use super::*;

const IDENTITY: [f32; 16] = [
    1.0, 0.0, 0.0, 0.0, //
    0.0, 1.0, 0.0, 0.0, //
    0.0, 0.0, 1.0, 0.0, //
    0.0, 0.0, 0.0, 1.0,
];

fn translated(t: [f32; 3]) -> [u32; 16] {
    let mut m = IDENTITY;
    m[12..15].copy_from_slice(&t);
    m.map(f32::to_bits)
}

fn still_bob() -> ViewBob {
    ViewBob {
        enabled: false,
        ..ViewBob::initial_globals()
    }
}

fn identity_euler(_: [f32; 4]) -> anyhow::Result<[f32; 16]> {
    Ok(IDENTITY)
}

/// Rotation of +90 degrees about +Y in row-vector memory order: row 0 is the
/// image of +X, row 2 the image of +Z.
fn quarter_yaw(_: [f32; 4]) -> anyhow::Result<[f32; 16]> {
    Ok([
        0.0, 0.0, -1.0, 0.0, //
        0.0, 1.0, 0.0, 0.0, //
        1.0, 0.0, 0.0, 0.0, //
        0.0, 0.0, 0.0, 1.0,
    ])
}

const OWNER: OwnerItemPose = OwnerItemPose {
    position: [1.0, 2.0, 3.0, 0.0],
    rotation: [0.0, 0.5, 0.0, 0.0],
};

fn inputs<'a>(
    euler: &'a dyn Fn([f32; 4]) -> anyhow::Result<[f32; 16]>,
    bone: CameraBone,
) -> EyeInputs<'a> {
    EyeInputs {
        owner: Some(OWNER),
        first_person: true,
        bone,
        owner_world_bits: Some(translated([1.0, 2.0, 3.0])),
        euler_order4: euler,
        bob: still_bob(),
    }
}

fn eye_bone() -> CameraBone {
    CameraBone::Resolved {
        full_bits: translated([0.0, 1.5, 0.25]),
    }
}

fn written(production: EyeProduction) -> EyeWrites {
    match production {
        EyeProduction::Written(writes) => writes,
        other => panic!("expected writes, got {other:?}"),
    }
}

#[test]
fn eye_is_bone_translation_through_owner_world() {
    let writes = written(produce_eye(&inputs(&identity_euler, eye_bone())).unwrap());
    assert_eq!(writes.view.eye, [1.0, 3.5, 3.25]);
    // Basis row 2 is +Z, so the target sits one unit behind along -Z.
    assert_eq!(writes.view.target, [1.0, 3.5, 2.25]);
    assert_eq!(writes.view.up, [0.0, 1.0, 0.0]);
    assert_eq!(writes.view, writes.unbobbed);
}

#[test]
fn orientation_comes_from_item_euler_not_owner_world() {
    let mut rotated_world = inputs(&identity_euler, eye_bone());
    // A rotated owner world moves the eye but not the basis.
    let mut world = IDENTITY;
    world[0] = 0.0;
    world[2] = -1.0;
    world[8] = 1.0;
    world[10] = 0.0;
    world[12..15].copy_from_slice(&[1.0, 2.0, 3.0]);
    rotated_world.owner_world_bits = Some(world.map(f32::to_bits));
    let writes = written(produce_eye(&rotated_world).unwrap());
    assert_eq!(writes.view.eye, [1.25, 3.5, 3.0]);
    assert_eq!(writes.view.target, [1.25, 3.5, 2.0]);

    let yawed = written(produce_eye(&inputs(&quarter_yaw, eye_bone())).unwrap());
    assert_eq!(yawed.view.eye, [1.0, 3.5, 3.25]);
    assert_eq!(yawed.view.target, [0.0, 3.5, 3.25]);
    assert_eq!(
        row3(&yawed.basis_bits, 0),
        [0.0, 0.0, -1.0],
        "bob right axis follows the item yaw"
    );
}

#[test]
fn basis_fourth_row_uses_item_xy_with_euler_zw() {
    let mut full = IDENTITY;
    full[3] = 1.0; // nonaffine row-0 fourth lane exposes the product row 3
    let mut euler = IDENTITY;
    euler[12..16].copy_from_slice(&[9.0, 9.0, 0.5, 2.0]);
    let provider = move |_: [f32; 4]| -> anyhow::Result<[f32; 16]> { Ok(euler) };
    let writes = written(
        produce_eye(&inputs(
            &provider,
            CameraBone::Resolved {
                full_bits: full.map(f32::to_bits),
            },
        ))
        .unwrap(),
    );
    let row0: Vec<f32> = writes.basis_bits[..4]
        .iter()
        .map(|&b| f32::from_bits(b))
        .collect();
    assert_eq!(row0, [1.0 + 1.0, 0.0 + 2.0, 0.5, 2.0]);
}

#[test]
fn view_bob_uses_basis_rows_after_the_caches() {
    let mut bobbing = inputs(&quarter_yaw, eye_bone());
    bobbing.bob = ViewBob {
        dip_active: true,
        dip_phase: 1.0,
        ..still_bob()
    };
    let writes = written(produce_eye(&bobbing).unwrap());
    let dip = bobbing.bob.dip_scale * crate::camera::fast_sin(std::f32::consts::FRAC_PI_2);
    assert_eq!(writes.view.eye[1], writes.unbobbed.eye[1] + dip);
    assert_eq!(writes.view.target[1], writes.unbobbed.target[1] + dip);
    assert_eq!(writes.view.up, writes.unbobbed.up);
}

#[test]
fn source_returns_and_pending_inputs_stay_distinct() {
    let mut no_owner = inputs(&identity_euler, eye_bone());
    no_owner.owner = None;
    assert_eq!(
        produce_eye(&no_owner),
        Ok(EyeProduction::Returned(SourceReturn::NoOwnerItem))
    );
    for (bone, expected) in [
        (
            CameraBone::ComponentAbsent,
            SourceReturn::NoFirstPersonComponent,
        ),
        (CameraBone::SkeletonAbsent, SourceReturn::NoSkeleton),
        (CameraBone::TagUnresolved, SourceReturn::CameraTagUnresolved),
    ] {
        assert_eq!(
            produce_eye(&inputs(&identity_euler, bone)),
            Ok(EyeProduction::Returned(expected))
        );
    }
    assert_eq!(
        produce_eye(&inputs(&identity_euler, CameraBone::Pending("pose"))),
        Err(EyeUnresolved::Pending("pose"))
    );
    let mut no_world = inputs(&identity_euler, eye_bone());
    no_world.owner_world_bits = None;
    assert_eq!(
        produce_eye(&no_world),
        Err(EyeUnresolved::Pending("owner_world_matrix_803012d0"))
    );
    let failing = |_: [f32; 4]| -> anyhow::Result<[f32; 16]> { anyhow::bail!("no order4") };
    assert!(matches!(
        produce_eye(&inputs(&failing, eye_bone())),
        Err(EyeUnresolved::Provider(_))
    ));
    let mut third = inputs(&identity_euler, eye_bone());
    third.first_person = false;
    assert_eq!(produce_eye(&third), Err(EyeUnresolved::ThirdPersonBranch));
}

#[test]
fn lazy_cache_marks_computed_even_after_a_source_return() {
    let stale = PlayerViewCache {
        eye: [5.0; 3],
        target: [6.0; 3],
        up: [0.0, 1.0, 0.0],
    };
    let mut slot = ViewCacheSlot {
        computed: false,
        cache: stale,
    };
    let read = read_view_cache(&mut slot, || {
        Ok(EyeProduction::Returned(SourceReturn::NoSkeleton))
    })
    .unwrap();
    assert!(slot.computed);
    assert_eq!(read.cache, stale);

    let again = read_view_cache(&mut slot, || panic!("producer must not rerun")).unwrap();
    assert_eq!(again.produced, None);

    let mut fresh = ViewCacheSlot {
        computed: false,
        cache: stale,
    };
    let pending = read_view_cache(&mut fresh, || Err(EyeUnresolved::Pending("pose")));
    assert_eq!(pending, Err(EyeUnresolved::Pending("pose")));
    assert!(!fresh.computed);

    let produced = read_view_cache(&mut fresh, || {
        produce_eye(&inputs(&identity_euler, eye_bone()))
    })
    .unwrap();
    assert!(fresh.computed);
    assert_eq!(produced.cache.eye, [1.0, 3.5, 3.25]);
}
