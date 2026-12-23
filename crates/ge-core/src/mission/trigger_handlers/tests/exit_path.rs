//! Radius03, Radius1b, StartPoint and sequence rules with authored values.
use super::*;

const LEVEL: u32 = 0x0100_0042;

fn sequence_volume(control: u32) -> Runtime {
    let mut rt = runtime(&[(1, control)]);
    rt.w78 = 0x8400_00aa;
    rt
}

fn requests(host: &FakeHost) -> Vec<Request> {
    host.calls
        .iter()
        .filter_map(|call| match call {
            Call::Request(request) => Some(*request),
            _ => None,
        })
        .collect()
}

fn exit_volume(bits: u32) -> Runtime {
    runtime(&[(1, LEVEL), (2, 1), (3, bits)])
}

fn leaving_host() -> FakeHost {
    let mut host = FakeHost::new();
    host.player = Some(true);
    host.occupant = Some(Some(Occupant(7)));
    host.level = Some(Some(0x0100_0001));
    host.level_pending = Some(false);
    host
}

#[test]
fn radius03_creates_its_sequence_once_and_reports_busy_unless_masked() {
    let mut rt = sequence_volume(0);
    let mut host = FakeHost::new().replies(&[Some(KindReply::Spawned(Some(ItemHandle(3))))]);
    host.blocked = Some(false);
    host.visible = Some(true);
    assert_eq!(
        radius03::active_update(&mut rt, &mut host),
        Ok(Status::Unchanged)
    );
    assert_eq!(rt.item, Some(ItemHandle(3)));
    assert_eq!(
        radius03::active_update(&mut rt, &mut host),
        Ok(Status::Unchanged)
    );
    assert_eq!(
        host.calls,
        vec![
            Call::Effect(KindEffect::Radius03Spawn {
                token: 0,
                definition: 0x8400_00aa
            }),
            Call::Request(Request::SequenceBusy(true)),
            Call::Request(Request::SequenceBusy(true)),
        ]
    );
}

#[test]
fn radius03_without_a_spawn_provider_or_player_state_is_pending() {
    let mut rt = sequence_volume(radius03::NO_BUSY);
    let mut host = FakeHost::new();
    assert_eq!(
        radius03::active_update(&mut rt, &mut host)
            .unwrap_err()
            .missing,
        Missing::Player
    );
    host.blocked = Some(false);
    assert_eq!(
        radius03::active_update(&mut rt, &mut host)
            .unwrap_err()
            .missing,
        Missing::KindStep
    );
    assert_eq!(rt.item, None);
}

#[test]
fn a_finished_radius03_deactivates_or_finishes_after_the_sequence_is_gone() {
    let mut host = FakeHost::new();
    host.blocked = Some(false);
    let mut rt = sequence_volume(radius03::KEEP_DONE | radius03::NO_BUSY);
    sequence::finished(&mut rt, &mut host);
    assert_eq!(
        radius03::active_update(&mut rt, &mut host),
        Ok(Status::Deactivate)
    );
    assert_ne!(rt.numeric[1] & radius03::DONE, 0, "bit0 keeps it");
    assert!(host.calls.is_empty(), "bit3 silences the global byte");

    let mut rt = sequence_volume(radius03::ONE_SHOT);
    sequence::finished(&mut rt, &mut host);
    assert_eq!(
        radius03::active_update(&mut rt, &mut host),
        Ok(Status::Finish)
    );
    assert_eq!(
        requests(&host),
        vec![
            Request::PromptFade(PromptFade::Reset),
            Request::SequenceBusy(false),
            Request::SequenceBusy(false),
        ]
    );
}

#[test]
fn radius03_fade_gate_waits_for_the_host_fade() {
    let mut rt = sequence_volume(radius03::FADE_FIRST | radius03::NO_BUSY);
    let mut host = FakeHost::new().replies(&[Some(KindReply::Spawned(None))]);
    host.blocked = Some(false);
    host.fade = Some(0.5);
    assert_eq!(
        radius03::active_update(&mut rt, &mut host),
        Ok(Status::Unchanged)
    );
    assert_ne!(rt.numeric[1] & radius03::FADING, 0);
    host.fade = Some(0.0);
    radius03::active_update(&mut rt, &mut host).unwrap();
    assert_eq!(rt.numeric[1] & radius03::FADING, 0);
    assert_eq!(requests(&host).len(), 1, "the fade begins once");
    assert!(matches!(host.calls.last(), Some(Call::Effect(_))));
}

#[test]
fn radius03_receive_and_poll() {
    let mut rt = sequence_volume(0);
    let mut host = FakeHost::new().inside(&[Some(false), Some(true)]);
    assert_eq!(
        radius03::receive(&mut rt, &mut host, Message(0x4108_0022)),
        Ok(Status::Activate)
    );
    assert_eq!(
        radius03::receive(&mut rt, &mut host, Message(0x21)),
        Ok(Status::Unchanged)
    );
    rt.item = Some(ItemHandle(9));
    radius03::receive(&mut rt, &mut host, Message(0x21)).unwrap();
    radius03::receive(&mut rt, &mut host, Message(0x9c)).unwrap();
    assert_eq!(
        requests(&host),
        vec![
            Request::ItemDelete(ItemHandle(9)),
            Request::ItemSkip(ItemHandle(9)),
        ]
    );
    assert_eq!(
        radius03::inactive_poll(&mut rt, &mut host),
        Ok(Status::Unchanged)
    );
    assert_eq!(
        radius03::inactive_poll(&mut rt, &mut host),
        Ok(Status::Activate)
    );
}

#[test]
fn radius1b_poll_fires_once_and_writes_the_pending_level() {
    let mut rt = exit_volume(radius1b::FORCE);
    let mut host = leaving_host();
    assert_eq!(
        radius1b::inactive_poll(&mut rt, &mut host),
        Ok(Status::Unchanged)
    );
    assert_eq!(
        requests(&host),
        vec![
            Request::HoldPlayer {
                at_least_bits: 1.0f32.to_bits()
            },
            Request::RecordCurrentLevel(0x0100_0001),
            Request::LevelChange(LevelChange {
                level: LEVEL,
                entrance: 1,
                stored: false,
                extra: 0
            }),
        ]
    );
    assert_ne!(rt.numeric[3] & radius1b::FIRED, 0);
    host.calls.clear();
    radius1b::inactive_poll(&mut rt, &mut host).unwrap();
    assert!(host.calls.is_empty(), "the latch stops later polls");
}

#[test]
fn radius1b_disabled_or_empty_does_nothing() {
    let mut rt = exit_volume(radius1b::FORCE);
    rt.header = HEADER_DISABLED;
    let mut host = leaving_host();
    radius1b::inactive_poll(&mut rt, &mut host).unwrap();
    assert!(host.calls.is_empty());
    rt.header = 0;
    host.occupant = Some(None);
    radius1b::inactive_poll(&mut rt, &mut host).unwrap();
    assert!(requests(&host).is_empty());
    assert_eq!(rt.numeric[3], radius1b::FORCE);
}

#[test]
fn radius1b_same_level_teleports_and_a_held_level_is_not_overwritten() {
    let mut rt = exit_volume(0);
    let mut host = leaving_host();
    host.level = Some(Some(LEVEL));
    assert_eq!(
        radius1b::fire(&mut rt, &mut host, Slot::ReceiveMessage),
        Ok(Status::Deactivate)
    );
    assert_eq!(
        requests(&host).last(),
        Some(&Request::Teleport { entrance: 1 })
    );

    let mut rt = exit_volume(radius1b::STORE | radius1b::FLOW_FLAG);
    rt.numeric[2] = 4;
    rt.numeric[4] = 11;
    let mut host = leaving_host();
    host.level_pending = Some(true);
    radius1b::fire(&mut rt, &mut host, Slot::ReceiveMessage).unwrap();
    assert_eq!(
        requests(&host),
        vec![
            Request::RecordCurrentLevel(0x0100_0001),
            Request::RecordLevelToken(LEVEL),
            Request::EntranceFlags,
        ]
    );
    host.level_pending = Some(false);
    host.calls.clear();
    radius1b::fire(&mut rt, &mut host, Slot::ReceiveMessage).unwrap();
    assert_eq!(
        requests(&host)[3..],
        [
            Request::FlowFlag19,
            Request::LevelChange(LevelChange {
                level: LEVEL,
                entrance: 4,
                stored: true,
                extra: 11
            })
        ]
    );
}

#[test]
fn radius1b_missing_level_state_keeps_the_latch_and_reports_pending() {
    let mut rt = exit_volume(radius1b::FORCE);
    let mut host = leaving_host();
    host.level = None;
    assert_eq!(
        radius1b::inactive_poll(&mut rt, &mut host)
            .unwrap_err()
            .missing,
        Missing::Level
    );
    assert_ne!(rt.numeric[3] & radius1b::FIRED, 0, "latch precedes it");

    let mut rt = exit_volume(radius1b::RESIDENT_TARGET);
    host.level = Some(None);
    host.resident = Some(false);
    assert_eq!(
        radius1b::fire(&mut rt, &mut host, Slot::ReceiveMessage)
            .unwrap_err()
            .missing,
        Missing::Level
    );
}

#[test]
fn radius1b_active_counts_down_then_fires_and_message_0x10_fires() {
    let mut rt = exit_volume(radius1b::FORCE);
    rt.numeric[14] = 1.0f32.to_bits();
    let mut host = leaving_host();
    host.frame_seconds = Some(0.5);
    host.time_scale = Some(1.0);
    assert_eq!(
        radius1b::active_update(&mut rt, &mut host),
        Ok(Status::Unchanged)
    );
    assert_eq!(
        radius1b::active_update(&mut rt, &mut host),
        Ok(Status::Deactivate)
    );
    assert_eq!(f32::from_bits(rt.numeric[14]), 0.0);

    let mut rt = exit_volume(radius1b::FORCE);
    assert_eq!(
        radius1b::receive(&mut rt, &mut host, Message(0)),
        Ok(Status::Activate)
    );
    assert_eq!(
        radius1b::receive(&mut rt, &mut host, Message(0x22)),
        Ok(Status::Unchanged)
    );
    assert_eq!(rt.numeric[3], radius1b::FORCE, "neither fires");
    assert_eq!(
        radius1b::receive(&mut rt, &mut host, Message(0x10)),
        Ok(Status::Deactivate)
    );
}

#[test]
fn sequence_selectors_name_links_and_self_only() {
    assert_eq!(sequence::recipient(0x4901_0000), Some(Target::Link(0)));
    assert_eq!(sequence::recipient(0x4901_0006), Some(Target::Link(6)));
    assert_eq!(sequence::recipient(0x4901_0007), None);
    assert_eq!(sequence::recipient(0x4901_0008), Some(Target::SelfTrigger));
    assert_eq!(sequence::recipient(0x4901_0009), None);
    assert_eq!(sequence::recipient(0x4900_ffff), None);

    let mut rt = linked(runtime(&[]), &[(0, 5, true)]);
    let mut host = FakeHost::new();
    assert!(sequence::post(
        &mut rt,
        &mut host,
        Message(0x4108_0022),
        0x4901_0000
    ));
    assert!(!sequence::post(
        &mut rt,
        &mut host,
        Message(0x4108_0022),
        0x4901_0001
    ));
    assert_eq!(
        host.calls,
        vec![Call::Deliver(Target::Link(0), 0x4108_0022)]
    );
}

#[test]
fn start_point_delays_a_requested_send_by_two_updates() {
    let mut rt = runtime(&[(1, start_point::REQUESTED)]);
    start_point::active_update(&mut rt);
    assert_eq!(rt.numeric[1], start_point::DELAYED);
    assert_eq!(rt.flags, 0);
    start_point::active_update(&mut rt);
    assert_eq!(rt.numeric[1], 0);
    assert_eq!(rt.flags, FLAG_SEND_PENDING);

    let mut host = FakeHost::new();
    rt.numeric[1] = start_point::ARMED;
    start_point::receive(&mut rt, &mut host, Message(0xa3)).unwrap();
    assert_eq!(rt.numeric[1], 0);
    assert_eq!(host.calls, vec![Call::Base(0xa3)]);
}

#[test]
fn start_point_checkpoint_types_its_references_and_stores_once() {
    let mut rt = runtime(&[
        (0, 4),
        (1, start_point::QUIET),
        (4, 0x4300_0009),
        (5, 0x2d70_0005),
        (7, 0x4200_0031),
        (8, 77),
        (9, 0x2d70_0006),
    ]);
    let checkpoint = Call::Effect(KindEffect::Checkpoint {
        entrance: 4,
        options: start_point::QUIET,
        record: 0x4300_0009,
        sound: 0x2d70_0005,
        level: 77,
        stream: 0x2d70_0006,
    });
    let mut host = FakeHost::new().replies(&[Some(KindReply::Done)]);
    host.resource = Some(0);
    start_point::receive(&mut rt, &mut host, Message(0xa3)).unwrap();
    assert_eq!(
        host.calls,
        vec![
            Call::Base(0xa3),
            Call::Resource(start_point::GATE_QUERY),
            Call::Notify(0x4200_0031, 1, false),
            checkpoint,
        ]
    );

    // A stored answer skips the whole checkpoint.
    let mut host = FakeHost::new();
    host.resource = Some(1);
    start_point::receive(&mut rt, &mut host, Message(0xa3)).unwrap();
    assert_eq!(host.calls.len(), 2);

    // Without a provider nothing is stored.
    let mut host = FakeHost::new();
    assert_eq!(
        start_point::receive(&mut rt, &mut host, Message(0xa3))
            .unwrap_err()
            .missing,
        Missing::ResourceProvider(start_point::GATE_QUERY)
    );

    // Untyped words read as zero and there is no gate.
    let mut rt = runtime(&[(4, 0x4300_0000), (7, 0x4100_0031), (9, 0x2e00_0001)]);
    let mut host = FakeHost::new().replies(&[Some(KindReply::Done)]);
    start_point::receive(&mut rt, &mut host, Message(0xa3)).unwrap();
    assert_eq!(
        host.calls[1..],
        [Call::Effect(KindEffect::Checkpoint {
            entrance: 0,
            options: 0,
            record: 0,
            sound: 0,
            level: 0,
            stream: 0,
        })]
    );
}
