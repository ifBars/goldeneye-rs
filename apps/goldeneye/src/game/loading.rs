//! Mission CPU ownership never crosses the worker boundary. In particular
//! GameAssets' non-Send disc partition is created, retained and dropped on this
//! thread. A detached static render payload may cross after it is decoded.
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TryRecvError},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, ensure};
use ge_assets::resource::GameAssets;
use ge_core::frame::{
    driver::Iteration,
    schedule::{FrameInput, Outcome, Slot, Visit},
};
use ge_core::mission::session::{
    NewGameRequest, OperationResult, Session, SessionId, UserId,
    local_users::name::{self, Caller, ProfileName},
};

use super::{
    FailureCategory, SessionStage, Snapshot, WorldEvidence, frame, live_hud::LiveHud,
    player::update::Progress, presentation, profile::FreshCampaignProfile, world::OwnedWorld,
    world_hooks::loader::LateStatus,
};
use crate::mission::MissionContext;

#[derive(Debug, Clone)]
pub(super) struct Counts {
    pub resources: usize,
    pub maps: usize,
    pub start_points: usize,
    pub world: Option<WorldEvidence>,
}

pub(super) trait Retained {
    fn counts(&self) -> Counts;
    fn take_render_world(&mut self) -> Option<presentation::World> {
        None
    }
    fn camera_snapshot(&self) -> Option<presentation::CameraSnapshot> {
        None
    }
    fn finish_session_load(
        &mut self,
        _session: &mut Session,
        _binding: &ge_core::mission::session::LoadBinding,
    ) -> Result<bool> {
        Ok(false)
    }
    /// The reconstructed part of the world's item handler passes.
    fn begin_frame(&mut self, _request: frame::Request) {}
    fn item_handler_passes(&mut self, _input: &FrameInput) -> Result<()> {
        Ok(())
    }
    fn movement_evidence(&self) -> Option<super::live_movement::Evidence> {
        None
    }
    fn aim_point(&self) -> Option<presentation::AimPoint> {
        None
    }
    /// The values the gameplay HUD shows. Each stays `None` without a producer.
    fn player_status(&self) -> Option<super::status::PlayerStatus> {
        None
    }
    fn weapon(&self) -> Option<&super::live_weapon::LiveWeapon> {
        None
    }
    /// Counts of the player's per-frame update.
    fn player_progress(&self) -> Option<Progress> {
        None
    }
    /// The HUD the latest in-mission frame produced, once.
    fn take_hud(&mut self) -> Option<frame::HudFrame> {
        None
    }
    /// A dispatched frame completed its in-mission update.
    fn in_mission_update_completed(&mut self) -> Result<Option<LateStatus>> {
        Ok(None)
    }
}

struct LoadedMission {
    _assets: GameAssets,
    context: MissionContext,
    world: OwnedWorld,
    render_world: Option<presentation::World>,
    movement: super::live_movement::LiveMovement,
    frame_input: Option<(
        crate::gameplay_input::player::PlayerInput,
        Option<[f32; 2]>,
        crate::gameplay_input::aim::AimInput,
    )>,
    weapon: super::live_weapon::LiveWeapon,
    weapon_spec: Option<ge_core::combat::WeaponSpec>,
    /// `None` when its assets did not load or it failed; the mission goes on.
    hud: Option<LiveHud>,
    hud_event: Option<super::live_hud::probe::Event>,
    hud_frame: Option<frame::HudFrame>,
}

impl LoadedMission {
    /// Advance the text HUD after the player's update. A HUD fault is
    /// reported once and drops the HUD, not the mission.
    fn hud_pass(&mut self, device: ge_core::input::ControlDevice, seconds: f32) {
        let player = self.world.hud_player();
        let Some(hud) = self.hud.as_mut() else {
            return;
        };
        hud.bind_player(player, device);
        let event = self.hud_event.take();
        let result = event
            .map_or(Ok(()), |event| event.apply(hud))
            .and_then(|()| {
                hud.advance(super::live_hud::Inputs {
                    player,
                    device,
                    // The trigger pass owns the pause and its continue input.
                    continue_requested: false,
                    seconds,
                })
            });
        let (layers, evidence) = match result {
            Ok((_, layers)) => (layers, hud.evidence().clone()),
            Err(error) => {
                eprintln!("mission HUD stopped: {error:#}");
                self.hud = None;
                Default::default()
            }
        };
        self.hud_frame = Some(frame::HudFrame { layers, evidence });
    }
}

/// Every exit path releases the admitted host session, including load failures
/// and cancellation during I/O. Native provider scheduling remains separate.
struct Admission(Session);
impl Drop for Admission {
    fn drop(&mut self) {
        let _ = self.0.teardown();
    }
}

impl LoadedMission {
    /// Shots leave from the camera this frame committed.
    fn weapon_pass(&mut self, aspect: f32, dt: f32) -> Result<()> {
        if let Some(spec) = self.weapon_spec
            && !self.weapon.armed()
        {
            self.weapon.give(spec)?;
        }
        let view = self
            .world
            .camera_snapshot()
            .map(|camera| super::live_weapon::View {
                camera,
                aim: self.movement.aim_point(),
                aspect,
            });
        if let Some(shot) = self.weapon.step(0, self.movement.held(), view, dt)? {
            // The mission has no other player to hit yet.
            self.weapon.resolve(&self.context, &shot, &[]);
        }
        Ok(())
    }
}

impl Retained for LoadedMission {
    fn counts(&self) -> Counts {
        Counts {
            resources: self.context.retained_resources().len(),
            maps: self.context.retained_map_count(),
            start_points: self.context.prepared_start_point_count(),
            world: Some(self.world.evidence().clone()),
        }
    }
    fn take_render_world(&mut self) -> Option<presentation::World> {
        self.render_world.take()
    }
    fn camera_snapshot(&self) -> Option<presentation::CameraSnapshot> {
        self.world.camera_snapshot()
    }
    fn begin_frame(&mut self, request: frame::Request) {
        // A paced-out request keeps its event for the next frame that runs.
        self.hud_event = request.hud_event.or(self.hud_event.take());
        self.frame_input = Some((request.input, request.movement_probe, request.aim));
        self.weapon_spec = request.weapon;
    }
    fn item_handler_passes(&mut self, input: &FrameInput) -> Result<()> {
        let (sample, probe, aim) = self
            .frame_input
            .context("mission frame input was not captured")?;
        // Source order: the component tick (v19c) precedes the commit, then
        // physics, then the handler update poses the skeleton.
        self.world.player_animation_stage(&input.step)?;
        self.world.movement_pass(
            &self.context,
            &mut self.movement,
            sample,
            probe,
            aim,
            Duration::from_secs_f32(input.step.seconds_step),
        )?;
        // Movement runs first so the pose and eye read the moved player item.
        self.world.item_handler_passes()?;
        self.hud_pass(sample.device, input.step.seconds_step);
        self.weapon_pass(aim.aspect, input.step.seconds_step)
    }
    fn take_hud(&mut self) -> Option<frame::HudFrame> {
        self.hud_frame.take()
    }
    fn player_status(&self) -> Option<super::status::PlayerStatus> {
        Some(super::status::PlayerStatus {
            ammo: self.weapon.ammo(),
            ..Default::default()
        })
    }
    fn weapon(&self) -> Option<&super::live_weapon::LiveWeapon> {
        Some(&self.weapon)
    }
    fn player_progress(&self) -> Option<Progress> {
        self.world.player_progress()
    }
    fn aim_point(&self) -> Option<presentation::AimPoint> {
        self.movement.aim_point()
    }
    fn movement_evidence(&self) -> Option<super::live_movement::Evidence> {
        Some(self.movement.evidence().clone())
    }
    fn in_mission_update_completed(&mut self) -> Result<Option<LateStatus>> {
        self.world.in_mission_update_completed()
    }
    fn finish_session_load(
        &mut self,
        session: &mut Session,
        binding: &ge_core::mission::session::LoadBinding,
    ) -> Result<bool> {
        self.world
            .finish_session_load(session, binding, &self.context, &mut self._assets)
    }
}

pub(super) enum Event {
    Loading(Snapshot),
    Loaded {
        counts: Counts,
        render_world: Option<presentation::World>,
    },
    Ready {
        manager_flags: u32,
        user_flags: u32,
        player_created: bool,
    },
    Frame(frame::Receipt),
    Failed(FailureCategory),
}

pub(super) struct Worker {
    pub events: Receiver<Event>,
    pub frames: SyncSender<frame::Request>,
    pub cancel: Option<SyncSender<()>>,
    pub handle: JoinHandle<()>,
}

pub(super) fn spawn(
    path: PathBuf,
    request: NewGameRequest,
    identity: u64,
    profile: Option<FreshCampaignProfile>,
    resource_states: super::resource_states::Shared,
    world_hooks: super::world_hooks::Attempt,
) -> Result<Worker> {
    spawn_with(request, identity, profile, move |request| {
        // The typed NewGame request corresponds to source handoff flag1.
        // Reset values before mission loading while retaining the shared owner.
        world_hooks.ensure_current()?;
        world_hooks.new_game_loader_handoff()?;
        resource_states.new_game_handoff()?;
        let attempt = ge_core::mission::loader::phase::AttemptId::new(identity)?;
        let mut work = ge_core::mission::loader::work::WorkOwner::new(
            attempt,
            ge_core::mission::loader::work::Budget { tickets: 128 },
        )?;
        work.enqueue(attempt, request.level_hash())?;
        let mut inputs = None;
        work.execute_next(attempt, |_| {
            let mut assets = GameAssets::open(&path, "Filelist.bin")?;
            ensure!(
                assets.disc.identity.game_id == "SJBE52" && assets.disc.identity.revision == 0,
                "game session requires SJBE52 revision zero"
            );
            let context = MissionContext::load_with_start_point(
                &mut assets,
                request.level_hash(),
                request.difficulty(),
                request.start_point_id(),
            )?;
            let data = assets
                .disc
                .supplied_data(ge_assets::supplied_data::LoadBudget {
                    max_dol_bytes: 16 * 1024 * 1024,
                    retained_data_bytes: 1024 * 1024,
                })?;
            inputs = Some((assets, context, data));
            Ok(())
        })?;
        let (mut assets, context, data) = inputs
            .ok_or_else(|| anyhow::anyhow!("mission input callback did not retain its owners"))?;
        let world = OwnedWorld::build(
            &context,
            data,
            resource_states,
            &mut assets,
            world_hooks,
            work,
        )?;
        let render_world = presentation::World::prepare(&context)?;
        let movement = super::live_movement::LiveMovement::build(&context)?;
        let hud = LiveHud::load(&mut assets)
            .inspect_err(|error| eprintln!("mission HUD unavailable: {error:#}"))
            .ok();
        Ok(LoadedMission {
            _assets: assets,
            context,
            world,
            render_world: Some(render_world),
            movement,
            frame_input: None,
            hud,
            hud_event: None,
            hud_frame: None,
            weapon: Default::default(),
            weapon_spec: None,
        })
    })
}

/// R deliberately has no Send bound: its value is constructed and destroyed
/// inside the spawned closure, and only Counts leave the thread.
pub(super) fn spawn_with<F, R>(
    request: NewGameRequest,
    identity: u64,
    profile: Option<FreshCampaignProfile>,
    load: F,
) -> Result<Worker>
where
    F: FnOnce(NewGameRequest) -> Result<R> + Send + 'static,
    R: Retained + 'static,
{
    let (events_tx, events) = mpsc::sync_channel(4);
    let (frames, frame_requests) = mpsc::sync_channel(1);
    let (cancel, cancelled) = mpsc::sync_channel(1);
    let handle = thread::Builder::new()
        .name("goldeneye-game-session".to_owned())
        .spawn(move || {
            let admitted = admit(request, identity, profile.as_ref());
            let mut session = match admitted {
                Ok(session) => Admission(session),
                Err(_) => {
                    let _ = events_tx.send(Event::Failed(FailureCategory::Admission));
                    return;
                }
            };
            if stopped(&cancelled) {
                return;
            }
            let binding = match session.0.bind_loader(
                ge_core::mission::loader::phase::AttemptId::new(identity)
                    .expect("admission identity is nonzero"),
            ) {
                Ok(binding) => binding,
                Err(_) => {
                    let _ = events_tx.send(Event::Failed(FailureCategory::Admission));
                    return;
                }
            };
            let mut snapshot = Snapshot::admitting(request);
            let managers = session.0.managers().expect("admitted owned user managers");
            snapshot.stage = SessionStage::Loading;
            snapshot.session_active = true;
            snapshot.local_users = managers.local_user_count;
            snapshot.mode = session.0.mode();
            snapshot.backend = session.0.backend();
            snapshot.manager_ready_flags_raw = managers.readiness_flags_raw;
            snapshot.user_ready_flags_raw = managers.user.flags_raw;
            snapshot.source_create_counter = session.0.source_create_counter();
            snapshot.created_session_selected = session.0.active() == Some(session.0.identity());
            if events_tx.send(Event::Loading(snapshot)).is_err() {
                return;
            }
            let mut retained = match load(request) {
                Ok(retained) => retained,
                Err(error) => {
                    eprintln!("mission provider failed: {error:#}");
                    let _ = events_tx.send(Event::Failed(FailureCategory::Loading));
                    return;
                }
            };
            if stopped(&cancelled) {
                return;
            }
            let ready = match retained.finish_session_load(&mut session.0, &binding) {
                Ok(ready) => ready,
                Err(error) => {
                    eprintln!("mission finalizer failed: {error:#}");
                    let _ = events_tx.send(Event::Failed(FailureCategory::Loading));
                    return;
                }
            };
            if stopped(&cancelled) {
                return;
            }
            let counts = retained.counts();
            let render_world = retained.take_render_world();
            if events_tx
                .send(Event::Loaded {
                    counts,
                    render_world,
                })
                .is_err()
            {
                return;
            }
            if ready {
                let managers = session
                    .0
                    .managers()
                    .expect("admitted manager owner remains retained");
                if events_tx
                    .send(Event::Ready {
                        manager_flags: managers.readiness_flags_raw,
                        user_flags: managers.user.flags_raw,
                        player_created: managers.user.created_byte_raw != 0,
                    })
                    .is_err()
                {
                    return;
                }
                let mut frame_loop =
                    match frame::WorkerLoop::<R>::new(Instant::now()).and_then(|mut frame_loop| {
                        frame_loop.bind_partial(
                            Slot::ItemHandlerPasses,
                            Box::new(|retained: &mut R, input| retained.item_handler_passes(input)),
                            "third-person pose, posed player root motion and other item handler updates",
                        )?;
                        Ok(frame_loop)
                    }) {
                        Ok(frame_loop) => frame_loop,
                        Err(error) => {
                            eprintln!("mission frame driver failed: {error:#}");
                            let _ = events_tx.send(Event::Failed(FailureCategory::Worker));
                            return;
                        }
                    };
                loop {
                    if stopped(&cancelled) {
                        break;
                    }
                    match frame_requests.recv_timeout(Duration::from_millis(16)) {
                        Ok(request) => {
                            retained.begin_frame(request);
                            let mut receipt = frame_loop.iterate(&mut retained, request);
                            if let Err(error) = after_frame(&mut retained, &mut receipt) {
                                eprintln!("mission frame failed: {error:#}");
                                let _ = events_tx.send(Event::Failed(FailureCategory::Worker));
                                break;
                            }
                            if events_tx.send(Event::Frame(receipt)).is_err() {
                                break;
                            }
                        }
                        Err(RecvTimeoutError::Timeout) => {}
                        Err(RecvTimeoutError::Disconnected) => break,
                    }
                }
            } else {
                // Hold the actual session, partition and mission until
                // cancellation or controller shutdown; no JSON reconstruction
                // or detached owner.
                let _ = cancelled.recv();
            }
            drop(retained);
            drop(session);
        })?;
    Ok(Worker {
        events,
        frames,
        cancel: Some(cancel),
        handle,
    })
}

/// A frame whose hooks all returned hands its in-mission update to the late
/// loader, then publishes the current camera.
fn after_frame(retained: &mut impl Retained, receipt: &mut frame::Receipt) -> Result<()> {
    if let Iteration::Ran { trace, .. } = &receipt.iteration {
        if let Some(Visit {
            slot,
            outcome: Outcome::Failed(error),
        }) = trace
            .visits
            .iter()
            .find(|visit| matches!(visit.outcome, Outcome::Failed(_)))
        {
            anyhow::bail!("frame slot {slot:?} failed: {error}");
        }
        // A suspended or gated frame never reaches the in-mission update.
        if !trace.stopped && trace.visits.iter().any(|v| v.slot == Slot::EngineClocks) {
            receipt.loader = retained.in_mission_update_completed()?;
        }
    }
    receipt.camera = retained.camera_snapshot();
    receipt.aim = retained.aim_point();
    receipt.status = retained.player_status();
    if let Some(weapon) = retained.weapon() {
        receipt.impacts = weapon.impacts();
        receipt.weapon = Some(weapon.evidence());
    }
    receipt.movement = retained.movement_evidence();
    receipt.player = retained.player_progress();
    receipt.hud = retained.take_hud();
    Ok(())
}

fn stopped(cancelled: &Receiver<()>) -> bool {
    !matches!(cancelled.try_recv(), Err(TryRecvError::Empty))
}

/// Explicit single-player host provider adaptation. Native operation scheduling,
/// external provider handles and account/profile history are not reproduced.
fn admit(
    request: NewGameRequest,
    identity: u64,
    profile: Option<&FreshCampaignProfile>,
) -> Result<Session> {
    let id = SessionId::new(identity)?;
    let user = UserId::new(identity)?;
    let mut session = Session::begin(request, id, user);
    session.mode_result(OperationResult::Succeeded)?;
    session.begin_create()?;
    // The campaign path supplies one local user (ordinal zero). A failed
    // provider read is not an empty profile and cannot select a caller default.
    let record = profile.map_or(ProfileName::Unavailable, |profile| {
        ProfileName::Captured(profile.name())
    });
    session.capture_local_user_name(name::select(Caller::SessionSetup, 0, &[], record)?)?;
    session.create_result(OperationResult::Succeeded)?;
    ensure!(
        session.select_pending(id)?,
        "owned session selection failed"
    );
    session.admission_result(OperationResult::Succeeded)?;
    ensure!(
        session.active() == Some(id),
        "owned session was not admitted"
    );
    Ok(session)
}
