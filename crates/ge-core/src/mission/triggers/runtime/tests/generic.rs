use super::*;

fn flagged(resource: u32) -> NodeSeed {
    let mut seed = seed(1, TriggerKind::Generic);
    seed.header = header::SKIP_ROOM_GATE;
    seed.kind_seed = KindSeed::Generic {
        radius_bits: 2.0f32.to_bits(),
        resource,
    };
    seed.radius_squared_bits = Some(4.0f32.to_bits());
    seed
}

#[test]
fn fade_alpha_is_linear_past_eighty_percent_and_clamped_at_zero() {
    assert_eq!(fade_alpha(0.5, 1.0), 1.0);
    assert_eq!(fade_alpha(0.8, 1.0), 1.0);
    assert_eq!(fade_alpha(0.9, 1.0), 5.0f32 * ((1.0f32 - 0.9) / 1.0));
    assert_eq!(fade_alpha(1.5, 1.0), 0.0);
    assert_eq!(fade_alpha(f32::MAX, 4.0), 0.0);
    assert!(fade_alpha(f32::NAN, 1.0) == 1.0, "NaN fails the > test");
}

#[test]
fn entering_reads_the_variant_and_messages_store_offset_flags() {
    let mut host = FakeHost {
        variant: Some(1234),
        ..FakeHost::default()
    };
    let mut rt = runtime(vec![flagged(0x4200_0007)]);
    assert!(rt.tree_pass(&mut host).complete());
    assert_eq!(node(&rt, 1).variant_byte(), 4);
    assert_eq!(state_of(&rt, 1), state::ACTIVE);

    rt.post_message(&mut host, id(9), id(1), Message::new(0x4108_0022));
    rt.post_message(&mut host, id(9), id(1), Message::new(0x4108_0021));
    assert_eq!(node(&rt, 1).mode_byte(), 20);
    assert_eq!(
        host.calls,
        vec![
            Call::Flag {
                trigger: 1,
                resource: 0x4200_0007,
                index: 14
            },
            Call::Flag {
                trigger: 1,
                resource: 0x4200_0007,
                index: 24
            },
        ]
    );
}

#[test]
fn leaving_stores_the_mode_flag_unless_muted_then_deactivates() {
    let mut host = FakeHost::default();
    let mut rt = runtime(vec![flagged(0x4200_0007)]);
    rt.tree_pass(&mut host);
    rt.post_message(&mut host, id(9), id(1), Message::new(0x4108_0022));
    host.calls.clear();
    host.point = Some([3.0, 0.0, 0.0]);
    let report = rt.tree_pass(&mut host);
    assert!(report.events.contains(&Event::Deactivated(id(1))));
    assert_eq!(
        host.calls,
        vec![Call::Flag {
            trigger: 1,
            resource: 0x4200_0007,
            index: 10
        }]
    );

    let mut host = FakeHost {
        muted: Some(true),
        ..FakeHost::default()
    };
    let mut rt = runtime(vec![flagged(0x4200_0007)]);
    rt.tree_pass(&mut host);
    host.point = Some([3.0, 0.0, 0.0]);
    rt.tree_pass(&mut host);
    assert!(host.calls.is_empty());
    assert_eq!(state_of(&rt, 1), 0);
}

#[test]
fn disabled_generic_never_polls_and_message_zero_activates_it_anyway() {
    let mut host = FakeHost::default();
    let mut seed = flagged(0);
    seed.header |= header::DISABLED;
    let mut rt = runtime(vec![seed]);
    rt.tree_pass(&mut host);
    assert_eq!(state_of(&rt, 1), 0);
    rt.post_message(&mut host, id(9), id(1), Message::new(0x4108_0000));
    assert_eq!(state_of(&rt, 1), state::ACTIVE);
    // Its next active update sees DISABLED and exits.
    rt.tree_pass(&mut host);
    assert_eq!(state_of(&rt, 1), 0);
}

#[test]
fn model_token_spawns_an_attached_item_that_fades_and_is_released_on_exit() {
    let mut host = FakeHost {
        attached: AttachedOutcome::Spawned(ItemHandle(77)),
        ..FakeHost::default()
    };
    let mut seed = flagged(0);
    seed.word78 = 0x0900_0001;
    seed.word74 = 0x0800_0002;
    seed.property_mask = property::WORD74 | property::WORD78;
    seed.header |= header::ATTACHED_WAKE;
    let mut rt = runtime(vec![seed]);
    rt.tree_pass(&mut host);
    assert_eq!(node(&rt, 1).attached(), Some(ItemHandle(77)));
    host.attached = AttachedOutcome::Done;
    host.point = Some([1.9, 0.0, 0.0]);
    rt.tree_pass(&mut host);
    host.point = Some([3.0, 0.0, 0.0]);
    rt.tree_pass(&mut host);
    let ops: Vec<_> = host
        .calls
        .iter()
        .map(|call| match call {
            Call::Attached { op, .. } => *op,
            other => panic!("unexpected {other:?}"),
        })
        .collect();
    let near = 1.9f32 * 1.9;
    assert_eq!(
        ops,
        vec![
            AttachedOp::Spawn {
                model: 0x0900_0001,
                variant: Some(0x0800_0002)
            },
            AttachedOp::Fade { alpha: 0.0 },
            AttachedOp::Wake,
            AttachedOp::Fade {
                alpha: fade_alpha(near, 4.0)
            },
            AttachedOp::Detach,
            AttachedOp::Release,
        ]
    );
    assert_eq!(node(&rt, 1).attached(), None);
}

#[test]
fn unavailable_variant_provider_halts_before_activation() {
    let mut host = FakeHost {
        variant: None,
        ..FakeHost::default()
    };
    let mut rt = runtime(vec![flagged(0x4200_0007)]);
    let report = rt.tree_pass(&mut host);
    assert_eq!(
        report.halted.unwrap().reason,
        Pending::Unavailable("trigger flag provider")
    );
    assert_eq!(state_of(&rt, 1), 0);
}

#[test]
fn a_destructible_object_comes_and_goes_without_fading() {
    let mut host = FakeHost {
        attached: AttachedOutcome::Spawned(ItemHandle(77)),
        ..FakeHost::default()
    };
    let mut seed = flagged(0x4200_0007);
    seed.kind = TriggerKind::Object96;
    seed.word78 = 0x0900_0001;
    seed.header |= header::ATTACHED_WAKE;
    let mut rt = runtime(vec![seed]);
    rt.tree_pass(&mut host);
    assert_eq!(state_of(&rt, 1), state::ACTIVE);
    host.attached = AttachedOutcome::Done;
    rt.tree_pass(&mut host);
    host.point = Some([3.0, 0.0, 0.0]);
    rt.tree_pass(&mut host);
    let attached = |op| Call::Attached { trigger: 1, op };
    let spawn = AttachedOp::Spawn {
        model: 0x0900_0001,
        variant: None,
    };
    let left = Call::Flag {
        trigger: 1,
        resource: 0x4200_0007,
        index: 0,
    };
    assert_eq!(
        host.calls,
        [
            attached(spawn),
            left,
            attached(AttachedOp::Detach),
            attached(AttachedOp::Release),
        ]
    );
}
