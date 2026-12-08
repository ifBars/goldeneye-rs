use super::*;
use crate::mission::trigger_handlers::radius06;

const OCC: Occupant = Occupant(7);

#[test]
fn provider_start_requires_a_typed_resource_and_nonzero_answer() {
    let mut rt = runtime(&[(4, 0x4200_0031)]);
    let mut host = FakeHost::new();
    host.resource = Some(1);
    radius06::initial_activation(&mut rt, &mut host).unwrap();
    assert!(rt.active());

    let mut rt = runtime(&[(4, 0x4300_0031)]);
    let mut host = FakeHost::new();
    radius06::initial_activation(&mut rt, &mut host).unwrap();
    assert!(!rt.active() && host.calls.is_empty());

    let mut rt = runtime(&[(4, 0x4200_0031)]);
    let err = radius06::initial_activation(&mut rt, &mut FakeHost::new()).unwrap_err();
    assert_eq!(err.missing, Missing::ResourceProvider(0x4200_0031));
}

#[test]
fn poll_selects_query_checks_sight_and_notifies_resource() {
    let mut rt = runtime(&[(1, radius06::ALTERNATE_QUERY), (4, 0x4200_0001)]);
    rt.w78 = 1;
    let mut host = FakeHost::new();
    host.occupant = Some(Some(OCC));
    host.sight = Some(true);
    assert_eq!(
        radius06::inactive_poll(&mut rt, &mut host),
        Ok(Status::Activate)
    );
    assert_eq!(
        host.calls,
        vec![
            Call::Occupant(OccupantQuery::Alternate(0x100)),
            Call::Sight(OCC),
            Call::Notify(0x4200_0001, 1, true),
        ]
    );

    host.sight = Some(false);
    host.calls.clear();
    assert_eq!(
        radius06::inactive_poll(&mut rt, &mut host),
        Ok(Status::Unchanged)
    );
}

#[test]
fn active_update_paths() {
    // Empty volume deactivates and runs the tail.
    let mut rt = runtime(&[]);
    let mut host = FakeHost::new();
    host.occupant = Some(None);
    assert_eq!(
        radius06::active_update(&mut rt, &mut host),
        Ok(Status::Deactivate)
    );
    assert_eq!(host.calls.last(), Some(&Call::DeactivateTail));

    // Marking replaces the sight test and repeat re-arms the send.
    let mut rt = runtime(&[(1, radius06::MARK_OCCUPANT | radius06::REPEAT_SEND)]);
    rt.w78 = 1;
    let mut host = FakeHost::new();
    host.occupant = Some(Some(OCC));
    assert_eq!(
        radius06::active_update(&mut rt, &mut host),
        Ok(Status::Unchanged)
    );
    assert_eq!(
        host.calls,
        vec![
            Call::Occupant(OccupantQuery::Primary(0x60)),
            Call::Mark(OCC)
        ]
    );
    assert_ne!(rt.flags & FLAG_SEND_PENDING, 0);

    // Hold skips the query entirely.
    let mut rt = runtime(&[(1, radius06::HOLD)]);
    let mut host = FakeHost::new();
    assert_eq!(
        radius06::active_update(&mut rt, &mut host),
        Ok(Status::Unchanged)
    );
    assert!(host.calls.is_empty());

    // Disabled runs the tail first.
    rt.header = HEADER_DISABLED;
    assert_eq!(
        radius06::active_update(&mut rt, &mut host),
        Ok(Status::Deactivate)
    );
    assert_eq!(host.calls, vec![Call::DeactivateTail]);
}
