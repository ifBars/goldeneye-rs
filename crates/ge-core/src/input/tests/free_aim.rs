use super::super::{AimStep, FreeAim, free_aim};

const DT: f32 = 1. / 60.;
const ROOM: [f32; 2] = [10.; 2];

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-5
}

#[test]
fn a_zero_zone_turns_the_view_by_the_input() {
    let step = free_aim([0.; 2], [0.2, -0.1], FreeAim::CENTRED, ROOM, DT);
    assert_eq!(
        step,
        AimStep {
            offset: [0.; 2],
            view: [0.2, -0.1]
        }
    );
}

#[test]
fn inside_the_mouse_zone_only_the_aim_point_moves() {
    let step = free_aim([0.; 2], [0.05, 0.02], FreeAim::MOUSE, ROOM, DT);
    assert_eq!(step.offset, [0.05, 0.02]);
    assert_eq!(step.view, [0.; 2]);
    // Holding the mouse still holds the view still.
    let held = free_aim(step.offset, [0.; 2], FreeAim::MOUSE, ROOM, DT);
    assert_eq!(held.offset, step.offset);
    assert_eq!(held.view, [0.; 2]);
}

#[test]
fn the_aim_direction_always_moves_by_exactly_the_input() {
    for tuning in [FreeAim::CENTRED, FreeAim::MOUSE, FreeAim::STICK] {
        let (mut offset, mut view, mut input) = ([0.; 2], [0.; 2], [0.; 2]);
        for frame in 0..600 {
            let phase = frame as f32 * 0.07;
            let delta = [0.03 * phase.sin(), 0.02 * (phase * 1.7).cos()];
            let step = free_aim(offset, delta, tuning, ROOM, DT);
            offset = step.offset;
            for axis in 0..2 {
                view[axis] += step.view[axis];
                input[axis] += delta[axis];
                assert!(offset[axis].abs() <= tuning.zone[axis] + 1e-6);
                assert!((view[axis] + offset[axis] - input[axis]).abs() < 1e-4);
            }
        }
    }
}

#[test]
fn the_view_catches_up_after_a_stick_is_released() {
    let mut offset = FreeAim::STICK.zone;
    offset[1] = 0.;
    let start = offset[0];
    let mut view = 0.;
    for _ in 0..60 {
        let step = free_aim(offset, [0.; 2], FreeAim::STICK, ROOM, DT);
        offset = step.offset;
        view += step.view[0];
    }
    assert!(offset[0] < start * 0.01);
    assert!(close(view + offset[0], start));
}

#[test]
fn at_the_pitch_limit_the_aim_point_stops_at_the_zone_edge() {
    let zone = FreeAim::MOUSE.zone[1];
    let step = free_aim([0.; 2], [0., 1.], FreeAim::MOUSE, [1., 0.], DT);
    assert_eq!(step.view[1], 0.);
    assert!(close(step.offset[1], zone));
    // Coming back leaves the edge at once: the excess was dropped.
    let back = free_aim(step.offset, [0., -0.01], FreeAim::MOUSE, [1., 0.], DT);
    assert!(close(back.offset[1], zone - 0.01));
    assert_eq!(back.view[1], 0.);
}

#[test]
fn recentring_does_not_depend_on_the_frame_rate() {
    let run = |frames: usize| {
        (0..frames).fold([0.03, 0.], |offset, _| {
            let dt = 0.5 / frames as f32;
            free_aim(offset, [0.; 2], FreeAim::STICK, ROOM, dt).offset
        })
    };
    assert!(close(run(15)[0], run(120)[0]));
}
