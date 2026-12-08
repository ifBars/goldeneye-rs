use super::{body, item};
use crate::mission::player::physics::Owner;
use crate::movement::body::{
    CONTACT_GROUND, CONTACT_TOUCH, FLAG_IGNORE_GROUND, FLAG_NO_HORIZONTAL_CLAMP, FLAG_SKIP_GRAVITY,
    FrameTiming, ITEM_KEEP_9C, PathBody,
};
use anyhow::bail;

const DT: FrameTiming = FrameTiming {
    frame_seconds: 0.5,
    scale: 1.0,
};

fn no_extent() -> anyhow::Result<f32> {
    bail!("extent must not be queried on the player path")
}

#[test]
fn reads_constructor_owner_and_player_initialization() {
    let mut owner = Owner::from_constructor();
    let fresh = PathBody::from_physics_owner(&owner).unwrap();
    assert_eq!(fresh.gravity.to_bits(), 0x411c_cccd);
    assert_eq!(fresh.flags, 0);
    owner.bind_item(7).unwrap();
    owner
        .apply_player_initialization(Some(0x4003_1234), || Ok(()))
        .unwrap();
    let body = PathBody::from_physics_owner(&owner).unwrap();
    assert_eq!(body.gravity, 30.);
    assert_ne!(body.flags & FLAG_NO_HORIZONTAL_CLAMP, 0);
    assert_eq!(body.tracks_contact_depth, 1);
}

#[test]
fn deferred_handler_scalar_does_not_block_movement_view() {
    let mut owner = Owner::from_constructor();
    owner.bind_item(7).unwrap();
    // A deferred handler kind leaves +0x168 unknown; the movement view does
    // not read it, so construction still succeeds.
    owner.apply_player_initialization(None, || Ok(())).unwrap();
    assert!(PathBody::from_physics_owner(&owner).is_ok());
}

#[test]
fn airborne_gravity_accumulates_then_moves_item() {
    let mut b = body();
    b.flags = FLAG_NO_HORIZONTAL_CLAMP;
    b.pending_displacement = [1., 0., 0., 0.];
    let mut i = item();
    let out = b.step(&mut i, DT, no_extent).unwrap();
    // v = 0 - 30*0.5 = -15; dy = -15*0.5 = -7.5
    assert_eq!(b.vertical_speed, -15.);
    assert_eq!(i.position, [2., -5.5, 3., 0.]);
    assert_eq!(b.applied_displacement, [1., -7.5, 0., 0.]);
    assert_eq!(b.snapshot_position, [1., 2., 3., 0.]);
    assert_eq!(b.snapshot_displacement, [1., 0., 0., 0.]);
    assert_eq!(b.displacement, [0.; 4]);
    assert_eq!(b.pending_displacement, [0.; 4]);
    assert_eq!(b.moved, 1);
    assert!(!out.clamp_evaluated);
    // probe y = -5.5 + (0.1 - (-15*0.5))
    assert_eq!(out.zone_probe[1], -5.5 + (0.1f32 + 7.5));
}

#[test]
fn grounded_sticks_downward_without_gravity() {
    let mut b = body();
    b.flags = FLAG_NO_HORIZONTAL_CLAMP;
    b.contact = CONTACT_GROUND;
    b.vertical_speed = -15.;
    let mut i = item();
    b.step(&mut i, DT, no_extent).unwrap();
    assert_eq!(b.vertical_speed, -6.);
    assert_eq!(i.position[1], -1.);
    assert_eq!(b.previous_contact, CONTACT_GROUND);

    let mut rising = body();
    rising.flags = FLAG_NO_HORIZONTAL_CLAMP;
    rising.contact = CONTACT_GROUND;
    rising.vertical_speed = 4.;
    rising.step(&mut item(), DT, no_extent).unwrap();
    assert_eq!(rising.vertical_speed, 4.);
}

#[test]
fn leaving_ground_resets_downward_speed_before_gravity() {
    let mut b = body();
    b.flags = FLAG_NO_HORIZONTAL_CLAMP;
    b.previous_contact = CONTACT_GROUND;
    b.vertical_speed = -6.;
    b.step(&mut item(), DT, no_extent).unwrap();
    assert_eq!(b.vertical_speed, -15.);

    let mut ignored = body();
    ignored.flags = FLAG_NO_HORIZONTAL_CLAMP | FLAG_IGNORE_GROUND;
    ignored.contact = CONTACT_GROUND;
    ignored.previous_contact = CONTACT_GROUND;
    ignored.vertical_speed = -6.;
    ignored.step(&mut item(), DT, no_extent).unwrap();
    assert_eq!(ignored.vertical_speed, -21.);
}

#[test]
fn skip_gravity_still_applies_existing_vertical_speed() {
    let mut b = body();
    b.flags = FLAG_NO_HORIZONTAL_CLAMP | FLAG_SKIP_GRAVITY;
    b.vertical_speed = 2.;
    let mut i = item();
    b.step(&mut i, DT, no_extent).unwrap();
    assert_eq!(b.vertical_speed, 2.);
    assert_eq!(i.position[1], 3.);
}

#[test]
fn commits_corrections_and_rotates_latched_fields() {
    let mut b = body();
    b.flags = FLAG_NO_HORIZONTAL_CLAMP | FLAG_SKIP_GRAVITY;
    b.correction = [0., 0., -1., 0.5];
    b.rotation_delta = [0., 0.25, 0., 0.];
    b.rotation_correction = [0., 0.25, 0., 0.];
    b.field_9c = [9.; 4];
    b.field_13c = [3.; 4];
    b.countdown = 2;
    let mut i = item();
    i.flags = ITEM_KEEP_9C;
    b.step(&mut i, DT, no_extent).unwrap();
    assert_eq!(i.position, [1., 2., 2., 0.5]);
    assert_eq!(i.rotation, [0., 0.5, 0., 0.]);
    assert_eq!(b.applied_displacement, [0., 0., -1., 0.]);
    assert_eq!(b.field_9c, [9.; 4]);
    assert_eq!(b.field_12c, [3.; 4]);
    assert_eq!(b.field_13c, [0.; 4]);
    assert_eq!(b.countdown, 1);
    assert_eq!(b.snapshot_rotation_delta, [0., 0.25, 0., 0.]);

    let mut cleared = body();
    cleared.flags = FLAG_NO_HORIZONTAL_CLAMP | FLAG_SKIP_GRAVITY;
    cleared.field_9c = [9.; 4];
    cleared.countdown = -3;
    cleared.step(&mut item(), DT, no_extent).unwrap();
    assert_eq!(cleared.field_9c, [0.; 4]);
    assert_eq!(cleared.countdown, -3);
}

#[test]
fn stationary_step_reports_not_moved() {
    let mut b = body();
    b.flags = FLAG_NO_HORIZONTAL_CLAMP | FLAG_SKIP_GRAVITY;
    b.correction = [0.0009, 0., 0., 0.];
    b.step(&mut item(), DT, no_extent).unwrap();
    assert_eq!(b.moved, 0);
}

#[test]
fn horizontal_clamp_only_without_player_flag() {
    let mut b = body();
    b.flags = FLAG_SKIP_GRAVITY;
    b.pending_displacement = [3., 0., 4., 0.];
    let mut i = item();
    let out = b.step(&mut i, DT, || Ok(5.)).unwrap();
    assert!(out.clamp_evaluated);
    // limit 4: (3,0,4) scaled to length 4 within the host rsqrt tolerance.
    let d = b.applied_displacement;
    let length = (d[0] * d[0] + d[2] * d[2]).sqrt();
    assert!((length - 4.).abs() < 1e-5, "{d:?}");

    let mut rising = body();
    rising.flags = FLAG_SKIP_GRAVITY;
    rising.vertical_speed = 2.;
    rising.pending_displacement = [3., 0., 4., 0.];
    rising.step(&mut item(), DT, || Ok(5.)).unwrap();
    let d = rising.applied_displacement;
    assert_eq!(d[1], 1., "rising Y is held aside");
    assert!(((d[0] * d[0] + d[2] * d[2]).sqrt() - 4.).abs() < 1e-5);

    let mut zero = body();
    zero.flags = FLAG_SKIP_GRAVITY;
    zero.pending_displacement = [3., 0., 4., 0.];
    zero.step(&mut item(), DT, || Ok(0.)).unwrap();
    assert_eq!(zero.applied_displacement, [3., 0., 4., 0.]);
}

#[test]
fn extent_failure_writes_nothing() {
    let mut b = body();
    b.pending_displacement = [1., 0., 0., 0.];
    let before = b.clone();
    let mut i = item();
    assert!(b.step(&mut i, DT, || bail!("unresolved shape")).is_err());
    assert_eq!(b, before);
    assert_eq!(i, item());
}

#[test]
fn contact_pass_latches_and_pushes_out() {
    let mut b = body();
    b.contact = CONTACT_GROUND | CONTACT_TOUCH;
    b.begin_contact_pass();
    assert_eq!(b.contact, 0);
    b.ground_latch = 1;
    b.push_out = [0., 0.5, 0., 7.];
    let mut i = item();
    b.finish_contact_pass(&mut i, &[]);
    assert_eq!(i.position, [1., 2.5, 3., 0.]);
    assert_eq!(b.push_out[3], 0.);
    assert_eq!(b.contact, CONTACT_GROUND);
    assert_eq!(b.ground_latch, 0);
    assert_eq!(b.rest_frames, 0);
}

#[test]
fn resting_touch_promotes_to_ground_after_more_than_100_frames() {
    let mut b = body();
    b.rest_reference_y = 2.;
    let mut i = item();
    for frame in 0..=100 {
        b.contact = 0;
        b.touch_latch = 1;
        b.finish_contact_pass(&mut i, &[]);
        assert_eq!(b.contact, CONTACT_TOUCH, "frame {frame}");
    }
    assert_eq!(b.rest_frames, 101);
    b.contact = 0;
    b.touch_latch = 1;
    b.finish_contact_pass(&mut i, &[]);
    assert_eq!(b.contact, CONTACT_TOUCH | CONTACT_GROUND);
    assert_eq!(b.rest_frames, 101);

    let mut sliding = body();
    sliding.rest_frames = 50;
    sliding.rest_reference_y = 1.;
    sliding.touch_latch = 1;
    let mut j = item();
    sliding.finish_contact_pass(&mut j, &[]);
    assert_eq!(sliding.rest_frames, 0);
    assert_eq!(sliding.rest_reference_y, 2.);
}

#[test]
fn contact_depth_uses_largest_included_record_minus_push_out() {
    let mut b = body();
    b.tracks_contact_depth = 1;
    b.push_out = [0., 0.25, 0., 0.];
    b.finish_contact_pass(&mut item(), &[(0.5, false), (9., true), (1., false)]);
    assert!((b.contact_depth - 0.75).abs() < 1e-6);
    b.push_out = [0., 3., 0., 0.];
    b.finish_contact_pass(&mut item(), &[(1., false)]);
    assert_eq!(b.contact_depth, 0.);
}
