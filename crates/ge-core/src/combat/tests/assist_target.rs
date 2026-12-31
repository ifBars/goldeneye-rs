use super::{Body, NoTarget, STAND_IN_BODY, assist_target};

const EYE: [f32; 3] = [0., 1.5, 0.];
const AHEAD: [f32; 3] = [0., 0., 1.];

fn at(x: f32, z: f32) -> Body {
    Body {
        feet: [x, 0., z],
        ..STAND_IN_BODY
    }
}

#[test]
fn only_a_body_on_the_aim_line_counts() {
    let find = |x| assist_target(EYE, AHEAD, [at(x, 10.)], |_| true);
    // The body is 0.35 wide to each side, and 0.028 more counts at 10.
    assert_eq!(find(0.36), Ok([0.36, 1.4, 10.]));
    assert_eq!(find(0.39), Err(NoTarget::Aside));
    assert_eq!(
        assist_target(EYE, AHEAD, [at(0., -10.)], |_| true),
        Err(NoTarget::Aside),
        "behind"
    );
}

#[test]
fn aiming_at_any_height_of_the_body_counts() {
    let down = |angle: f32| [0., -angle.sin(), angle.cos()];
    let find = |angle| assist_target(EYE, down(angle), [at(0., 10.)], |_| true);
    assert!(find(0.1).is_ok(), "at the legs");
    assert_eq!(find(0.3), Err(NoTarget::Aside), "at the floor in front");
}

#[test]
fn the_nearest_visible_body_wins() {
    let bodies = [at(0., 20.), at(0.1, 8.)];
    let near = assist_target(EYE, AHEAD, bodies, |_| true).unwrap();
    assert_eq!(near[2], 8.);
    let far = assist_target(EYE, AHEAD, bodies, |point| point[2] > 10.).unwrap();
    assert_eq!(far[2], 20.);
    assert_eq!(
        assist_target(EYE, AHEAD, bodies, |_| false),
        Err(NoTarget::Hidden)
    );
}
