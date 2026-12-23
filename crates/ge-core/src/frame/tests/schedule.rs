use crate::frame::schedule::*;
use crate::frame::step::{EngineClocks, INITIAL_BASELINES, StepGlobals};

#[derive(Default)]
struct Log(Vec<Slot>);

fn input(app_mode: Option<u32>) -> FrameInput {
    FrameInput {
        step: StepGlobals::from_rate(INITIAL_BASELINES, 1.0, 60.0),
        suspend: Gate::Open,
        app_mode,
        world_mask: 0,
        physics_manager: Gate::Open,
        physics_secondary: Gate::Open,
    }
}

fn recorder(slot: Slot) -> Hook<Log> {
    Box::new(move |log: &mut Log, _: &FrameInput| {
        log.0.push(slot);
        Ok(())
    })
}

fn scheduler(policy: PendingPolicy) -> Scheduler<Log> {
    Scheduler::new(policy, UpdateGate::ALWAYS, EngineClocks::default())
}

#[test]
fn unbound_systems_stay_pending_and_frame_is_incomplete() {
    let mut scheduler = scheduler(PendingPolicy::Continue);
    let trace = scheduler.run_frame(&mut Log::default(), &input(Some(0)));
    assert!(!trace.complete());
    let pending: Vec<Slot> = trace.pending().collect();
    assert!(pending.contains(&Slot::InputPrelude));
    assert!(pending.contains(&Slot::PhysicsScaled));
    assert!(pending.contains(&Slot::ItemHandlerPasses));
    assert!(pending.contains(&Slot::RenderSubmit));
    // Owned rules still ran: the clocks advanced exactly one step.
    assert_eq!(scheduler.state().clocks.app_frames, 1);
    assert_eq!(scheduler.state().frames, 1);
}

#[test]
fn gameplay_frame_visits_bound_hooks_in_source_order() {
    let mut scheduler = scheduler(PendingPolicy::Continue);
    let bound = [
        Slot::Present,
        Slot::ItemHandlerPasses,
        Slot::InputPrelude,
        Slot::PhysicsScaled,
        Slot::ItemPreUpdate,
        Slot::RenderSubmit,
        Slot::DeferredDelete,
        Slot::PhysicsSecondary,
        Slot::ViewUpdate,
    ];
    for slot in bound {
        scheduler.bind(slot, recorder(slot)).unwrap();
    }
    let mut log = Log::default();
    let trace = scheduler.run_frame(&mut log, &input(Some(0)));
    assert_eq!(
        log.0,
        vec![
            Slot::InputPrelude,
            Slot::ViewUpdate,
            Slot::ItemPreUpdate,
            Slot::PhysicsScaled,
            Slot::PhysicsSecondary,
            Slot::ItemHandlerPasses,
            Slot::DeferredDelete,
            Slot::RenderSubmit,
            Slot::Present,
        ]
    );
    assert_eq!(trace.ran().collect::<Vec<_>>(), log.0);
}

#[test]
fn stop_policy_halts_at_first_pending_slot() {
    let mut scheduler = scheduler(PendingPolicy::Stop);
    scheduler
        .bind(Slot::OuterServiceA, recorder(Slot::OuterServiceA))
        .unwrap();
    let mut log = Log::default();
    let trace = scheduler.run_frame(&mut log, &input(Some(0)));
    assert!(trace.stopped);
    assert_eq!(
        trace.pending().collect::<Vec<_>>(),
        vec![Slot::OuterServiceB]
    );
    assert_eq!(log.0, vec![Slot::OuterServiceA]);
    assert_eq!(scheduler.state().clocks.app_frames, 0);
}

#[test]
fn failing_hook_stops_and_retains_partial_trace() {
    let mut scheduler = scheduler(PendingPolicy::Continue);
    scheduler
        .bind(Slot::InputPrelude, recorder(Slot::InputPrelude))
        .unwrap();
    scheduler
        .bind(
            Slot::ItemPreUpdate,
            Box::new(|_: &mut Log, _: &FrameInput| anyhow::bail!("synthetic")),
        )
        .unwrap();
    scheduler
        .bind(Slot::Present, recorder(Slot::Present))
        .unwrap();
    let mut log = Log::default();
    let trace = scheduler.run_frame(&mut log, &input(Some(0)));
    assert!(trace.stopped);
    let last = trace.visits.last().unwrap();
    assert_eq!(last.slot, Slot::ItemPreUpdate);
    assert_eq!(last.outcome, Outcome::Failed("synthetic".into()));
    assert_eq!(log.0, vec![Slot::InputPrelude]);
}

#[test]
fn suspended_frame_skips_the_body_and_unknown_suspend_stops() {
    let mut scheduler = scheduler(PendingPolicy::Continue);
    let mut suspended = input(Some(0));
    suspended.suspend = Gate::Closed;
    let trace = scheduler.run_frame(&mut Log::default(), &suspended);
    assert_eq!(trace.visits.last().unwrap().outcome, Outcome::GateClosed);
    assert!(!trace.visits.iter().any(|v| v.slot == Slot::InputPrelude));
    suspended.suspend = Gate::Unknown;
    let trace = scheduler.run_frame(&mut Log::default(), &suspended);
    assert!(trace.stopped);
    assert_eq!(trace.visits.last().unwrap().outcome, Outcome::GateUnknown);
}

#[test]
fn missing_physics_manager_skips_both_physics_calls() {
    let mut scheduler = scheduler(PendingPolicy::Continue);
    let mut frame = input(Some(0));
    frame.physics_manager = Gate::Closed;
    let trace = scheduler.run_frame(&mut Log::default(), &frame);
    let physics: Vec<&Visit> = trace
        .visits
        .iter()
        .filter(|v| matches!(v.slot, Slot::PhysicsScaled | Slot::PhysicsSecondary))
        .collect();
    assert_eq!(physics.len(), 1);
    assert_eq!(physics[0].outcome, Outcome::GateClosed);
}

#[test]
fn non_gameplay_or_unknown_app_mode_does_not_reach_the_mission_update() {
    let mut scheduler = scheduler(PendingPolicy::Continue);
    let trace = scheduler.run_frame(&mut Log::default(), &input(Some(10)));
    assert!(trace.visits.iter().any(|v| v.slot == Slot::OtherAppMode));
    assert!(!trace.visits.iter().any(|v| v.slot == Slot::WorldTreePass));
    assert_eq!(scheduler.state().clocks.app_frames, 0);
    let trace = scheduler.run_frame(&mut Log::default(), &input(None));
    assert!(trace.stopped);
}

#[test]
fn source_noops_and_owned_rules_cannot_be_bound() {
    let mut scheduler = scheduler(PendingPolicy::Continue);
    assert_eq!(
        scheduler
            .bind(Slot::GameNoopA, recorder(Slot::GameNoopA))
            .err(),
        Some(BindError::SourceNoop(Slot::GameNoopA))
    );
    assert_eq!(
        scheduler
            .bind(Slot::EngineClocks, recorder(Slot::EngineClocks))
            .err(),
        Some(BindError::OwnedRule(Slot::EngineClocks))
    );
}

#[test]
fn update_gate_mode_two_enables_every_twelfth_frame() {
    let mut gate = UpdateGate {
        gating: true,
        mode: 2,
        counter: 0,
    };
    let enabled: Vec<bool> = (0..24).map(|_| gate.evaluate()).collect();
    let on: Vec<usize> = enabled
        .iter()
        .enumerate()
        .filter(|(_, e)| **e)
        .map(|(i, _)| i)
        .collect();
    assert_eq!(on, vec![11, 23]);
    let mut gate = UpdateGate {
        gating: true,
        mode: 1,
        counter: 0,
    };
    assert!(!gate.evaluate());
    assert_eq!(gate.counter, 0);
}

#[test]
fn disabled_update_skips_app_state_and_runs_disabled_tail() {
    let mut scheduler: Scheduler<Log> = Scheduler::new(
        PendingPolicy::Continue,
        UpdateGate {
            gating: true,
            mode: 1,
            counter: 0,
        },
        EngineClocks::default(),
    );
    scheduler
        .bind(Slot::DisabledTail, recorder(Slot::DisabledTail))
        .unwrap();
    scheduler
        .bind(Slot::AppStatePrelude, recorder(Slot::AppStatePrelude))
        .unwrap();
    let mut log = Log::default();
    scheduler.run_frame(&mut log, &input(Some(0)));
    assert_eq!(log.0, vec![Slot::DisabledTail]);
}

#[test]
fn partial_slot_runs_its_hook_and_stays_pending() {
    let mut scheduler = scheduler(PendingPolicy::Continue);
    scheduler
        .bind_partial(
            Slot::ItemHandlerPasses,
            recorder(Slot::ItemHandlerPasses),
            "other passes",
        )
        .unwrap();
    let mut log = Log::default();
    let trace = scheduler.run_frame(&mut log, &input(Some(0)));
    assert_eq!(log.0, vec![Slot::ItemHandlerPasses]);
    assert!(
        trace
            .visits
            .iter()
            .any(|visit| visit.slot == Slot::ItemHandlerPasses
                && visit.outcome == Outcome::Pending("other passes"))
    );
    assert!(!trace.complete());
    assert!(trace.ran().next().is_none());
}
