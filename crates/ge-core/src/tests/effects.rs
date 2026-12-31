use super::*;

const STILL: Vector = [0.; 3];

/// One particle a tick, up to two, that flies along Z for a second.
fn spec() -> ParticleSpec {
    let quarter = std::f32::consts::FRAC_PI_2;
    ParticleSpec {
        looks: 1,
        stops_for_good: true,
        random_turn: [false; 3],
        shared_size: true,
        delay_seconds: 0.,
        seconds_per_tick: 1. / 60.,
        producing_seconds: [0., 2.],
        start: [STILL; 2],
        size: [[2.; 3], STILL],
        velocity_add: STILL,
        velocity_multiply: [1.; 3],
        angle_a: [quarter, 0.],
        angle_b: [quarter, 0.],
        speed: [60., 0.],
        life_seconds: [1., 0.],
        per_tick: 1.,
        most: 2,
        stays_in_world: true,
        keys: Default::default(),
    }
}

fn near(a: Vector, b: Vector) {
    for (a, b) in a.into_iter().zip(b) {
        assert!((a - b).abs() < 1e-4, "{a} is not {b}");
    }
}

/// Run some ticks with the source open and return what shows.
fn run(spec: ParticleSpec, frame: Frame, ticks: usize) -> Vec<Appearance> {
    let mut emitter = Emitter::new(Arc::new(spec));
    let mut random = Random::new(1);
    for _ in 0..ticks {
        emitter.tick(&frame, true, &mut random);
    }
    emitter.visible(&frame).collect()
}

/// Turned so that Z points along world X, twice as long, from (5, 0, 0).
fn turned() -> Frame {
    Frame {
        axes: [[0., 0., -1.], [0., 1., 0.], [2., 0., 0.]],
        origin: [5., 0., 0.],
    }
}

#[test]
fn frames_nest_and_come_from_matrices() {
    let mut matrix = [0.; 16];
    for axis in 0..3 {
        matrix[axis * 4..axis * 4 + 3].copy_from_slice(&turned().axes[axis]);
    }
    matrix[12] = 5.;
    let outer = Frame::from_matrix(&matrix);
    assert_eq!(outer, turned());
    let inner = Frame {
        origin: [0., 1., 2.],
        ..Frame::default()
    };
    let both = outer.then(&inner);
    near(
        both.point([1., 0., 3.]),
        outer.point(inner.point([1., 0., 3.])),
    );
    near(both.origin, [9., 1., 0.]);
}

#[test]
fn particles_fly_from_the_source_in_its_directions() {
    let seen = run(spec(), turned(), 3);
    assert_eq!(seen.len(), 2);
    // Made on the first tick and moved on the two after it.
    near(seen[0].position, [9., 0., 0.]);
    near(seen[1].position, [7., 0., 0.]);
    near(seen[0].velocity, [2., 0., 0.]);
}

#[test]
fn velocity_is_multiplied_then_added_to() {
    let slowing = ParticleSpec {
        velocity_multiply: [0.5; 3],
        velocity_add: [0., -0.25, 0.],
        ..spec()
    };
    let seen = run(slowing, Frame::default(), 3);
    near(seen[0].velocity, [0., -0.375, 0.25]);
    near(seen[0].position, [0., -0.25, 1.5]);
}

#[test]
fn the_most_limits_what_was_made_or_what_lives() {
    let short = ParticleSpec {
        life_seconds: [3. / 60., 0.],
        ..spec()
    };
    assert_eq!(run(short.clone(), Frame::default(), 10).len(), 0);
    let endless = ParticleSpec {
        stops_for_good: false,
        ..short
    };
    assert_eq!(run(endless, Frame::default(), 10).len(), 2);
    let slow = ParticleSpec {
        per_tick: 0.3,
        most: 10,
        ..spec()
    };
    // The fourth, seventh and tenth or eleventh tick make one each.
    assert_eq!(run(slow, Frame::default(), 11).len(), 3);
}

#[test]
fn a_closed_source_stops_but_its_particles_live_on() {
    let mut emitter = Emitter::new(Arc::new(spec()));
    let mut random = Random::new(1);
    emitter.tick(&Frame::default(), true, &mut random);
    for _ in 0..50 {
        emitter.tick(&Frame::default(), false, &mut random);
    }
    assert_eq!(emitter.visible(&Frame::default()).count(), 1);
    for _ in 0..12 {
        emitter.tick(&Frame::default(), false, &mut random);
    }
    assert!(emitter.is_empty());
}

#[test]
fn particles_can_follow_their_source() {
    let mut emitter = Emitter::new(Arc::new(ParticleSpec {
        stays_in_world: false,
        ..spec()
    }));
    let mut random = Random::new(1);
    for _ in 0..2 {
        emitter.tick(&Frame::default(), true, &mut random);
    }
    let seen: Vec<_> = emitter.visible(&turned()).collect();
    near(seen[0].position, [7., 0., 0.]);
}

#[test]
fn keys_change_the_look_over_a_life() {
    let mut keyed = spec();
    let key = |percent, value, slope| Key {
        percent,
        value,
        slope,
    };
    keyed.keys[3] = vec![key(0., 1., 0.1), key(50., 6., 0.)];
    keyed.keys[6] = vec![key(0., 200., 0.)];
    let seen = run(keyed.clone(), Frame::default(), 7);
    // Six ticks of sixty are ten percent.
    assert!((seen[0].size[0] - 2.).abs() < 1e-3);
    assert_eq!(seen[0].size[1], 2.);
    assert_eq!(seen[0].color, [200., 128., 128., 127.5]);
    assert!((seen[0].seconds - 0.1).abs() < 1e-3);
    let late = run(keyed, Frame::default(), 40);
    assert_eq!(late[0].size[0], 6.);
}

#[test]
fn random_numbers_stay_within_their_spread() {
    let mut random = Random::new(7);
    let values: Vec<f32> = (0..1000).map(|_| random.vary([5., 2.])).collect();
    assert!(values.iter().all(|v| (3. ..=7.).contains(v)));
    assert!(values.iter().any(|v| *v < 3.2) && values.iter().any(|v| *v > 6.8));
    let wild = ParticleSpec {
        random_turn: [false, false, true],
        size: [[2.; 3], [0.5, 0., 0.]],
        most: 30,
        ..spec()
    };
    let seen = run(wild, Frame::default(), 30);
    assert!(
        seen.iter()
            .all(|p| p.size[0] == p.size[1] && (1.5..=2.5).contains(&p.size[0]))
    );
    assert!(seen.iter().any(|p| p.turn[2] != seen[0].turn[2]));
    assert!(seen.iter().all(|p| p.turn[0] == 0.));
}
