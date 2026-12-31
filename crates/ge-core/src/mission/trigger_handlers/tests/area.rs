use super::*;
use crate::mission::trigger_handlers::area;

const FLAG: u32 = 0x4200_0005;

fn behind(answer: bool) -> Option<KindReply> {
    Some(KindReply::Flag(answer))
}

#[test]
fn an_area_is_on_while_enabled_flagged_and_meant_for_the_difficulty() {
    let host = |value, difficulty| FakeHost {
        resource: Some(value),
        difficulty: Some(difficulty),
        ..FakeHost::new()
    };
    let mut rt = runtime(&[(0, FLAG)]);
    let poll = area::switch_inactive_poll;
    assert_eq!(poll(&mut rt, &mut host(0, 1)), Ok(Status::Unchanged));
    assert_eq!(poll(&mut rt, &mut host(2, 1)), Ok(Status::Activate));
    // Difficulty 1 is written as 2.
    rt.numeric[1] = 0x4400_0002;
    assert_eq!(poll(&mut rt, &mut host(1, 1)), Ok(Status::Activate));
    assert_eq!(poll(&mut rt, &mut host(1, 0)), Ok(Status::Unchanged));
    let missing = poll(&mut rt, &mut FakeHost::new()).unwrap_err();
    assert_eq!(missing.missing, Missing::Difficulty);

    let update = area::switch_active_update;
    let mut kept = host(1, 1);
    assert_eq!(update(&mut rt, &mut kept), Ok(Status::Unchanged));
    assert_eq!(kept.calls, [Call::Resource(FLAG)]);
    let mut left = host(0, 1);
    assert_eq!(update(&mut rt, &mut left), Ok(Status::Deactivate));
    assert_eq!(left.calls, [Call::Resource(FLAG), Call::DeactivateTail]);
    rt.header = HEADER_DISABLED;
    assert_eq!(poll(&mut rt, &mut host(1, 1)), Ok(Status::Unchanged));
    assert_eq!(update(&mut rt, &mut host(1, 1)), Ok(Status::Deactivate));
    // Without a flag an area is never on.
    let mut rt = runtime(&[]);
    assert_eq!(update(&mut rt, &mut host(1, 1)), Ok(Status::Deactivate));
}

#[test]
fn a_doorway_stores_the_side_the_player_came_from_when_they_pass() {
    for (from, to, stored) in [
        (true, false, Some(1)),
        (false, true, Some(0)),
        (true, true, None),
        (false, false, None),
    ] {
        let mut rt = runtime(&[(1, FLAG)]);
        rt.counter = area::NO_SIDE;
        let mut host = FakeHost::new()
            .inside(&[Some(true), Some(true), Some(false)])
            .replies(&[behind(from), behind(to)]);
        let entered = area::doorway_inactive_poll(&mut rt, &mut host);
        assert_eq!(entered, Ok(Status::Activate));
        let update = area::doorway_active_update;
        assert_eq!(update(&mut rt, &mut host), Ok(Status::Unchanged));
        assert_eq!(update(&mut rt, &mut host), Ok(Status::Deactivate));
        let written = host.calls.iter().find_map(|call| match call {
            Call::Notify(FLAG, value, _) => Some(*value),
            _ => None,
        });
        assert_eq!(written, stored, "{from} to {to}");
    }
}

#[test]
fn a_doorway_turned_off_or_entered_from_nowhere_stores_nothing() {
    for (header, side) in [(HEADER_DISABLED, 1), (0, area::NO_SIDE)] {
        let mut rt = runtime(&[(1, FLAG)]);
        (rt.header, rt.counter) = (header, side);
        let mut host = FakeHost::new()
            .inside(&[Some(false)])
            .replies(&[behind(false)]);
        let left = area::doorway_active_update(&mut rt, &mut host);
        assert_eq!(left, Ok(Status::Deactivate));
        let quiet = |call: &Call| !matches!(call, Call::Notify(..));
        assert!(host.calls.iter().all(quiet));
    }
}
