use super::*;

fn hint(header: u32) -> Runtime {
    let mut seed = seed(1, TriggerKind::CommonBe);
    seed.header = header;
    seed.numeric[0] = 0x4700_0021;
    runtime(vec![seed])
}

#[test]
fn common_be_never_activates_itself() {
    let mut host = FakeHost::default();
    let mut rt = hint(0x200);
    for _ in 0..3 {
        assert!(rt.tree_pass(&mut host).complete());
    }
    assert_eq!(state_of(&rt, 1), 0);
    assert!(host.calls.is_empty());
}

#[test]
fn enable_shows_then_follows_up_and_disable_hides_the_numeric_token() {
    let mut host = FakeHost::default();
    let mut rt = hint(0x201);
    let report = rt.post_message(&mut host, id(9), id(1), Message::new(0x4108_0022));
    assert!(report.complete());
    assert_eq!(
        report.events,
        vec![Event::Delivered {
            from: id(9),
            to: id(1),
            message: Message::new(0x4108_0022),
            response: Response::Keep
        }]
    );
    rt.post_message(&mut host, id(9), id(1), Message::new(0x4108_0021));
    assert_eq!(
        host.calls,
        vec![
            Call::Show(0x4700_0021),
            Call::AfterShow,
            Call::Hide(0x4700_0021)
        ]
    );
    assert_eq!(node(&rt, 1).header(), 0x201);
}

#[test]
fn missing_local_user_skips_the_follow_up_but_unavailable_halts() {
    let mut host = FakeHost {
        hint: HintOutcome::NoLocalUser,
        ..FakeHost::default()
    };
    let mut rt = hint(0x201);
    assert!(
        rt.post_message(&mut host, id(9), id(1), Message::new(0x22))
            .complete()
    );
    assert_eq!(host.calls, vec![Call::Show(0x4700_0021)]);

    host.hint = HintOutcome::Unavailable;
    let report = rt.post_message(&mut host, id(9), id(1), Message::new(0x22));
    assert_eq!(
        report.halted.unwrap().reason,
        Pending::Unavailable("tutorial hint")
    );

    host.hint = HintOutcome::Done;
    host.after_hint = Applied::Unavailable;
    let report = rt.post_message(&mut host, id(9), id(1), Message::new(0x22));
    assert_eq!(
        report.halted.unwrap().reason,
        Pending::Unavailable("tutorial hint follow-up")
    );
}

#[test]
fn an_active_common_be_deactivates_once_disabled() {
    let mut host = FakeHost::default();
    let mut seed = seed(1, TriggerKind::CommonBe);
    seed.factory_status = FactoryStatus::Status2;
    let mut rt = runtime(vec![seed]);
    rt.tree_pass(&mut host);
    assert_eq!(state_of(&rt, 1), state::ACTIVE);
    rt.post_message(&mut host, id(9), id(1), Message::new(0x21));
    rt.tree_pass(&mut host);
    assert_eq!(state_of(&rt, 1), state::MESSAGED);
}
