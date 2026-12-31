use crate::movement::crouch::Crouch;

const DT: f32 = 0.05;

fn wait(crouch: &mut Crouch, seconds: f32) {
    for _ in 0..(seconds / DT).round() as usize {
        crouch.step(false, true, || true, DT);
    }
}

#[test]
fn each_press_toggles_after_a_short_wait() {
    let mut crouch = Crouch::default();
    crouch.step(true, true, || true, DT);
    assert!(crouch.crouched());
    crouch.step(true, true, || true, DT);
    assert!(crouch.crouched(), "too soon");
    wait(&mut crouch, 0.3);
    crouch.step(true, true, || true, DT);
    assert!(!crouch.crouched());
}

#[test]
fn the_air_and_a_low_ceiling_refuse_the_toggle() {
    let mut crouch = Crouch::default();
    crouch.step(true, false, || true, DT);
    assert!(!crouch.crouched());
    // Going down needs no room.
    crouch.step(true, true, || false, DT);
    assert!(crouch.crouched());
    wait(&mut crouch, 0.3);
    crouch.step(true, true, || false, DT);
    assert!(crouch.crouched());
}

#[test]
fn a_scene_lowers_the_player_who_then_stands_up_as_usual() {
    let mut crouch = Crouch::default();
    crouch.lower();
    crouch.lower();
    wait(&mut crouch, 2.);
    assert!(crouch.crouched() && crouch.amount() > 0.99);
    crouch.step(true, true, || true, DT);
    assert!(!crouch.crouched());
}

#[test]
fn the_view_goes_down_faster_than_up() {
    let mut crouch = Crouch::default();
    crouch.step(true, true, || true, 0.1);
    assert!((crouch.amount() - 5. / 6.).abs() < 1e-5);
    wait(&mut crouch, 2.);
    assert!((crouch.view_drop() - 0.66).abs() < 1e-5);
    crouch.step(true, true, || true, 0.1);
    assert!((crouch.amount() - 0.5).abs() < 1e-5);
}
