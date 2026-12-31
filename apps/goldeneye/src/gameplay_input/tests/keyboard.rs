use super::*;
use crate::gameplay_input::bindings::Bindings;
use ge_core::input::{Buttons, ChannelState, RemoteFrameContext};

fn device() -> KeyboardMouse {
    KeyboardMouse::new(Bindings::default().keyboard)
}

fn stick(status: &RemoteStatus) -> [f32; 2] {
    match status.extension {
        RemoteExtension::Nunchuk { stick } => stick,
        other => panic!("expected nunchuk, got {other:?}"),
    }
}

#[test]
fn buttons_produce_kpad_edges_once() {
    let mut input = device();
    input.mouse_button(MouseButton::Left, true);
    let first = input.sample();
    assert_eq!(
        (first.hold, first.trigger, first.release),
        (0x0400, 0x0400, 0)
    );
    let second = input.sample();
    assert_eq!((second.hold, second.trigger), (0x0400, 0));
    input.sample_sent();
    input.sample_read();
    input.mouse_button(MouseButton::Left, false);
    let third = input.sample();
    assert_eq!((third.hold, third.release), (0, 0x0400));
}

#[test]
fn a_short_click_waits_for_a_frame_to_read_it() {
    let mut input = device();
    input.sample_sent();
    // Pressed and released while the mission works on an earlier sample.
    input.mouse_button(MouseButton::Left, true);
    input.mouse_button(MouseButton::Left, false);
    input.sample_read();
    assert_eq!(input.sample().hold, 0x0400);
    input.sample_sent();
    // That request was paced out, so the next one repeats the click.
    assert_eq!(input.sample().hold, 0x0400);
    input.sample_sent();
    input.sample_read();
    assert_eq!(input.sample().hold, 0);
    input.mouse_button(MouseButton::Left, true);
    input.focus(false);
    assert_eq!(input.sample().hold, 0);
}

#[test]
fn wasd_deflects_the_nunchuk_with_unit_diagonals() {
    let mut input = device();
    input.key(KeyCode::KeyW, true);
    assert_eq!(stick(&input.sample()), [0.0, 1.0]);
    input.key(KeyCode::KeyD, true);
    let [x, y] = stick(&input.sample());
    assert!((x.hypot(y) - 1.0).abs() < 1e-6 && x > 0.0 && y > 0.0);
    input.key(KeyCode::KeyS, true);
    assert_eq!(stick(&input.sample()), [1.0, 0.0], "opposites cancel");
}

#[test]
fn cursor_inside_the_window_is_a_valid_pointer() {
    let mut input = device();
    assert_eq!(input.sample().pointer_valid, 0);
    input.cursor_moved([0.0, 300.0], [800, 600]);
    let status = input.sample();
    assert_eq!(status.pointer_valid, 1);
    assert_eq!(status.pointer, [-1.0, 0.0]);
    input.cursor_moved([800.0, 10.0], [800, 600]);
    assert_eq!(input.sample().pointer_valid, 0, "right edge is outside");
    input.cursor_moved([10.0, 10.0], [800, 600]);
    input.cursor_left();
    assert_eq!(input.sample().pointer_valid, 0);
}

#[test]
fn focus_loss_releases_held_inputs() {
    let mut input = device();
    input.key(KeyCode::KeyE, true);
    input.cursor_moved([10.0, 10.0], [800, 600]);
    assert_eq!(input.sample().hold, 0x0800);
    input.focus(false);
    let status = input.sample();
    assert_eq!(
        (status.hold, status.release, status.pointer_valid),
        (0, 0x0800, 0)
    );
    input.key(KeyCode::KeyE, true);
    assert_eq!(input.sample().hold, 0, "unfocused presses are ignored");
}

#[test]
fn samples_feed_the_core_translation() {
    let mut input = device();
    let mut channel = ChannelState::new([0, 1, 2, 3]);
    input.mouse_button(MouseButton::Right, true);
    input.key(KeyCode::KeyA, true);
    input.cursor_moved([400.0, 300.0], [800, 600]);
    channel.update_remote(Some(&input.sample()), RemoteFrameContext::default());
    assert_eq!(channel.held[0], Buttons::Z | Buttons::STICK1_LEFT);
    assert_eq!(channel.pointer.position, [0.5, 0.5]);
    assert!(channel.pointer.valid);
}

#[test]
fn background_cursor_event_does_not_resurface_after_focus_returns() {
    let mut input = device();
    input.focus(false);
    input.cursor_moved([100.0, 100.0], [640, 480]);
    input.focus(true);
    assert_eq!(input.sample().pointer_valid, 0);
    input.cursor_moved([100.0, 100.0], [640, 480]);
    assert_eq!(input.sample().pointer_valid, 1);
}

#[test]
fn captured_mouse_motion_accumulates_and_counts_as_use() {
    let mut input = device();
    input.mouse_moved([10.0, -4.0]);
    input.mouse_moved([5.0, 0.0]);
    assert_eq!(input.motion(), [15.0, -4.0]);
    assert_eq!(input.take_activity(), Activity::None, "sensor jitter");
    input.mouse_moved([40.0, 0.0]);
    assert_eq!(input.take_activity(), Activity::Cursor);
    input.focus(false);
    input.mouse_moved([40.0, 0.0]);
    assert_eq!(input.motion(), [55.0, -4.0]);
}

#[test]
fn a_held_pointer_stays_inside_its_own_view() {
    // The bottom half of a 1000x800 window.
    let held = HeldPointer {
        area: [0, 400, 1000, 400],
        window: [1000, 800],
        speed: 2.0,
    };
    let mut input = device();
    input.hold_pointer(Some(held));
    assert_eq!(input.sample().pointer, [0.0, 0.5], "starts in the middle");
    input.mouse_moved([50.0, 0.0]);
    let moved = input.sample();
    assert!((moved.pointer[0] - 0.2).abs() < 1e-6);
    // The real cursor and a repeated hold change nothing.
    input.cursor_moved([10.0, 10.0], [1000, 800]);
    input.cursor_left();
    input.hold_pointer(Some(held));
    assert_eq!(input.sample().pointer, moved.pointer);
    // Far past the corner it stops at the edge of the view, still valid.
    input.mouse_moved([-9000.0, -9000.0]);
    assert_eq!(input.sample().pointer, [-1.0, 0.0]);
    input.mouse_moved([9000.0, 9000.0]);
    let corner = input.sample();
    assert_eq!(corner.pointer_valid, 1);
    assert!(corner.pointer.iter().all(|at| (0.99..1.0).contains(at)));
    input.hold_pointer(None);
    assert_eq!(input.sample().pointer_valid, 0);
}
