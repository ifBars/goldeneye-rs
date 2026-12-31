//! Window-to-worker requests for the pure in-mission frame driver.
//!
//! The scheduler begins with every non-owned slot pending. The worker binds only
//! reconstructed work, and a partly reconstructed slot stays pending.
use std::time::Instant;

use anyhow::Result;
use ge_core::frame::{
    driver::{Driver, Iteration},
    pacing::{Pacer, SOURCE_LIMITS},
    schedule::{FrameInput, Gate, Hook, PendingPolicy, Scheduler, Slot, UpdateGate},
    step::StepGlobals,
};
use serde::Serialize;

use crate::gameplay_input::local_players::LocalInput;

use super::{
    player::update::Progress,
    split::{MAX_PLAYERS, PlayerView},
    world_hooks::loader::LateStatus,
};

const TICKS_PER_SECOND: u64 = 1_000_000_000;

#[derive(Debug, Clone)]
pub(super) struct Request {
    pub requested_at: Instant,
    /// One entry per player; `None` stands still.
    pub players: [Option<LocalInput>; MAX_PLAYERS],
    pub movement_probe: Option<[f32; 2]>,
    /// The guns each player gets when they start or respawn.
    pub guns: [Option<std::sync::Arc<ge_core::combat::Arsenal>>; MAX_PLAYERS],
    /// Developer probe: the first player shoots the second.
    pub duel_probe: Option<super::duel::DuelProbe>,
    /// Developer probe: the duel's first player fetches the dropped guns.
    pub duel_collect: bool,
    /// A bounded developer probe's HUD event.
    pub hud_event: Option<super::live_hud::probe::Event>,
    /// Developer probe: the first player goes to this trigger row.
    pub visit: Option<u16>,
    /// Developer probe: the first player shoots the range's targets.
    pub aim_targets: bool,
}

/// The HUD one in-mission frame produced.
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct HudFrame {
    pub layers: Vec<ge_render::frontend::Layer>,
    pub evidence: super::live_hud::Evidence,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Receipt {
    pub iteration: Iteration,
    /// What each player sees after this frame.
    pub views: [PlayerView; MAX_PLAYERS],
    /// Per player; absent without a second player or a mission.
    pub weapons: [Option<super::live_weapon::Evidence>; MAX_PLAYERS],
    pub pickups: Option<super::pickups::Evidence>,
    /// The mission's enemies, the same for every view.
    pub enemies: Vec<super::enemies::Seen>,
    pub enemy_counts: Option<super::enemies::Evidence>,
    /// Late loader progress after this frame's in-mission update.
    pub loader: Option<LateStatus>,
    pub movement: Option<super::live_movement::Evidence>,
    /// What this frame made audible.
    pub sounds: Vec<ge_core::sound::SoundEvent>,
    pub second_movement: Option<super::live_movement::Evidence>,
    pub versus: Option<super::versus::Evidence>,
    /// Per-frame player update counts after this frame.
    pub player: Option<Progress>,
    pub triggers: Option<super::live_triggers::Evidence>,
    /// Present when this request ran an in-mission frame with a loaded HUD.
    pub hud: Option<HudFrame>,
}

pub(super) struct WorkerLoop<C> {
    epoch: Instant,
    driver: Driver,
    scheduler: Scheduler<C>,
}

impl<C> WorkerLoop<C> {
    pub fn new(epoch: Instant) -> Result<Self> {
        let step = StepGlobals::initial();
        Ok(Self {
            epoch,
            driver: Driver::new(
                Pacer::new(TICKS_PER_SECOND, SOURCE_LIMITS, step.rate, 0)
                    .map_err(|error| anyhow::anyhow!("frame pacer initialization: {error:?}"))?,
                step,
            ),
            scheduler: Scheduler::new(
                PendingPolicy::Continue,
                UpdateGate::ALWAYS,
                Default::default(),
            ),
        })
    }

    pub fn bind_partial(
        &mut self,
        slot: Slot,
        hook: Hook<C>,
        remaining: &'static str,
    ) -> Result<()> {
        self.scheduler
            .bind_partial(slot, hook, remaining)
            .map_err(|error| anyhow::anyhow!("frame slot binding: {error:?}"))
    }

    pub fn iterate(&mut self, context: &mut C, request: Request) -> Receipt {
        let now = ticks_since(self.epoch, request.requested_at);
        let epoch = self.epoch;
        let iteration = self.driver.iterate(
            now,
            &mut self.scheduler,
            context,
            |step| FrameInput {
                step,
                // The native host has no system suspend menu. This is the
                // documented host adaptation, not a reconstructed predicate.
                suspend: Gate::Open,
                // The retained request is the single-player mission state.
                // Missing subsystem hooks remain Pending below it.
                app_mode: Some(0),
                world_mask: 0,
                // No live manager gate is bound yet. Closing it avoids
                // inventing either physics-manager predicate.
                physics_manager: Gate::Closed,
                physics_secondary: Gate::Closed,
            },
            || ticks_since(epoch, Instant::now()),
        );
        Receipt {
            iteration,
            views: Default::default(),
            second_movement: None,
            versus: None,
            weapons: Default::default(),
            pickups: None,
            enemies: Vec::new(),
            enemy_counts: None,
            loader: None,
            movement: None,
            sounds: Vec::new(),
            player: None,
            triggers: None,
            hud: None,
        }
    }
}

fn ticks_since(epoch: Instant, now: Instant) -> u64 {
    u64::try_from(now.saturating_duration_since(epoch).as_nanos()).unwrap_or(u64::MAX)
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Evidence {
    pub requests: u64,
    pub completed: u64,
    pub ran: u64,
    pub not_due: u64,
    pub in_flight: bool,
    pub last_resynced: bool,
    pub last_complete: bool,
    pub last_stopped: bool,
    pub last_pending_slots: Vec<String>,
    /// Late loader phases the frames advanced, once phase 21 returned.
    pub loader: Option<LateStatus>,
    pub movement: Option<super::live_movement::Evidence>,
    /// The split-screen guest's movement.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub second_movement: Option<super::live_movement::Evidence>,
    /// The split-screen match.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub versus: Option<super::versus::Evidence>,
    /// Each player's shots and ammunition.
    pub weapons: [Option<super::live_weapon::Evidence>; MAX_PLAYERS],
    /// Guns dropped and picked up in a match.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pickups: Option<super::pickups::Evidence>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enemies: Option<super::enemies::Evidence>,
    /// The player item's per-frame update, once phase 21 scheduled it.
    pub player: Option<Progress>,
    pub triggers: Option<super::live_triggers::Evidence>,
    /// The text HUD, once a frame advanced it.
    pub hud: Option<super::live_hud::Evidence>,
    pub scope: &'static str,
}

impl Evidence {
    pub(super) fn fresh() -> Self {
        Self {
            scope: "Window requests drive the worker-owned frame driver. Only the trigger tree pass, the player item's first-person update and the camera item pass run, and their slots stay pending; every other unbound subsystem remains Pending. Closed physics gates establish no manager absence in the original runtime. Late loader phases consume these in-mission updates; that is not gameplay readiness.",
            ..Self::default()
        }
    }

    pub(super) fn requested(&mut self) {
        self.requests += 1;
        self.in_flight = true;
    }

    pub(super) fn completed(&mut self, receipt: &Receipt) {
        self.completed += 1;
        self.in_flight = false;
        if receipt.loader.is_some() {
            self.loader = receipt.loader;
        }
        if receipt.movement.is_some() {
            self.movement = receipt.movement.clone();
        }
        if receipt.second_movement.is_some() {
            self.second_movement = receipt.second_movement.clone();
        }
        if receipt.versus.is_some() {
            self.versus = receipt.versus.clone();
        }
        self.pickups = receipt.pickups.or(self.pickups);
        self.enemies = receipt.enemy_counts.or(self.enemies);
        for (slot, weapon) in receipt.weapons.iter().enumerate() {
            self.weapons[slot] = weapon.or(self.weapons[slot]);
        }
        if let Some(hud) = &receipt.hud {
            self.hud = Some(hud.evidence.clone());
        }
        if receipt.player.is_some() {
            self.player = receipt.player;
        }
        if receipt.triggers.is_some() {
            self.triggers = receipt.triggers.clone();
        }
        match &receipt.iteration {
            Iteration::NotDue { resynced } => {
                self.not_due += 1;
                self.last_resynced = *resynced;
                self.last_complete = false;
                self.last_stopped = false;
                self.last_pending_slots.clear();
            }
            Iteration::Ran {
                resynced, trace, ..
            } => {
                self.ran += 1;
                self.last_resynced = *resynced;
                self.last_complete = trace.complete();
                self.last_stopped = trace.stopped;
                self.last_pending_slots = trace.pending().map(|slot| format!("{slot:?}")).collect();
            }
        }
    }

    /// A trigger ended this mission's level.
    /// The players have left the result of a match.
    pub(super) fn match_left(&self) -> bool {
        self.versus.as_ref().is_some_and(|versus| versus.left)
    }

    pub(super) fn level_exited(&self) -> bool {
        self.triggers
            .as_ref()
            .is_some_and(|triggers| triggers.level_exit.is_some())
    }

    pub(super) fn cancelled(&mut self) {
        self.in_flight = false;
        // The end of one session must not carry over to the next.
        self.triggers = None;
        if let Some(versus) = self.versus.as_mut() {
            versus.left = false;
        }
    }
}
