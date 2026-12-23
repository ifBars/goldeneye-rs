//! Window-to-worker requests for the pure in-mission frame driver.
//!
//! The scheduler begins with every non-owned slot pending. This seam does not
//! bind missing systems or infer that the loader has reached gameplay.
use std::time::Instant;

use anyhow::Result;
use ge_core::frame::{
    driver::{Driver, Iteration},
    pacing::{Pacer, SOURCE_LIMITS},
    schedule::{FrameInput, Gate, PendingPolicy, Scheduler, UpdateGate},
    step::StepGlobals,
};
use serde::Serialize;

use super::presentation::CameraSnapshot;

const TICKS_PER_SECOND: u64 = 1_000_000_000;

#[derive(Debug, Clone, Copy)]
pub(super) struct Request {
    pub requested_at: Instant,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Receipt {
    pub iteration: Iteration,
    /// No current owner supplies this. It remains an explicit future hand-off
    /// from worker-owned camera state to the native presentation path.
    pub camera: Option<CameraSnapshot>,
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
            camera: None,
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
    pub scope: &'static str,
}

impl Evidence {
    pub(super) fn fresh() -> Self {
        Self {
            scope: "Window requests drive the worker-owned pure frame driver. Every unbound subsystem remains Pending; closed physics gates establish no manager absence in the original runtime. No current receipt supplies a gameplay camera.",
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

    pub(super) fn cancelled(&mut self) {
        self.in_flight = false;
    }
}
