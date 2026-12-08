//! One iteration of the paced outer loop.
//!
//! The host supplies both tick reads; this module never reads a clock. The
//! iteration runs at most one game frame. A host that calls it more often than
//! the deadline advances receives `NotDue` and must not simulate.
use super::pacing::{Begin, Pacer};
use super::schedule::{FrameInput, Scheduler, Trace};
use super::step::StepGlobals;

#[derive(Debug, Clone, PartialEq)]
pub enum Iteration {
    /// The deadline has not passed; nothing ran and the rate is unchanged.
    NotDue { resynced: bool },
    /// A frame was dispatched (possibly suspended or stopped; see the trace),
    /// then the rate adapted. `step` is the globals the frame used.
    Ran {
        resynced: bool,
        step: StepGlobals,
        trace: Trace,
        overran: bool,
    },
}

pub struct Driver {
    pacer: Pacer,
    step: StepGlobals,
}

impl Driver {
    /// `step` must already reflect the pacer's starting rate.
    pub fn new(pacer: Pacer, step: StepGlobals) -> Self {
        Self { pacer, step }
    }

    pub fn pacer(&self) -> &Pacer {
        &self.pacer
    }
    pub fn step(&self) -> &StepGlobals {
        &self.step
    }
    pub fn set_timescale(&mut self, timescale: f32) {
        self.step.set_timescale(timescale);
    }

    /// `now` is the first tick read; `after` is called once after the frame
    /// body for the second tick read. `frame` supplies the frame's remaining
    /// inputs given the current step globals.
    pub fn iterate<C>(
        &mut self,
        now: u64,
        scheduler: &mut Scheduler<C>,
        ctx: &mut C,
        frame: impl FnOnce(StepGlobals) -> FrameInput,
        after: impl FnOnce() -> u64,
    ) -> Iteration {
        let Begin { resync_rate, due } = self.pacer.begin(now);
        let resynced = resync_rate.is_some();
        if let Some(rate) = resync_rate {
            self.rate_setter(rate);
        }
        if !due {
            return Iteration::NotDue { resynced };
        }
        let input = frame(self.step);
        let trace = scheduler.run_frame(ctx, &input);
        let adapt = self.pacer.adapt(after());
        self.rate_setter(adapt.rate);
        Iteration::Ran {
            resynced,
            step: input.step,
            trace,
            overran: adapt.overran,
        }
    }

    fn rate_setter(&mut self, rate: f32) {
        self.step = StepGlobals::from_rate(self.step.baselines, self.step.timescale, rate);
    }
}
