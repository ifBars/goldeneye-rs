use super::*;

fn batch(entity_flags: u32, flags: u16, transparency: u16) -> Batch {
    Batch {
        model: ge_assets::transform::IDENTITY,
        follows_camera: false,
        placement_index: None,
        entity_address: 0,
        entity_flags,
        sort_priority: 0,
        index_format_raw: 0x203,
        binding_index: 0,
        raw_binding_index: 0,
        flags,
        transparency,
        declared_triangles: 0,
        unknown_words: [0; 5],
        first_index: 0,
        index_count: 0,
    }
}

#[test]
fn hidden_meshes_and_batches_are_not_drawn() {
    assert_eq!(surface(&batch(0x100, 0xe90, 0)), None);
    assert_eq!(surface(&batch(0x500, 0x80, 0)), None);
    assert!(surface(&batch(0x100, 0x80, 0)).is_some());
}

#[test]
fn opaque_surfaces_cut_out_low_alpha_and_write_depth() {
    let plain = Surface {
        blend: Blend::Alpha,
        fog: FogTarget::Map,
        alpha_above: 185,
        cull_back: true,
        depth_test: true,
        depth_write: true,
    };
    assert_eq!(surface(&batch(0x100, 0x80, 0)), Some(plain));
    let soft = Surface {
        alpha_above: 1,
        ..plain
    };
    assert_eq!(surface(&batch(0x100, 0x88, 0)), Some(soft));
    let two_sided = Surface {
        cull_back: false,
        ..plain
    };
    assert_eq!(surface(&batch(0x100, 0x40, 0)), Some(two_sided));
    assert!(!surface(&batch(0x900, 0x80, 0)).unwrap().depth_write);
    assert!(!surface(&batch(0x1100, 0x80, 0)).unwrap().depth_test);
}

#[test]
fn transparency_selects_the_blend_and_low_byte_does_not() {
    for (raw, blend) in [
        (0x0001, Blend::Alpha),
        (0x0100, Blend::Add),
        (0x0200, Blend::Subtract),
        (0x0301, Blend::Multiply),
    ] {
        assert_eq!(surface(&batch(0, 0x80, raw)).unwrap().blend, blend);
    }
}

#[test]
fn translucent_meshes_leave_depth_unless_forced() {
    assert!(!surface(&batch(0x4000_0000, 0x88, 0)).unwrap().depth_write);
    assert!(surface(&batch(0x4000_0008, 0x88, 0)).unwrap().depth_write);
    assert!(surface(&batch(0x2000_0000, 0x80, 0)).unwrap().depth_write);
    assert!(is_sorted(&batch(0x4000_0000, 0, 0)) && is_sorted(&batch(0x2000_0000, 0, 0)));
    assert!(!is_sorted(&batch(0x4100, 0, 0)));
}

#[test]
fn the_viewer_comes_back_out_of_a_view_projection() {
    let camera = crate::camera::Camera {
        eye: [3., -2., 40.],
        target: [10., 1., 5.],
        vertical_fov_degrees: 55.,
        near: 0.02,
        far: 13000.,
    };
    let found = eye(&camera.matrix(16. / 9.).unwrap()).unwrap();
    for axis in 0..3 {
        assert!((found[axis] - camera.eye[axis]).abs() < 1e-3, "{found:?}");
    }
    assert_eq!(eye(&[0.; 16]), None);
    assert_eq!(follow([1., 2., 3.], true, [10., 20., 30.]), [11., 2., 33.]);
    assert_eq!(follow([1., 2., 3.], false, [10., 20., 30.]), [1., 2., 3.]);
}

#[test]
fn fog_skips_glows_and_marked_meshes_and_whitens_multiplied_layers() {
    let target = |entity, raw| surface(&batch(entity, 0x80, raw)).unwrap().fog;
    assert_eq!(target(0x4100, 0), FogTarget::Map);
    assert_eq!(target(0x10, 0), FogTarget::None);
    assert_eq!(target(0x4100, 0x100), FogTarget::None);
    assert_eq!(target(0x4100, 0x301), FogTarget::White);
    let fog = Fog {
        start: -2.,
        end: 300.,
        color: [140, 118, 120],
    };
    let plain = surface(&batch(0x4100, 0x80, 0)).unwrap();
    assert_eq!(plain.constants(None).len(), 1);
    assert!(plain.constants(Some(fog)).contains(&("FOG_RANGE", 602.)));
}

#[test]
fn sorted_meshes_draw_far_to_near_between_priorities() {
    let mesh = |draw: usize, z: f32, priority| SortedMesh {
        draws: vec![draw, draw + 1],
        center: [0., 0., z],
        follows_camera: false,
        priority,
    };
    let meshes = [
        mesh(0, 2., 0),
        mesh(2, 9., 0),
        mesh(4, 1., -40),
        mesh(6, 50., 100),
        mesh(8, 50., 1),
    ];
    let mut matrix = ge_assets::transform::IDENTITY;
    (matrix[11], matrix[15]) = (1., 0.);
    assert_eq!(draw_order(&meshes, &matrix), [4, 5, 2, 3, 0, 1, 8, 9, 6, 7]);
}
