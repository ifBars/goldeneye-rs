use super::*;

const DT: f32 = 0.02;
const GUN: Steadiness = Steadiness {
    still: 0.9,
    moving: 0.5,
    kick: 0.4,
    recovery_seconds: 0.5,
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
