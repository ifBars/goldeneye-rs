use super::*;

fn triangle() -> (V, [V; 2]) {
    ([0., 0., 0.], [[4., 0., 0.], [0., 0., 4.]])
}

#[test]
fn segment_crossing_triangle_returns_the_interior_hit() {
    let (origin, edges) = triangle();
    let hit = segment_triangle([1., 2., 1.], [0., -4., 0.], origin, edges).unwrap();
    assert_eq!(hit.squared_distance, 0.);
    assert!((hit.segment_parameter - 0.5).abs() < 1e-6);
    assert!((hit.triangle_parameters[0] - 0.25).abs() < 1e-6);
    assert!((hit.triangle_parameters[1] - 0.25).abs() < 1e-6);
}

#[test]
fn edge_and_vertex_candidates_reconstruct_closest_points() {
    let (origin, edges) = triangle();
    let edge = segment_triangle([2., 0.3, -1.], [0., 1., 0.], origin, edges).unwrap();
    assert!((edge.squared_distance - 1.09).abs() < 1e-6);
    assert_eq!(edge.segment_parameter, 0.);
    assert!((edge.triangle_parameters[0] - 0.5).abs() < 1e-6);
    assert_eq!(edge.triangle_parameters[1], 0.);

    let vertex = segment_triangle([-1., 0.3, -1.], [0., 1., 0.], origin, edges).unwrap();
    assert!((vertex.squared_distance - 2.09).abs() < 1e-6);
    assert_eq!(vertex.triangle_parameters, [0., 0.]);
}

#[test]
fn degenerate_triangle_uses_edges_and_keeps_first_equal_candidate() {
    // Vertices B and C are the same. Edges zero and one have the same closest
    // point, but their barycentric encodings differ. Source-order strict `<`
    // keeps edge zero's [1, 0] instead of edge one's [0, 1].
    let result = segment_triangle(
        [1., 0.2, 0.],
        [0., 0., 0.],
        [0., 0., 0.],
        [[1., 0., 0.], [1., 0., 0.]],
    )
    .unwrap();
    assert!((result.squared_distance - 0.04).abs() < 1e-6);
    assert_eq!(result.triangle_parameters, [1., 0.]);

    let collapsed =
        point_triangle([1., 2., 3.], [0., 0., 0.], [[0., 0., 0.], [0., 0., 0.]]).unwrap();
    assert!((collapsed.squared_distance - 14.).abs() < 1e-6);
    assert_eq!(collapsed.parameters, [0., 0.]);
}

#[test]
fn nonfinite_inputs_are_rejected_before_candidate_dispatch() {
    let (origin, edges) = triangle();
    let error = segment_triangle([f32::NAN, 0., 0.], [0.; 3], origin, edges).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("nonfinite collision intermediate")
    );
}
