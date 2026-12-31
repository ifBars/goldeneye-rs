use super::*;
use crate::gameplay_input::{bindings::Bindings, devices::Mapper, keyboard::KeyboardMouse};
use ge_core::input::DeviceType;
use winit::keyboard::KeyCode;

const PUMP: Duration = Duration::from_millis(8);

/// Pads as the SDL backend reports them: channel, family and raw state.
fn pump(pads: &[(u8, Family, PadSnapshot)]) -> ChannelFrame {
    let bindings = Bindings::default().gamepad;
    let mut frame = ChannelFrame::default();
    for &(channel, family, snapshot) in pads {
        let index = channel as usize;
        frame.samples[index] = Some(Mapper::new(family, &bindings).sample(&snapshot));
        frame.families[index] = Some(family);
        frame.instances[index] = Some(u32::from(channel));
        frame.snapshots[index] = Some(snapshot);
    }
    frame
}

fn idle() -> PadSnapshot {
    PadSnapshot::default()
}

fn stick(x: i16, y: i16) -> PadSnapshot {
    PadSnapshot {
        left: [x, y],
        ..PadSnapshot::default()
    }
}

fn mouse_at(position: [f32; 2]) -> RemoteStatus {
    let mut sample = RemoteStatus::from_hold(0, 0, DeviceType::Nunchuk);
    sample.pointer = position;
    sample.pointer_valid = 1;
    sample
}

#[test]
fn the_last_device_used_drives_the_player() {
    let mut active = ActiveDevice::default();
    let xbox = Family::ClassicLayout;
    active.update(&pump(&[(0, xbox, idle())]), Activity::None);
    assert_eq!(
        active.source(),
        Source::KeyboardMouse,
        "connecting is not use"
    );

    let pressed = pump(&[(0, xbox, idle().with(&[button::NORTH]))]);
    active.update(&pressed, Activity::None);
    assert_eq!(active.source(), Source::Pad(0));
    let input = active.player_input(&pressed, mouse_at([0.5; 2]));
    assert_eq!(input.device, ControlDevice::Classic);
    assert_eq!(Some(input.sample), pressed.samples[0]);

    active.update(&pump(&[(0, xbox, idle())]), Activity::Cursor);
    assert_eq!(active.source(), Source::KeyboardMouse);

    // A second pad, on the GameCube bank, takes over the same way.
    let cube = pump(&[(0, xbox, idle()), (4, Family::GameCube, stick(0, -32_767))]);
    active.update(&cube, Activity::None);
    assert_eq!(active.source(), Source::Pad(4));
    assert_eq!(
        active.player_input(&cube, mouse_at([0.; 2])).device,
        ControlDevice::GameCube
    );
}

#[test]
fn stick_drift_and_held_input_do_not_steal_the_player() {
    let mut active = ActiveDevice::default();
    let drift = pump(&[(0, Family::ClassicLayout, stick(12_000, 0))]);
    active.update(&drift, Activity::None);
    assert_eq!(active.source(), Source::KeyboardMouse);

    // Taking the keyboard keeps it, even while the stick is still held over.
    let bindings = Bindings::default().gamepad;
    let mut mapper = Mapper::new(Family::ClassicLayout, &bindings);
    let held = stick(32_767, 0);
    let mut frame = ChannelFrame::default();
    frame.families[0] = Some(Family::ClassicLayout);
    frame.samples[0] = Some(mapper.sample(&held));
    active.update(&frame, Activity::None);
    assert_eq!(active.source(), Source::Pad(0));
    for _ in 0..3 {
        frame.samples[0] = Some(mapper.sample(&held));
        active.update(&frame, Activity::Press);
        assert_eq!(active.source(), Source::KeyboardMouse);
    }
}

#[test]
fn unplugging_the_active_pad_returns_to_the_keyboard() {
    let mut active = ActiveDevice::default();
    let pressed = pump(&[(2, Family::ClassicLayout, idle().with(&[button::SOUTH]))]);
    active.update(&pressed, Activity::None);
    assert_eq!(active.source(), Source::Pad(2));
    let none = ChannelFrame::default();
    // Even before the next update, a missing pad is not a neutral pad.
    assert_eq!(
        active.player_input(&none, mouse_at([0.25; 2])),
        PlayerInput::keyboard_mouse(mouse_at([0.25; 2]))
    );
    active.update(&none, Activity::None);
    assert_eq!(active.source(), Source::KeyboardMouse);
    active.update(&pressed, Activity::None);
    assert_eq!(
        active.source(),
        Source::Pad(2),
        "a reconnect presses afresh"
    );
}

#[test]
fn a_wii_remote_aims_with_the_mouse() {
    let mut active = ActiveDevice::default();
    let family = Family::WiiRemote(WiiAttachment::Nunchuk);
    let frame = pump(&[(0, family, idle().with(&[button::EAST]))]);
    active.update(&frame, Activity::None);
    // No fresh press here, so only the cursor could change the device.
    let idle = pump(&[(0, family, idle())]);
    active.update(&idle, Activity::Cursor);
    assert_eq!(active.source(), Source::Pad(0));
    let input = active.player_input(&frame, mouse_at([0.5, -0.25]));
    let ChannelInput::Remote(remote) = input.sample else {
        panic!("a Remote is a Remote record");
    };
    assert_eq!((remote.pointer, remote.pointer_valid), ([0.5, -0.25], 1));
    assert_eq!(remote.hold, 0x0800, "its own buttons stay");
}

#[test]
fn keyboard_activity_ignores_repeats_and_small_cursor_moves() {
    let mut keyboard = KeyboardMouse::new(Bindings::default().keyboard);
    keyboard.key(KeyCode::KeyW, true);
    assert_eq!(keyboard.take_activity(), Activity::Press);
    keyboard.key(KeyCode::KeyW, true);
    keyboard.key(KeyCode::KeyW, false);
    assert_eq!(keyboard.take_activity(), Activity::None);

    keyboard.cursor_moved([100., 100.], [1000, 1000]);
    keyboard.cursor_moved([130., 100.], [1000, 1000]);
    assert_eq!(keyboard.take_activity(), Activity::None);
    // Slow travel still adds up.
    keyboard.cursor_moved([155., 100.], [1000, 1000]);
    assert_eq!(keyboard.take_activity(), Activity::Cursor);
}

#[test]
fn face_buttons_follow_each_family() {
    let press =
        |family, sdl| MenuPad::default().frame(&pump(&[(0, family, idle().with(&[sdl]))]), PUMP);
    let confirm = Some(MenuPress::Menu(MenuInput::Confirm));
    let back = Some(MenuPress::Menu(MenuInput::Back));
    let remote = Family::WiiRemote(WiiAttachment::None);
    assert_eq!(press(Family::ClassicLayout, button::SOUTH), confirm);
    assert_eq!(press(Family::ClassicLayout, button::EAST), back);
    assert_eq!(press(Family::GameCube, button::SOUTH), confirm);
    assert_eq!(press(Family::GameCube, button::WEST), back);
    assert_eq!(press(remote, button::EAST), confirm);
    assert_eq!(press(remote, button::SOUTH), back);
    assert_eq!(press(remote, button::START), Some(MenuPress::Start));
    assert_eq!(press(Family::ClassicLayout, button::LEFT_SHOULDER), None);
}

#[test]
fn directions_press_once_then_repeat() {
    let mut menu = MenuPad::default();
    let down = pump(&[(0, Family::ClassicLayout, stick(0, 32_767))]);
    let expected = Some(MenuPress::Menu(MenuInput::Down));
    assert_eq!(menu.frame(&down, PUMP), expected);
    assert_eq!(menu.frame(&down, Duration::from_millis(390)), None);
    assert_eq!(menu.frame(&down, Duration::from_millis(20)), expected);
    assert_eq!(menu.frame(&down, Duration::from_millis(100)), None);
    assert_eq!(menu.frame(&down, Duration::from_millis(30)), expected);

    // Hysteresis: a slightly relaxed stick is still the same press.
    let relaxed = pump(&[(0, Family::ClassicLayout, stick(0, 15_000))]);
    assert_eq!(menu.frame(&relaxed, PUMP), None);
    let released = pump(&[(0, Family::ClassicLayout, idle())]);
    assert_eq!(menu.frame(&released, PUMP), None);
    assert_eq!(
        menu.frame(&relaxed, PUMP),
        None,
        "below the press threshold"
    );
    assert_eq!(menu.frame(&down, PUMP), expected);

    // Confirm never repeats.
    let mut menu = MenuPad::default();
    let held = pump(&[(0, Family::ClassicLayout, idle().with(&[button::SOUTH]))]);
    assert!(menu.frame(&held, PUMP).is_some());
    assert_eq!(menu.frame(&held, Duration::from_secs(2)), None);
}

#[test]
fn a_replacement_pad_holding_a_button_presses_afresh() {
    let mut active = ActiveDevice::default();
    let mut held = pump(&[(4, Family::GameCube, idle().with(&[button::SOUTH]))]);
    active.update(&held, Activity::None);
    active.update(&held, Activity::Press);
    assert_eq!(active.source(), Source::KeyboardMouse);
    held.instances[4] = Some(99);
    active.update(&held, Activity::None);
    assert_eq!(active.source(), Source::Pad(4));
}

#[test]
fn one_pad_holding_confirm_does_not_mask_another() {
    let mut menu = MenuPad::default();
    let xbox = Family::ClassicLayout;
    let south = idle().with(&[button::SOUTH]);
    let confirm = Some(MenuPress::Menu(MenuInput::Confirm));
    assert_eq!(
        menu.frame(&pump(&[(0, xbox, south), (1, xbox, idle())]), PUMP),
        confirm
    );
    assert_eq!(
        menu.frame(&pump(&[(0, xbox, south), (1, xbox, south)]), PUMP),
        confirm
    );
}

#[test]
fn the_scoreboard_buttons_follow_each_device() {
    let mut keyboard = KeyboardMouse::new(Bindings::default().keyboard);
    assert!(!PlayerInput::keyboard_mouse(keyboard.sample()).scoreboard());
    keyboard.key(KeyCode::Tab, true);
    assert!(PlayerInput::keyboard_mouse(keyboard.sample()).scoreboard());

    let pad = |hold| {
        let mut sample = RemoteStatus::from_hold(0, 0, DeviceType::Classic);
        sample.extension = RemoteExtension::Classic(ge_core::input::ClassicStatus {
            hold,
            ..Default::default()
        });
        PlayerInput::keyboard_mouse(sample).scoreboard()
    };
    assert!(pad(ClassicButton::Minus.kpad_bit()));
    assert!(!pad(ClassicButton::Plus.kpad_bit()));

    let rest = PlayerInput::keyboard_mouse(keyboard.sample());
    let gamecube = |buttons| {
        PlayerInput {
            sample: ChannelInput::GameCube(ge_core::input::GameCubeStatus {
                buttons,
                ..Default::default()
            }),
            ..rest
        }
        .scoreboard()
    };
    let [z, a] = [0x0010, 0x0100];
    assert!([gamecube(z), gamecube(a), gamecube(z | a)] == [false, false, true]);
}
