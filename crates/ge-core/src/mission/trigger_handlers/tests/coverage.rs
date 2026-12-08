use super::*;
use crate::mission::triggers::TriggerKind;

#[test]
fn shared_and_undecoded_slots_report_pending_not_success() {
    let mut rt = runtime(&[]);
    let mut host = FakeHost::new();
    for (kind, slot, entry) in [
        (TriggerKind::Generic, Slot::ActiveUpdate, 0),
        (TriggerKind::A3, Slot::ReceiveMessage, 0x8002_3c70),
        (TriggerKind::Range27, Slot::ActiveUpdate, 0x800c_8090),
        (TriggerKind::Radius03, Slot::ReceiveMessage, 0x8003_c5b0),
        (TriggerKind::StartPoint, Slot::ActiveUpdate, 0x8003_f4d0),
    ] {
        let err = dispatch(kind, slot, &mut rt, &mut host, Some(Message(0))).unwrap_err();
        assert_eq!(
            err.missing,
            Missing::UndecodedPath(entry),
            "{kind:?} {slot:?}"
        );
    }
    assert!(host.calls.is_empty());
}

#[test]
fn dispatch_routes_owned_slots() {
    let mut rt = runtime(&[]);
    let mut host = FakeHost::new();
    assert_eq!(
        dispatch(
            TriggerKind::Common8A,
            Slot::ActiveUpdate,
            &mut rt,
            &mut host,
            None
        ),
        Ok(Status::Activate)
    );
    assert_eq!(
        dispatch(
            TriggerKind::StartPoint,
            Slot::InactivePoll,
            &mut rt,
            &mut host,
            None
        ),
        Ok(Status::Deactivate)
    );
    assert_eq!(
        dispatch(
            TriggerKind::Resource08,
            Slot::ReceiveMessage,
            &mut rt,
            &mut host,
            Some(Message(0x22))
        ),
        Ok(Status::Unchanged)
    );
    assert_eq!(rt.counter, 1);
    assert!(
        dispatch(
            TriggerKind::Resource08,
            Slot::ReceiveMessage,
            &mut rt,
            &mut host,
            None
        )
        .is_err()
    );
}

#[test]
fn status_raw_round_trip() {
    for raw in 0..4 {
        assert_eq!(Status::from_raw(raw).unwrap().raw(), raw);
    }
    assert_eq!(Status::from_raw(4), None);
}
