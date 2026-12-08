use crate::hud::notices::*;
use crate::hud::text_box::{PixelRect, Viewport};

const VIEW: Viewport = Viewport {
    width: 640,
    height: 480,
};

fn units(text: &str) -> Option<Vec<u16>> {
    Some(text.encode_utf16().collect())
}

#[test]
fn reveal_is_one_unit_per_frame_with_escaped_newline_as_one_step() {
    let mut queue = NoticeQueue::new();
    queue.push(0x4300_0010, units("a b\\nc"), false, 4).unwrap();
    let mut sounds = Vec::new();
    for _ in 0..4 {
        sounds.extend(queue.frame(false, VIEW, 0.5, |_| Some(10)).sounds);
    }
    let item = &queue.items()[0];
    assert_eq!(item.revealed, 5);
    assert!(!item.complete);
    // 'a' stops the constructor's playing flag, ' ' starts, 'b' stops, "\n" starts.
    assert_eq!(
        sounds,
        [
            SoundEvent::Stop(NOTICE_SOUND),
            SoundEvent::Start(NOTICE_SOUND),
            SoundEvent::Stop(NOTICE_SOUND),
            SoundEvent::Start(NOTICE_SOUND),
        ]
    );
    assert_eq!(
        item.duration, NOTICE_DURATION,
        "hold time waits for the reveal"
    );
}

#[test]
fn hold_then_fade_over_the_final_second_then_expire() {
    let mut queue = NoticeQueue::new();
    queue.push(0x4300_0011, units(""), true, 4).unwrap();
    assert_eq!(queue.items()[0].scale, Some(REDUCED_SCALE));
    let first = queue.frame(false, VIEW, 4.5, |_| None);
    assert_eq!(first.sounds, [SoundEvent::Start(NOTICE_SOUND)]);
    let item = &queue.items()[0];
    assert!(item.complete);
    assert_eq!(item.alpha, 127);
    let last = queue.frame(false, VIEW, 1.0, |_| Some(9));
    assert_eq!(last.removed, [0x4300_0011]);
    assert!(queue.items().is_empty());
    assert_eq!(queue.scroll, 9, "removal scroll takes the measured height");
}

#[test]
fn hint_visibility_freezes_the_list_and_rects_stack_completed_items() {
    let mut queue = NoticeQueue::new();
    queue.push(0x4300_0001, None, false, 4).unwrap();
    queue.push(0x4300_0002, units("xy"), false, 4).unwrap();
    assert!(queue.items()[0].text_missing);
    queue.scroll = 7;
    let frozen = queue.frame(true, VIEW, 1.0, |_| Some(20));
    assert_eq!(frozen, NoticeFrame::default());
    assert_eq!(queue.scroll, 7);
    assert_eq!(queue.items()[0].rect, None);

    queue.frame(false, VIEW, 0.1, |_| Some(20));
    // Scroll 7 -> 7 - 3 = 4; first item completes immediately (empty text).
    assert_eq!(queue.scroll, 4);
    assert_eq!(
        queue.items()[0].rect,
        Some(PixelRect {
            x: 33,
            y: 35,
            width: 267,
            height: 242,
        })
    );
    assert_eq!(queue.items()[1].rect.unwrap().y, 55);
    assert!(queue.push(0, None, false, 2).is_err());
}
