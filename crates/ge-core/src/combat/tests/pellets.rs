use super::*;

const AHEAD: [f32; 3] = [0., 0., 1.];

fn angle(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dot: f32 = (0..3).map(|i| a[i] * b[i]).sum();
    dot.clamp(-1., 1.).acos()
}

#[test]
fn an_ordinary_bullet_is_one_scattered_shot() {
    let mut spray = Spray::new(Pellets::ONE, 0.2, [0.5, 0.3]);
    let bullet = spray.next(AHEAD, [0.9, 0.9]).unwrap();
    assert_eq!(bullet, scatter(AHEAD, 0.2, [0.5, 0.3]));
    assert_eq!(spray.next(AHEAD, [0.; 2]), None);
}

#[test]
fn pellets_stay_in_the_cone_and_go_around_it() {
    let pellets = Pellets {
        count: 5,
        cone: 0.15,
    };
    for turn in [0., 0.5, 1.] {
        let mut spray = Spray::new(pellets, 0., [0.; 2]);
        let mut last: Option<f32> = None;
        for _ in 0..5 {
            let [x, y, z] = spray.next(AHEAD, [1., turn]).unwrap();
            assert!((angle([x, y, z], AHEAD) - 0.15).abs() < 1e-3);
            let around = x.atan2(y).to_degrees();
            if let Some(last) = last {
                let step = (around - last).rem_euclid(360.);
                assert!((44.9..=90.1).contains(&step), "turned {step}");
            }
            last = Some(around);
        }
        assert_eq!(spray.next(AHEAD, [0.; 2]), None);
    }
}

#[test]
fn inaccuracy_moves_all_pellets_together() {
    let pellets = Pellets { count: 5, cone: 0. };
    let mut spray = Spray::new(pellets, 0.2, [1., 0.25]);
    let line = scatter(AHEAD, 0.2, [1., 0.25]);
    for draw in [0.1, 0.4, 0.6, 0.8, 1.] {
        assert_eq!(spray.next(AHEAD, [draw; 2]), Some(line));
    }
}
