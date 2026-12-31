use super::*;
use std::thread;

fn frame(shade: u8) -> Frame {
    Frame {
        size: [64, 64],
        pixels: vec![shade; 64 * 64 * 4],
        bgra: false,
    }
}

fn outbox() -> Outbox {
    let outbox = Outbox::default();
    outbox.set_view(Some([64, 64]));
    outbox
}

fn frame_shade(outbox: &Outbox) -> u8 {
    match outbox.next() {
        Some(Item::Frame(frame)) => frame.pixels[0],
        _ => panic!("expected a picture"),
    }
}

#[test]
fn only_the_newest_picture_waits() {
    let outbox = outbox();
    outbox.send_frame(frame(1));
    outbox.send_frame(frame(2));
    assert_eq!(frame_shade(&outbox), 2);
    assert!(outbox.state().frame.is_none());
}

#[test]
fn a_slow_phone_is_not_sent_a_backlog() {
    let outbox = outbox();
    for shade in 0..2 {
        assert_eq!(outbox.wanted(), Some([64, 64]));
        outbox.send_frame(frame(shade));
        assert_eq!(frame_shade(&outbox), shade);
    }
    assert_eq!(outbox.wanted(), None, "two are on their way");
    outbox.send_frame(frame(9));
    thread::scope(|scope| {
        let waiting = scope.spawn(|| frame_shade(&outbox));
        outbox.shown();
        assert_eq!(waiting.join().unwrap(), 9);
    });
}

#[test]
fn pictures_stop_when_the_phone_wants_none() {
    let outbox = outbox();
    outbox.send_frame(frame(1));
    outbox.set_view(None);
    outbox.send_frame(frame(2));
    assert_eq!(outbox.wanted(), None);
    assert!(outbox.state().frame.is_none());
}

#[test]
fn messages_go_first_and_survive_closing() {
    let outbox = outbox();
    outbox.send_frame(frame(1));
    outbox.send_control(&mut b"bye".to_vec());
    outbox.close();
    let mut sent = Vec::new();
    outbox.write_to(&mut sent).unwrap();
    assert_eq!(sent, b"bye");
    assert_eq!(outbox.wanted(), None);
}
