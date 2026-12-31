use super::*;

const ENABLE: u32 = 0x4108_0022;
const TICK: f32 = 0.1;

fn message(frame: i16, message: u32) -> SequenceCommand {
    let action = SequenceAction::Message {
        message,
        selector: 0,
    };
    SequenceCommand { frame, action }
}

fn wait(frame: i16, wait: Wait) -> SequenceCommand {
    let action = SequenceAction::Wait(wait);
    SequenceCommand { frame, action }
}

/// Ten frames at ten frames a second.
fn play(commands: Vec<SequenceCommand>) -> Playing {
    let sequence = Sequence::new(TriggerSequence {
        duration_frames: 10,
        frames_per_second: 10.0,
        commands,
        unread_commands: 0,
    });
    let owner = TriggerId::new(1).unwrap();
    Playing::new(owner, ItemHandle(5), sequence.unwrap())
}

/// Messages issued over some updates, given the trigger's own mark.
fn run_marked(playing: &mut Playing, updates: usize, messaged: &mut bool) -> Vec<u32> {
    let mut issued = Vec::new();
    for _ in 0..updates {
        playing.advance(TICK);
        while let Some(due) = playing.next_due(|_| false, *messaged) {
            issued.push(due.message);
        }
        if playing.take_forgotten() {
            *messaged = false;
        }
    }
    issued
}

fn run(playing: &mut Playing, updates: usize) -> Vec<u32> {
    run_marked(playing, updates, &mut false)
}

#[test]
fn a_message_stored_after_a_wait_in_the_same_frame_stays_behind_it() {
    let mut playing = play(vec![
        message(3, 1),
        wait(3, Wait::Message(ENABLE)),
        message(3, 2),
    ]);
    playing.message(Message::new(ENABLE));
    assert_eq!(run(&mut playing, 30), [1], "it was not waiting yet");
    playing.message(Message::new(0x4108_0021));
    assert!(run(&mut playing, 5).is_empty());
    assert!(!playing.ended());
    playing.message(Message::new(ENABLE));
    assert_eq!(run(&mut playing, 8), [2]);
    assert!(playing.ended());
}

#[test]
fn each_wait_ends_on_its_own_condition() {
    for (until, sent) in [
        (Wait::Message(0x4108_0099), 0x4108_0099),
        (Wait::Code(0x10), 0x4108_0010),
        (Wait::Code(0x11), 0x4108_0011),
    ] {
        let mut playing = play(vec![wait(1, until), message(1, 7)]);
        assert!(run(&mut playing, 5).is_empty());
        playing.message(Message::new(0));
        assert!(run(&mut playing, 1).is_empty());
        playing.message(Message::new(sent));
        assert_eq!(run(&mut playing, 1), [7]);
    }
    for until in [
        Wait::Shot(4),
        Wait::AnyMessage,
        Wait::Forever,
        Wait::Resource(9),
    ] {
        let mut playing = play(vec![wait(1, until), message(1, 7)]);
        run(&mut playing, 1);
        playing.message(Message::new(ENABLE));
        assert!(run(&mut playing, 100).is_empty());
        assert!(!playing.ended());
    }
    for until in [Wait::Seconds(1.0), Wait::RandomSeconds([0.5, 1.0])] {
        let mut playing = play(vec![wait(1, until), message(1, 7)]);
        assert!(run(&mut playing, 5).is_empty());
        assert_eq!(run(&mut playing, 8), [7]);
    }
}

#[test]
fn a_restart_waits_again_and_cannot_hold_an_update_up() {
    let restart = SequenceCommand {
        frame: 4,
        action: SequenceAction::Restart,
    };
    let mut target = play(vec![wait(1, Wait::AnyMessage), message(2, 7), restart]);
    // The mark is used up, so it opens the wait once each time.
    for _ in 0..3 {
        let mut messaged = true;
        assert_eq!(run_marked(&mut target, 20, &mut messaged), [7]);
        assert!(!messaged);
    }
    let mut spinning = play(vec![SequenceCommand {
        frame: 0,
        ..restart
    }]);
    assert!(run(&mut spinning, 3).is_empty());
}

#[test]
fn messages_three_to_twelve_jump_to_a_segment() {
    let segment = |frame| SequenceCommand {
        frame,
        action: SequenceAction::Segment,
    };
    let mut target = play(vec![
        wait(1, Wait::Forever),
        segment(4),
        message(4, 7),
        wait(5, Wait::Shot(4)),
        segment(8),
        message(8, 9),
    ]);
    assert!(run(&mut target, 10).is_empty());
    target.message(Message::new(0x4108_0004));
    assert_eq!(run(&mut target, 10), [7]);
    // It can be sent back to wait again; a segment that is not there does
    // nothing.
    target.message(Message::new(0x4108_0004));
    target.message(Message::new(0x4108_000c));
    assert_eq!(run(&mut target, 10), [7]);
    target.message(Message::new(0x4108_0005));
    assert_eq!(run(&mut target, 10), [9]);
    assert!(target.ended());
}

#[test]
fn only_a_shot_at_a_waiting_target_opens_its_wait() {
    let mut target = play(vec![wait(2, Wait::Shot(0xc)), message(3, 7)]);
    assert!(!target.wants_shot());
    run(&mut target, 5);
    assert!(target.wants_shot());
    target.shot();
    assert_eq!(run(&mut target, 3), [7]);
    assert!(!target.wants_shot());
    // Something else has to hit this one.
    let mut other = play(vec![wait(2, Wait::Shot(0x8))]);
    run(&mut other, 5);
    assert!(!other.wants_shot());
}
