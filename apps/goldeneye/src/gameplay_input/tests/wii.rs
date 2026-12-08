use super::*;
use ge_core::input::{Buttons, ChannelState, RemoteFrameContext, UpdateOutcome};

const ALLOWED: RemoteFrameContext = RemoteFrameContext {
    classic_allowed: true,
    home_suppressed: false,
    auxiliary: 0,
};

#[test]
fn bare_remote_buttons_become_kpad_core_bits() {
    let mut remote = Remote::new(WiiAttachment::None);
    let pad = PadSnapshot::default().with(&[
        button::EAST,
        button::SOUTH,
        button::WEST,
        button::NORTH,
        button::START,
        button::BACK,
        button::GUIDE,
        button::DPAD_UP,
        button::LEFT_SHOULDER,
    ]);
    let status = remote.sample(&pad);
    assert_eq!(status.device, DeviceType::Core);
    assert_eq!(status.extension, RemoteExtension::None);
    // A 0x800, B 0x400, 1 0x200, 2 0x100, + 0x10, - 0x1000, HOME 0x8000,
    // up 0x8. No Nunchuk, so no C.
    assert_eq!(status.hold, 0x9f18);
    assert_eq!(status.trigger, status.hold);
    assert_eq!(status.pointer_valid, 0, "no pointer is synthesised");
    let again = remote.sample(&PadSnapshot::default().with(&[button::EAST]));
    assert_eq!((again.hold, again.trigger), (0x0800, 0));
    assert_eq!(again.release, 0x9718);
}

#[test]
fn nunchuk_carries_c_z_and_an_upward_stick() {
    let mut remote = Remote::new(WiiAttachment::Nunchuk);
    let pad = PadSnapshot {
        left: [16384, -32768],
        triggers: [AXIS_MAX, 0],
        ..Default::default()
    }
    .with(&[button::LEFT_SHOULDER]);
    let status = remote.sample(&pad);
    assert_eq!(status.device, DeviceType::Nunchuk);
    assert_eq!(status.hold, 0x6000);
    let RemoteExtension::Nunchuk { stick } = status.extension else {
        panic!("expected a nunchuk payload");
    };
    assert!((stick[0] - 0.5).abs() < 1e-4 && stick[1] == 1.0);

    let mut channel = ChannelState::new([0, 1, 2, 3]);
    channel.update_remote(Some(&status), ALLOWED);
    assert_eq!(
        channel.held[0],
        Buttons::C | Buttons::Z | Buttons::STICK1_UP
    );
    assert_eq!(channel.axes[1], -1.0, "stored as -y");
}

#[test]
fn classic_attachment_uses_classic_bits_and_digital_triggers() {
    let mut remote = Remote::new(WiiAttachment::Classic);
    let pad = PadSnapshot {
        triggers: [AXIS_MAX, AXIS_MAX],
        right: [32767, 0],
        ..Default::default()
    }
    .with(&[
        button::EAST,
        button::SOUTH,
        button::GUIDE,
        button::DPAD_DOWN,
    ]);
    let status = remote.sample(&pad);
    assert_eq!(status.device, DeviceType::Classic);
    assert_eq!(status.hold, 0, "core word is not exposed with a Classic");
    let RemoteExtension::Classic(classic) = status.extension else {
        panic!("expected a classic payload");
    };
    // a 0x10, b 0x40, HOME 0x800, down 0x4000, ZL 0x80, ZR 0x4.
    assert_eq!(classic.hold, 0x48d4);
    assert_eq!(classic.right_stick, [1.0, 0.0]);

    let mut channel = ChannelState::new([0, 1, 2, 3]);
    let outcome = channel.update_remote(Some(&status), ALLOWED);
    assert_eq!(
        outcome,
        UpdateOutcome::Updated {
            home_requested: false,
            classic_home_triggered: true
        }
    );
    assert_eq!(
        channel.held[0],
        Buttons::A
            | Buttons::B
            | Buttons::DPAD_DOWN
            | Buttons::ZL
            | Buttons::ZR
            | Buttons::STICK2_RIGHT
    );
}

#[test]
fn gamecube_adapter_positions_become_pad_bits() {
    let pad = PadSnapshot::default().with(&[
        button::SOUTH,
        button::WEST,
        button::EAST,
        button::NORTH,
        button::RIGHT_SHOULDER,
        button::START,
        button::MISC3,
        button::MISC4,
        button::DPAD_LEFT,
    ]);
    // A 0x100, B 0x200, X 0x400, Y 0x800, Z 0x10, START 0x1000, L 0x40,
    // R 0x20, left 0x1.
    assert_eq!(gamecube(&pad).buttons, 0x1f71);
}

#[test]
fn gamecube_sticks_and_triggers_use_sdl_calibration_spans() {
    let pad = PadSnapshot {
        left: [AXIS_MAX, -32768],
        right: [-16384, 0],
        triggers: [AXIS_MAX, 0],
        ..Default::default()
    };
    let status = gamecube(&pad);
    assert_eq!(status.stick, [88, 88], "full travel, y up");
    assert_eq!(status.substick, [-44, 0]);
    assert_eq!(status.triggers, [176, 0]);

    let mut channel = ChannelState::new([0, 1, 2, 3]);
    channel.update_gamecube(Some(&status));
    // Analog L past the original clamp sets L; sticks past ±32 set directions.
    assert_eq!(
        channel.held[0],
        Buttons::L | Buttons::STICK1_RIGHT | Buttons::STICK1_UP | Buttons::STICK2_LEFT
    );
    assert_eq!(channel.triggers, [1.0, 0.0]);
    assert!((channel.axes[0] - 88.0 / 56.0).abs() < 1e-6, "raw / 56");
}
