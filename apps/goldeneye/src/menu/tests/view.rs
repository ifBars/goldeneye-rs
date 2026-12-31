use super::*;
#[test]
fn hits_follow_page_rows_gaps_slider_arrows_and_letterboxing() {
    let mut state = State::new(false);
    assert_eq!(
        state_hit([220., 120.], [640, 480], &state),
        Some(Hit::Row(0))
    );
    assert_eq!(state_hit([220., 136.], [640, 480], &state), None);
    assert_eq!(state_hit([40., 120.], [800, 480], &state), None);
    assert_eq!(
        state_hit([300., 120.], [800, 480], &state),
        Some(Hit::Row(0))
    );
    state.select_index(5);
    state.input(ge_core::frontend::Input::Confirm);
    assert_eq!(state_hit([220., 203.], [640, 480], &state), None);
    state.select_index(2);
    state.input(ge_core::frontend::Input::Confirm);
    assert_eq!(
        state_hit([435., 120.], [640, 480], &state),
        Some(Hit::Decrease(0))
    );
    assert_eq!(
        state_hit([575., 120.], [640, 480], &state),
        Some(Hit::Increase(0))
    );
    assert_eq!(
        state_hit([300., 410.], [640, 480], &state),
        Some(Hit::Reset)
    );
    assert_eq!(
        state_hit([480., 410.], [640, 480], &state),
        Some(Hit::Decrease(0))
    );
    assert_eq!(
        state_hit([575., 410.], [640, 480], &state),
        Some(Hit::Increase(0))
    );
    assert_eq!(state_hit([0., 0.], [0, 0], &state), None);
    assert_eq!(state_hit([f64::NAN, 120.], [640, 480], &state), None);
}
#[test]
fn brightness_changes_rgb_without_geometry_or_alpha_mutation() {
    let mut layers = vec![
        Quad {
            texture: 7,
            rect: [1., 2., 3., 4.],
            uv: [0., 0., 1., 1.],
            color: [0.8, 0.4, 0.2, 0.7],
        }
        .into(),
    ];
    brightness(&mut layers, 100);
    brightness(&mut layers, 25);
    let Layer::Quad(quad) = &layers[0] else {
        panic!()
    };
    assert_eq!(quad.color, [0.2, 0.1, 0.05, 0.7]);
    assert_eq!(quad.rect, [1., 2., 3., 4.]);
    assert_eq!(quad.texture, 7);
}

#[test]
fn setup_rows_step_at_their_arrows_and_move_on_when_clicked() {
    use ge_core::frontend::Input;
    let mut state = State::new(false);
    state.select_index(4);
    state.input(Input::Confirm);
    state.input(Input::Confirm);
    let at = |state: &State, x, y| state_hit([x, y], [640, 480], state);
    assert_eq!(at(&state, 400., 120.), Some(Hit::Row(0)));
    assert_eq!(at(&state, 400., 147.), Some(Hit::Decrease(1)));
    assert_eq!(at(&state, 487., 147.), Some(Hit::Row(1)));
    assert_eq!(at(&state, 575., 147.), Some(Hit::Increase(1)));
    assert_eq!(at(&state, 300., 410.), Some(Hit::Reset));
    assert_eq!(at(&state, 575., 410.), Some(Hit::Confirm));
    state.input(Input::Down);
    assert_eq!(at(&state, 575., 410.), Some(Hit::Increase(1)));
}

#[test]
fn profile_pages_take_clicks_on_rows_and_speed_arrows() {
    use crate::profiles::store::{Profile, Settings};
    use ge_core::{frontend::Input, profile::Name};
    let profile = Profile {
        id: "a".into(),
        name: Name::new("Ana").unwrap(),
        settings: Settings::default(),
    };
    let mut page = Menu::list(vec![profile], [None; 2], Some(0));
    page.select_index(2);
    page.input(Input::Confirm);
    let at = |x, y| page_hit([x, y], [640, 480], &page);
    assert_eq!(at(435., 120.), Some(Hit::Row(0)), "no value to change");
    assert_eq!(at(300., 147.), Some(Hit::Row(1)));
    assert_eq!(at(435., 147.), Some(Hit::Decrease(1)));
    assert_eq!(at(575., 147.), Some(Hit::Increase(1)));
    assert_eq!(at(120., 410.), Some(Hit::Back));
    assert_eq!(at(300., 290.), None, "below the last row");
}

#[test]
fn long_text_shrinks_to_its_room_and_short_text_does_not() {
    assert_eq!(fitted(100., 138., 25.), 25.);
    assert_eq!(fitted(172.5, 138., 25.), 20.);
    assert_eq!(fitted(1000., 100., 20.), 8., "still visible");
}
