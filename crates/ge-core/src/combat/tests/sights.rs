use super::*;

const DT: f32 = 0.02;

fn hold(sights: &mut Sights, aimed: Option<f32>, frames: usize) {
    for _ in 0..frames {
        sights.step(aimed, DT);
    }
}

#[test]
fn holding_aim_narrows_the_view_to_the_guns_angle_and_back() {
    let mut sights = Sights::default();
    assert_eq!((sights.zoom(), sights.aiming()), (1., false));
    hold(&mut sights, Some(30.), 6);
    let halfway = (39.5f32.to_radians() / 2.).tan() / (24.5f32.to_radians()).tan();
    assert!((sights.zoom() - halfway).abs() < 1e-4, "{}", sights.zoom());
    hold(&mut sights, Some(30.), 7);
    let aimed = (15f32.to_radians()).tan() / (24.5f32.to_radians()).tan();
    assert!((sights.zoom() - aimed).abs() < 1e-5);
    assert!(sights.aiming());
    // Released: walking speed returns at once, the view follows.
    hold(&mut sights, None, 1);
    assert!(!sights.aiming() && sights.zoom() < 1.);
    hold(&mut sights, None, 10);
    assert_eq!(sights.zoom(), 1.);
}
