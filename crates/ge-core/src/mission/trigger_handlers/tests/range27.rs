use super::*;
use crate::mission::trigger_handlers::range;
use crate::mission::trigger_handlers::range27::{self, NO_TAKE, TAKEN};

const TOKEN: u32 = 0x2d70_0001;
const DEFINITION: u32 = 0x8400_00bb;

/// Secondary radius 2, so the take test is `distance² < 4`.
fn pickup() -> Runtime {
    let mut rt = runtime(&[(2, 2.0f32.to_bits()), (13, TOKEN)]);
    rt.w78 = DEFINITION;
    rt.counter = 3;
    rt
}

fn reach(distance_squared: f32, point_y: f32) -> Reach {
    Reach {
        distance_squared_bits: distance_squared.to_bits(),
        point_y_bits: point_y.to_bits(),
        position_y_bits: 10.0f32.to_bits(),
    }
}

fn exit_calls() -> [Call; 3] {
    [
        Call::Notify(TOKEN, 3, true),
        Call::DeactivateTail,
        Call::Effect(KindEffect::PickupUnregister),
    ]
}

#[test]
fn poll_stays_out_while_the_stored_state_is_set() {
    let mut rt = pickup();
    let mut host = FakeHost::new();
    host.resource = Some(3);
    assert_eq!(
        range27::inactive_poll(&mut rt, &mut host),
        Ok(Status::Unchanged)
    );
    assert_eq!(host.calls, [Call::Resource(TOKEN)]);

    // The stored state is read even when disabled.
    rt.header = HEADER_DISABLED;
    let mut host = FakeHost::new();
    host.resource = Some(0);
    assert_eq!(
        range27::inactive_poll(&mut rt, &mut host),
        Ok(Status::Unchanged)
    );
    assert_eq!(host.calls, [Call::Resource(TOKEN)]);
}

#[test]
fn poll_spawns_inside_without_shape_refresh_or_variant_write() {
    let mut rt = pickup();
    rt.shape_attached = true;
    let mut host = FakeHost::new()
        .inside(&[Some(true)])
        .replies(&[Some(KindReply::Done)]);
    host.resource = Some(0);
    assert_eq!(
        range27::inactive_poll(&mut rt, &mut host),
        Ok(Status::Activate)
    );
    assert_eq!(rt.counter, 3);
    assert_eq!(
        host.calls,
        [
            Call::Resource(TOKEN),
            Call::Inside(InsideQuery::Plain),
            Call::Effect(KindEffect::RangeSpawn),
        ]
    );

    let err = range27::inactive_poll(&mut rt, &mut FakeHost::new()).unwrap_err();
    assert_eq!(err.missing, Missing::ResourceProvider(TOKEN));
}

#[test]
fn leaving_or_disabling_runs_the_exit_and_deactivates() {
    let mut rt = pickup();
    let mut host = FakeHost::new()
        .inside(&[Some(false)])
        .replies(&[Some(KindReply::Done)]);
    assert_eq!(
        range27::active_update(&mut rt, &mut host),
        Ok(Status::Deactivate)
    );
    assert_eq!(host.calls[0], Call::Inside(InsideQuery::WithDepth));
    assert_eq!(&host.calls[1..], &exit_calls());

    rt.header = HEADER_DISABLED;
    let mut host = FakeHost::new().replies(&[Some(KindReply::Done)]);
    assert_eq!(
        range27::active_update(&mut rt, &mut host),
        Ok(Status::Deactivate)
    );
    assert_eq!(host.calls, exit_calls());
}

#[test]
fn a_taken_pickup_stores_its_state_and_finishes() {
    let mut rt = pickup();
    rt.numeric[3] = TAKEN;
    let mut host = FakeHost::new().replies(&[Some(KindReply::Done)]);
    assert_eq!(
        range27::active_update(&mut rt, &mut host),
        Ok(Status::Finish)
    );
    assert_eq!(host.calls[0], Call::Notify(TOKEN, 1, false));
    assert_eq!(&host.calls[1..], &exit_calls());

    // The inactive poll finishes too, without the first notify.
    let mut host = FakeHost::new().replies(&[Some(KindReply::Done)]);
    assert_eq!(
        range27::inactive_poll(&mut rt, &mut host),
        Ok(Status::Finish)
    );
    assert_eq!(host.calls, exit_calls());
}

#[test]
fn the_take_routine_needs_the_tighter_radius_and_height() {
    // Both comparisons are strict, and a NaN fails them.
    for (distance, point_y) in [
        (4.0, 10.0),
        (1.0, 11.5),
        (1.0, 8.5),
        (f32::NAN, 10.0),
        (1.0, f32::NAN),
    ] {
        let mut rt = pickup();
        let mut host = FakeHost::new().inside(&[Some(true)]);
        host.reach = Some(reach(distance, point_y));
        assert_eq!(
            range27::active_update(&mut rt, &mut host),
            Ok(Status::Unchanged)
        );
        assert_eq!(
            host.calls,
            [
                Call::Inside(InsideQuery::WithDepth),
                Call::Reach,
                Call::UpdateTail
            ],
            "{distance} {point_y}"
        );
    }

    let mut rt = pickup();
    rt.numeric[3] = NO_TAKE;
    let mut host = FakeHost::new().inside(&[Some(true)]);
    range27::active_update(&mut rt, &mut host).unwrap();
    assert!(!host.calls.contains(&Call::Reach));
}

#[test]
fn the_take_routine_writes_back_then_the_link_send_and_tail_run() {
    let mut rt = pickup();
    rt.numeric[5] = 0x4300_0046;
    rt.numeric[6] = 7;
    rt.numeric[9] = 9;
    rt.item = Some(ItemHandle(1));
    rt.header = range::ITEM_LINK_SEND | range::ITEM_ACTIVATE;
    let after = PickupState {
        flags: TAKEN,
        stock: [0, 1, 2],
    };
    let mut host = FakeHost::new()
        .inside(&[Some(true)])
        .replies(&[Some(KindReply::Pickup(after)), Some(KindReply::Done)]);
    host.reach = Some(reach(3.0, 11.0));
    // The finish happens on the next call, not this one.
    assert_eq!(
        range27::active_update(&mut rt, &mut host),
        Ok(Status::Unchanged)
    );
    assert_eq!(rt.numeric[3], TAKEN);
    assert_eq!(rt.numeric[6..9], [0, 1, 2]);
    assert_eq!(
        host.calls,
        [
            Call::Inside(InsideQuery::WithDepth),
            Call::Reach,
            Call::Effect(KindEffect::PickupTake {
                definition: DEFINITION,
                options: 0x4300_0046,
                reserve: 9,
                distance_squared_bits: 3.0f32.to_bits(),
                state: PickupState {
                    flags: 0,
                    stock: [7, 0, 0]
                },
            }),
            Call::Effect(KindEffect::RangeLinkSend),
            Call::UpdateTail,
        ]
    );
}

#[test]
fn a_missing_take_routine_stops_before_the_link_send() {
    for reply in [None, Some(KindReply::Done)] {
        let mut rt = pickup();
        rt.item = Some(ItemHandle(1));
        rt.header = range::ITEM_LINK_SEND;
        let mut host = FakeHost::new().inside(&[Some(true)]).replies(&[reply]);
        host.reach = Some(reach(1.0, 10.0));
        let err = range27::active_update(&mut rt, &mut host).unwrap_err();
        assert_eq!(err.missing, Missing::KindStep);
        assert!(!host.calls.contains(&Call::UpdateTail));
        assert_eq!(rt.numeric[3], 0);
    }
}
