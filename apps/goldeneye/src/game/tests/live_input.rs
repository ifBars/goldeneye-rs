use super::*;
use crate::gameplay_input::{
    bindings::Bindings,
    devices::{ChannelInput, Family, Mapper, PadSnapshot, WiiAttachment},
};
use ge_core::input::{
    DeviceType, PROFILE_DEFAULT_SETTINGS_BYTE, ProfileControlFloats, RemoteExtension, RemoteStatus,
};

const DT: f32 = 1. / 60.;
const ACTOR: Actor = Actor {
    aiming: false,
    look_lock: false,
    invert_y: false,
    turn_ramp: TurnRamp {
        remaining: 4.,
        duration: 4.,
    },
};

fn settings(dual: bool) -> TurnSettings {
    ProfileControlFloats::PROFILE_DEFAULT.unaimed(dual, PROFILE_DEFAULT_SETTINGS_BYTE)
}

fn pad(family: Family, left: [i16; 2], right: [i16; 2]) -> PlayerInput {
    let snapshot = PadSnapshot {
        left,
        right,
        ..Default::default()
    };
    PlayerInput {
        source: Source::Pad(if family.gamecube() { 4 } else { 0 }),
        instance: Some(1),
        device: family.control_device(),
        sample: Mapper::new(family, &Bindings::default().gamepad).sample(&snapshot),
    }
}

fn keyboard(stick: [f32; 2], pointer: [f32; 2]) -> PlayerInput {
    let mut sample = RemoteStatus::from_hold(0, 0, DeviceType::Nunchuk);
    sample.extension = RemoteExtension::Nunchuk { stick };
    sample.pointer = pointer;
    sample.pointer_valid = 1;
    PlayerInput::keyboard_mouse(sample)
}

fn run(live: &mut LiveInput, input: &PlayerInput, frames: usize) -> Frame {
    let settings = settings(dual_analog(input.device));
    let mut last = None;
    for _ in 0..frames {
        last = Some(live.frame(input, ACTOR, settings, 0, DT).unwrap());
    }
    last.unwrap()
}

#[test]
fn dual_analog_pads_move_left_and_look_right() {
    for family in [Family::ClassicLayout, Family::GameCube] {
        // SDL y points down: left stick forward, right stick right and up.
        let mut live = LiveInput::new();
        let forward = run(&mut live, &pad(family, [0, -32_767], [0, 0]), 60);
        assert!(forward.command.movement[1] > 0.95, "{family:?} {forward:?}");
        assert_eq!(forward.command.movement[0], 0.);
        assert_eq!(forward.look, [0.; 2]);

        let mut live = LiveInput::new();
        let look = run(&mut live, &pad(family, [0, 0], [23_000, -23_000]), 60);
        assert_eq!(look.command.movement, [0.; 2]);
        assert!(look.look[0] > 0.4 && look.look[1] > 0.4, "{look:?}");
        assert!(!look.auto_centred && !look.pointer_valid);
        assert_eq!(look.cursor, [0.5; 2]);
    }
}

#[test]
fn stick_look_has_no_turn_ramp_and_smooths_after_the_first_frame() {
    let mut live = LiveInput::new();
    let right = pad(Family::ClassicLayout, [0, 0], [32_767, 0]);
    // The first frame carries the smoothing reset, so the look is immediate.
    assert_eq!(run(&mut live, &right, 1).look, [1., 0.]);
    let rest = pad(Family::ClassicLayout, [0, 0], [0, 0]);
    let first = run(&mut live, &rest, 1).look[0];
    let second = run(&mut live, &rest, 1).look[0];
    assert!(first > second && second > 0., "{first} {second}");
    // 0.5^(10 * dt * 4.5)
    assert!((first - 0.5f32.powf(0.75)).abs() < 1e-5, "{first}");
}

#[test]
fn a_remote_turns_by_its_pointer_through_the_ramp() {
    let mut live = LiveInput::new();
    let edge = keyboard([0., 1.], [1., 0.]);
    let early = run(&mut live, &edge, 30);
    let late = run(&mut live, &edge, 240);
    assert!(early.pointer_valid && early.look[0] > 0.);
    assert!(late.look[0] > early.look[0] * 2., "{early:?} {late:?}");
    assert!(late.command.movement[1] > 0.95);
}

#[test]
fn switching_devices_drops_held_input() {
    let mut live = LiveInput::new();
    let right = pad(Family::ClassicLayout, [0, 0], [32_767, 0]);
    run(&mut live, &right, 30);
    // The stick's look must not turn a keyboard player with a centred mouse.
    let centred = keyboard([0.; 2], [0.; 2]);
    let switched = run(&mut live, &centred, 1);
    assert_eq!(switched.look, [0.; 2]);
    // Returning to the pad at rest starts from its own neutral state.
    let rest = pad(Family::ClassicLayout, [0, 0], [0, 0]);
    assert_eq!(run(&mut live, &rest, 1).look, [0.; 2]);
}

#[test]
fn a_replacement_on_the_same_channel_starts_neutral() {
    let mut live = LiveInput::new();
    let nunchuk = Family::WiiRemote(WiiAttachment::Nunchuk);
    run(&mut live, &pad(nunchuk, [0, -32_767], [0, 0]), 30);
    // A bare Remote carries no stick, so the reader would keep the old axes.
    let mut bare = pad(Family::WiiRemote(WiiAttachment::None), [0, 0], [0, 0]);
    bare.instance = Some(2);
    assert_eq!(run(&mut live, &bare, 1).command.raw_move, [0.; 2]);
}

/// The Classic layout is also what a phone sends.
#[test]
fn a_player_with_sticks_always_has_an_aim_point() {
    for family in [Family::ClassicLayout, Family::GameCube] {
        for right in [[0, 0], [32_767, -32_767]] {
            let input = pad(family, [0, 0], right);
            let frame = run(&mut LiveInput::new(), &input, 60);
            assert_eq!(
                frame.aim_point(dual_analog(input.device)),
                Some(AimPoint::Angles([0.; 2])),
                "{family:?}"
            );
        }
    }
    let mut lost = keyboard([0.; 2], [0.; 2]);
    if let ChannelInput::Remote(remote) = &mut lost.sample {
        remote.pointer_valid = 0;
    }
    let frame = run(&mut LiveInput::new(), &lost, 60);
    assert_eq!(frame.aim_point(false), None);
}
