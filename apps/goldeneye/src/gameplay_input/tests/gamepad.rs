use super::*;
use crate::gameplay_input::bindings::Bindings;
use crate::gameplay_input::devices::button;
use ge_core::input::{Buttons, ChannelState, RemoteFrameContext};

fn classic(status: &RemoteStatus) -> ClassicStatus {
    match status.extension {
        RemoteExtension::Classic(classic) => classic,
        other => panic!("expected classic, got {other:?}"),
    }
}

#[test]
fn a_fresh_device_reports_a_new_press() {
    let held = PadSnapshot::default().with(&[button::SOUTH]);
    let mut pad = Gamepad::new(Bindings::default().gamepad);
    assert_eq!(classic(&pad.sample(&held)).trigger, 0x0040);
    assert_eq!(classic(&pad.sample(&held)).trigger, 0, "still held");
    let mut reconnected = Gamepad::new(Bindings::default().gamepad);
    assert_eq!(
        classic(&reconnected.sample(&held)).trigger,
        0x0040,
        "reconnect starts with nothing held"
    );
}

#[test]
fn positional_faces_follow_the_classic_layout() {
    let mut pad = Gamepad::new(Bindings::default().gamepad);
    let all = PadSnapshot::default().with(&[
        button::SOUTH,
        button::EAST,
        button::WEST,
        button::NORTH,
        button::START,
        button::BACK,
    ]);
    // b 0x40, a 0x10, y 0x20, x 0x08, + 0x400, - 0x1000.
    assert_eq!(classic(&pad.sample(&all)).hold, 0x1478);
}

#[test]
fn triggers_use_the_configured_threshold() {
    let mut pad = Gamepad::new(Bindings::default().gamepad);
    // 30/255 of SDL's 0..32767 trigger travel is 3855.
    let mut state = PadSnapshot {
        triggers: [3790, 3856],
        ..Default::default()
    };
    assert_eq!(classic(&pad.sample(&state)).hold, 0x0004);
    state.triggers[0] = AXIS_MAX;
    assert_eq!(classic(&pad.sample(&state)).hold, 0x0084);
    assert_eq!(trigger_byte(AXIS_MAX), 255);
    assert_eq!(trigger_byte(0), 0);
}

#[test]
fn thumbsticks_have_radial_dead_zones_unit_travel_and_y_up() {
    assert_eq!(stick([7000, 0], 7849), [0.0, 0.0]);
    assert_eq!(stick([32767, 0], 7849), [1.0, 0.0]);
    let [x, y] = stick([-32768, -32768], 7849);
    assert!((x.hypot(y) - 1.0).abs() < 1e-6 && x < 0.0 && y > 0.0);
    let [_, half] = stick([0, -20308], 7849);
    assert!((half - 0.5).abs() < 1e-3, "{half}");
}

#[test]
fn classic_samples_reach_the_translation_when_allowed() {
    let mut pad = Gamepad::new(Bindings::default().gamepad);
    let mut channel = ChannelState::new([0, 1, 2, 3]);
    let state = PadSnapshot {
        right: [0, -32768],
        triggers: [0, AXIS_MAX],
        ..Default::default()
    }
    .with(&[button::RIGHT_SHOULDER]);
    let context = RemoteFrameContext {
        classic_allowed: true,
        ..Default::default()
    };
    channel.update_remote(Some(&pad.sample(&state)), context);
    assert_eq!(
        channel.held[0],
        Buttons::R | Buttons::ZR | Buttons::STICK2_UP
    );
    assert_eq!(channel.axes[3], -1.0);
}

#[test]
fn unfocused_pad_releases_once_and_ignores_all_polled_controls() {
    let mut bindings = Bindings::default().gamepad;
    bindings.trigger_threshold = 0;
    let mut pad = Gamepad::new(bindings);
    let state = PadSnapshot {
        left: [32767, 0],
        right: [0, -32767],
        ..Default::default()
    }
    .with(&[button::SOUTH]);
    let held = classic(&pad.sample(&state)).hold;
    assert_ne!(held, 0);
    pad.focus(false);
    let neutral = classic(&pad.sample(&state));
    assert_eq!(
        (neutral.hold, neutral.trigger, neutral.release),
        (0, 0, held)
    );
    assert_eq!(
        (neutral.left_stick, neutral.right_stick),
        ([0.0; 2], [0.0; 2])
    );
    assert_eq!(classic(&pad.sample(&state)).release, 0);
    pad.focus(true);
    assert_eq!(classic(&pad.sample(&state)).trigger, held);
}
