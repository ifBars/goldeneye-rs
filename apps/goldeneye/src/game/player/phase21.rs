//! Loader phase 21 on the published player: completion poll, user binding, the
//! five user snapshot refreshes, the StartPoint attach, the camera item and the
//! view tail through the first camera update.
mod camera;
mod script;
pub(in crate::game::player) mod update;
mod view;

use super::Owned;
use anyhow::{Context, Result, bail, ensure};
use ge_core::mission::{
    player::world::World,
    source_rng::SourceRngOwner,
    trigger_scripts::{Program, Vm},
    triggers::runtime::{Event, post_creation_event},
};
use ge_core::mission::{
    player::{
        identity::{CompletionId, ItemId, PlayerId},
        item_registry,
    },
    session::{
        Session,
        local_users::State,
        player_load::{
            phase21::{
                Advance, Phase21, SnapshotRefresh, Stage, Step, Target,
                snapshot::{BOOT_PRESET, ControlRecord, ControllerDevices, UserSnapshotCache},
                startpoint::{self, StartPointFields, StartPointTarget},
            },
            publication::{CompletionObject, OwnedCompletion, UserCompletion},
        },
    },
    triggers::{AnimatorState, Registry, TriggerId},
};

/// The host's keyboard and mouse stand for the first controller channel.
const HOST_CHANNEL: u32 = 0;
/// 0x805de780: the host presents a wide view. The user cache is seeded from the
/// same byte, so the value does not change which refresh reports a change.
const HOST_WIDESCREEN: u8 = 1;
/// `gameplay_input` maps keyboard and mouse to a Wii Remote with Nunchuk:
/// extension type 1, no GameCube pad.
const HOST_DEVICES: ControllerDevices = ControllerDevices {
    manager_present: true,
    gamecube_connected: false,
    gamecube_exclusion: None,
    remote_extension: 1,
};
/// Game owner +0x37c. Only a death restart or a level link sets it, and a fresh
/// New Game has run neither.
const FRESH_GAME_BYTE_37C: u8 = 0;
/// Game owner +0x646. Level setup (0x8000e000) stores zero before this phase and
/// only 0x80009a40 sets it.
const FRESH_GAME_BYTE_646: u8 = 0;

/// The owners phase 21 reaches besides the player itself.
pub(crate) struct Phase21World<'a> {
    pub session: &'a Session,
    pub rng: &'a mut SourceRngOwner,
    pub world: &'a mut World,
    pub items: &'a mut item_registry::Registry,
    pub triggers: &'a mut Registry,
    /// Trigger script programs by animator identity.
    pub scripts: &'a [Option<Program>],
}

struct Snapshot {
    record: ControlRecord,
    cache: UserSnapshotCache,
}

#[derive(Default)]
pub(super) struct Retained {
    pub cursor: Phase21,
    /// The user+34 store: the player's own EXItem.
    pub user_item: Option<ItemId>,
    pub pending: Option<&'static str>,
    snapshot: Option<Snapshot>,
    /// Refresh calls answered and how many of them reported a change.
    pub refreshes: u32,
    pub refresh_changes: u32,
    /// user+8c..+108 = 0.
    pub tail_cleared: bool,
    pub input_channel_linked: bool,
    pub startpoint: Option<TriggerId>,
    pub startpoint_attached: bool,
    /// The StartPoint's script instance after its creation event, and the
    /// messages that run delivered.
    pub script: Option<Box<Vm>>,
    pub script_deliveries: u32,
    /// user+10c, set only around the camera factory call.
    camera_creation: bool,
    pub camera: Option<camera::Camera>,
    /// user+3c holds the camera item.
    pub user_camera: bool,
    pub view: view::ViewTail,
    pub update: Option<update::Update>,
    /// Session mode word the phase-21 update ran under.
    session_mode: Option<u32>,
}

impl Retained {
    fn camera_update(
        &mut self,
        player: &mut Owned,
        world: &mut World,
        rng: &mut SourceRngOwner,
    ) -> Result<()> {
        // The camera pass only visits a camera item that exists, and this one
        // is scheduled once the view tail has run its first update.
        let (Stage::Returned, Some(camera), Some(session_mode)) =
            (self.cursor.stage(), self.camera.as_mut(), self.session_mode)
        else {
            return Ok(());
        };
        self.update = Some(update::update(
            player,
            camera,
            self.view.render_mut()?,
            world,
            rng,
            session_mode,
        )?);
        Ok(())
    }

    /// Phase 21 returned with a camera item, so in-mission updates visit the
    /// player and its camera.
    pub fn scheduled(&self) -> bool {
        matches!(self.cursor.stage(), Stage::Returned) && self.camera.is_some()
    }

    /// User bytes +0x136 and +0x137.
    pub fn hint_bytes(&self) -> Option<[u8; 2]> {
        let cache = &self.snapshot.as_ref()?.cache;
        Some([cache.flag(0x136).ok()?, cache.flag(0x137).ok()?])
    }

    pub fn controller_classic(&self) -> Option<u8> {
        self.snapshot
            .as_ref()
            .map(|snapshot| snapshot.cache.classic())
    }
}

impl Owned {
    /// The creation operation has returned and the caller stored the created
    /// byte.
    pub(super) fn created(&self) -> bool {
        self.publication
            .as_ref()
            .is_some_and(|prefix| prefix.cursor().returned())
    }

    /// The view the latest camera update committed, if one ran.
    pub fn committed_view(&self) -> Option<ge_core::camera::CameraView> {
        self.phase21
            .as_ref()?
            .update
            .map(|update| update.frame.view)
    }

    /// The first user's user+34 item is linked.
    pub fn user_item_linked(&self) -> bool {
        self.phase21
            .as_ref()
            .is_some_and(|phase| phase.user_item.is_some())
    }

    /// One scheduled camera update after phase 21 returned.
    pub fn camera_pass(&mut self, world: &mut World, rng: &mut SourceRngOwner) -> Result<()> {
        let Some(mut retained) = self.phase21.take() else {
            return Ok(());
        };
        let result = retained.camera_update(self, world, rng);
        self.phase21 = Some(retained);
        result
    }

    /// Phase 21 ran its completion stores, so the loader owes phase 22.
    pub fn phase22_queued(&self) -> bool {
        self.phase21
            .as_ref()
            .is_some_and(|phase| phase.cursor.stage() == Stage::Returned)
    }

    /// The late loader's stop replaces phase 21's own dependency.
    pub fn record_late_loader(&mut self, pending: &'static str) {
        if let Some(phase) = &mut self.phase21 {
            phase.pending = Some(pending);
        }
    }

    /// One poll of loader case 21 for the returned creation operation.
    pub fn advance_phase21(&mut self, context: Phase21World<'_>) -> Result<()> {
        if !self.created() {
            return Ok(());
        }
        ensure!(self.phase21.is_none(), "phase21 poll replays");
        let mut retained = Retained::default();
        let mut cursor = Phase21::new();
        let result = cursor.advance(&mut Owners {
            player: self,
            context,
            retained: &mut retained,
        });
        retained.cursor = cursor;
        let pending = match &result {
            Ok(Advance::Waiting { .. }) => Some("phase21_completion_poll"),
            Ok(Advance::Pending(reason)) => Some(*reason),
            Ok(Advance::QueuePhase22) => Some("loader_phase22"),
            Err(_) => None,
        };
        retained.pending = pending;
        // The reached prefix stays retained when a provider fails.
        self.phase21 = Some(retained);
        result.map(|_| ())
    }
}

struct Owners<'a, 'b> {
    player: &'a mut Owned,
    context: Phase21World<'b>,
    retained: &'a mut Retained,
}

impl Owners<'_, '_> {
    fn identity(&self) -> PlayerId {
        self.player.base.player()
    }
    fn completion(&self) -> Option<OwnedCompletion> {
        self.player
            .publication
            .as_ref()
            .and_then(|p| p.completion())
    }
    fn user_completion(&self, user: usize) -> Result<UserCompletion> {
        ensure!(user == 0, "phase21 local user is absent");
        let managers = self
            .context
            .session
            .managers()
            .context("phase21 manager absent")?;
        let object = match managers.user_completion {
            None => None,
            Some(id) => {
                let object = self
                    .completion()
                    .filter(|object| object.id() == id)
                    .context("phase21 linked completion has no owner")?;
                let backlink: Option<CompletionId> = self.player.base.completion();
                Some(CompletionObject {
                    kind: object.kind(),
                    interface_linked: backlink == Some(id),
                })
            }
        };
        Ok(UserCompletion {
            user_present: true,
            object,
        })
    }
    fn user_item(&self) -> Result<ItemId> {
        self.retained.user_item.context("phase21 user item absent")
    }
    /// The user record and cache as the user constructor left them, from the
    /// boot config record. No saved profile is read.
    fn snapshot(&mut self) -> Result<&mut Snapshot> {
        if self.retained.snapshot.is_none() {
            let preset = self
                .player
                .loadout
                .supplied_data()
                .control_preset(BOOT_PRESET)?;
            let mut record = ControlRecord::boot_default(&preset);
            let cache = UserSnapshotCache::construct(HOST_CHANNEL, &mut record, HOST_WIDESCREEN);
            self.retained.snapshot = Some(Snapshot { record, cache });
        }
        self.retained
            .snapshot
            .as_mut()
            .context("phase21 snapshot owner absent")
    }
    fn camera(&mut self) -> Result<(&mut camera::Camera, &mut World)> {
        let camera = self
            .retained
            .camera
            .as_mut()
            .context("phase21 camera owner absent")?;
        Ok((camera, &mut *self.context.world))
    }
    fn startpoint(&self, index: usize) -> Result<TriggerId> {
        self.context
            .triggers
            .catalog()
            .get(index)
            .copied()
            .context("phase21 StartPoint index is outside the catalog")
    }
}

/// Providers only a checkpoint restore or a network session reaches.
fn unreached<T>() -> Result<T> {
    bail!("phase21 restore or network provider is not reconstructed")
}

impl Target for Owners<'_, '_> {
    fn phase_resource_word(&mut self) -> Result<u32> {
        // 8000c10c copies the current level word into the gate at level load.
        Ok(self.context.session.request().level_hash())
    }
    fn user_completions(&mut self) -> Result<Vec<UserCompletion>> {
        Ok(vec![self.user_completion(0)?])
    }
    fn binding_resource_word(&mut self) -> Result<u32> {
        Ok(self.context.session.request().level_hash())
    }
    fn user_count(&mut self) -> Result<usize> {
        let managers = self
            .context
            .session
            .managers()
            .context("phase21 manager absent")?;
        Ok(usize::try_from(managers.local_user_count)?)
    }
    fn resolve_completion(&mut self, user: usize) -> Result<UserCompletion> {
        self.user_completion(user)
    }
    fn store_user_player(&mut self, user: usize, bound: bool) -> Result<()> {
        // Publication already stored the same player through user+38.
        let identity = self.identity();
        let managers = self
            .context
            .session
            .managers()
            .context("phase21 manager absent")?;
        ensure!(
            user == 0
                && bound
                && managers.user.player_association.state() == State::Bound(identity),
            "phase21 user player differs from publication"
        );
        Ok(())
    }
    fn link_user_item(&mut self, user: usize) -> Result<bool> {
        ensure!(user == 0, "phase21 local user is absent");
        self.retained.user_item = self.player.base.item();
        Ok(self.retained.user_item.is_some())
    }
    fn refresh_snapshot(&mut self, user: usize, call: SnapshotRefresh) -> Result<Step<bool>> {
        ensure!(user == 0, "phase21 local user is absent");
        // 0x80108e80 looks the player up in the user list; a NULL player+98c
        // makes the player itself the key, and user+38 already holds it.
        ensure!(
            self.player.base.word(0x98c) == Some(0),
            "phase21 player association is not the constructor NULL"
        );
        let snapshot = self.snapshot()?;
        let changed = match call {
            SnapshotRefresh::At801c82f0 => snapshot.cache.refresh_controller(&HOST_DEVICES)?,
            SnapshotRefresh::At801cd900 => snapshot
                .cache
                .refresh_flags(&snapshot.record, HOST_WIDESCREEN),
            SnapshotRefresh::At801cdaa0 => snapshot.cache.refresh_class(&mut snapshot.record),
            SnapshotRefresh::At801cdc30 => snapshot.cache.refresh_first_sticks(&snapshot.record),
            SnapshotRefresh::At801cde70 => snapshot.cache.refresh_second_sticks(&snapshot.record),
        };
        self.retained.refreshes += 1;
        self.retained.refresh_changes += u32::from(changed);
        Ok(Step::Done(changed))
    }
    fn session_mode(&mut self) -> Result<u32> {
        Ok(self.context.session.mode())
    }
    fn network_join_active(&mut self) -> Result<bool> {
        // Manager +0x10 and +0x14 are BSS and only a network session stores
        // them. This host constructs none.
        Ok(false)
    }
    fn clear_snapshot_tail(&mut self, _: usize) -> Result<()> {
        self.retained.tail_cleared = true;
        Ok(())
    }
    fn link_player_tuning(&mut self, _: usize) -> Result<()> {
        let channel = self.snapshot()?.cache.index();
        self.player.base.link_input_channel(channel)?;
        self.retained.input_channel_linked = true;
        Ok(())
    }
    fn user_item_position(&mut self, _: usize) -> Result<[f32; 4]> {
        let item = self.user_item()?;
        Ok(self
            .context
            .world
            .item(item)?
            .position_bits()
            .map(f32::from_bits))
    }
    fn startpoint_positions(&mut self) -> Result<Vec<[f32; 4]>> {
        let triggers = &self.context.triggers;
        triggers
            .catalog()
            .iter()
            .map(|&id| {
                Ok(triggers
                    .trigger(id)?
                    .common()
                    .position_bits
                    .map(f32::from_bits))
            })
            .collect()
    }
    fn attach_startpoint(&mut self, _: usize, index: usize) -> Result<()> {
        let trigger = self.startpoint(index)?;
        let item = self.user_item()?;
        self.context
            .world
            .item_mut(item)?
            .attach_start_point(trigger);
        self.context
            .triggers
            .attach_start_point_item(trigger, item)?;
        self.retained.startpoint = Some(trigger);
        Ok(())
    }
    fn startpoint_attached(&mut self, _: usize, index: usize) -> Result<Step<()>> {
        let id = self.startpoint(index)?;
        let object = self.context.triggers.trigger(id)?;
        let numeric = object.runtime_numeric();
        let fields = StartPointFields {
            mask: object.common().property_mask_raw,
            flags: object.runtime_header_flags_raw(),
            numeric1: numeric[1],
            numeric6: numeric[6],
        };
        let result = startpoint::attached(fields, &mut Attach { owners: self, id })?;
        self.retained.startpoint_attached = result == Step::Done(());
        Ok(result)
    }
    fn set_camera_creation_flag(&mut self, _: usize, value: bool) -> Result<()> {
        self.retained.camera_creation = value;
        Ok(())
    }
    fn create_camera_item(&mut self, _: usize) -> Result<Step<bool>> {
        ensure!(
            self.retained.camera_creation && self.retained.camera.is_none(),
            "camera factory runs once, under the user's creation byte"
        );
        let target = self.user_item()?;
        self.retained.camera = Some(camera::create(
            self.context.world,
            self.context.items,
            target,
        )?);
        Ok(Step::Done(true))
    }
    fn store_user_camera(&mut self, _: usize, present: bool) -> Result<()> {
        self.retained.user_camera = present;
        Ok(())
    }
    fn register_camera(&mut self, _: usize) -> Result<Step<()>> {
        let (camera, world) = self.camera()?;
        camera.register(world)?;
        Ok(Step::Done(()))
    }
    fn ensure_camera_physics(&mut self, _: usize) -> Result<Step<()>> {
        let (camera, world) = self.camera()?;
        camera.ensure_physics(world)?;
        Ok(Step::Done(()))
    }
    fn set_camera_mode_zero(&mut self, _: usize) -> Result<Step<()>> {
        self.camera()?.0.set_mode_zero()?;
        Ok(Step::Done(()))
    }
    fn restore_byte_set(&mut self) -> Result<bool> {
        // 0x806eb9d9 is set only by a checkpoint restore; none ran.
        Ok(false)
    }
    fn call_800caf40(&mut self) -> Result<Step<()>> {
        unreached()
    }
    fn game_byte_646(&mut self) -> Result<u8> {
        Ok(FRESH_GAME_BYTE_646)
    }
    /// 0x80009a40: each user's player forgets +0xfed and the application takes
    /// its item position, then the game view is set up.
    fn call_80009a40(&mut self) -> Result<Step<()>> {
        self.player.base.store_view_reset_byte()?;
        if let Some(item) = self.retained.user_item {
            // 0x800081e0 skips only a player whose +0x704 word is six.
            if self.player.base.word(0x704) != Some(6) {
                let item = self.context.world.item(item)?;
                if item.zone() == u16::MAX {
                    return Ok(Step::Pending("phase21_position_zone_8032ac70"));
                }
                let position = item.position_bits().map(f32::from_bits);
                let zone = item.zone();
                self.retained.view.record_position(position, zone);
            }
        }
        self.retained.view.initialize_game_view()?;
        Ok(Step::Done(()))
    }
    /// 0x801ad470: the session's view layout exists in modes two and three.
    fn lookup_801ad470(&mut self) -> Result<bool> {
        Ok(matches!(self.context.session.mode(), 2 | 3))
    }
    /// 0x80170c90 with the one-view layout; 0x801c8160 links the view to the
    /// user's camera handler and player.
    fn call_80170c90(&mut self) -> Result<Step<()>> {
        ensure!(
            self.user_count()? == 1,
            "split-screen view layouts are not reconstructed"
        );
        let camera = match self.retained.camera.as_ref() {
            Some(camera) => Some(
                self.context
                    .world
                    .item(camera.item)?
                    .position_bits()
                    .map(f32::from_bits),
            ),
            None => None,
        };
        self.retained.view.create_render_view(camera)?;
        self.player.base.link_render_view()?;
        Ok(Step::Done(()))
    }
    fn render_view_rect_words(&mut self) -> Result<Option<[i32; 4]>> {
        Ok(self.retained.view.render.map(|render| render.viewport.rect))
    }
    fn configure_listener(&mut self) -> Result<Step<()>> {
        self.retained.view.write_view_point()?;
        Ok(Step::Done(()))
    }
    fn store_game_view_defaults(&mut self) -> Result<()> {
        self.retained.view.store_game_defaults()
    }
    fn configure_game_view(&mut self, rect: [f32; 4]) -> Result<Step<()>> {
        self.retained.view.configure_game(rect)?;
        Ok(Step::Done(()))
    }
    fn copy_loader_scalars(&mut self) -> Result<()> {
        // The view keeps the words the loader stored at phase 16.
        ensure!(
            self.retained.view.game.is_some(),
            "game view owner is absent"
        );
        Ok(())
    }
    fn render_view_virtual(&mut self) -> Result<Step<()>> {
        // GX view application belongs to the host renderer.
        self.retained.view.host_adaptations += 1;
        Ok(Step::Done(()))
    }
    fn register_world_view(&mut self) -> Result<Step<()>> {
        // 0x8032b450 builds portal visibility for the renderer. The host draws
        // every retained static map instead.
        self.retained.view.world_view_registered = true;
        self.retained.view.host_adaptations += 1;
        Ok(Step::Done(()))
    }
    fn finish_view_registration(&mut self) -> Result<Step<()>> {
        // 0x802deb10 waits for queued loads; the host loads synchronously.
        self.retained.view.registration_finished = true;
        self.retained.view.host_adaptations += 1;
        Ok(Step::Done(()))
    }
    fn camera_handler_present(&mut self, user: usize) -> Result<bool> {
        ensure!(user == 0, "phase21 local user is absent");
        Ok(self.retained.user_camera && self.retained.camera.is_some())
    }
    fn update_camera(&mut self, user: usize) -> Result<Step<()>> {
        ensure!(user == 0, "phase21 local user is absent");
        let session_mode = self.context.session.mode();
        self.retained.session_mode = Some(session_mode);
        let camera = self
            .retained
            .camera
            .as_mut()
            .context("phase21 camera owner absent")?;
        self.retained.update = Some(update::update(
            self.player,
            camera,
            self.retained.view.render_mut()?,
            self.context.world,
            self.context.rng,
            session_mode,
        )?);
        Ok(Step::Done(()))
    }
    fn clear_restore_byte(&mut self) -> Result<()> {
        // 0x806eb9d9 is already zero; no checkpoint restore ran.
        Ok(())
    }
    fn manager_14_present(&mut self) -> Result<bool> {
        // Only a network session stores manager +0x14.
        Ok(false)
    }
    fn set_owner_flag_200(&mut self) -> Result<Step<()>> {
        unreached()
    }
}

/// The StartPoint virtual's view of the same owners.
struct Attach<'a, 'b, 'c> {
    owners: &'a mut Owners<'b, 'c>,
    id: TriggerId,
}

impl StartPointTarget for Attach<'_, '_, '_> {
    fn animator_event_100(&mut self) -> Result<Step<()>> {
        let requested = self.owners.player.request.selection().requested_id_after;
        let linked = self.handler_is_player()?;
        let object = self.owners.context.triggers.trigger(self.id)?;
        let identity = object.runtime_numeric()[0];
        let program = match object.animator() {
            // No script object: +0x84 is NULL.
            AnimatorState::NotRequired | AnimatorState::StoppedAbsent => {
                return Ok(Step::Done(()));
            }
            AnimatorState::Pending | AnimatorState::Failed => {
                return Ok(Step::Pending("phase21_startpoint_animator_owner"));
            }
            AnimatorState::Initialized(id) => usize::try_from(id.get() - 1)
                .ok()
                .and_then(|at| self.owners.context.scripts.get(at))
                .context("StartPoint script identity has no owner")?,
        };
        let Some(program) = program.clone() else {
            return Ok(Step::Pending("phase21_startpoint_script_program"));
        };
        let mut host = script::Host {
            linked,
            identity,
            requested,
        };
        let creation =
            post_creation_event(self.owners.context.triggers, self.id, program, &mut host)?;
        let delivered = creation
            .report
            .events
            .iter()
            .filter(|event| matches!(event, Event::Delivered { .. }))
            .count();
        self.owners.retained.script_deliveries = u32::try_from(delivered)?;
        self.owners.retained.script = creation.script;
        Ok(if creation.report.halted.is_some() {
            Step::Pending("phase21_startpoint_script_803acee0")
        } else if !creation.report.requests.is_empty() {
            Step::Pending("phase21_startpoint_script_unperformed_work")
        } else {
            Step::Done(())
        })
    }
    fn handler_is_player(&mut self) -> Result<bool> {
        let item = self.owners.user_item()?;
        Ok(self.owners.context.world.item(item)?.handler() == Some(self.owners.identity()))
    }
    fn call_8010ff60(&mut self) -> Result<Step<()>> {
        Ok(Step::Pending("phase21_player_8010ff60"))
    }
    fn call_80157650(&mut self, _: u32) -> Result<Step<()>> {
        Ok(Step::Pending("phase21_player_animation_80157650"))
    }
    fn game_byte_37c(&mut self) -> Result<u8> {
        Ok(FRESH_GAME_BYTE_37C)
    }
    fn player_virtual_138(&mut self) -> Result<Step<()>> {
        Ok(Step::Pending("phase21_player_virtual_138"))
    }
    fn store_player_byte_1030(&mut self, value: u8) -> Result<()> {
        self.owners.player.base.store_start_point_byte(value)
    }
    fn store_numeric1(&mut self, value: u32) -> Result<()> {
        self.owners
            .context
            .triggers
            .store_start_point_numeric1(self.id, value)
    }
}
