use super::*;

#[test]
fn visits_run_in_frame_order_once_each() {
    let texts = ["900:35".to_owned(), "20:1".to_owned()];
    let mut visits = Visits::parse(&texts).unwrap();
    assert_eq!(visits.due(19), None);
    assert_eq!(visits.due(25), Some(1));
    visits.sent();
    assert_eq!(visits.due(899), None);
    assert_eq!(visits.due(900), Some(35));
    visits.sent();
    assert_eq!(visits.due(9000), None);
    for bad in ["35", "x:1", "1:70000", "1:2:3"] {
        assert!(Visits::parse(&[bad.to_owned()]).is_err(), "{bad}");
    }
}

#[test]
fn a_visitor_stands_behind_the_trigger_and_looks_along_it() {
    let pose = before(PlayerPose {
        position: [2., 1., 3.],
        yaw: std::f32::consts::FRAC_PI_2,
    });
    assert!((pose.position[0] - 1.2).abs() < 1e-6 && (pose.position[2] - 3.).abs() < 1e-6);
    assert_eq!(pose.position[1], 1.);
    assert_eq!(pose.yaw, std::f32::consts::FRAC_PI_2);
}

#[test]
fn the_marksman_aims_at_each_target_in_turn() {
    let camera = CameraSnapshot::developer_probe(&[0., 1.5, 0., 1., 1., 4., 60.])
        .unwrap()
        .unwrap();
    let board = |x: f32| Board {
        low: [x - 0.1, 1., 5.],
        high: [x + 0.1, 2., 5.2],
    };
    let targets = [board(-2.), board(3.)];
    let mut marksman = Marksman::default();
    assert!(marksman.aim(&camera, &[]).is_none());
    let mut met = [0; 2];
    let mut pulls = 0;
    for _ in 0..TARGET_PERIOD * 2 {
        let (point, pull) = marksman.aim(&camera, &targets).unwrap();
        pulls += u32::from(pull);
        let shot = ge_core::combat::Shot {
            shooter: 0,
            origin: camera.view.eye,
            direction: point.direction(&camera, 1.).unwrap(),
            range: 50.,
            damage: ge_core::combat::STAND_IN_PISTOL.damage,
        };
        let (index, _) = ge_core::combat::nearest_board(&shot, None, targets).unwrap();
        met[index] += 1;
    }
    assert_eq!(met, [TARGET_PERIOD; 2]);
    assert_eq!(pulls, TARGET_PERIOD);
}
