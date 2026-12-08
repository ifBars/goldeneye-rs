use super::*;

fn post(rt: &mut Runtime, host: &mut FakeHost, target: u64, raw: u32) -> PassReport {
    rt.post_message(host, id(99), id(target), Message::new(raw))
}

fn one(kind: TriggerKind, header: u32) -> Runtime {
    let mut seed = seed(1, kind);
    seed.header = header;
    // Keep the volume outside so only messages change state.
    seed.radius_squared_bits = Some(0.0f32.to_bits());
    seed.position_bits[0] = 10.0f32.to_bits();
    runtime(vec![seed])
}

#[test]
fn enable_and_disable_toggle_header_bit_zero_and_mark_messaged() {
    let mut host = FakeHost::default();
    let mut rt = one(TriggerKind::Generic, 0x201);
    assert!(post(&mut rt, &mut host, 1, 0x4108_0022).complete());
    assert_eq!(node(&rt, 1).header(), 0x200);
    assert_eq!(state_of(&rt, 1), state::MESSAGED);
    assert!(post(&mut rt, &mut host, 1, 0x4108_0021).complete());
    assert_eq!(node(&rt, 1).header(), 0x201);
}

#[test]
fn selection_codes_store_variant_and_flag_codes_set_state_bits() {
    let mut host = FakeHost::default();
    let mut rt = one(TriggerKind::CommonBe, 0);
    post(&mut rt, &mut host, 1, 0x0000_0007);
    assert_eq!(node(&rt, 1).variant_byte(), 4);
    post(&mut rt, &mut host, 1, 0x0000_0010);
    post(&mut rt, &mut host, 1, 0x0000_0011);
    assert_eq!(
        state_of(&rt, 1),
        state::MESSAGED | state::MESSAGE_10 | state::MESSAGE_11
    );
    post(&mut rt, &mut host, 1, 0x0000_009a);
    assert_eq!(node(&rt, 1).header(), header::MESSAGE_9A);
    post(&mut rt, &mut host, 1, 0x0000_009b);
    assert_eq!(node(&rt, 1).header(), 0);
}

#[test]
fn code_zero_marks_pending_send_only_when_inactive_with_send_on_activate() {
    let mut host = FakeHost::default();
    let mut rt = one(TriggerKind::CommonBe, header::SEND_ON_ACTIVATE);
    post(&mut rt, &mut host, 1, 0x4108_0000);
    assert_eq!(
        state_of(&rt, 1),
        state::SEND_PENDING,
        "code 0 is not MESSAGED"
    );

    let mut rt = one(TriggerKind::CommonBe, 0);
    post(&mut rt, &mut host, 1, 0);
    assert_eq!(state_of(&rt, 1), 0);
}

#[test]
fn animator_receives_messages_only_with_the_animator_property() {
    let mut host = FakeHost::default();
    let mut with = seed(1, TriggerKind::CommonBe);
    with.animator = Some(AnimatorId::new(7).unwrap());
    with.property_mask = property::ANIMATOR;
    let mut without = seed(2, TriggerKind::CommonBe);
    without.animator = Some(AnimatorId::new(8).unwrap());
    let mut rt = runtime(vec![with, without]);
    post(&mut rt, &mut host, 1, 0x4108_0010);
    post(&mut rt, &mut host, 2, 0x4108_0010);
    assert_eq!(
        host.calls,
        vec![
            Call::AnimatorMessage {
                animator: 7,
                channel: 7,
                message: 0x4108_0010
            },
            Call::Signal {
                animator: 7,
                code: 0x104
            },
        ]
    );
}
