use super::*;

const DT: f32 = 0.02;
const GUN: Steadiness = Steadiness {
    still: 0.9,
    moving: 0.5,
    kick: 0.4,
    recovery_seconds: 0.5,
    settle_seconds: 0.2,
};

fn after(accuracy: &mut Accuracy, push: f32, frames: usize) -> f32 {
    for _ in 0..frames {
        accuracy.step(&GUN, push, false, DT);
    }
    accuracy.value(&GUN)
}

#[test]
fn running_loses_accuracy_and_standing_brings_it_back() {
    let mut accuracy = Accuracy::default();
    assert!((accuracy.value(&GUN) - 0.9).abs() < 1e-6);
    let halfway = after(&mut accuracy, 1., 13);
    assert!(halfway < 0.75 && halfway > 0.65, "{halfway}");
    assert!((after(&mut accuracy, 1., 20) - 0.5).abs() < 1e-6);
    // Half a push settles halfway.
    assert!((after(&mut accuracy, 0.5, 20) - 0.7).abs() < 1e-6);
    assert!((after(&mut accuracy, 0., 20) - 0.9).abs() < 1e-6);
}

#[test]
fn shots_kick_the_gun_and_waiting_steadies_it() {
    let mut accuracy = Accuracy::default();
    accuracy.step(&GUN, 0., true, DT);
    assert!((accuracy.value(&GUN) - 0.74).abs() < 1e-6);
    for _ in 0..5 {
        accuracy.step(&GUN, 0., true, DT);
    }
    // Never worse than at a run.
    assert_eq!(accuracy.value(&GUN), 0.5);
    assert!((after(&mut accuracy, 0., 26) - 0.9).abs() < 1e-6);
}

#[test]
fn a_settled_gun_shoots_straight_before_the_reticle_closes() {
    let mut accuracy = Accuracy::default();
    assert_eq!(accuracy.spread(&GUN), 0.);
    accuracy.step(&GUN, 0., true, DT);
    let open = (1. - accuracy.value(&GUN)) * 0.2705;
    assert!((accuracy.spread(&GUN) - open).abs() < 1e-6);
    after(&mut accuracy, 0., 11);
    assert_eq!(accuracy.spread(&GUN), 0.);
    // The lightest push unsettles it again.
    accuracy.step(&GUN, 0.1, false, DT);
    assert!(accuracy.spread(&GUN) > 0.);
}

#[test]
fn stances_blend_and_crouching_never_passes_full_accuracy() {
    let aimed = Steadiness { still: 1., ..GUN };
    assert_eq!(GUN.blend(&aimed, 0.), GUN);
    assert!((GUN.blend(&aimed, 0.5).still - 0.95).abs() < 1e-6);
    let low = GUN.crouched(1.5);
    assert_eq!((low.moving, low.kick), (0.75, GUN.kick));
    assert_eq!(Accuracy::default().value(&low), 1.);
}

#[test]
fn a_scattered_shot_leaves_by_the_drawn_angle_whatever_the_aim() {
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    for aim in [[0., 0., 1.], [0.6, 0.8, 0.], [0., -1., 0.], [0., 1., 0.]] {
        assert_eq!(scatter(aim, 0.2, [0., 0.7]), aim);
        for side in [0., 0.3, 0.8] {
            let shot = scatter(aim, 0.2, [0.5, side]);
            assert!((dot(shot, shot) - 1.).abs() < 1e-5);
            assert!((dot(shot, aim) - 0.1f32.cos()).abs() < 1e-5);
        }
        let [a, b] = [0., 0.5].map(|side| scatter(aim, 0.2, [1., side]));
        assert!((dot(a, b) - 0.4f32.cos()).abs() < 1e-5, "opposite sides");
    }
}
