use super::*;

fn pose(z: f32) -> Option<PlayerPose> {
    Some(PlayerPose {
        position: [0., 0., z],
        yaw: 0.,
    })
}

#[test]
fn the_target_walks_ahead_and_stops() {
    assert_eq!(
        Duel::sticks(DuelProbe::Pointer, [pose(0.), pose(0.)]),
        [[0., 0.], [0., 1.]]
    );
    assert_eq!(
        Duel::sticks(DuelProbe::Pointer, [pose(0.), pose(3.)]),
        [[0.; 2]; 2]
    );
    assert_eq!(
        Duel::sticks(DuelProbe::Pointer, [pose(0.), None]),
        [[0.; 2]; 2]
    );
}

#[test]
fn only_the_first_player_pulls_the_trigger_and_lets_go_between_pulls() {
    let mut duel = Duel::default();
    let mut pulls = 0;
    let mut before = false;
    for _ in 0..3 * TRIGGER_PERIOD {
        let [first, second] = duel.trigger();
        assert!(second.is_none());
        let pulled = first.is_some_and(|(_, buttons)| buttons.contains(Buttons::B));
        pulls += u32::from(pulled && !before);
        before = pulled;
    }
    assert!((3..=4).contains(&pulls));
}

#[test]
fn the_gamepad_duel_keeps_its_target_in_aim_assist_range() {
    let walks = |z| Duel::sticks(DuelProbe::Pad { assist: true }, [pose(0.), pose(z)])[1][1];
    assert_eq!([walks(5.), walks(8.5)], [1., 0.]);
}

/// Whichever way the stick moves the player, it stays near the target.
#[test]
fn the_gamepad_keeps_crossing_its_target() {
    for (yaw, direction) in [(0_f32, 1.), (0., -1.), (2., 1.)] {
        let mut duel = Duel::default();
        let target = PlayerPose {
            position: [8. * yaw.sin(), 0., 8. * yaw.cos()],
            yaw,
        };
        let mut offset = 0_f32;
        let mut crossings = 0;
        for _ in 0..600 {
            let first = PlayerPose {
                position: [offset * yaw.cos(), 0., -offset * yaw.sin()],
                yaw,
            };
            let local = duel.pad(false, [Some(first), Some(target)]);
            assert!(!local.aim.stick.assist);
            let ChannelInput::Remote(sample) = local.input.sample else {
                panic!("a Classic record");
            };
            let RemoteExtension::Classic(classic) = sample.extension else {
                panic!("a Classic record");
            };
            assert_eq!(classic.right_stick, [0.; 2]);
            assert_ne!(classic.hold & ClassicButton::Zl.kpad_bit(), 0);
            let before = offset;
            offset += classic.left_stick[0] * direction * 2.6 / 60.;
            crossings += u32::from(before.signum() != offset.signum());
            assert!(offset.abs() < 1.5, "{offset}");
        }
        assert!(crossings > 8, "{crossings}");
    }
}
