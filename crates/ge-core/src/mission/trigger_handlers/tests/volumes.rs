use super::*;
use crate::mission::trigger_handlers::{messages, volumes};

const DONE: Option<KindReply> = Some(KindReply::Done);

#[test]
fn radius74_entry_clears_top_bits_and_step_holds_activity() {
    let mut rt = runtime(&[(2, 0xffff_ffff)]);
    let mut host = FakeHost::new()
        .inside(&[Some(true)])
        .replies(&[Some(KindReply::Flag(false))]);
    assert_eq!(
        volumes::radius74_inactive_poll(&mut rt, &mut host),
        Ok(Status::Activate)
    );
    assert_eq!(rt.numeric[2], 0x3fff_ffff);

    let mut host = FakeHost::new().replies(&[Some(KindReply::Flag(true))]);
    assert_eq!(
        volumes::radius74_active_update(&mut rt, &mut host),
        Ok(Status::Unchanged)
    );
    assert_eq!(host.calls.len(), 1);

    let mut host = FakeHost::new()
        .inside(&[Some(false)])
        .replies(&[Some(KindReply::Flag(false))]);
    assert_eq!(
        volumes::radius74_active_update(&mut rt, &mut host),
        Ok(Status::Deactivate)
    );
}

#[test]
fn shape71_registers_while_enabled() {
    let mut rt = runtime(&[]);
    let mut host = FakeHost::new().replies(&[DONE]);
    assert_eq!(
        volumes::shape71_inactive_poll(&mut rt, &mut host),
        Ok(Status::Activate)
    );
    assert_eq!(
        volumes::shape71_active_update(&mut rt, &mut host),
        Ok(Status::Unchanged)
    );
    rt.header = HEADER_DISABLED;
    let mut host = FakeHost::new().replies(&[DONE]);
    assert_eq!(
        volumes::shape71_active_update(&mut rt, &mut host),
        Ok(Status::Deactivate)
    );
    assert_eq!(
        host.calls,
        vec![Call::Effect(KindEffect::Shape71Unregister)]
    );
}

#[test]
fn aux_ac_token_bypasses_the_inside_test() {
    let mut rt = runtime(&[(4, 0x5430_0001)]);
    let mut host = FakeHost::new().replies(&[DONE]);
    assert_eq!(
        volumes::aux_ac_inactive_poll(&mut rt, &mut host),
        Ok(Status::Activate)
    );
    assert_eq!(host.calls, vec![Call::Effect(KindEffect::AuxAcStart)]);
    assert_eq!(
        volumes::aux_ac_active_update(&mut rt, &mut FakeHost::new()),
        Ok(Status::Unchanged)
    );

    let mut rt = runtime(&[]);
    let mut host = FakeHost::new().inside(&[Some(false)]).replies(&[DONE]);
    assert_eq!(
        volumes::aux_ac_active_update(&mut rt, &mut host),
        Ok(Status::Deactivate)
    );
    assert_eq!(
        host.calls,
        vec![
            Call::Inside(InsideQuery::WithDepth),
            Call::Effect(KindEffect::AuxAcStop)
        ]
    );
}

#[test]
fn common8a_latches_primary_only_when_bit1_requests_it() {
    let mut rt = runtime(&[(0, 2)]);
    let mut host = FakeHost::new().replies(&[DONE, DONE]);
    messages::common8a_receive(&mut rt, &mut host, Message(0xaa)).unwrap();
    messages::common8a_receive(&mut rt, &mut host, Message(0xaa)).unwrap();
    assert_eq!(host.calls.len(), 1);
    assert_eq!(rt.numeric[0], 0x8000_0002);

    let mut rt = runtime(&[]);
    let mut host = FakeHost::new().replies(&[DONE, DONE, DONE]);
    messages::common8a_receive(&mut rt, &mut host, Message(0xaa)).unwrap();
    messages::common8a_receive(&mut rt, &mut host, Message(0xaa)).unwrap();
    messages::common8a_receive(&mut rt, &mut host, Message(0x21)).unwrap();
    assert_eq!(
        host.calls.last(),
        Some(&Call::Effect(KindEffect::Common8aSecondary))
    );
    assert_eq!(host.calls.len(), 3);
}

#[test]
fn radius1b_receive() {
    let mut rt = runtime(&[]);
    assert_eq!(
        messages::radius1b_receive(&mut rt, &mut FakeHost::new(), Message(0)),
        Ok(Status::Activate)
    );
    let mut host = FakeHost::new().replies(&[Some(KindReply::Status(1))]);
    assert_eq!(
        messages::radius1b_receive(&mut rt, &mut host, Message(0x10)),
        Ok(Status::Deactivate)
    );
    let mut host = FakeHost::new().replies(&[Some(KindReply::Status(9))]);
    assert!(messages::radius1b_receive(&mut rt, &mut host, Message(0x10)).is_err());
}
