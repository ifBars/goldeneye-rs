use super::*;

const ITEM: TargetItem = TargetItem {
    position: [2.0, 1.0, -3.0, 0.0],
    rotation: [0.0, 0.0, 0.0, 0.0],
};

#[test]
fn init_clears_amplitude_roll_mode_and_transition() {
    let init = initialize_handler(Some(&ITEM), HandlerInitGlobals::initial());
    let handler = init.handler;
    assert_eq!(handler.mode, 0);
    assert_eq!(handler.shake_amplitude, 0.0);
    assert_eq!((handler.roll, handler.extra_roll), (0.0, 0.0));
    assert!(!handler.fixed_up);
    assert!(!handler.transition.active);
    assert!(!init.transition_values_written);
    assert_eq!(init.orbit.floor, -f32::MAX);
    assert_eq!(init.orbit.radius, 1.5);
}

#[test]
fn target_seed_raises_item_position_by_height() {
    let height = HandlerInitGlobals::initial().height;
    assert_eq!(
        seed_target(Some(&ITEM), height),
        [2.0, height + 1.0, -3.0, 0.0]
    );
    assert_eq!(seed_target(None, height), [0.0; 4]);
    let init = initialize_handler(Some(&ITEM), HandlerInitGlobals::initial());
    assert_eq!(init.handler.target, [2.0, height + 1.0, -3.0]);
    assert_eq!(init.follow_point, [2.0, 1.0 + height, -3.0, 0.0]);
}

#[test]
fn eye_seed_orbits_behind_the_item_yaw() {
    let init = initialize_handler(Some(&ITEM), HandlerInitGlobals::initial());
    // Yaw pi + 0: the orbit offset points along -Z.
    assert!((init.orbit.yaw - std::f32::consts::PI).abs() < 1e-6);
    let eye = init.item_position;
    let reach = 1.5 - 0.05f32;
    let pitch = 1.5f32;
    assert!((eye[0] - 2.0).abs() < 1e-5);
    assert!((eye[2] - (-3.0 - pitch.sin() * reach)).abs() < 1e-5);
    assert!((eye[1] - (1.0 + 1.6 + reach * pitch.cos())).abs() < 1e-5);
    assert_eq!(eye[3], 0.0);
    assert_eq!(init.handler.eye, [eye[0], eye[1], eye[2]]);
}

#[test]
fn eye_seed_without_item_orbits_the_origin_and_honors_floor() {
    let mut orbit = initialize_handler(None, HandlerInitGlobals::initial()).orbit;
    assert_eq!(orbit.yaw, 0.0);
    let eye = seed_eye_mode0(None, &orbit);
    assert!(eye[2] > 0.0, "yaw zero leans toward +Z");
    orbit.floor = 10.0;
    assert_eq!(seed_eye_mode0(None, &orbit)[1], 10.0);
    orbit.floor = f32::NAN;
    assert_ne!(seed_eye_mode0(None, &orbit)[1], 10.0);
}

#[test]
fn mode_setter_keeps_zero_for_seven_and_reports_hooks() {
    let mut handler = initialize_handler(None, HandlerInitGlobals::initial()).handler;
    assert_eq!(
        set_mode(&mut handler, 7, true),
        ModeChange::KeptZeroForSeven
    );
    assert_eq!(handler.mode, 0);
    assert_eq!(
        set_mode(&mut handler, 0, true),
        ModeChange::Applied {
            leave_mode_22_hook: false,
            enter_mode_10_hook: false,
            physics: PhysicsFlags::Clear302,
        }
    );
    assert_eq!(
        set_mode(&mut handler, 10, true),
        ModeChange::Applied {
            leave_mode_22_hook: false,
            enter_mode_10_hook: true,
            physics: PhysicsFlags::Set302,
        }
    );
    handler.mode = 0x16;
    assert_eq!(
        set_mode(&mut handler, 7, false),
        ModeChange::Applied {
            leave_mode_22_hook: true,
            enter_mode_10_hook: false,
            physics: PhysicsFlags::Absent,
        }
    );
    assert_eq!(handler.mode, 7);
}
