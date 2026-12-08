use super::*;
use crate::gameplay_input::bindings::Bindings;
use ge_core::input::{Buttons, ChannelState, RemoteFrameContext};

fn classic(status: &RemoteStatus) -> ClassicStatus {
    match status.extension {
        RemoteExtension::Classic(classic) => classic,
        other => panic!("expected classic, got {other:?}"),
    }
}

#[test]
fn disconnected_pad_has_no_sample_and_resets_edges() {
    let mut pad = Gamepad::new(Bindings::default().gamepad);
    let held = XInputGamepad {
        buttons: 0x1000,
        ..Default::default()
    };
    assert_eq!(classic(&pad.sample(Some(held)).unwrap()).trigger, 0x0040);
    assert!(pad.sample(None).is_none());
    assert_eq!(
        classic(&pad.sample(Some(held)).unwrap()).trigger,
        0x0040,
        "reconnect reports a fresh press"
    );
}

#[test]
fn triggers_use_the_configured_threshold() {
    let mut pad = Gamepad::new(Bindings::default().gamepad);
    let mut state = XInputGamepad {
        left_trigger: 29,
        right_trigger: 30,
        ..Default::default()
    };
    assert_eq!(classic(&pad.sample(Some(state)).unwrap()).hold, 0x0004);
    state.left_trigger = 255;
    assert_eq!(classic(&pad.sample(Some(state)).unwrap()).hold, 0x0084);
}

#[test]
fn thumbsticks_have_radial_dead_zones_and_unit_travel() {
    assert_eq!(stick(7000, 0, 7849), [0.0, 0.0]);
    assert_eq!(stick(32767, 0, 7849), [1.0, 0.0]);
    let [x, y] = stick(-32768, -32768, 7849);
    assert!((x.hypot(y) - 1.0).abs() < 1e-6 && x < 0.0 && y < 0.0);
    let [_, half] = stick(0, 20308, 7849);
    assert!((half - 0.5).abs() < 1e-3, "{half}");
}

#[test]
fn classic_samples_reach_the_translation_when_allowed() {
    let mut pad = Gamepad::new(Bindings::default().gamepad);
    let mut channel = ChannelState::new([0, 1, 2, 3]);
    let state = XInputGamepad {
        buttons: 0x0200,
        right_trigger: 255,
        thumb_ry: 32767,
        ..Default::default()
    };
    let context = RemoteFrameContext {
        classic_allowed: true,
        ..Default::default()
    };
    channel.update_remote(pad.sample(Some(state)).as_ref(), context);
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
    let state = XInputGamepad {
        buttons: 0x1000,
        thumb_lx: 32767,
        thumb_ry: 32767,
        ..Default::default()
    };
    let held = classic(&pad.sample(Some(state)).unwrap()).hold;
    assert_ne!(held, 0);
    pad.focus(false);
    let neutral = classic(&pad.sample(Some(state)).unwrap());
    assert_eq!(
        (neutral.hold, neutral.trigger, neutral.release),
        (0, 0, held)
    );
    assert_eq!(
        (neutral.left_stick, neutral.right_stick),
        ([0.0; 2], [0.0; 2])
    );
    assert_eq!(classic(&pad.sample(Some(state)).unwrap()).release, 0);
    pad.focus(true);
    assert_eq!(classic(&pad.sample(Some(state)).unwrap()).trigger, held);
}
