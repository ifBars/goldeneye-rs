use super::*;
use SplitLayout::{LeftRight, TopBottom};

#[test]
fn one_player_has_the_whole_window_and_two_have_equal_halves() {
    assert_eq!(views([960, 720], 1, TopBottom), [[0, 0, 960, 720]]);
    assert_eq!(
        views([1920, 1080], 2, TopBottom),
        [[0, 0, 1920, 539], [0, 541, 1920, 539]]
    );
    for height in 1..40 {
        let views = views([7, height], 2, TopBottom);
        for [x, y, width, tall] in &views {
            assert!(x + width <= 7 && y + tall <= height && *tall > 0);
        }
        assert_eq!(views[0][3], views[1][3]);
    }
}

#[test]
fn areas_are_window_fractions() {
    assert_eq!(areas([960, 720], 1, TopBottom), [[0., 0., 1., 1.]; 2]);
    let [top, bottom] = areas([1000, 1000], 2, TopBottom);
    assert_eq!(top, [0., 0., 1., 0.499]);
    assert_eq!(bottom, [0., 0.501, 1., 0.499]);
}

#[test]
fn a_half_is_magnified_like_the_originals() {
    assert!((split_fov(49., TopBottom) - 33.8).abs() < 0.05);
    // The same factor at any angle, so aimed zoom keeps its strength.
    let tangent = |degrees: f32| (degrees.to_radians() * 0.5).tan();
    assert!((tangent(20.) / tangent(split_fov(20., TopBottom)) - 1.5).abs() < 1e-4);
}

#[test]
fn a_left_right_split_gives_equal_columns_and_a_taller_view() {
    assert_eq!(
        views([1920, 1080], 2, LeftRight),
        [[0, 0, 959, 1080], [961, 0, 959, 1080]]
    );
    assert_eq!(views([3, 9], 2, LeftRight), [[0, 0, 3, 9]; 2]);
    let [left, right] = areas([1000, 1000], 2, LeftRight);
    assert_eq!(left, [0., 0., 0.499, 1.]);
    assert_eq!(right, [0.501, 0., 0.499, 1.]);
    assert!((72. ..73.).contains(&split_fov(55., LeftRight)));
}

#[test]
fn a_view_on_its_own_screen_gets_its_angle_back() {
    for degrees in [30., 55., 90.] {
        for layout in [TopBottom, LeftRight] {
            let half = split_fov(degrees, layout);
            assert!((whole_fov(half, layout) - degrees).abs() < 1e-3);
        }
    }
}

/// The mouse player's pointer covers all of their half and none of the other.
#[test]
fn a_held_pointer_spans_its_own_half() {
    use crate::gameplay_input::{
        aim::AimStyle,
        bindings::Bindings,
        devices::{ChannelFrame, ChannelInput},
        keyboard::{HeldPointer, KeyboardMouse},
        local_players::LocalPlayers,
    };
    let size = [1280, 720];
    for player in 0..2 {
        let mut mouse = KeyboardMouse::new(Bindings::default().keyboard);
        mouse.focus(true);
        mouse.hold_pointer(Some(HeldPointer {
            area: views(size, 2, TopBottom)[player],
            window: size,
            speed: 1.,
        }));
        // Player one owns the keyboard, so its slot stands in for both halves.
        let mut players = LocalPlayers::new(2, 0, AimStyle::Original, 1.);
        let mut areas = areas(size, 2, TopBottom);
        areas.swap(0, player);
        for (counts, wanted) in [
            ([0., 0.], [0., 0.]),
            ([-5000., -5000.], [-1., -1.]),
            ([9000., 9000.], [1., 1.]),
        ] {
            mouse.mouse_moved(counts);
            let inputs = players.inputs(
                &ChannelFrame::default(),
                mouse.sample(),
                mouse.motion(),
                areas,
            );
            let ChannelInput::Remote(remote) = inputs[0].unwrap().input.sample else {
                panic!("the keyboard stands in for a Wii Remote");
            };
            for (at, wanted) in remote.pointer.iter().zip(wanted) {
                assert!((at - wanted).abs() < 0.01);
            }
        }
    }
}
