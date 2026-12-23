use super::*;
use crate::movement::contact::resolve::ShapeKernel;

fn triangle(points: [[f32; 3]; 3]) -> ResolveTriangle {
    let p = points.map(|p| [p[0], p[1], p[2], 1.]);
    ResolveTriangle {
        origin: p[0],
        edges: [
            std::array::from_fn(|i| p[1][i] - p[0][i]),
            std::array::from_fn(|i| p[2][i] - p[0][i]),
        ],
    }
}

fn capsule(point: [f32; 3], segment: [f32; 3], radius: f32) -> PhysicsShape {
    PhysicsShape::Capsule {
        point: [point[0], point[1], point[2], 0.],
        segment: [segment[0], segment[1], segment[2], 0.],
        radius,
    }
}

#[test]
fn capsule_floor_contact_uses_segment_and_triangle_witnesses() {
    let result = SourceKernel
        .evaluate(
            &capsule([0., 0.4, 0.], [0., 0.65, 0.], 0.5),
            &triangle([[-5., 0., -5.], [-5., 0., 5.], [5., 0., -5.]]),
        )
        .unwrap();
    let KernelResult::Contact {
        depth,
        witness_a,
        witness_b,
    } = result
    else {
        panic!("expected contact")
    };
    assert!((depth - 0.1).abs() < 1e-6);
    assert_eq!(witness_a, [0., 0.4, 0., 0.]);
    assert_eq!(witness_b[0], 0.);
    assert_eq!(witness_b[1], 0.);
    assert_eq!(witness_b[2], 0.);
    assert_eq!(witness_b[3], 0.);
}

#[test]
fn capsule_wall_edge_and_vertex_contacts_are_bounded_to_the_triangle() {
    let wall = triangle([[2., -1., -1.], [2., 1., -1.], [2., -1., 1.]]);
    let KernelResult::Contact {
        depth, witness_b, ..
    } = SourceKernel
        .evaluate(&capsule([1.7, 0., 0.], [0., 0.5, 0.], 0.5), &wall)
        .unwrap()
    else {
        panic!("expected wall contact")
    };
    assert!((depth - 0.2).abs() < 1e-6);
    assert_eq!(witness_b, [2., 0., 0., 0.]);

    let small = triangle([[0., 0., 0.], [1., 0., 0.], [0., 0., 1.]]);
    let KernelResult::Contact { witness_b, .. } = SourceKernel
        .evaluate(&capsule([1.2, 0.1, -0.2], [0., 0.2, 0.], 0.4), &small)
        .unwrap()
    else {
        panic!("expected edge contact")
    };
    assert!((witness_b[0] - 1.).abs() < 1e-6);
    assert_eq!(witness_b[1], 0.);
    assert_eq!(witness_b[2], 0.);
}

#[test]
fn separated_capsule_stores_depth_without_exposing_witnesses() {
    let result = SourceKernel
        .evaluate(
            &capsule([0., 2., 0.], [0., 1., 0.], 0.5),
            &triangle([[-1., 0., -1.], [-1., 0., 1.], [1., 0., -1.]]),
        )
        .unwrap();
    let KernelResult::Separated { depth } = result else {
        panic!("expected separation")
    };
    assert!((depth + 1.5).abs() < 1e-6);
}

#[test]
fn sphere_uses_the_reconstructed_point_triangle_helper() {
    let result = SourceKernel
        .evaluate(
            &PhysicsShape::Sphere {
                center: [0., 0.25, 0., 0.],
                radius: 0.5,
            },
            &triangle([[-1., 0., -1.], [-1., 0., 1.], [1., 0., -1.]]),
        )
        .unwrap();
    let KernelResult::Contact { depth, .. } = result else {
        panic!("expected sphere contact")
    };
    assert!((depth - 0.25).abs() < 1e-6);
}

#[test]
fn kind_two_stays_pending() {
    let error = SourceKernel
        .evaluate(
            &PhysicsShape::KindTwo {
                center: [0.; 4],
                extents: [1.; 3],
            },
            &triangle([[0.; 3]; 3]),
        )
        .unwrap_err();
    assert!(error.to_string().contains("802db040"));
}
