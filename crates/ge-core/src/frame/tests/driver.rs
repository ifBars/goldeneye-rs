use crate::frame::driver::*;
use crate::frame::pacing::{Pacer, SOURCE_LIMITS};
use crate::frame::schedule::*;
use crate::frame::step::{EngineClocks, INITIAL_BASELINES, StepGlobals};

fn setup(rate: f32) -> (Driver, Scheduler<Vec<f32>>) {
    let pacer = Pacer::new(6_000, SOURCE_LIMITS, rate, 0).unwrap();
    let step = StepGlobals::from_rate(INITIAL_BASELINES, 1.0, rate);
    let mut scheduler = Scheduler::new(
        PendingPolicy::Continue,
        UpdateGate::ALWAYS,
        EngineClocks::default(),
    );
    scheduler
        .bind(
            Slot::PhysicsScaled,
            Box::new(|seen: &mut Vec<f32>, input: &FrameInput| {
                seen.push(input.step.scaled_seconds_step());
                Ok(())
            }),
        )
        .unwrap();
    (Driver::new(pacer, step), scheduler)
}

fn frame(step: StepGlobals) -> FrameInput {
    FrameInput {
        step,
        suspend: Gate::Open,
        app_mode: Some(0),
        world_mask: 0,
        physics_manager: Gate::Open,
        physics_secondary: Gate::Closed,
    }
}

#[test]
fn not_due_iteration_runs_nothing() {
    let (mut driver, mut scheduler) = setup(60.0);
    let mut seen = Vec::new();
    let result = driver.iterate(0, &mut scheduler, &mut seen, frame, || unreachable!());
    assert_eq!(result, Iteration::NotDue { resynced: false });
    assert!(seen.is_empty());
}

#[test]
fn a_late_frame_runs_once_with_the_current_step_then_lowers_the_rate() {
    let (mut driver, mut scheduler) = setup(60.0);
    let mut seen = Vec::new();
    // Two periods late: still one frame, no catch-up.
    let result = driver.iterate(201, &mut scheduler, &mut seen, frame, || 205);
    let Iteration::Ran { overran, step, .. } = result else {
        panic!("frame due")
    };
    assert!(overran);
    assert_eq!(step.rate, 60.0);
    assert_eq!(seen, vec![1.0f32 / 60.0]);
    assert_eq!(driver.step().rate, 59.0);
    assert_eq!(driver.step().seconds_step, 1.0f32 / 59.0);
}

#[test]
fn resync_applies_minimum_rate_before_the_next_frame() {
    let (mut driver, mut scheduler) = setup(60.0);
    let mut seen = Vec::new();
    let result = driver.iterate(10_000, &mut scheduler, &mut seen, frame, || unreachable!());
    assert_eq!(result, Iteration::NotDue { resynced: true });
    assert_eq!(driver.step().rate, 30.0);
    let next = driver.pacer().deadline() + 1;
    driver.iterate(next, &mut scheduler, &mut seen, frame, || next);
    assert_eq!(seen, vec![1.0f32 / 30.0]);
    assert_eq!(driver.step().rate, 31.0);
}
