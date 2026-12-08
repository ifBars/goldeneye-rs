use super::*;
use crate::mission::trigger_handlers::resource08;

#[test]
fn counter_rule() {
    assert_eq!(resource08::next_count(0, 0x53), 0);
    assert_eq!(resource08::next_count(3, 0x53), 2);
    assert_eq!(resource08::next_count(9, 0x64), 0);
    assert_eq!(resource08::next_count(255, 0x22), 0);
    assert_eq!(resource08::next_count(1, 0), 2);
}

#[test]
fn initial_counter_from_provider_byte_or_zero() {
    let mut rt = runtime(&[(1, 0x4200_0005)]);
    let mut host = FakeHost::new();
    host.resource = Some(0x1_02);
    resource08::initial_counter(&mut rt, &mut host).unwrap();
    assert_eq!(rt.counter, 2);

    let mut rt = runtime(&[(1, 0x4200_0000)]);
    rt.counter = 9;
    resource08::initial_counter(&mut rt, &mut FakeHost::new()).unwrap();
    assert_eq!(rt.counter, 0);
}

#[test]
fn reaching_target_while_idle_activates_and_arms_send() {
    let mut rt = runtime(&[(0, 2)]);
    let mut host = FakeHost::new();
    assert_eq!(
        resource08::receive(&mut rt, &mut host, Message(0x4108_0022)),
        Ok(Status::Unchanged)
    );
    assert_eq!(
        resource08::receive(&mut rt, &mut host, Message(0x4108_0022)),
        Ok(Status::Activate)
    );
    assert_eq!(rt.counter, 2);
    assert_ne!(rt.flags & FLAG_SEND_PENDING, 0);
}

#[test]
fn reset_deactivates_active_counter_and_notifies_resource_with_new_value() {
    let mut rt = runtime(&[(0, 5), (1, 0x4200_0009)]);
    rt.flags = FLAG_ACTIVE;
    rt.counter = 4;
    let mut host = FakeHost::new();
    assert_eq!(
        resource08::receive(&mut rt, &mut host, Message(0x64)),
        Ok(Status::Deactivate)
    );
    assert_eq!(rt.counter, 0);
    assert_eq!(
        host.calls,
        vec![Call::Base(0x64), Call::Notify(0x4200_0009, 0, true)]
    );
}

#[test]
fn reaching_target_while_active_does_not_reactivate() {
    let mut rt = runtime(&[(0, 1)]);
    rt.flags = FLAG_ACTIVE;
    let mut host = FakeHost::new();
    assert_eq!(
        resource08::receive(&mut rt, &mut host, Message(0x22)),
        Ok(Status::Unchanged)
    );
    assert_eq!(rt.flags & FLAG_SEND_PENDING, 0);
}

#[test]
fn negative_target_never_matches_a_byte_counter() {
    let mut rt = runtime(&[(0, u32::MAX)]);
    rt.counter = 254;
    let mut host = FakeHost::new();
    assert_eq!(
        resource08::receive(&mut rt, &mut host, Message(0x22)),
        Ok(Status::Unchanged)
    );
    assert_eq!(rt.counter, 255);
}
