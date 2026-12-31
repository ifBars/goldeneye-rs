use super::*;
use crate::gameplay_input::devices::{AXIS_MAX, PadSnapshot, button};

fn key(code: KeyCode) -> Pressed {
    Pressed::Key(Input::from_key(code).unwrap())
}

fn bound(bindings: &Bindings, control: Control) -> [String; 2] {
    [Device::KeyboardMouse, Device::Gamepad].map(|device| control.bound(bindings, device))
}

#[test]
fn defaults_read_as_the_players_would_name_them() {
    let bindings = Bindings::default();
    assert_eq!(
        bound(&bindings, Control::Fire),
        ["Left Click", "Right Trigger"]
    );
    assert_eq!(
        bound(&bindings, Control::Aim),
        ["Right Click", "Left Trigger"]
    );
    assert_eq!(
        bound(&bindings, Control::Crouch),
        ["Space / Left Ctrl", "B"]
    );
    assert_eq!(bound(&bindings, Control::SwitchWeapon), ["1", "Y"]);
    assert_eq!(bound(&bindings, Control::Forward)[0], "W");
    for device in [Device::KeyboardMouse, Device::Gamepad] {
        for control in device.controls() {
            assert_ne!(control.bound(&bindings, device), "None", "{control:?}");
        }
    }
}

#[test]
fn a_new_key_replaces_the_old_ones() {
    let mut bindings = Bindings::default();
    Control::Crouch.bind(&mut bindings, key(KeyCode::ControlLeft));
    assert_eq!(bound(&bindings, Control::Crouch)[0], "Left Ctrl");
    Control::Forward.bind(&mut bindings, key(KeyCode::KeyI));
    assert_eq!(bound(&bindings, Control::Forward)[0], "I");
    // Untouched controls keep theirs.
    assert_eq!(bound(&bindings, Control::Fire)[0], "Left Click");
    assert_eq!(bindings.gamepad, Bindings::default().gamepad);
}

#[test]
fn taking_another_controls_key_swaps_them() {
    let mut bindings = Bindings::default();
    // Between two buttons, and between a button and a direction.
    Control::Fire.bind(
        &mut bindings,
        Pressed::Key(Input::Mouse(MouseButton::Right)),
    );
    assert_eq!(bound(&bindings, Control::Fire)[0], "Right Click");
    assert_eq!(bound(&bindings, Control::Aim)[0], "Left Click");
    Control::Use.bind(&mut bindings, key(KeyCode::KeyW));
    assert_eq!(bound(&bindings, Control::Use)[0], "W");
    assert_eq!(bound(&bindings, Control::Forward)[0], "E");
    Control::Crouch.bind(&mut bindings, Pressed::Pad(PadButton::RightTrigger));
    assert_eq!(bound(&bindings, Control::Crouch)[1], "Right Trigger");
    assert_eq!(bound(&bindings, Control::Fire)[1], "B");
}

#[test]
fn a_key_from_an_unlisted_button_moves_without_a_swap() {
    let mut bindings = Bindings::default();
    // H is the Home button, which has no row.
    Control::Reload.bind(&mut bindings, key(KeyCode::KeyH));
    assert_eq!(bound(&bindings, Control::Reload)[0], "H");
    let home = |(_, button): &(Input, RemoteButton)| *button == RemoteButton::Home;
    assert!(!bindings.keyboard.buttons.iter().any(home));
    // Binding what is already bound changes nothing visible.
    Control::Reload.bind(&mut bindings, key(KeyCode::KeyH));
    assert_eq!(bound(&bindings, Control::Reload)[0], "H");
}

fn pads(pad: PadSnapshot, family: Family, instance: u32) -> ChannelFrame {
    let mut frame = ChannelFrame::default();
    frame.snapshots[2] = Some(pad);
    frame.families[2] = Some(family);
    frame.instances[2] = Some(instance);
    frame
}

#[test]
fn capture_waits_for_a_fresh_press_on_a_pad_with_bindings() {
    let mut capture = PadCapture::default();
    let held = PadSnapshot::default().with(&[button::SOUTH]);
    let classic = Family::ClassicLayout;
    assert_eq!(capture.frame(&pads(held, classic, 1)), None, "just arrived");
    assert_eq!(capture.frame(&pads(held, classic, 1)), None, "still held");
    let mut trigger = held;
    trigger.triggers[1] = AXIS_MAX;
    assert_eq!(
        capture.frame(&pads(trigger, classic, 1)),
        Some(PadButton::RightTrigger)
    );
    let start = PadSnapshot::default().with(&[button::START, button::GUIDE]);
    assert_eq!(capture.frame(&pads(start, classic, 1)), None);
    assert_eq!(
        capture.frame(&pads(held, classic, 1)),
        Some(PadButton::A),
        "pressed again"
    );
    let neutral = PadSnapshot::default();
    capture.frame(&pads(neutral, Family::GameCube, 3));
    assert_eq!(capture.frame(&pads(held, Family::GameCube, 3)), None);
}
