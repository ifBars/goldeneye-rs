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
fn actor12_active_update_loss_and_guards() {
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
    let mut host = FakeHost::new().replies(&[Some(KindReply::Flag(true))]);
    assert_eq!(
        actor12::active_update(&mut rt, &mut host),
        Ok(Status::Unchanged)
    );
    assert_eq!(host.calls, vec![Call::Effect(KindEffect::Actor12ActorIdle)]);

    rt.header = HEADER_DISABLED;
    let mut host = FakeHost::new().replies(&[Some(KindReply::Done)]);
    assert_eq!(
        actor12::active_update(&mut rt, &mut host),
        Ok(Status::Deactivate)
    );
    assert_eq!(host.calls, vec![Call::Effect(KindEffect::Actor12MarkActor)]);
}

const DONE: Option<KindReply> = Some(KindReply::Done);

fn flag(value: bool) -> Option<KindReply> {
    Some(KindReply::Flag(value))
}

/// Radius² 4, so the bound is 5 and the loss distance is 20.
fn tail() -> Runtime {
    let mut rt = runtime(&[(10, 0x4200_0002)]);
    rt.item = Some(ITEM);
    rt.radius_squared_bits = 4.0f32.to_bits();
    rt
}

fn distances(trigger: f32, actor: f32) -> Option<ActorReach> {
    Some(ActorReach {
        trigger_squared_bits: trigger.to_bits(),
        actor_squared_bits: actor.to_bits(),
    })
}

#[test]
fn actor12_nonresident_actor_is_removed_only_when_allowed() {
    for (removable, status) in [(false, Status::Unchanged), (true, Status::Deactivate)] {
        let mut rt = tail();
        let mut host = FakeHost::new().replies(&[flag(false), flag(false), flag(removable), DONE]);
        assert_eq!(actor12::active_update(&mut rt, &mut host), Ok(status));
        assert_eq!(
            host.calls.len(),
            if removable { 4 } else { 3 },
            "no distance, loss flag or notify"
        );
        assert_eq!(rt.flags, 0);
    }
}

#[test]
fn actor12_keeps_an_actor_that_is_near_enough() {
    // Either position within the bound keeps the actor unless it is itself
    // beyond four bounds. NaN is not beyond.
    for (trigger, actor) in [(5.0, 6.0), (6.0, 5.0), (1.0, 20.0), (f32::NAN, 6.0)] {
        let mut rt = tail();
        let mut host = FakeHost::new().replies(&[flag(false), flag(true)]);
        host.actor_reach = distances(trigger, actor);
        assert_eq!(
            actor12::active_update(&mut rt, &mut host),
            Ok(Status::Unchanged),
            "{trigger} {actor}"
        );
        assert_eq!(host.calls.last(), Some(&Call::ActorReach));
    }
    for radius in [f32::MAX, f32::NAN] {
        let mut rt = tail();
        rt.radius_squared_bits = radius.to_bits();
        let mut host = FakeHost::new().replies(&[flag(false), flag(true)]);
        assert_eq!(
            actor12::active_update(&mut rt, &mut host),
            Ok(Status::Unchanged)
        );
        assert!(!host.calls.contains(&Call::ActorReach));
    }
}

#[test]
fn actor12_writes_off_a_far_actor_near_its_trigger() {
    let mut rt = tail();
    let mut host = FakeHost::new().replies(&[flag(false), flag(true), DONE]);
    host.actor_reach = distances(1.0, 21.0);
    assert_eq!(
        actor12::active_update(&mut rt, &mut host),
        Ok(Status::Deactivate)
    );
    assert_eq!(rt.flags, actor12::LOST);
    assert_eq!(
        host.calls[3..],
        [
            Call::Effect(KindEffect::Actor12MarkActor),
            Call::Notify(0x4200_0002, 1, true),
            Call::Signal(actor12::LOSS_EVENT),
        ]
    );
}

#[test]
fn actor12_fades_a_distant_actor_and_removes_it_at_zero() {
    let fade = |current: f32, flags: u32| {
        let mut rt = tail();
        rt.flags = flags;
        let mut host = FakeHost::new().replies(&[
            flag(false),
            flag(true),
            Some(KindReply::Value(current.to_bits())),
            DONE,
            DONE,
        ]);
        host.actor_reach = distances(6.0, 6.0);
        let status = actor12::active_update(&mut rt, &mut host).unwrap();
        let written = host.calls.iter().find_map(|call| match call {
            Call::Effect(KindEffect::Actor12SetFade { value_bits }) => {
                Some(f32::from_bits(*value_bits))
            }
            _ => None,
        });
        assert_eq!(rt.flags, flags, "the fade records no loss");
        (status, written.unwrap(), host.calls.len())
    };
    assert_eq!(fade(1.0, 0), (Status::Activate, 1.0 - 0.02f32, 5));
    assert_eq!(fade(0.01, 0), (Status::Deactivate, 0.0, 6));
    assert_eq!(
        fade(0.02, actor12::FINISH_ON_LOSS),
        (Status::Finish, 0.0, 6)
    );
    assert_eq!(fade(f32::NAN, 0), (Status::Deactivate, 0.0, 6));
}

#[test]
fn actor12_tail_stops_at_the_first_missing_answer() {
    let mut rt = tail();
    let mut host = FakeHost::new().replies(&[flag(false), flag(true)]);
    let err = actor12::active_update(&mut rt, &mut host).unwrap_err();
    assert_eq!(err.missing, Missing::ActorWindow);

    let mut host = FakeHost::new().replies(&[flag(false), flag(true), None]);
    host.actor_reach = distances(6.0, 6.0);
    let err = actor12::active_update(&mut rt, &mut host).unwrap_err();
    assert_eq!(err.missing, Missing::KindStep);
}
