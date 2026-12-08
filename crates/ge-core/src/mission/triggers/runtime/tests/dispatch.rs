use super::*;

/// Generic sender (always inside), sending `message` to the given links.
fn sender(value: u64, message: u32, links: &[u64]) -> NodeSeed {
    let mut seed = seed(value, TriggerKind::Generic);
    seed.header = header::SKIP_ROOM_GATE | header::SEND_ON_ACTIVATE;
    seed.numeric[15] = message;
    for (slot, &target) in links.iter().enumerate() {
        seed.links[slot] = Link::Trigger(id(target));
    }
    seed
}

fn hint(value: u64, token: u32) -> NodeSeed {
    let mut seed = seed(value, TriggerKind::CommonBe);
    seed.header = 0x201;
    seed.numeric[0] = token;
    seed
}

#[test]
fn activation_marks_send_and_the_next_visit_delivers_in_link_order() {
    let mut host = FakeHost::default();
    let mut rt = runtime(vec![
        sender(1, 0x4108_0022, &[3, 2]),
        hint(2, 0x4700_0002),
        hint(3, 0x4700_0003),
    ]);
    let first = rt.tree_pass(&mut host);
    assert!(first.complete());
    assert_eq!(state_of(&rt, 1), state::ACTIVE | state::SEND_PENDING);
    assert!(host.calls.is_empty(), "no send in the activating visit");

    let second = rt.tree_pass(&mut host);
    assert!(second.complete());
    assert_eq!(state_of(&rt, 1), state::ACTIVE);
    assert_eq!(
        host.calls,
        vec![
            Call::Show(0x4700_0003),
            Call::AfterShow,
            Call::Show(0x4700_0002),
            Call::AfterShow
        ]
    );
    assert_eq!(node(&rt, 2).header(), 0x200, "ENABLE cleared DISABLED");
    assert_eq!(state_of(&rt, 2), state::MESSAGED, "hint stays inactive");
}

#[test]
fn the_no_send_token_clears_pending_without_delivering() {
    let mut host = FakeHost::default();
    let mut rt = runtime(vec![sender(1, Message::NO_SEND_RAW, &[2]), hint(2, 5)]);
    rt.tree_pass(&mut host);
    rt.tree_pass(&mut host);
    assert_eq!(state_of(&rt, 1), state::ACTIVE);
    assert!(host.calls.is_empty());
    assert_eq!(state_of(&rt, 2), 0);
}

#[test]
fn message_zero_activates_generic_targets_and_children_follow_their_parent() {
    let mut host = FakeHost::default();
    let mut far = seed(2, TriggerKind::Generic);
    // Outside its own volume: only a message can activate it.
    far.radius_squared_bits = Some(0.0f32.to_bits());
    far.position_bits[0] = 1.0f32.to_bits();
    far.header = header::SKIP_ROOM_GATE;
    let mut child = seed(3, TriggerKind::Generic);
    child.header = header::SKIP_ROOM_GATE;
    child.parent = Some(id(2));
    let mut rt = runtime(vec![sender(1, 0, &[2]), far, child]);

    rt.tree_pass(&mut host);
    assert_eq!(
        state_of(&rt, 3),
        0,
        "child of an inactive parent is not visited"
    );
    let report = rt.tree_pass(&mut host);
    // Code 0 activates the target; its own later visit finds it outside and
    // deactivates it before its child is reached.
    let activated = report
        .events
        .iter()
        .position(|event| *event == Event::Activated(id(2)))
        .unwrap();
    let deactivated = report
        .events
        .iter()
        .position(|event| *event == Event::Deactivated(id(2)))
        .unwrap();
    assert!(activated < deactivated);
    assert_eq!(state_of(&rt, 3), 0);
    assert_eq!(node(&rt, 2).children(), &[id(3)]);
}

#[test]
fn children_are_visited_in_the_same_pass_their_parent_activates() {
    let mut host = FakeHost::default();
    let mut first = seed(2, TriggerKind::Generic);
    first.header = header::SKIP_ROOM_GATE;
    first.parent = Some(id(1));
    let mut second = first.clone();
    second.id = id(3);
    let mut rt = runtime(vec![sender(1, Message::NO_SEND_RAW, &[]), first, second]);
    let report = rt.tree_pass(&mut host);
    let order: Vec<_> = report
        .events
        .iter()
        .filter_map(|event| match event {
            Event::Activated(trigger) => Some(trigger.get()),
            _ => None,
        })
        .collect();
    assert_eq!(order, vec![1, 2, 3], "children follow in tail-append order");
}

#[test]
fn dead_targets_are_skipped_and_kill_is_one_shot() {
    struct KillOnce;
    impl KindRuntime for KillOnce {
        fn active_update(&self, _: &mut Cx<'_>, _: TriggerId) -> Result<Response, Halt> {
            Ok(Response::Kill)
        }
        fn inactive_update(&self, _: &mut Cx<'_>, _: TriggerId) -> Result<Response, Halt> {
            Ok(Response::Kill)
        }
        fn message(&self, _: &mut Cx<'_>, _: TriggerId, _: Message) -> Result<Response, Halt> {
            panic!("dead triggers receive no messages")
        }
        fn exit(&self, _: &mut Cx<'_>, _: TriggerId) -> Result<(), Halt> {
            Ok(())
        }
    }
    let mut kinds = Kinds::reconstructed();
    kinds.register(TriggerKind::A3, Box::new(KillOnce)).unwrap();
    let mut a3 = seed(2, TriggerKind::A3);
    a3.factory_status = FactoryStatus::Status2;
    let mut rt = Runtime::new(
        Graph::new(vec![a3, sender(1, 0x4108_0022, &[2])]).unwrap(),
        kinds,
    );
    let mut host = FakeHost::default();
    let report = rt.tree_pass(&mut host);
    assert_eq!(state_of(&rt, 2), state::DEAD);
    assert!(report.events.contains(&Event::Deactivated(id(2))));
    assert!(report.events.contains(&Event::Killed(id(2))));
    let again = rt.tree_pass(&mut host);
    assert!(again.complete());
    assert!(
        !again
            .events
            .iter()
            .any(|event| matches!(event, Event::Updated { trigger, .. } if *trigger == id(2)))
    );
}

#[test]
fn unsupported_kinds_and_blocked_links_halt_with_partial_state() {
    let mut host = FakeHost::default();
    let mut rt = runtime(vec![sender(1, 0, &[]), seed(2, TriggerKind::Radius06)]);
    let report = rt.tree_pass(&mut host);
    assert_eq!(
        report.halted,
        Some(Halt {
            trigger: id(2),
            reason: Pending::UnsupportedKind(TriggerKind::Radius06)
        })
    );
    assert_eq!(
        state_of(&rt, 1),
        state::ACTIVE | state::SEND_PENDING,
        "kept"
    );

    let mut blocked = sender(1, 0x4108_0022, &[]);
    blocked.links[1] = Link::Blocked { ordinal: 9 };
    let mut rt = runtime(vec![blocked]);
    rt.tree_pass(&mut host);
    let report = rt.tree_pass(&mut host);
    assert_eq!(
        report.halted.unwrap().reason,
        Pending::BlockedLink { ordinal: 9 }
    );
    assert_eq!(
        state_of(&rt, 1) & state::SEND_PENDING,
        state::SEND_PENDING,
        "pending send is not cleared by a halted delivery"
    );
}

#[test]
fn activation_hook_starts_animators_and_deactivation_destroys_them() {
    let mut host = FakeHost {
        animator: AnimatorStart::Created(AnimatorId::new(40).unwrap()),
        ..FakeHost::default()
    };
    let mut volume = seed(1, TriggerKind::Generic);
    volume.header = header::SKIP_ROOM_GATE;
    volume.property_mask = property::ANIMATOR;
    volume.animator_index_raw = 3;
    let mut rt = runtime(vec![volume]);
    rt.tree_pass(&mut host);
    assert_eq!(node(&rt, 1).animator(), AnimatorId::new(40).ok());
    assert_eq!(
        host.calls,
        vec![
            Call::StartAnimator {
                trigger: 1,
                index: 3
            },
            Call::Signal {
                animator: 40,
                code: 0xff
            }
        ]
    );
    host.calls.clear();
    host.point = Some([100.0, 0.0, 0.0]);
    // radius² is MAX, so force the exit through DISABLE instead.
    rt.post_message(&mut host, id(9), id(1), Message::new(0x21));
    host.calls.clear();
    rt.tree_pass(&mut host);
    assert_eq!(
        host.calls,
        vec![
            Call::Signal {
                animator: 40,
                code: 0x101
            },
            Call::Destroy(40)
        ]
    );
    assert_eq!(node(&rt, 1).animator(), None);
    assert_eq!(state_of(&rt, 1) & state::ACTIVE, 0);
}

#[test]
fn map_data_miss_keeps_the_old_animator_and_unavailable_start_halts() {
    let mut host = FakeHost {
        animator: AnimatorStart::MapDataMissing,
        ..FakeHost::default()
    };
    let mut volume = seed(1, TriggerKind::Generic);
    volume.header = header::SKIP_ROOM_GATE;
    volume.property_mask = property::ANIMATOR;
    volume.animator = Some(AnimatorId::new(5).unwrap());
    let mut rt = runtime(vec![volume.clone()]);
    assert!(rt.tree_pass(&mut host).complete());
    assert_eq!(node(&rt, 1).animator(), AnimatorId::new(5).ok());

    host.animator = AnimatorStart::Unavailable;
    let mut rt = runtime(vec![volume]);
    let report = rt.tree_pass(&mut host);
    assert_eq!(
        report.halted.unwrap().reason,
        Pending::Unavailable("trigger animator start")
    );
    assert_eq!(state_of(&rt, 1), state::ACTIVE, "state precedes the hook");
}

#[test]
fn force_activate_and_deactivate_follow_the_dispatcher_rules() {
    let mut host = FakeHost::default();
    let mut far = seed(1, TriggerKind::CommonBe);
    far.header = header::SEND_ON_ACTIVATE;
    let mut rt = runtime(vec![far]);
    rt.force_activate(&mut host, id(1));
    assert_eq!(state_of(&rt, 1), state::ACTIVE | state::SEND_PENDING);
    rt.force_deactivate(&mut host, id(1));
    assert_eq!(state_of(&rt, 1), state::SEND_PENDING);
}
