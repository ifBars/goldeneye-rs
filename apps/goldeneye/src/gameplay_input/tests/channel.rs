use super::*;
use crate::gameplay_input::{
    bindings::Bindings,
    devices::{PadSnapshot, button},
    gamepad::Gamepad,
    keyboard::KeyboardMouse,
};
use ge_core::input::{Buttons, DEFAULT_AXIS_REMAP};
use winit::{event::MouseButton, keyboard::KeyCode};

#[test]
fn disconnect_releases_translated_pad_and_clears_axes_once() {
    let mut channel = HostChannel::new([3, 2, 1, 0]);
    let mut pad = Gamepad::new(Bindings::default().gamepad);
    let context = RemoteFrameContext {
        classic_allowed: true,
        auxiliary: 0x80,
        ..Default::default()
    };
    let held = PadSnapshot {
        left: [0, -32767],
        ..Default::default()
    }
    .with(&[button::SOUTH]);
    channel.frame(true, Some(&pad.sample(&held)), context);
    let previous = *channel.state();
    assert_ne!(previous.held[0], Buttons::NONE);
    assert_ne!(previous.axes, [0.0; 4]);
    assert_eq!(
        channel.frame(false, None, context),
        HostUpdate::ReleasedDisconnected
    );
    assert_eq!(channel.state().released, previous.held);
    assert_eq!(channel.state().held, [Buttons::NONE; 2]);
    assert_eq!(channel.state().axes, [0.0; 4]);
    assert_eq!(channel.state().axis_remap, [3, 2, 1, 0]);
    channel.frame(false, None, context);
    assert_eq!(channel.state().released, [Buttons::NONE; 2]);
    let mut pad = Gamepad::new(Bindings::default().gamepad);
    channel.frame(true, Some(&pad.sample(&held)), context);
    assert_ne!(channel.state().pressed[0], Buttons::NONE);
}

#[test]
fn temporary_missing_sample_preserves_native_skip_semantics() {
    let mut channel = HostChannel::new(DEFAULT_AXIS_REMAP);
    let mut keyboard = KeyboardMouse::new(Bindings::default().keyboard);
    keyboard.key(KeyCode::KeyW, true);
    channel.frame(
        true,
        Some(&keyboard.sample()),
        RemoteFrameContext::default(),
    );
    let previous = *channel.state();
    assert_eq!(
        channel.frame(true, None, RemoteFrameContext::default()),
        HostUpdate::Translated(UpdateOutcome::SkippedNoSample)
    );
    assert_eq!(*channel.state(), previous);
}

#[test]
fn focus_loss_releases_keys_and_invalidates_pointer() {
    let mut channel = HostChannel::new(DEFAULT_AXIS_REMAP);
    let mut keyboard = KeyboardMouse::new(Bindings::default().keyboard);
    keyboard.mouse_button(MouseButton::Left, true);
    keyboard.cursor_moved([100.0, 100.0], [640, 480]);
    channel.frame(
        true,
        Some(&keyboard.sample()),
        RemoteFrameContext::default(),
    );
    assert!(channel.state().pointer.valid);
    keyboard.focus(false);
    channel.focus(false);
    assert_eq!(
        channel.frame(
            true,
            Some(&keyboard.sample()),
            RemoteFrameContext::default()
        ),
        HostUpdate::ReleasedUnfocused
    );
    assert_ne!(channel.state().released[0], Buttons::NONE);
    assert!(!channel.state().pointer.valid);
    keyboard.focus(true);
    channel.focus(true);
    channel.frame(
        true,
        Some(&keyboard.sample()),
        RemoteFrameContext::default(),
    );
    assert_eq!(channel.state().held, [Buttons::NONE; 2]);
    assert_eq!(channel.state().released, [Buttons::NONE; 2]);
}
