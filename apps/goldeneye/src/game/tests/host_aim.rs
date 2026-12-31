use super::*;
use crate::gameplay_input::aim::AimStyle;

const DT: f32 = 1. / 60.;

fn aim(style: AimStyle) -> AimInput {
    AimInput {
        style,
        ..Default::default()
    }
}

#[test]
fn the_original_style_never_turns_here() {
    let mut host = HostAim::default();
    let drive = Drive::Mouse([1.; 2]);
    assert_eq!(host.turn(aim(AimStyle::Original), drive, 0., DT), None);
    assert_eq!(host.offset, [0.; 2]);
}

#[test]
fn skipped_requests_do_not_lose_mouse_motion() {
    let mut host = HostAim::default();
    // The first total is a baseline, not motion.
    assert_eq!(host.take_motion([5., 5.]), [0.; 2]);
    assert_eq!(host.take_motion([5.5, 4.75]), [0.5, -0.25]);
    assert_eq!(host.take_motion([5.5, 4.75]), [0.; 2]);
}

#[test]
fn a_centred_mouse_turns_the_view_by_its_motion() {
    let mut host = HostAim::default();
    // Right and up: positive yaw, negative stored pitch.
    let drive = Drive::Mouse([0.1, 0.05]);
    let (yaw, pitch) = host.turn(aim(AimStyle::Centred), drive, 0., DT).unwrap();
    assert!((yaw * DT - 0.1).abs() < 1e-6);
    assert!((pitch + 0.05).abs() < 1e-6);
    assert_eq!(host.offset, [0.; 2]);
}

#[test]
fn a_free_mouse_moves_the_aim_point_first() {
    let mut host = HostAim::default();
    let style = aim(AimStyle::Free);
    let small = host.turn(style, Drive::Mouse([0.1, 0.]), 0., DT);
    assert_eq!(small, Some((0., 0.)));
    assert_eq!(host.offset, [0.1, 0.]);
    let (yaw, _) = host.turn(style, Drive::Mouse([0.1, 0.]), 0., DT).unwrap();
    assert!((yaw * DT + host.offset[0] - 0.2).abs() < 1e-6);
}

#[test]
fn a_centred_stick_keeps_the_original_turn_rate() {
    let mut host = HostAim::default();
    let drive = Drive::Stick {
        look: [0.5, 0.],
        rates: [0.3, 0.15],
    };
    let (yaw, pitch) = host.turn(aim(AimStyle::Centred), drive, 0.25, DT).unwrap();
    assert!((yaw - 0.5 * LOOK_GAIN * 0.3).abs() < 1e-5);
    assert_eq!(pitch, 0.25);
}

#[test]
fn pitch_stops_at_the_original_limit() {
    let mut host = HostAim::default();
    let drive = Drive::Mouse([0., 3.]);
    let (_, pitch) = host.turn(aim(AimStyle::Centred), drive, 0., DT).unwrap();
    assert!((pitch + FRAC_PI_4).abs() < 1e-6);
}
