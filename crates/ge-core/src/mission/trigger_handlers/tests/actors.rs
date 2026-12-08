use super::*;
use crate::mission::trigger_handlers::{actor12, ad};

const ITEM: ItemHandle = ItemHandle(42);
const DEF: u32 = 0x0400_2589;

fn ad_runtime() -> Runtime {
    let mut rt = runtime(&[]);
    rt.w78 = DEF;
    rt.w74 = 0x01b5_0069;
    rt
}

#[test]
fn ad_poll_spawns_once_inside_and_sets_spawned_bit() {
    let mut rt = ad_runtime();
    let mut host = FakeHost::new()
        .inside(&[Some(true)])
        .replies(&[Some(KindReply::Spawned(Some(ITEM)))]);
    assert_eq!(ad::inactive_poll(&mut rt, &mut host), Ok(Status::Activate));
    assert_eq!(rt.item, Some(ITEM));
    assert_eq!(rt.numeric[1], ad::SPAWNED);
    assert_eq!(
        host.calls[1],
        Call::Effect(KindEffect::AdSpawn {
            definition: DEF,
            resource: None
        })
    );
    // Spawned bit blocks a second spawn before the inside test.
    let mut host = FakeHost::new();
    assert_eq!(ad::inactive_poll(&mut rt, &mut host), Ok(Status::Unchanged));
    assert!(host.calls.is_empty());
}

#[test]
fn ad_resource_source_and_gate() {
    let mut rt = ad_runtime();
    rt.mask = ad::RESOURCE_SOURCE_MASK;
    rt.numeric[2] = 0x4200_0003;
    let mut host = FakeHost::new();
    host.resource = Some(1);
    assert_eq!(ad::inactive_poll(&mut rt, &mut host), Ok(Status::Unchanged));

    host.resource = Some(0);
    host.inside = [Some(true)].into_iter().collect();
    host.replies = [Some(KindReply::Spawned(None))].into_iter().collect();
    host.calls.clear();
    assert_eq!(ad::inactive_poll(&mut rt, &mut host), Ok(Status::Activate));
    assert_eq!(
        host.calls,
        vec![
            Call::Resource(0x4200_0003),
            Call::Inside(InsideQuery::Plain),
            Call::Effect(KindEffect::AdSpawn {
                definition: DEF,
                resource: Some(0x01b5_0069)
            }),
            Call::Notify(0x4200_0003, 1, false),
        ]
    );
    assert_eq!(
        rt.numeric[1], 0,
        "a failed creation leaves numeric1 unchanged"
    );
}

#[test]
fn ad_non_actor_definition_is_not_attempted() {
    let mut rt = ad_runtime();
    rt.w78 = 0x0500_0001;
    let mut host = FakeHost::new().inside(&[Some(true)]);
    assert_eq!(ad::inactive_poll(&mut rt, &mut host), Ok(Status::Activate));
    assert!(!host.calls.iter().any(|c| matches!(c, Call::Effect(_))));
}

#[test]
fn ad_active_update_records_loss_and_message_spawns_on_base_result() {
    let mut rt = ad_runtime();
    rt.numeric[1] = ad::SPAWNED | 5;
    assert_eq!(
        ad::active_update(&mut rt, &mut FakeHost::new()),
        Ok(Status::Deactivate)
    );
    assert_eq!(rt.numeric[1], ad::GONE | 5);

    let mut rt = ad_runtime();
    rt.item = Some(ITEM);
    assert_eq!(
        ad::active_update(&mut rt, &mut FakeHost::new()),
        Ok(Status::Deactivate)
    );
    rt.numeric[1] = ad::SPAWNED;
    assert_eq!(
        ad::active_update(&mut rt, &mut FakeHost::new()),
        Ok(Status::Unchanged)
    );

    let mut rt = ad_runtime();
    let mut host = FakeHost::new().replies(&[Some(KindReply::Spawned(Some(ITEM)))]);
    host.base = Some(1);
    assert_eq!(
        ad::receive(&mut rt, &mut host, Message(0x4108_0000)),
        Ok(Status::Activate)
    );
    assert_eq!(rt.item, Some(ITEM));
    let mut host = FakeHost::new();
    assert_eq!(
        ad::receive(&mut rt, &mut host, Message(0x4108_0022)),
        Ok(Status::Unchanged)
    );
}

#[test]
fn actor12_messages() {
    let mut rt = runtime(&[]);
    rt.header = HEADER_DISABLED;
    let mut host = FakeHost::new();
    assert_eq!(
        actor12::receive(&mut rt, &mut host, Message(0x22)),
        Ok(Status::Unchanged)
    );
    assert!(!rt.disabled());

    rt.header = HEADER_DISABLED;
    assert_eq!(
        actor12::receive(&mut rt, &mut host, Message(0)),
        Ok(Status::Unchanged)
    );
    assert!(!rt.disabled());
    rt.item = Some(ITEM);
    assert_eq!(
        actor12::receive(&mut rt, &mut host, Message(0)),
        Ok(Status::Activate)
    );

    let mut host = FakeHost::new().replies(&[Some(KindReply::Done)]);
    actor12::receive(&mut rt, &mut host, Message(0x9d)).unwrap();
    assert_eq!(
        host.calls.last(),
        Some(&Call::Effect(KindEffect::Actor12OrderPlayer))
    );

    rt.header = HEADER_DISABLED;
    let mut host = FakeHost::new();
    actor12::receive(&mut rt, &mut host, Message(0xb0)).unwrap();
    assert_eq!(host.calls, vec![Call::Base(0xb0)]);
}

#[test]
fn actor12_poll_order() {
    let flag = |v| Some(KindReply::Flag(v));
    let mut rt = runtime(&[(10, 0x4200_0001)]);
    let mut host = FakeHost::new().replies(&[flag(true), flag(true), flag(true)]);
    host.resource = Some(0);
    assert_eq!(
        actor12::inactive_poll(&mut rt, &mut host),
        Ok(Status::Activate)
    );
    assert_eq!(
        host.calls,
        vec![
            Call::Effect(KindEffect::Actor12VariantMatches),
            Call::Resource(0x4200_0001),
            Call::Effect(KindEffect::Actor12InWindow),
            Call::Effect(KindEffect::Actor12Spawn),
        ]
    );

    let mut host = FakeHost::new().replies(&[flag(false)]);
    assert_eq!(
        actor12::inactive_poll(&mut rt, &mut host),
        Ok(Status::Unchanged)
    );

    let mut rt = runtime(&[]);
    let mut host = FakeHost::new().replies(&[flag(true), flag(false)]);
    assert_eq!(
        actor12::inactive_poll(&mut rt, &mut host),
        Ok(Status::Deactivate)
    );

    rt.flags = actor12::RESPAWN_BLOCK;
    let mut host = FakeHost::new().replies(&[flag(true), flag(true)]);
    assert_eq!(
        actor12::inactive_poll(&mut rt, &mut host),
        Ok(Status::Unchanged)
    );
}

#[test]
fn actor12_active_update_loss_and_undecoded_tail() {
    let mut rt = runtime(&[(10, 0x4200_0002)]);
    rt.flags = FLAG_ACTIVE | actor12::FINISH_ON_LOSS;
    let mut host = FakeHost::new();
    assert_eq!(
        actor12::active_update(&mut rt, &mut host),
        Ok(Status::Finish)
    );
    assert_eq!(rt.flags & actor12::LOST, actor12::LOST);
    assert_eq!(host.calls, vec![Call::Notify(0x4200_0002, 1, true)]);

    let mut rt = runtime(&[]);
    assert_eq!(
        actor12::active_update(&mut rt, &mut FakeHost::new()),
        Ok(Status::Deactivate)
    );

    rt.item = Some(ITEM);
    let mut host = FakeHost::new().replies(&[Some(KindReply::Flag(false))]);
    let err = actor12::active_update(&mut rt, &mut host).unwrap_err();
    assert_eq!(err.missing, Missing::UndecodedPath(0x8003_6744));

    rt.header = HEADER_DISABLED;
    let mut host = FakeHost::new().replies(&[Some(KindReply::Done)]);
    assert_eq!(
        actor12::active_update(&mut rt, &mut host),
        Ok(Status::Deactivate)
    );
    assert_eq!(host.calls, vec![Call::Effect(KindEffect::Actor12MarkActor)]);
}
