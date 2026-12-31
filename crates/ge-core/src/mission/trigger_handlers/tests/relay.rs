use super::*;
use crate::mission::trigger_handlers::relay;

fn links() -> Runtime {
    // Link 1 has no pointer, link 2 has ordinal -1, link 7 is outside the
    // native relay guard.
    linked(
        runtime(&[(0, 0x4108_0022)]),
        &[
            (0, 4, true),
            (1, 5, false),
            (2, -1, true),
            (3, 9, true),
            (7, 11, true),
        ],
    )
}

fn delivered(host: &FakeHost) -> Vec<(Target, u32)> {
    host.calls
        .iter()
        .filter_map(|c| match c {
            Call::Deliver(t, m) => Some((*t, *m)),
            _ => None,
        })
        .collect()
}

#[test]
fn active91_starts_active_unless_disabled() {
    let mut rt = runtime(&[]);
    relay::active91_initial_flags(&mut rt);
    assert!(rt.active());
    let mut rt = runtime(&[]);
    rt.header = HEADER_DISABLED;
    relay::active91_initial_flags(&mut rt);
    assert!(!rt.active());
}

#[test]
fn active91_toggles_and_relays_to_admitted_links_only() {
    let mut rt = links();
    let mut host = FakeHost::new();
    assert_eq!(
        relay::active91_receive(&mut rt, &mut host, Message(0x4108_0022)),
        Ok(Status::Activate)
    );
    assert_eq!(
        delivered(&host),
        vec![
            (Target::Link(0), 0x4108_0022),
            (Target::Link(3), 0x4108_0022)
        ]
    );
    assert!(!host.calls.contains(&Call::Base(0x4108_0022)));

    rt.flags = FLAG_ACTIVE;
    let mut host = FakeHost::new();
    assert_eq!(
        relay::active91_receive(&mut rt, &mut host, Message(0x4108_0021)),
        Ok(Status::Deactivate)
    );
    assert_eq!(delivered(&host).len(), 2);
}

#[test]
fn active91_ineffective_0x21_suppresses_relay_but_0x22_does_not() {
    let mut rt = links();
    let mut host = FakeHost::new();
    assert_eq!(
        relay::active91_receive(&mut rt, &mut host, Message(0x21)),
        Ok(Status::Unchanged)
    );
    assert!(delivered(&host).is_empty());

    rt.flags = FLAG_ACTIVE;
    assert_eq!(
        relay::active91_receive(&mut rt, &mut host, Message(0x22)),
        Ok(Status::Unchanged)
    );
    assert_eq!(delivered(&host).len(), 2);
}

#[test]
fn common09_sends_each_link_its_own_word_on_0x10_after_base_handler() {
    let mut rt = links();
    rt.numeric[3] = 0x4108_0021;
    let mut host = FakeHost::new();
    assert_eq!(
        relay::common09_receive(&mut rt, &mut host, Message(0x4108_0010)),
        Ok(Status::Unchanged)
    );
    assert_eq!(host.calls[0], Call::Base(0x4108_0010));
    assert_eq!(
        delivered(&host),
        vec![
            (Target::Link(0), 0x4108_0022),
            (Target::Link(3), 0x4108_0021)
        ]
    );

    let mut host = FakeHost::new();
    relay::common09_receive(&mut rt, &mut host, Message(0x4108_0022)).unwrap();
    assert!(delivered(&host).is_empty());

    let mut host = FakeHost::new();
    host.base = None;
    assert!(relay::common09_receive(&mut rt, &mut host, Message(0x10)).is_err());
}

#[test]
fn constant_slots() {
    assert_eq!(relay::constant_active_update().raw(), 2);
    assert_eq!(relay::constant_inactive_poll().raw(), 1);
}
