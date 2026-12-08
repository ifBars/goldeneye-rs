use super::{body, identity, item, quarter_turn};
use crate::movement::body::FLAG_NO_HORIZONTAL_CLAMP;
use crate::movement::commit::{
    PlayerMotion, RootMotionSample, StageOutcome, commit, locomotion_stage, root_motion_channel,
};
use crate::movement::math::{PI, TWO_PI, wrap_angle};
use anyhow::{Result, bail};

fn motion() -> PlayerMotion {
    PlayerMotion {
        dt: 0.5,
        local_velocity: [0.; 4],
        angular_velocity: [0.; 4],
        world_displacement: [0.; 4],
        angular_displacement: [0.; 4],
        root_motion_enabled: true,
        facing_override: None,
        mode_hash: 0,
        local_velocity_copy: [9.; 4],
        accumulated_displacement: [1., 1., 1., 1.],
    }
}

fn fixed(matrix: [f32; 16]) -> impl Fn([f32; 4]) -> Result<[f32; 16]> {
    move |_| Ok(matrix)
}

#[test]
fn channel_selection_matches_mode_ranges() {
    for hash in [
        0x0900_040e,
        0x0900_0411,
        0x0900_0295,
        0x0900_0296,
        0x0900_028e,
        0x0900_028f,
    ] {
        assert_eq!(root_motion_channel(hash), 4, "{hash:#x}");
    }
    for hash in [
        0x0900_040d,
        0x0900_0412,
        0x0900_0297,
        0x0900_0290,
        0x0900_0294,
        0,
        0x0900_071e,
    ] {
        assert_eq!(root_motion_channel(hash), 3, "{hash:#x}");
    }
}

#[test]
fn identity_frame_commit_writes_displacement_and_restores_local_velocity() {
    let mut m = motion();
    m.local_velocity = [2., 0., 4., 0.];
    m.world_displacement = [0.5, -1., 0.25, 8.];
    let mut i = item();
    let mut b = body();
    let out = commit(&mut m, &mut i, Some(&mut b), &fixed(identity()))
        .unwrap()
        .unwrap();
    assert_eq!(b.displacement, [1.5, -1., 2.25, 0.]);
    assert_eq!(m.local_velocity, [3., -2., 4.5, 0.]);
    assert_eq!(m.world_displacement, [0.; 4]);
    assert_eq!(m.angular_displacement, [0.; 4]);
    assert!((out.horizontal_distance - (1.5f32 * 1.5 + 2.25 * 2.25).sqrt()).abs() < 1e-5);
    assert_eq!(
        i.position,
        item().position,
        "position waits for the physics step"
    );
}

#[test]
fn rotated_frame_maps_local_forward_to_world() {
    let mut m = motion();
    m.local_velocity = [2., 0., 0., 0.];
    let mut i = item();
    let mut b = body();
    commit(&mut m, &mut i, Some(&mut b), &fixed(quarter_turn())).unwrap();
    assert_eq!(b.displacement, [0., 0., 1., 0.]);
    // The rigid inverse of the same frame returns the local direction.
    assert_eq!(m.local_velocity, [2., 0., 0., 0.]);
}

#[test]
fn facing_override_selects_the_first_frame_only() {
    let mut m = motion();
    m.facing_override = Some([0., 1., 0., 0.]);
    m.local_velocity = [2., 0., 0., 0.];
    let seen = std::cell::RefCell::new(Vec::new());
    let frame = |euler: [f32; 4]| {
        seen.borrow_mut().push(euler);
        Ok(identity())
    };
    commit(&mut m, &mut item(), Some(&mut body()), &frame).unwrap();
    assert_eq!(*seen.borrow(), vec![[0., 1., 0., 0.], [0.; 4]]);
}

#[test]
fn rotation_commits_wrapped_and_angular_velocity_restored() {
    let mut m = motion();
    m.angular_velocity = [0., 4., 0., 2.];
    m.angular_displacement = [0., 1.5, 0., 0.];
    let mut i = item();
    i.rotation = [0., 2., 0., 0.];
    commit(&mut m, &mut i, Some(&mut body()), &fixed(identity())).unwrap();
    // 2 + 4*0.5 + 1.5 = 5.5 wraps by f32 2*pi; W is not wrapped.
    assert_eq!(i.rotation[1], 5.5 - TWO_PI);
    assert_eq!(i.rotation[3], 1.);
    assert_eq!(m.angular_velocity, [0., 7., 0., 2.]);
}

#[test]
fn angle_wrap_follows_sign_rules() {
    assert_eq!(wrap_angle(1.), 1.);
    assert_eq!(wrap_angle(-3.), -3.);
    assert_eq!(wrap_angle(-5.5), TWO_PI - 5.5);
    assert_eq!(wrap_angle(PI), PI - TWO_PI);
    let large = wrap_angle(20.);
    assert!(large.abs() < PI, "{large}");
    assert!(wrap_angle(f32::NAN).is_nan());
}

#[test]
fn zero_dt_produces_zero_velocities() {
    let mut m = motion();
    m.dt = 0.;
    m.local_velocity = [5., 0., 0., 0.];
    m.world_displacement = [1., 0., 0., 0.];
    let mut b = body();
    commit(&mut m, &mut item(), Some(&mut b), &fixed(identity())).unwrap();
    assert_eq!(b.displacement, [1., 0., 0., 0.]);
    assert_eq!(m.local_velocity, [0.; 4]);
}

#[test]
fn missing_physics_writes_nothing() {
    let mut m = motion();
    m.local_velocity = [1.; 4];
    let before = m.clone();
    let mut i = item();
    let fail = |_: [f32; 4]| -> Result<[f32; 16]> { bail!("must not be called") };
    assert_eq!(commit(&mut m, &mut i, None, &fail).unwrap(), None);
    assert_eq!(m, before);
}

#[test]
fn unresolved_frame_failure_is_transactional() {
    let mut m = motion();
    m.local_velocity = [1., 0., 0., 0.];
    let before = m.clone();
    let mut b = body();
    let mut i = item();
    let calls = std::cell::Cell::new(0);
    let second_fails = |_: [f32; 4]| {
        calls.set(calls.get() + 1);
        if calls.get() == 2 {
            bail!("order-four builder unresolved")
        }
        Ok(identity())
    };
    assert!(commit(&mut m, &mut i, Some(&mut b), &second_fails).is_err());
    assert_eq!(m, before);
    assert_eq!(b, body());
    assert_eq!(i, item());
}

#[test]
fn stage_converts_root_motion_then_commits_and_accumulates() {
    let mut m = motion();
    let mut i = item();
    let mut b = body();
    b.flags = FLAG_NO_HORIZONTAL_CLAMP;
    let sample = RootMotionSample {
        translation: [0.5, 0., 1., 0.],
        euler: [0., 0.25, 0., 0.],
    };
    let out = locomotion_stage(
        &mut m,
        &mut i,
        Some(&mut b),
        false,
        Some(sample),
        &fixed(identity()),
    )
    .unwrap();
    assert!(matches!(
        out,
        StageOutcome::Ran {
            root_motion_applied: true,
            commit: Some(_)
        }
    ));
    // Root delta / dt, then * dt again in the commit.
    assert_eq!(b.displacement, [0.5, 0., 1., 0.]);
    assert_eq!(m.local_velocity, [1., 0., 2., 0.]);
    assert_eq!(m.local_velocity_copy, m.local_velocity);
    assert_eq!(m.accumulated_displacement, [1.5, 1., 2., 1.]);
    assert_eq!(i.rotation[1], 0.25);
}

#[test]
fn stage_gate_and_absent_component() {
    let mut m = motion();
    let before = m.clone();
    let out = locomotion_stage(
        &mut m,
        &mut item(),
        Some(&mut body()),
        true,
        None,
        &fixed(identity()),
    )
    .unwrap();
    assert_eq!(out, StageOutcome::Gated);
    assert_eq!(m, before);

    m.local_velocity = [2., 0., 0., 0.];
    let mut b = body();
    let out = locomotion_stage(
        &mut m,
        &mut item(),
        Some(&mut b),
        false,
        None,
        &fixed(identity()),
    )
    .unwrap();
    assert!(matches!(
        out,
        StageOutcome::Ran {
            root_motion_applied: false,
            ..
        }
    ));
    assert_eq!(b.displacement, [1., 0., 0., 0.]);

    let mut disabled = motion();
    disabled.root_motion_enabled = false;
    disabled.local_velocity = [2., 0., 0., 0.];
    let sample = RootMotionSample {
        translation: [9.; 4],
        euler: [0.; 4],
    };
    let mut b = body();
    locomotion_stage(
        &mut disabled,
        &mut item(),
        Some(&mut b),
        false,
        Some(sample),
        &fixed(identity()),
    )
    .unwrap();
    assert_eq!(b.displacement, [1., 0., 0., 0.]);
}

#[test]
fn sampler_delta_commits_through_order_four_facing() {
    use crate::animation::root_motion::RootSample;
    use crate::animation::rotation::euler_order4_matrix;
    let mut m = motion();
    let mut i = item();
    i.rotation = [0., std::f32::consts::FRAC_PI_2, 0., 0.];
    let mut b = body();
    b.flags = FLAG_NO_HORIZONTAL_CLAMP;
    let root = RootSample {
        translation: [0., 0., 1., 0.],
        rotation: [0., 0., 0., 1.],
    };
    let sample = RootMotionSample::from_root(&root);
    assert_eq!(sample.translation, [0., 0., 1., 0.]);
    assert!(sample.euler.iter().all(|v| v.abs() < 1e-7));
    locomotion_stage(
        &mut m,
        &mut i,
        Some(&mut b),
        false,
        Some(sample),
        &euler_order4_matrix,
    )
    .unwrap();
    // Local forward +Z under a quarter yaw (Ry·Rx·Rz) commits as world +X.
    assert!(
        (b.displacement[0] - 1.).abs() < 1e-6,
        "{:?}",
        b.displacement
    );
    assert!(b.displacement[2].abs() < 1e-6);
    assert!(
        (m.local_velocity[2] - 2.).abs() < 1e-5,
        "{:?}",
        m.local_velocity
    );
}
