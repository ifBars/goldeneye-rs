use super::*;
use crate::{
    scene::{Batch, Vertex},
    skin::parts::{Binding, Group},
    transform::IDENTITY,
};

fn influence(bone: u8) -> Influence {
    Influence {
        bones: [bone; 2],
        weights_raw: [0x2000, 0],
    }
}

fn binding(mesh_address: usize, bones: [u8; 3]) -> Binding {
    Binding {
        address: 0,
        mesh_address,
        runs: 3,
        influences: bones.map(influence).to_vec(),
    }
}

fn part(bindings: Vec<Binding>) -> Part {
    Part {
        group: Group::At68,
        word_8_raw: 0,
        entity_reference_raw: 0,
        word_10_raw: 0,
        entity_index: 0,
        entity_type: 0x603,
        bindings,
    }
}

/// Two one-triangle meshes that use the same position indices in turn.
fn geometry() -> Geometry {
    let vertex = |position_index| Vertex {
        position: [0.0; 3],
        uv: [0.0; 2],
        color: [255; 4],
        color_index: 0,
        position_index,
        normal_index: 0,
        packed_normal_raw: 0,
    };
    let batch = |entity_address, first_index| Batch {
        model: IDENTITY,
        placement_index: None,
        entity_address,
        entity_flags: 0,
        index_format_raw: 0x203,
        binding_index: 0,
        raw_binding_index: 0,
        sort_priority: 0,
        follows_camera: false,
        flags: 0,
        transparency: 0,
        declared_triangles: 1,
        unknown_words: [0; 5],
        first_index,
        index_count: 3,
    };
    Geometry {
        texture_bindings: vec![0],
        meshes: 2,
        splits: 1,
        zone_links: 0,
        shared_visits: 0,
        bounds: [[0.0; 3]; 2],
        material_references: vec![],
        batches: vec![batch(0x100, 0), batch(0x200, 3)],
        vertices: [2, 0, 1, 1, 1, 0].map(vertex).to_vec(),
        indices: (0..6).collect(),
    }
}

#[test]
fn corners_take_the_influence_of_their_own_meshs_position() {
    let part = part(vec![
        binding(0x100, [10, 11, 12]),
        binding(0x200, [20, 21, 22]),
    ]);
    let mesh = assemble(geometry(), &part).unwrap();
    let bones = mesh.influences.iter().map(|i| i.bones[0]);
    assert!(bones.eq([12, 10, 11, 21, 21, 20]));
}

#[test]
fn unbound_corners_are_errors() {
    let missing_mesh = part(vec![binding(0x100, [0; 3])]);
    assert!(assemble(geometry(), &missing_mesh).is_err());

    let bound = part(vec![binding(0x100, [0; 3]), binding(0x200, [0; 3])]);
    let mut far = geometry();
    far.vertices[4].position_index = 3;
    assert!(assemble(far, &bound).is_err());
    let mut orphan = geometry();
    orphan.batches.pop();
    assert!(assemble(orphan, &bound).is_err());
}
