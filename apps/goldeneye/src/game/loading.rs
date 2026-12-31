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
use ge_core::combat::{Board, Body, ShotEnd};
use ge_core::frame::{
    driver::Iteration,
    schedule::{FrameInput, Outcome, Slot, Visit},
};
use ge_core::mission::session::{
    NewGameRequest, OperationResult, Session, SessionId, UserId,
    local_users::name::{self, Caller, ProfileName},
};
use ge_core::{
    input::ControlDevice,
    versus::{Damage, Event as MatchEvent},
};

use super::split::{MAX_PLAYERS, PlayerPose, PlayerView};
use super::{
    FailureCategory, SessionStage, Snapshot, WorldEvidence, frame,
    live_hud::{LiveHud, stage::Stage},
    player::update::Progress,
    presentation,
    profile::FreshCampaignProfile,
    world::OwnedWorld,
    world_hooks::loader::LateStatus,
};
use crate::mission::MissionContext;

#[derive(Debug, Clone)]
pub(super) struct Counts {
    pub resources: usize,
    pub maps: usize,
    pub start_points: usize,
    pub world: Option<WorldEvidence>,
    /// The selected level's sound banks.
    pub sound_banks: Vec<u32>,
}

pub(super) trait Retained {
    fn counts(&self) -> Counts;
    fn take_render_world(&mut self) -> Option<presentation::World> {
        None
    }
    fn views(&self) -> [PlayerView; MAX_PLAYERS] {
        Default::default()
    }
    fn finish_session_load(
        &mut self,
        _session: &mut Session,
        _binding: &ge_core::mission::session::LoadBinding,
    ) -> Result<bool> {
        Ok(false)
    }
    fn begin_frame(&mut self, _request: frame::Request) {}
    /// The trigger part of the world tree pass.
    fn world_tree_pass(&mut self, _input: &FrameInput) -> Result<()> {
        Ok(())
    }
    /// The reconstructed part of the world's item handler passes.
    fn item_handler_passes(&mut self, _input: &FrameInput) -> Result<()> {
        Ok(())
    }
    fn trigger_evidence(&self) -> Option<super::live_triggers::Evidence> {
        None
    }
    fn movement_evidence(&self) -> Option<super::live_movement::Evidence> {
        None
    }
    /// The audible events since the last frame.
    fn take_sounds(&mut self) -> Vec<ge_core::sound::SoundEvent> {
        Vec::new()
    }
    fn second_movement_evidence(&self) -> Option<super::live_movement::Evidence> {
        None
    }
    fn versus_evidence(&self) -> Option<super::versus::Evidence> {
        None
    }
    fn weapon_evidence(&self) -> [Option<super::live_weapon::Evidence>; MAX_PLAYERS] {
        [None; MAX_PLAYERS]
    }
    fn pickup_evidence(&self) -> Option<super::pickups::Evidence> {
        None
    }
    fn enemy_evidence(&self) -> Option<super::enemies::Evidence> {
        None
    }
    fn enemies(&self) -> Vec<super::enemies::Seen> {
        Vec::new()
    }
    /// Every kind of character the level's spawners can bring.
    fn enemy_parts(&self) -> Vec<super::enemies::Part> {
        Vec::new()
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
    sounds: super::sounds::Sounds,
    /// The other local player of a split screen.
    second: Option<super::second::Second>,
    /// The match on its own map. While present, that map replaces the
    /// Tutorial's for movement, zones and drawing.
    versus: Option<super::versus::Versus>,
    enemies: super::enemies::Enemies,
    display: super::match_display::MatchDisplay,
    frame_input: Option<frame::Request>,
    weapons: [super::live_weapon::LiveWeapon; MAX_PLAYERS],
    pickups: super::pickups::Pickups,
    duel: super::duel::Duel,
    collect: super::duel_collect::Collect,
    hud: Stage,
}

/// Every exit path releases the admitted host session, including load failures
/// and cancellation during I/O. Native provider scheduling remains separate.
struct Admission(Session);
impl Drop for Admission {
    fn drop(&mut self) {
        let _ = self.0.teardown();
    }
}

/// The HUD describes the first player's device.
fn hud_device(request: &frame::Request) -> ControlDevice {
    request.players[0].map_or(ControlDevice::Remote, |local| local.input.device)
}

impl LoadedMission {
    /// Either player can continue past a blocking hint.
    fn hud_pass(&mut self, request: &frame::Request, seconds: f32) {
        let inputs = request.players.map(|local| local.map(|local| local.input));
        let player = self.world.hud_player();
        self.hud
            .advance(player, hud_device(request), &inputs, seconds);
        self.sounds.hud(self.hud.take_sounds());
    }

    pub fn player_pose(&self, slot: usize) -> Option<PlayerPose> {
        match slot {
            0 => self.world.player_pose(),
            _ => self.second.as_ref()?.pose(),
        }
    }

    /// Both players' shots leave from the cameras this frame committed. Every
    /// shot meets the same two bodies, so two players can hit each other in
    /// one frame.
    fn weapon_pass(&mut self, request: &frame::Request, dt: f32) -> Result<Vec<Damage>> {
        let views = self.views();
        let can_act = |slot| {
            self.versus
                .as_ref()
                .map_or(self.enemies.alive(slot), |versus| versus.can_act(slot))
        };
        let duel = request.duel_probe.then(|| self.duel.trigger());
        let mut shots = Vec::new();
        let mut bodies = Vec::new();
        for (slot, weapon) in self.weapons.iter_mut().enumerate() {
            let (view, movement) = match (slot, &self.second) {
                (0, _) => (views[0], &self.movement),
                (_, Some(second)) => (views[slot], &second.movement),
                _ => continue,
            };
            // A match hands out weapons with its spawns.
            if let (None, false, Some(guns)) = (&self.versus, weapon.armed(), &request.guns) {
                weapon.equip(guns.as_ref().clone());
            }
            let acts = can_act(slot);
            if let (true, Some(pose)) = (acts, view.pose) {
                bodies.push((slot, Body::player(pose.position, view.crouch)));
            }
            let held = duel.map_or_else(|| movement.held(), |held| held[slot]);
            let aspect = request.players[slot].map_or(4. / 3., |local| local.aim.aspect);
            let sight = view.camera.map(|camera| super::live_weapon::View {
                camera,
                aim: view.aim,
                aspect,
            });
            let held = held.filter(|_| acts);
            shots.extend(weapon.step(slot, held, sight, dt)?);
            let stance = super::live_weapon::Stance {
                steady: !movement.falling(),
                push: movement.push(),
                crouched: movement.crouch().crouched(),
            };
            weapon.aim(held, stance, dt);
            if let Some(pose) = view.pose {
                self.sounds
                    .weapon(slot, pose.position, weapon.held_key(), weapon.events());
            }
        }
        let map = stage(&self.context, self.versus.as_ref());
        let targets = if self.versus.is_none() {
            self.world.boards()
        } else {
            Vec::new()
        };
        let boards: Vec<Board> = targets.iter().map(|(_, board)| *board).collect();
        if self.versus.is_none() {
            let enemies = self.enemies.bodies();
            bodies.extend(enemies.map(|(index, body)| (MAX_PLAYERS + index, body)));
            for shot in &shots {
                self.enemies.hear(shot.origin, shot.shooter);
            }
        }
        let mut hits = Vec::new();
        for shot in shots {
            let (end, board) = self.weapons[shot.shooter].resolve(map, &shot, &bodies, &boards);
            self.sounds.impact(&end);
            if let Some(board) = board {
                self.world.board_shot(targets[board].0);
            }
            let ShotEnd::Player(hit) = end else {
                continue;
            };
            if let Some(index) = hit.target.checked_sub(MAX_PLAYERS) {
                let gun = self.weapons[shot.shooter].mission_damage();
                self.enemies.hit(index, &hit, &gun.unwrap_or(shot.damage));
            } else {
                hits.push(Damage {
                    attacker: Some(hit.shooter),
                    victim: hit.target,
                    amount: hit.damage,
                });
            }
        }
        Ok(hits)
    }

    /// The Tutorial's enemies and the players' health there.
    fn enemy_pass(&mut self, hits: &[Damage], seconds: f32) -> Result<()> {
        let views = self.views();
        let targets: Vec<_> = views
            .iter()
            .enumerate()
            .filter_map(|(slot, view)| {
                Some(ge_core::enemies::Target {
                    slot,
                    body: Body::player(view.pose?.position, view.crouch),
                })
            })
            .collect();
        self.enemies
            .follow(self.world.character_orders(), &targets)?;
        let mut damage = self.enemies.step(seconds, &targets, |from, way, range| {
            super::live_weapon::level_distance(&self.context, from, way, range)
        });
        for hit in hits {
            damage[hit.victim] += hit.amount;
        }
        for (trigger, report) in self.enemies.take_reports() {
            self.world.report_character(trigger, report);
        }
        let poses = std::array::from_fn(|slot| self.player_pose(slot));
        let returns = self.enemies.hurt_players(damage, poses, seconds);
        for (slot, start) in returns.into_iter().enumerate() {
            if let Some(start) = start {
                self.place_player(slot, start.position, start.yaw)?;
            }
            self.set_player_frozen(slot, !self.enemies.alive(slot));
        }
        Ok(())
    }

    /// Damage from falls that ended or turned deadly this frame.
    fn fall_damage(&mut self) -> impl Iterator<Item = Damage> + use<> {
        let second = self.second.as_mut().map(|second| &mut second.movement);
        [Some(&mut self.movement), second]
            .map(|movement| movement?.take_fall_damage())
            .into_iter()
            .enumerate()
            .filter_map(|(victim, amount)| {
                Some(Damage {
                    attacker: None,
                    victim,
                    amount: amount?,
                })
            })
    }

    /// Moves a player and clears its motion and pitch.
    pub fn place_player(&mut self, slot: usize, position: [f32; 3], yaw: f32) -> Result<()> {
        let pose = PlayerPose { position, yaw };
        let context = stage(&self.context, self.versus.as_ref());
        match (slot, &mut self.second) {
            (0, _) => self.world.place_player(context, &mut self.movement, pose),
            (1, Some(second)) => second.place(context, pose),
            _ => anyhow::bail!("player slot {slot} is not in this session"),
        }
    }

    /// A frozen player still falls and collides, but its input is ignored.
    pub fn set_player_frozen(&mut self, slot: usize, frozen: bool) {
        if slot == 0 {
            self.movement.set_frozen(frozen);
        } else if let Some(second) = &mut self.second {
            second.movement.set_frozen(frozen);
        }
    }

    /// Puts the first player on the match's map before anyone moves there.
    /// False until that player exists.
    fn enter_versus(&mut self) -> Result<bool> {
        let Some(entrance) = self.versus.as_ref().and_then(|versus| versus.entrance()) else {
            return Ok(true);
        };
        if self.player_pose(0).is_none() {
            return Ok(false);
        }
        self.place_player(0, entrance.position, entrance.yaw)?;
        if let Some(versus) = &mut self.versus {
            versus.enter();
        }
        Ok(true)
    }

    /// The match rules, given all of the frame's damage. Spawns are applied
    /// here, each with fresh guns.
    fn versus_pass(
        &mut self,
        hits: Vec<Damage>,
        request: &frame::Request,
        seconds: f32,
    ) -> Result<()> {
        let poses = [self.player_pose(0), self.player_pose(1)];
        let ([Some(first), Some(second)], Some(versus)) = (poses, &mut self.versus) else {
            return self.display_pass(poses, &[], &[], request, seconds);
        };
        let health = |versus: &super::versus::Versus| {
            std::array::from_fn::<_, MAX_PLAYERS, _>(|slot| versus.health(slot).unwrap_or(0.))
        };
        let grounded = [
            self.movement.grounded(),
            self.second
                .as_ref()
                .is_some_and(|second| second.movement.grounded()),
        ];
        let before = health(versus);
        let events = versus.step(seconds, [first, second], grounded, hits.clone())?;
        self.sounds
            .versus(&events, [first.position, second.position]);
        self.sounds.clock(versus.status(0));
        // Damage to a dead or protected player does not count.
        let after = health(versus);
        let hits: Vec<_> = hits
            .into_iter()
            .filter(|hit| after[hit.victim] < before[hit.victim])
            .collect();
        let mut spawned = false;
        for &event in &events {
            match event {
                MatchEvent::Spawned { slot, pose } => {
                    self.place_player(slot, pose.position, pose.yaw)?;
                    if let Some(guns) = &request.guns {
                        let guns = if request.duel_collect {
                            self.collect.guns(slot, guns)
                        } else {
                            guns.as_ref().clone()
                        };
                        self.weapons[slot].equip(guns);
                    }
                    spawned = true;
                }
                MatchEvent::Died { slot, .. } => {
                    let fell = [first, second][slot].position;
                    self.pickups.died(slot, &mut self.weapons[slot], fell);
                    if slot == 1 {
                        self.collect.dropped(fell, first.position);
                    }
                }
                MatchEvent::Ended { .. } => self.pickups.clear(),
            }
        }
        if let (true, true, Some(pose)) = (spawned, request.duel_probe, self.player_pose(0)) {
            self.place_player(1, pose.position, pose.yaw)?;
        }
        for slot in 0..MAX_PLAYERS {
            let frozen = !self
                .versus
                .as_ref()
                .is_some_and(|versus| versus.can_act(slot));
            self.set_player_frozen(slot, frozen);
        }
        self.pickup_pass(request, seconds);
        self.display_pass(poses, &hits, &events, request, seconds)
    }

    /// What each player's display shows from now on.
    fn display_pass(
        &mut self,
        poses: [Option<PlayerPose>; MAX_PLAYERS],
        hits: &[Damage],
        events: &[ge_core::versus::Event],
        request: &frame::Request,
        seconds: f32,
    ) -> Result<()> {
        let views = self.views();
        let happened = super::match_display::Happened {
            seconds,
            views: &views,
            aspects: request
                .players
                .map(|player| player.map_or(4. / 3., |local| local.aim.aspect)),
            poses,
            living: std::array::from_fn(|slot| {
                self.versus
                    .as_ref()
                    .is_some_and(|versus| versus.can_act(slot))
            }),
            accuracy: std::array::from_fn(|slot| self.weapons[slot].accuracy()),
            scoreboard: request
                .players
                .map(|player| player.is_some_and(|local| local.input.scoreboard())),
            hits,
            events,
            fired: std::array::from_fn(|slot| self.weapons[slot].events().fired),
            radar: self
                .versus
                .as_ref()
                .map_or_else(Default::default, |versus| versus.radar()),
        };
        let level = stage(&self.context, self.versus.as_ref());
        self.display.step(
            |from, way, range| super::live_weapon::level_distance(level, from, way, range),
            &happened,
        )
    }

    /// Both players at the dropped guns, after a match's deaths and spawns.
    fn pickup_pass(&mut self, request: &frame::Request, seconds: f32) {
        for slot in 0..MAX_PLAYERS {
            let versus = self.versus.as_ref();
            let acts = versus.map_or(self.enemies.alive(slot), |v| v.can_act(slot));
            let pose = self.player_pose(slot).filter(|_| acts);
            let held = match (slot, &self.second) {
                (0, _) if request.duel_collect => self.collect.held(),
                (0, _) => self.movement.held(),
                (_, Some(second)) => second.movement.held(),
                _ => None,
            };
            // A takedown comes before anything else Use can do.
            let took_down = match pose {
                Some(pose) if self.versus.is_none() && self.pickups.pressing(slot, held) => {
                    self.enemies.take_down(slot, pose, |from, way, range| {
                        super::live_weapon::level_distance(&self.context, from, way, range)
                    })
                }
                _ => false,
            };
            let weapon = &mut self.weapons[slot];
            let taken = self.pickups.step(slot, weapon, pose, held, seconds);
            if took_down {
                self.pickups.spend(slot);
            }
            if let Some(pose) = pose {
                self.sounds.pickup(slot, pose.position, taken);
            }
            if slot == 0 {
                self.collect.reached(taken);
            }
        }
    }
}

/// The characters the level's spawners bring, with their guns.
fn cast(world: &OwnedWorld, assets: &mut GameAssets) -> super::enemies::Cast {
    let rows = world.cast();
    let keys: Vec<_> = rows.iter().map(|&(.., gun)| gun).collect();
    let guns = super::original_gun::identity(assets, &keys).unwrap_or_else(|error| {
        eprintln!("The enemies' guns could not be read: {error:#}");
        vec![None; keys.len()]
    });
    rows.into_iter()
        .zip(guns)
        .filter_map(|((trigger, definition, _), gun)| {
            Some((
                trigger,
                super::enemies::Part {
                    definition,
                    gun: gun?,
                },
            ))
        })
        .collect()
}

/// The maps the players are on.
fn stage<'a>(
    context: &'a MissionContext,
    versus: Option<&'a super::versus::Versus>,
) -> &'a MissionContext {
    versus.map_or(context, |versus| &versus.map)
}

impl Retained for LoadedMission {
    fn counts(&self) -> Counts {
        Counts {
            resources: self.context.retained_resources().len(),
            maps: self.context.retained_map_count(),
            start_points: self.context.prepared_start_point_count(),
            world: Some(self.world.evidence().clone()),
            sound_banks: super::sounds::level_banks(stage(&self.context, self.versus.as_ref())),
        }
    }
    fn take_render_world(&mut self) -> Option<presentation::World> {
        self.render_world.take()
    }
    fn views(&self) -> [PlayerView; MAX_PLAYERS] {
        let camera = self.world.camera_snapshot();
        let first = PlayerView {
            camera: if self.second.is_some() {
                camera.map(presentation::CameraSnapshot::for_split)
            } else {
                camera
            },
            aim: self.movement.aim_point(),
            pose: self.world.player_pose(),
            crouch: self.movement.crouch().amount(),
            falling: self.movement.falling(),
            ..PlayerView::default()
        };
        let second = self.second.as_ref().map(|second| second.view());
        let mut views = [first, second.unwrap_or_default()];
        let drops = [
            Some(&self.movement),
            self.second.as_ref().map(|second| &second.movement),
        ]
        .map(|movement| movement.map_or(0., |movement| movement.crouch().view_drop()));
        for (view, drop) in views.iter_mut().zip(drops) {
            view.camera = view.camera.map(|camera| camera.lowered(drop));
        }
        for (view, weapon) in views.iter_mut().zip(&self.weapons) {
            view.status.ammo = weapon.ammo();
            view.impacts = weapon.impacts();
            view.grip = weapon.grip();
            let zoom = weapon.raised().zoom;
            view.camera = view.camera.map(|camera| camera.zoomed(zoom));
        }
        let placed = if self.versus.is_none() {
            self.world.placed_guns()
        } else {
            Vec::new()
        };
        let boards = if self.versus.is_none() {
            self.world.boards()
        } else {
            Vec::new()
        };
        for (slot, view) in views.iter_mut().enumerate() {
            view.status.display = self.display.display(slot);
            view.boards = std::array::from_fn(|at| boards.get(at).map(|(_, board)| *board));
            view.status.pickup = self.pickups.note(slot);
            view.guns = self.pickups.shown(&placed);
        }
        if let Some(versus) = &self.versus {
            for (slot, view) in views.iter_mut().enumerate() {
                view.status.health = versus.health(slot);
                view.status.versus = versus.status(slot);
                if !versus.alive(slot) {
                    // Nobody sees a dead player's figure or its aim marker.
                    view.pose = None;
                    view.aim = None;
                }
            }
        } else {
            for (slot, view) in views.iter_mut().enumerate() {
                view.status.health = view.pose.map(|_| self.enemies.health(slot));
                if !self.enemies.alive(slot) {
                    view.pose = None;
                    view.aim = None;
                }
            }
        }
        views
    }
    fn begin_frame(&mut self, request: frame::Request) {
        self.hud.queue(request.hud_event);
        self.frame_input = Some(request);
    }
    fn world_tree_pass(&mut self, input: &FrameInput) -> Result<()> {
        // A match map replaces the Tutorial, whose triggers then stay idle.
        if self.versus.is_some() || self.hud.holds_mission() {
            return Ok(());
        }
        let stance = super::live_triggers::Stance {
            crouched: self.movement.crouch().crouched(),
            aiming: self.weapons[0].raised().aiming,
        };
        let mut hands = self.pickups.hands(0, &mut self.weapons[0]);
        let requests = self.world.trigger_pass(&input.step, stance, &mut hands)?;
        let taken = hands.taken;
        self.pickups.placed(0, taken);
        self.sounds.triggers(self.world.take_trigger_sounds());
        let request = self
            .frame_input
            .as_ref()
            .context("mission frame input was not captured")?;
        self.hud
            .request(self.world.hud_player(), hud_device(request), &requests);
        Ok(())
    }
    fn trigger_evidence(&self) -> Option<super::live_triggers::Evidence> {
        if self.versus.is_some() {
            return None;
        }
        self.world.trigger_evidence()
    }
    fn item_handler_passes(&mut self, input: &FrameInput) -> Result<()> {
        let request = self
            .frame_input
            .clone()
            .context("mission frame input was not captured")?;
        // A blocking hint, one this frame's triggers showed included, holds
        // both players and the last committed cameras.
        if self.hud.holds_mission() {
            self.hud_pass(&request, input.step.seconds_step);
            // The button that continues past the hint must not also act.
            self.movement.forget_presses();
            if let Some(second) = &mut self.second {
                second.movement.forget_presses();
            }
            for weapon in &mut self.weapons {
                weapon.forget_presses();
            }
            return Ok(());
        }
        // Source order: the component tick (v19c) precedes the commit, then
        // physics, then the handler update poses the skeleton.
        self.world.player_animation_stage(&input.step)?;
        if !self.enter_versus()? {
            return self.world.item_handler_passes();
        }
        let mut probes = [request.movement_probe; MAX_PLAYERS];
        if request.duel_probe {
            let poses = std::array::from_fn(|slot| self.player_pose(slot));
            probes = super::duel::Duel::sticks(poses).map(Some);
            if request.duel_collect {
                probes[0] = Some(self.collect.stick(poses[0]));
            }
        }
        let living = (0..MAX_PLAYERS)
            .all(|slot| self.versus.as_ref().is_none_or(|versus| versus.alive(slot)));
        let feet = |pose: Option<PlayerPose>| pose.filter(|_| living).map(|pose| pose.position);
        self.movement.set_neighbour(feet(self.player_pose(1)));
        let mut players = request.players;
        for (player, weapon) in players.iter_mut().zip(&self.weapons) {
            if let Some(player) = player {
                player.aim.sights = weapon.raised();
            }
        }
        let context = stage(&self.context, self.versus.as_ref());
        let elapsed = Duration::from_secs_f32(input.step.seconds_step);
        self.world
            .movement_pass(context, &mut self.movement, players[0], probes[0], elapsed)?;
        self.sounds.movement(0, self.movement.feet());
        // Movement runs first so the pose and eye read the moved player item.
        self.world.item_handler_passes()?;
        let first = feet(self.player_pose(0));
        if let Some(second) = &mut self.second {
            second.movement.set_neighbour(first);
            second.step(context, &mut self.world, players[1], probes[1], elapsed)?;
            self.sounds.movement(1, second.movement.feet());
        }
        if self.versus.is_none() {
            self.hud_pass(&request, input.step.seconds_step);
        }
        let mut hits = self.weapon_pass(&request, input.step.seconds_step)?;
        hits.extend(self.fall_damage());
        if self.versus.is_none() {
            self.enemy_pass(&hits, input.step.seconds_step)?;
            self.pickup_pass(&request, input.step.seconds_step);
            return Ok(());
        }
        self.versus_pass(hits, &request, input.step.seconds_step)
    }
    fn versus_evidence(&self) -> Option<super::versus::Evidence> {
        Some(super::versus::Evidence {
            display: self.display.evidence(),
            ..self.versus.as_ref()?.evidence().clone()
        })
    }
    fn weapon_evidence(&self) -> [Option<super::live_weapon::Evidence>; MAX_PLAYERS] {
        let two = self.second.is_some();
        std::array::from_fn(|slot| (slot == 0 || two).then(|| self.weapons[slot].evidence()))
    }
    fn pickup_evidence(&self) -> Option<super::pickups::Evidence> {
        Some(self.pickups.evidence())
    }
    fn enemy_evidence(&self) -> Option<super::enemies::Evidence> {
        self.versus.is_none().then(|| self.enemies.evidence())
    }
    fn enemies(&self) -> Vec<super::enemies::Seen> {
        self.enemies.seen()
    }
    fn enemy_parts(&self) -> Vec<super::enemies::Part> {
        self.enemies.parts()
    }
    fn take_hud(&mut self) -> Option<frame::HudFrame> {
        self.hud.take_frame()
    }
    fn player_progress(&self) -> Option<Progress> {
        self.world.player_progress()
    }
    fn movement_evidence(&self) -> Option<super::live_movement::Evidence> {
        Some(self.movement.evidence().clone())
    }
    fn take_sounds(&mut self) -> Vec<ge_core::sound::SoundEvent> {
        self.sounds.queue.take()
    }
    fn second_movement_evidence(&self) -> Option<super::live_movement::Evidence> {
        Some(self.second.as_ref()?.evidence().clone())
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
        enemy_parts: Vec<super::enemies::Part>,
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

/// Who plays, and the multiplayer level two players use.
#[derive(Debug, Clone, Copy)]
pub(super) struct LocalMatch {
    pub players: usize,
    pub level: u32,
}

pub(super) fn spawn(
    path: PathBuf,
    request: NewGameRequest,
    identity: u64,
    profile: Option<FreshCampaignProfile>,
    resource_states: super::resource_states::Shared,
    world_hooks: super::world_hooks::Attempt,
    local: LocalMatch,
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
        // Both parts of a match map must load, or the players share the
        // Tutorial without match rules.
        let versus = (local.players > 1).then(|| {
            let versus = super::versus::Versus::load(&mut assets, local.level, identity)?;
            let scenes = presentation::World::prepare(&versus.map)?;
            Ok::<_, anyhow::Error>((versus, scenes))
        });
        let (versus, mut render_world) = match versus {
            Some(Ok((versus, scenes))) => (Some(versus), scenes),
            Some(Err(error)) => {
                eprintln!(
                    "multiplayer level {:08x} is unavailable; using the Tutorial without match rules: {error:#}",
                    local.level
                );
                (None, presentation::World::prepare(&context)?)
            }
            None => (None, presentation::World::prepare(&context)?),
        };
        // Only another player's view shows a player's character.
        if local.players > 1 {
            render_world.character = crate::character::Model::load(&mut assets)
                .inspect_err(|error| {
                    eprintln!("player character unavailable; drawing box figures: {error:#}");
                })
                .ok()
                .map(Box::new);
        }
        render_world.arms = crate::character::Arms::load(&mut assets)
            .inspect_err(|error| eprintln!("first-person arms unavailable: {error:#}"))
            .ok()
            .map(Box::new);
        let stage = stage(&context, versus.as_ref());
        let movement = super::live_movement::LiveMovement::build(stage)?;
        let second = (local.players > 1)
            .then(|| super::second::Second::build(stage))
            .transpose()?;
        let hud = LiveHud::load(&mut assets)
            .inspect_err(|error| eprintln!("mission HUD unavailable: {error:#}"))
            .ok();
        let enemies = super::enemies::Enemies::new(cast(&world, &mut assets), request.difficulty());
        Ok(LoadedMission {
            enemies,
            _assets: assets,
            context,
            world,
            render_world: Some(render_world),
            movement,
            sounds: Default::default(),
            second,
            versus,
            display: Default::default(),
            frame_input: None,
            weapons: Default::default(),
            pickups: Default::default(),
            duel: Default::default(),
            collect: Default::default(),
            hud: Stage::new(hud),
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
    let (frames, frame_requests) = mpsc::sync_channel::<frame::Request>(1);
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
            let enemy_parts = retained.enemy_parts();
            if events_tx
                .send(Event::Loaded {
                    counts,
                    render_world,
                    enemy_parts,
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
                            Slot::WorldTreePass,
                            Box::new(|retained: &mut R, input| retained.world_tree_pass(input)),
                            "world countdown timer and trigger inputs without an owner",
                        )?;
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
                            retained.begin_frame(request.clone());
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
    receipt.views = retained.views();
    receipt.second_movement = retained.second_movement_evidence();
    receipt.weapons = retained.weapon_evidence();
    receipt.pickups = retained.pickup_evidence();
    receipt.enemy_counts = retained.enemy_evidence();
    receipt.enemies = retained.enemies();
    receipt.movement = retained.movement_evidence();
    receipt.sounds = retained.take_sounds();
    receipt.versus = retained.versus_evidence();
    receipt.player = retained.player_progress();
    receipt.triggers = retained.trigger_evidence();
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
