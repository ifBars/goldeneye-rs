use super::*;

#[test]
fn one_player_has_the_whole_window_and_two_have_equal_halves() {
    assert_eq!(views([960, 720], 1), [[0, 0, 960, 720]]);
    assert_eq!(
        views([1920, 1080], 2),
        [[0, 0, 1920, 539], [0, 541, 1920, 539]]
    );
    for height in 1..40 {
        let views = views([7, height], 2);
        for [x, y, width, tall] in &views {
            assert!(x + width <= 7 && y + tall <= height && *tall > 0);
        }
        assert_eq!(views[0][3], views[1][3]);
    }
}

#[test]
fn areas_are_window_fractions() {
    assert_eq!(areas([960, 720], 1), [[0., 0., 1., 1.]; 2]);
    let [top, bottom] = areas([1000, 1000], 2);
    assert_eq!(top, [0., 0., 1., 0.499]);
    assert_eq!(bottom, [0., 0.501, 1., 0.499]);
}

#[test]
fn the_split_field_of_view_narrows_and_widens_evenly() {
    let tangent = |degrees: f32| (degrees.to_radians() * 0.5).tan();
    let (full, split) = (55., split_fov(55.));
    assert!((40. ..41.).contains(&split));
    // Twice the aspect at 1/sqrt(2) of the height: sqrt(2) times the width.
    let (tall, wide) = (tangent(split) / tangent(full), 2. * tangent(split));
    assert!((tall * wide / tangent(full) - 1.).abs() < 1e-5);
}

#[test]
fn a_view_on_its_own_screen_gets_its_angle_back() {
    for degrees in [30., 55., 90.] {
        assert!((whole_fov(split_fov(degrees)) - degrees).abs() < 1e-3);
    }
}
