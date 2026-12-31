use super::*;

const DT: f32 = 1. / 60.;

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
    // Right and up: positive yaw, negative stored pitch.
    let (yaw, pitch) = turn([0.1, 0.05], 0., DT).unwrap();
    assert!((yaw * DT - 0.1).abs() < 1e-6);
    assert!((pitch + 0.05).abs() < 1e-6);
    assert_eq!(turn([0.1, 0.05], 0., 0.), None);
}

#[test]
fn pitch_stops_at_the_original_limit() {
    let (_, pitch) = turn([0., 3.], 0., DT).unwrap();
    assert!((pitch + FRAC_PI_4).abs() < 1e-6);
}
