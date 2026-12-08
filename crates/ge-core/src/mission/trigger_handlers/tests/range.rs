use super::*;
use crate::mission::trigger_handlers::range;

#[test]
fn poll_seeds_variation_from_provider_then_spawns() {
    let mut rt = runtime(&[(13, 0x2d70_0001)]);
    let mut host = FakeHost::new()
        .inside(&[Some(true)])
        .replies(&[Some(KindReply::Done)]);
    host.resource = Some(27);
    assert_eq!(
        range::inactive_poll(&mut rt, &mut host),
        Ok(Status::Activate)
    );
    assert_eq!(rt.counter, 7);
    assert_eq!(
        host.calls.last(),
        Some(&Call::Effect(KindEffect::RangeSpawn))
    );

    rt.header = HEADER_DISABLED;
    let mut host = FakeHost::new();
    assert_eq!(
        range::inactive_poll(&mut rt, &mut host),
        Ok(Status::Unchanged)
    );
    assert!(host.calls.is_empty());
}

#[test]
fn unbounded_radius_stays_active_without_inside_test() {
    let mut rt = runtime(&[]);
    rt.item = Some(ItemHandle(1));
    rt.header = range::ITEM_ACTIVATE | range::ITEM_LINK_SEND;
    let mut host = FakeHost::new().replies(&[Some(KindReply::Done); 3]);
    assert_eq!(
        range::active_update(&mut rt, &mut host),
        Ok(Status::Unchanged)
    );
    assert_eq!(
        host.calls,
        vec![
            Call::Effect(KindEffect::RangeRefresh),
            Call::Effect(KindEffect::RangeItemActivate),
            Call::Effect(KindEffect::RangeLinkSend),
        ]
    );
}

#[test]
fn bounded_radius_leaves_or_runs_update_tail() {
    let mut rt = runtime(&[(13, 0x2d70_0001)]);
    rt.radius_squared_bits = 4.0f32.to_bits();
    rt.counter = 3;
    let mut host = FakeHost::new()
        .inside(&[Some(false)])
        .replies(&[Some(KindReply::Done)]);
    assert_eq!(
        range::active_update(&mut rt, &mut host),
        Ok(Status::Deactivate)
    );
    assert_eq!(
        &host.calls[1..],
        &[
            Call::Inside(InsideQuery::WithDepth),
            Call::Notify(0x2d70_0001, 3, true),
            Call::DeactivateTail,
        ]
    );

    let mut host = FakeHost::new()
        .inside(&[Some(true)])
        .replies(&[Some(KindReply::Done)]);
    assert_eq!(
        range::active_update(&mut rt, &mut host),
        Ok(Status::Unchanged)
    );
    assert_eq!(host.calls.last(), Some(&Call::UpdateTail));
}

#[test]
fn receive_tail_toggles_and_spawns_on_base_result() {
    let mut rt = runtime(&[]);
    let mut host = FakeHost::new();
    range::receive_tail(&mut rt, &mut host, Message(0x8f)).unwrap();
    assert_eq!(rt.numeric[3], range::TOGGLE);
    range::receive_tail(&mut rt, &mut host, Message(0x90)).unwrap();
    assert_eq!(rt.numeric[3], 0);
    assert_eq!(
        range::receive_tail(&mut rt, &mut host, Message(0)),
        Ok(Status::Activate)
    );

    let mut host = FakeHost::new().replies(&[Some(KindReply::Done)]);
    host.base = Some(1);
    range::receive_tail(&mut rt, &mut host, Message(0x22)).unwrap();
    assert_eq!(
        host.calls.last(),
        Some(&Call::Effect(KindEffect::RangeSpawn))
    );

    let err = range::range82_receive(&mut rt, &mut FakeHost::new(), Message(0xa6)).unwrap_err();
    assert_eq!(err.missing, Missing::UndecodedPath(0x8003_2220));
    assert!(range::range82_receive(&mut rt, &mut FakeHost::new(), Message(0x8f)).is_ok());
}
