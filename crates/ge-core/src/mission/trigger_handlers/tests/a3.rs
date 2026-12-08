use super::*;
use crate::mission::trigger_handlers::a3;

const KEY: u32 = 0x5320_0011;

#[test]
fn poll_activates_only_for_state_one_and_types_the_key() {
    for (state, expected) in [
        (0, Status::Unchanged),
        (1, Status::Activate),
        (2, Status::Unchanged),
    ] {
        let mut rt = runtime(&[(1, KEY)]);
        let mut host = FakeHost::new();
        host.objective_state = Some(state);
        assert_eq!(a3::inactive_poll(&mut rt, &mut host), Ok(expected));
        assert_eq!(host.calls, vec![Call::ObjectiveState(KEY)]);
    }
    // A wrong prefix becomes key zero before lookup.
    let mut rt = runtime(&[(1, 0x5321_0011)]);
    let mut host = FakeHost::new();
    host.objective_state = Some(0);
    a3::inactive_poll(&mut rt, &mut host).unwrap();
    assert_eq!(host.calls, vec![Call::ObjectiveState(0)]);
}

#[test]
fn disabled_poll_skips_the_query_and_missing_registry_is_pending() {
    let mut rt = runtime(&[(1, KEY)]);
    rt.header = HEADER_DISABLED;
    let mut host = FakeHost::new();
    assert_eq!(a3::inactive_poll(&mut rt, &mut host), Ok(Status::Unchanged));
    assert!(host.calls.is_empty());

    rt.header = 0;
    let err = a3::inactive_poll(&mut rt, &mut host).unwrap_err();
    assert_eq!(err.missing, Missing::ObjectiveRegistry);
}

#[test]
fn active_update_deactivates_when_row_missing_or_not_in_progress() {
    for objective in [None, Some((2, 1)), Some((0, 1))] {
        let mut rt = runtime(&[(1, KEY)]);
        let mut host = FakeHost::new();
        host.objective = Some(objective);
        assert_eq!(
            a3::active_update(&mut rt, &mut host),
            Ok(Status::Deactivate)
        );
    }
}

#[test]
fn flagged_objective_drives_marker_then_self_messages_inside_radius() {
    let mut rt = runtime(&[(0, 30), (1, KEY), (2, 0x7d02_0000)]);
    rt.shape_attached = true;
    let mut host = FakeHost::new()
        .inside(&[Some(true)])
        .replies(&[Some(KindReply::Done)]);
    host.objective = Some(Some((1, 1)));
    assert_eq!(a3::active_update(&mut rt, &mut host), Ok(Status::Unchanged));
    let scaled = (f32::from_bits(0x3dcc_cccd) * 30.0).to_bits();
    assert_eq!(
        host.calls,
        vec![
            Call::Objective(KEY),
            Call::Shape,
            Call::Effect(KindEffect::A3Marker {
                token: 0x7d02_0000,
                scaled_bits: scaled
            }),
            Call::Inside(InsideQuery::Plain),
            Call::Deliver(Target::SelfTrigger, 0x4108_007d),
            Call::Deliver(Target::SelfTrigger, 0x4108_00b1),
        ]
    );
}

#[test]
fn zero_radius_skips_inside_test_and_unflagged_runs_player_hook() {
    let mut rt = runtime(&[(1, KEY)]);
    let mut host = FakeHost::new().replies(&[Some(KindReply::Done)]);
    host.objective = Some(Some((1, 1)));
    a3::active_update(&mut rt, &mut host).unwrap();
    assert!(!host.calls.iter().any(|c| matches!(c, Call::Inside(_))));

    let mut host = FakeHost::new().replies(&[Some(KindReply::Done)]);
    host.objective = Some(Some((1, 0)));
    a3::active_update(&mut rt, &mut host).unwrap();
    assert_eq!(
        host.calls.last(),
        Some(&Call::Effect(KindEffect::A3PlayerHook))
    );
}
