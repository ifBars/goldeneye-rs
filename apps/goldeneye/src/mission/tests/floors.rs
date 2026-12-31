use super::*;

#[test]
fn a_triangle_has_a_height_only_inside_it() {
    let [a, b, c] = [[0., 0., 0.], [4., 4., 0.], [0., 0., 4.]];
    assert_eq!(height_in(a, b, c, 1., 1.), Some(1.));
    assert_eq!(height_in(a, b, c, 3., 3.), None);
    assert_eq!(height_in(a, [0., 5., 0.], c, 0., 1.), None);
}

#[test]
fn nearby_holes_count_as_one_place() {
    let mut places = Vec::new();
    note(&mut places, [0.; 3]);
    note(&mut places, [1., 0., 0.]);
    note(&mut places, [9., 0., 0.]);
    assert_eq!(places, [([0.; 3], 2), ([9., 0., 0.], 1)]);
}
