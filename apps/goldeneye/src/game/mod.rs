//! Owned single-player CPU session controller for the existing native window.
//! All non-Send source ownership remains in its worker; only typed state/counts
//! reach the window. Retained map data never promotes world/player readiness.
mod actors;
mod bodies;
pub(crate) mod duel;
mod duel_collect;
pub(crate) mod enemies;
mod evidence;
mod frame;
mod host_aim;
mod level_line;
mod live_fall;
pub(crate) mod live_grenades;
pub(crate) mod live_hud;
mod live_input;
mod live_movement;
mod live_triggers;
pub(crate) mod live_weapon;
mod loading;
mod match_display;
mod objects;
pub(crate) mod original_gun;
pub(crate) mod pickups;
mod player;
pub(crate) mod presentation;
pub(crate) mod profile;
mod resource_states;
mod second;
mod sounds;
pub(crate) mod split;
pub(crate) mod status;
mod stick_aim;
pub(crate) mod tour;
pub(crate) mod versus;
pub mod view;
mod world;
mod world_hooks;

use std::{
    path::PathBuf,
    sync::mpsc::{TryRecvError, TrySendError},
    thread::JoinHandle,
    time::Instant,
};

use anyhow::{Result, ensure};
use ge_core::mission::session::{CampaignLevel, NewGameRequest};

pub use actors::Evidence as ActorDefinitionEvidence;
pub use evidence::{Evidence, FailureCategory, SessionStage, Snapshot};
pub use player::Evidence as PlayerInitializationEvidence;
pub use resource_states::Evidence as ResourceStateEvidence;
pub use world::Evidence as WorldEvidence;
pub use world::NavigationEvidence;
pub use world::PostTriggerResourceEvidence;
pub use world_hooks::Evidence as WorldHookEvidence;
pub use world_hooks::loader::Evidence as LoaderEvidence;

/// Host budget, not an original provider/thread count. A new attempt is refused
/// until an old non-interruptible asset read exits when this budget is full.
const MAX_RETIRED: usize = 2;

/// Where a one-player game begins instead of the Tutorial's start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entrance {
    pub level: CampaignLevel,
    pub start_point: u32,
}

pub struct Controller {
    path: PathBuf,
    profile: Option<profile::FreshCampaignProfile>,
    /// The first player's saved name; replaces `profile` when present.
    named: Option<profile::FreshCampaignProfile>,
    resource_states: resource_states::Shared,
    world_hooks: world_hooks::Shared,
    current: Option<loading::Worker>,
    retired: Vec<JoinHandle<()>>,
    snapshot: Option<Snapshot>,
    render_world: Option<presentation::World>,
    enemy_parts: Vec<enemies::Part>,
    enemies: Vec<enemies::Seen>,
    sounds: sounds::Pending,
    views: [split::PlayerView; split::MAX_PLAYERS],
    /// Local players in the current or latest session.
    players: usize,
    entrance: Option<Entrance>,
    /// Who each player is in a match.
    characters: [crate::character::CharacterSource; 2],
    /// What the split-screen players chose.
    match_setup: ge_core::versus::MatchSetup,
    /// The multiplayer level the command line put in place of the chosen map.
    versus_level: Option<u32>,
    hud: Vec<ge_render::frontend::Layer>,
    hud_probe: live_hud::probe::Script,
    visits: tour::Visits,
    aim_targets: bool,
    /// The guns players start with; a single player goes without by default.
    guns: Option<std::sync::Arc<ge_core::combat::Arsenal>>,
    /// The guns split-screen players carry when no others are chosen.
    versus_guns: Option<std::sync::Arc<ge_core::combat::Arsenal>>,
    /// The loadouts split-screen players choose from, by key.
    loadouts: std::collections::BTreeMap<u32, std::sync::Arc<ge_core::combat::Arsenal>>,
    duel_probe: Option<duel::DuelProbe>,
    duel_collect: bool,
    frame: frame::Evidence,
    next_identity: u64,
    requested: u64,
    loaded: u64,
    cancelled: u64,
    failed: u64,
    retired_worker_failures: u64,
}

impl Controller {
    pub fn new(path: PathBuf, profile: Option<profile::FreshCampaignProfile>) -> Self {
        Self {
            path,
            profile,
            named: None,
            resource_states: resource_states::Shared::from_constructor(),
            world_hooks: world_hooks::Shared::from_constructor(),
            current: None,
            retired: Vec::new(),
            snapshot: None,
            render_world: None,
            enemy_parts: Vec::new(),
            enemies: Vec::new(),
            sounds: Default::default(),
            views: Default::default(),
            players: 1,
            hud: Vec::new(),
            hud_probe: Default::default(),
            visits: Default::default(),
            aim_targets: false,
            guns: None,
            versus_guns: None,
            loadouts: Default::default(),
            duel_probe: None,
            match_setup: Default::default(),
            versus_level: None,
            duel_collect: false,
            entrance: None,
            characters: crate::character::CharacterSource::match_defaults(),
            frame: frame::Evidence::fresh(),
            next_identity: 1,
            requested: 0,
            loaded: 0,
            cancelled: 0,
            failed: 0,
            retired_worker_failures: 0,
        }
    }

    /// Authored HUD events for bounded developer probes.
    pub(crate) fn with_hud_probe(mut self, probe: live_hud::probe::Script) -> Self {
        self.hud_probe = probe;
        self
    }

    /// Who each player is in the next match.
    #[allow(dead_code, reason = "the match setup page will call it")]
    pub fn set_characters(&mut self, characters: [crate::character::CharacterSource; 2]) {
        self.characters = characters;
    }

    pub fn set_entrance(&mut self, entrance: Option<Entrance>) {
        self.entrance = entrance;
    }

    pub fn set_versus_level(&mut self, level: u32) {
        self.versus_level = Some(level);
    }

    /// The menu's choices for later split screens. The map gives way to
    /// [`Self::set_versus_level`].
    pub fn set_match_setup(&mut self, setup: ge_core::versus::MatchSetup) {
        self.match_setup = setup;
    }

    pub(crate) fn split_layout(&self) -> ge_core::versus::SplitLayout {
        self.match_setup.split
    }

    /// Names the campaign profile of later sessions; `None` keeps the
    /// original new-profile name.
    pub fn set_profile_name(&mut self, name: Option<&ge_core::profile::Name>) {
        self.named = name.map(profile::FreshCampaignProfile::named);
    }

    /// `players` is one, or two for a split screen.
    pub fn start(&mut self, request: NewGameRequest, players: usize) -> Result<()> {
        ensure!(
            (1..=split::MAX_PLAYERS).contains(&players),
            "unsupported local player count"
        );
        let request = match self.entrance.filter(|_| players == 1) {
            Some(entrance) => request.at(entrance.level, entrance.start_point),
            None => request,
        };
        ensure!(
            !self.is_active(),
            "a game session attempt is already active"
        );
        let profile = self.named.as_ref().or(self.profile.as_ref()).cloned();
        let resource_states = self.resource_states.clone();
        let world_hooks = self.fresh_world_hooks();
        let setup = self.match_setup;
        let local = loading::LocalMatch {
            players,
            level: self.versus_level.unwrap_or(setup.level()),
            rules: setup.rules(),
            layout: setup.split,
            guns: self.starting_ids(players),
            characters: self.characters.clone(),
        };
        let result = self.start_recovering(request, move |path, request, identity| {
            let attempt = world_hooks.begin(identity)?;
            let result = loading::spawn(
                path,
                request,
                identity,
                profile,
                resource_states,
                attempt,
                local,
            );
            if result.is_err() {
                world_hooks.invalidate();
            }
            result
        });
        if result.is_ok() {
            self.players = players;
        }
        result
    }

    /// Every session starts as the first one did. The original destroys its
    /// players when a session ends; nothing here does, and a player left behind
    /// stops the next one from finishing its setup and from moving.
    fn fresh_world_hooks(&mut self) -> world_hooks::Shared {
        self.world_hooks.invalidate();
        self.world_hooks = world_hooks::Shared::from_constructor();
        self.world_hooks.clone()
    }

    pub fn advance_frame_clock(&self, elapsed: std::time::Duration) -> Result<()> {
        self.world_hooks.advance(elapsed)
    }

    fn start_recovering(
        &mut self,
        request: NewGameRequest,
        spawn: impl FnOnce(PathBuf, NewGameRequest, u64) -> Result<loading::Worker>,
    ) -> Result<()> {
        ensure!(
            !self.is_active(),
            "a game session attempt is already active"
        );
        if self.start_with(request, spawn).is_err() {
            self.requested += 1;
            self.snapshot = Some(Snapshot::admitting(request));
            self.fail(FailureCategory::Worker);
        }
        Ok(())
    }

    fn start_with(
        &mut self,
        request: NewGameRequest,
        spawn: impl FnOnce(PathBuf, NewGameRequest, u64) -> Result<loading::Worker>,
    ) -> Result<()> {
        ensure!(
            !self.is_active(),
            "a game session attempt is already active"
        );
        self.render_world = None;
        self.sounds = Default::default();
        self.views = Default::default();
        self.enemies.clear();
        self.hud.clear();
        self.frame.cancelled();
        self.reap_finished();
        ensure!(
            self.retired.len() < MAX_RETIRED,
            "previous session workers are still stopping"
        );
        let next = self
            .next_identity
            .checked_add(1)
            .ok_or_else(|| anyhow::anyhow!("session identity budget exhausted"))?;
        let worker = spawn(self.path.clone(), request, self.next_identity)?;
        self.next_identity = next;
        self.current = Some(worker);
        self.snapshot = Some(Snapshot::admitting(request));
        self.requested += 1;
        Ok(())
    }

    pub fn poll(&mut self) -> Result<()> {
        self.reap_finished();
        // The fixed protocol sends at most three events; this is additionally
        // bounded so no event callback can become an unbounded drain loop.
        for _ in 0..4 {
            let result = match self.current.as_ref() {
                Some(worker) => worker.events.try_recv(),
                None => break,
            };
            match result {
                Ok(loading::Event::Loading(snapshot)) => {
                    if self
                        .snapshot
                        .as_ref()
                        .is_some_and(|s| s.stage == SessionStage::Admitting)
                    {
                        self.snapshot = Some(snapshot);
                    } else {
                        self.fail(FailureCategory::Worker);
                    }
                }
                Ok(loading::Event::Loaded {
                    counts,
                    render_world,
                    enemy_parts,
                }) => {
                    if let Some(snapshot) = self
                        .snapshot
                        .as_mut()
                        .filter(|s| s.stage == SessionStage::Loading)
                    {
                        snapshot.stage = SessionStage::AwaitingWorld;
                        snapshot.resources_retained = counts.resources;
                        snapshot.map_instances = counts.maps;
                        snapshot.source_start_points = counts.start_points;
                        snapshot.static_render_scenes =
                            render_world.as_ref().map_or(0, |world| world.scenes.len());
                        snapshot.world_initialization = counts.world;
                        self.sounds.banks = Some(counts.sound_banks);
                        self.render_world = render_world;
                        self.enemy_parts = enemy_parts;
                        self.loaded += 1;
                    } else {
                        self.fail(FailureCategory::Worker);
                    }
                }
                Ok(loading::Event::Ready {
                    manager_flags,
                    user_flags,
                    player_created,
                }) => {
                    if let Some(snapshot) = self
                        .snapshot
                        .as_mut()
                        .filter(|snapshot| snapshot.stage == SessionStage::AwaitingWorld)
                    {
                        ensure!(
                            manager_flags & 0x100 != 0 && user_flags & 0x100 != 0,
                            "world readiness did not reach the admitted user"
                        );
                        snapshot.stage = if player_created {
                            SessionStage::AwaitingCamera
                        } else {
                            SessionStage::AwaitingPlayer
                        };
                        snapshot.player_created = player_created;
                        snapshot.world_registered = true;
                        snapshot.manager_ready_flags_raw = manager_flags;
                        snapshot.user_ready_flags_raw = user_flags;
                    } else {
                        self.fail(FailureCategory::Worker);
                    }
                }
                Ok(loading::Event::Frame(mut receipt)) => {
                    if !self.frame.in_flight {
                        self.fail(FailureCategory::Worker);
                        continue;
                    }
                    self.frame.completed(&receipt);
                    self.sounds.receive(receipt.sounds);
                    // Paced-out requests keep the previous frame's layers.
                    if let Some(hud) = receipt.hud.take() {
                        self.hud = hud.layers;
                    }
                    ensure!(
                        receipt
                            .views
                            .iter()
                            .filter_map(|view| view.camera)
                            .all(|camera| camera.source == presentation::CameraSource::Live),
                        "worker supplied a non-live gameplay camera"
                    );
                    self.enemies = receipt.enemies;
                    if receipt.views[0].camera.is_some() {
                        self.views = receipt.views;
                        if let Some(snapshot) = self.snapshot.as_mut() {
                            snapshot.camera_ready = true;
                        }
                    }
                    if self.frame.level_exited() {
                        // The next level is not built, so the mission ends here.
                        self.views = Default::default();
                        self.enemies.clear();
                        self.enemies.clear();
                        if let Some(snapshot) = self.snapshot.as_mut() {
                            snapshot.stage = SessionStage::LevelExited;
                            snapshot.camera_ready = false;
                        }
                    }
                }
                Ok(loading::Event::Failed(category)) => self.fail(category),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    if !self
                        .snapshot
                        .as_ref()
                        .is_some_and(|s| s.stage == SessionStage::Failed)
                    {
                        self.fail(FailureCategory::Worker);
                    }
                    break;
                }
            }
        }
        Ok(())
    }

    fn fail(&mut self, category: FailureCategory) {
        self.world_hooks.invalidate();
        if let Some(snapshot) = self.snapshot.as_mut() {
            if snapshot.stage != SessionStage::Failed {
                self.failed += 1;
            }
            snapshot.stage = SessionStage::Failed;
            snapshot.session_active = false;
            snapshot.failure = Some(category);
            snapshot.local_users = 0;
            snapshot.mode = 0;
            snapshot.backend = 0;
            snapshot.created_session_selected = false;
            snapshot.resources_retained = 0;
            snapshot.map_instances = 0;
            snapshot.source_start_points = 0;
            snapshot.static_render_scenes = 0;
            snapshot.world_initialization = None;
            snapshot.world_registered = false;
            snapshot.player_created = false;
            snapshot.camera_ready = false;
            snapshot.manager_ready_flags_raw = 0;
            snapshot.user_ready_flags_raw = 0;
        }
        self.render_world = None;
        self.sounds = Default::default();
        self.views = Default::default();
        self.enemies.clear();
        self.hud.clear();
        self.frame.cancelled();
    }

    /// Signal/drop channels and retire the handle only. No join, disc read or
    /// wait runs in this window-event callback.
    pub fn cancel(&mut self) -> bool {
        if self.snapshot.take().is_none() {
            return false;
        }
        self.world_hooks.invalidate();
        self.render_world = None;
        self.sounds = Default::default();
        self.views = Default::default();
        self.enemies.clear();
        self.hud.clear();
        self.frame.cancelled();
        self.cancelled += 1;
        if let Some(mut worker) = self.current.take() {
            worker.cancel.take();
            self.retired.push(worker.handle);
        }
        true
    }

    /// The players have left the result of a match: cancel the session.
    pub fn match_left(&self) -> bool {
        self.is_active() && self.frame.match_left()
    }

    /// Mission frames that ran, rather than being paced out.
    pub fn frames_ran(&self) -> u64 {
        self.frame.ran
    }

    pub fn is_active(&self) -> bool {
        self.snapshot.is_some()
    }

    pub fn snapshot(&self) -> Option<&Snapshot> {
        self.snapshot.as_ref()
    }

    /// Queue at most one frame request without blocking the native window.
    /// The worker retains the session used as the scheduler context.
    pub fn request_frame(
        &mut self,
        requested_at: Instant,
        players: [Option<crate::gameplay_input::local_players::LocalInput>; split::MAX_PLAYERS],
        movement_probe: Option<[f32; 2]>,
    ) -> Result<bool> {
        if self.frame.in_flight
            || !self.snapshot.as_ref().is_some_and(|snapshot| {
                matches!(
                    snapshot.stage,
                    SessionStage::AwaitingPlayer | SessionStage::AwaitingCamera
                )
            })
        {
            return Ok(false);
        }
        let Some(worker) = self.current.as_ref() else {
            return Ok(false);
        };
        let hud_event = self.hud_probe.due(self.frame.ran);
        let visit = self.visits.due(self.frame.ran);
        match worker.frames.try_send(frame::Request {
            requested_at,
            players,
            movement_probe,
            guns: self.starting_guns(self.players),
            duel_probe: self.duel_probe,
            duel_collect: self.duel_collect,
            hud_event,
            visit,
            aim_targets: self.aim_targets,
        }) {
            Ok(()) => {
                if hud_event.is_some() {
                    self.hud_probe.sent();
                }
                if visit.is_some() {
                    self.visits.sent();
                }
                self.frame.requested();
                Ok(true)
            }
            Err(TrySendError::Full(_)) => Ok(false),
            Err(TrySendError::Disconnected(_)) => {
                anyhow::bail!("mission frame worker disconnected")
            }
        }
    }

    pub(crate) fn take_render_world(&mut self) -> Option<presentation::World> {
        self.render_world.take()
    }

    /// Every kind of enemy the level can bring, once it has loaded.
    #[expect(dead_code, reason = "Drawing the enemies will read it.")]
    pub(crate) fn enemy_parts(&self) -> &[enemies::Part] {
        &self.enemy_parts
    }

    /// The enemies after the latest frame, bodies included.
    pub(crate) fn enemies(&self) -> &[enemies::Seen] {
        &self.enemies
    }

    pub(crate) fn camera_snapshot(&self) -> Option<presentation::CameraSnapshot> {
        self.views[0].camera
    }

    /// The live mission HUD on the 640x480 reference canvas.
    pub(crate) fn hud_layers(&self) -> &[ge_render::frontend::Layer] {
        &self.hud
    }

    /// One view per local player.
    pub(crate) fn views(&self) -> &[split::PlayerView] {
        &self.views[..self.players]
    }

    /// Once per loaded level: the sound banks it names.
    pub(crate) fn take_sound_banks(&mut self) -> Option<Vec<u32>> {
        self.sounds.banks.take()
    }

    pub(crate) fn take_sounds(&mut self) -> Vec<ge_core::sound::SoundEvent> {
        std::mem::take(&mut self.sounds.events)
    }

    /// Each local player's ears, from the view they play in.
    pub(crate) fn listeners(&self) -> Vec<ge_core::sound::Listener> {
        self.views()
            .iter()
            .enumerate()
            .filter_map(|(player, view)| {
                sounds::listener(u8::try_from(player).ok()?, &view.camera?.view)
            })
            .collect()
    }

    /// Lets split-screen matches play themselves for a hidden check.
    pub fn set_duel_probe(&mut self, probe: Option<duel::DuelProbe>) {
        self.duel_probe = probe;
    }

    /// Stands the first player at triggers and shoots the range's targets.
    pub fn set_tour(&mut self, visits: tour::Visits, aim_targets: bool) {
        self.visits = visits;
        self.aim_targets = aim_targets;
    }

    /// Sends the duel's first player to the guns the second one drops.
    pub fn set_duel_collect(&mut self, enabled: bool) {
        self.duel_collect = enabled;
    }

    /// The gun split-screen players carry.
    pub fn arm_versus(&mut self, guns: ge_core::combat::Arsenal) {
        self.versus_guns = Some(std::sync::Arc::new(guns));
    }

    /// The loadouts the menu's choice picks from. Others get
    /// [`Self::arm_versus`]'s guns.
    pub fn set_loadouts(
        &mut self,
        loadouts: impl Iterator<Item = (u32, ge_core::combat::Arsenal)>,
    ) {
        self.loadouts = loadouts
            .map(|(key, guns)| (key, std::sync::Arc::new(guns)))
            .collect();
    }

    /// Every gun the players start with. Any of them can end up with any.
    fn starting_ids(&self, players: usize) -> Vec<ge_core::combat::GunId> {
        let mut ids = Vec::new();
        for guns in self.starting_guns(players).iter().flatten() {
            for id in guns.guns().iter().map(ge_core::combat::Gun::id) {
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
        }
        ids
    }

    fn starting_guns(
        &self,
        players: usize,
    ) -> [Option<std::sync::Arc<ge_core::combat::Arsenal>>; split::MAX_PLAYERS] {
        self.match_setup.loadouts.map(|key| {
            let chosen = || self.loadouts.get(&key).or(self.versus_guns.as_ref());
            let versus = (players > 1).then(chosen).flatten();
            self.guns.as_ref().or(versus).cloned()
        })
    }

    /// Hands every player this gun at the start and after each respawn.
    pub fn arm(&mut self, guns: Option<ge_core::combat::Arsenal>) {
        self.guns = guns.map(std::sync::Arc::new);
    }

    pub fn evidence(&self) -> Evidence {
        Evidence {
            requested: self.requested,
            loaded: self.loaded,
            cancelled: self.cancelled,
            failed: self.failed,
            retired_workers: self.retired.len(),
            retired_worker_failures: self.retired_worker_failures,
            active: self.snapshot.clone(),
            frame: self.frame.clone(),
            render_world_available: self.render_world.is_some(),
            camera_snapshot_available: self.views[0].camera.is_some(),
            provider: "host_local_semantic",
            native_provider_timing_verified: false,
            scope: "Owned fresh one-user session admission, retained CPU mission resources and partial live trigger initialization. Original ordinal slots, supported StartPoint/generic/common-BE objects and required fresh base animators remain on the session worker. Inactive membership and active objects are reported separately. Unsupported classes/references block catalog completion and readiness. Mode3/backend2 and semantic session selection are retained; native provider/event scheduling, host zone arithmetic parity and profile history are unverified. AwaitingWorld is not completed world/catalog initialization, player creation, a camera or gameplay readiness.",
        }
    }

    fn reap_finished(&mut self) {
        let mut index = 0;
        while index < self.retired.len() {
            if self.retired[index].is_finished() {
                let handle = self.retired.swap_remove(index);
                if handle.join().is_err() {
                    self.retired_worker_failures += 1;
                }
            } else {
                index += 1;
            }
        }
    }

    /// Called only after the native event loop exits. Asset reads may finish
    /// before their workers observe cancellation, so this is the join boundary.
    pub fn shutdown(&mut self) -> Result<()> {
        self.cancel();
        let mut panicked = false;
        for handle in std::mem::take(&mut self.retired) {
            panicked |= handle.join().is_err();
        }
        let cleanup = self.world_hooks.abort_pending_evaluation();
        ensure!(!panicked, "session worker failed during shutdown");
        cleanup?;
        Ok(())
    }
}

impl Drop for Controller {
    fn drop(&mut self) {
        // Best-effort cancellation if an earlier host error bypassed shutdown.
        // Joining remains explicit, never hidden in a window callback/drop.
        self.current.take();
    }
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
