use super::*;

const RANGE: Range = Range {
    minimum: 2.,
    maximum: 12.,
    shape: 0.,
};

fn ears(player: u8, x: f32) -> Listener {
    Listener {
        player,
        position: [x, 0., 0.],
        right: [1., 0., 0.],
    }
}

#[test]
fn level_falls_from_the_minimum_to_silence_at_the_maximum() {
    let level = |x| hear(&[ears(0, 0.)], [x, 0., 0.], RANGE).map(|h| h.level);
    assert_eq!(level(0.), Some(1.));
    assert_eq!(level(2.), Some(1.));
    assert_eq!(level(7.), Some(0.5));
    assert_eq!(level(12.), None);
    assert_eq!(level(f32::NAN), None);
    assert_eq!(level(f32::INFINITY), None);
}

#[test]
fn a_range_without_width_is_a_hard_edge() {
    let range = Range {
        minimum: 5.,
        maximum: 5.,
        shape: 0.,
    };
    let at = |x| hear(&[ears(0, 0.)], [x, 0., 0.], range);
    assert_eq!(at(5.).unwrap().level, 1.);
    assert_eq!(at(6.), None);
}

#[test]
fn a_shaped_range_bends_between_the_same_ends() {
    let level = |shape, x| {
        let range = Range { shape, ..RANGE };
        hear(&[ears(0, 0.)], [x, 0., 0.], range).unwrap().level
    };
    // Described source values for shape -0.43 at three quarters, half and a
    // quarter of the way in.
    for (x, expected) in [(4.5, 0.52), (7., 0.21), (9.5, 0.04)] {
        assert!((level(-0.43, x) - expected).abs() < 0.02);
    }
    assert!(level(0.5, 7.) > 0.7);
    assert_eq!(level(-0.43, 1.), 1.);
}

#[test]
fn two_players_hear_a_sound_once_as_the_nearer_one_does() {
    let both = [ears(0, 0.), ears(1, 10.)];
    let heard = hear(&both, [13., 0., 0.], RANGE).unwrap();
    let alone = hear(&both[1..], [13., 0., 0.], RANGE).unwrap();
    assert_eq!((heard.level, heard.pan), (alone.level, 0.));
    assert!(alone.pan > 0.);
    assert_eq!(hear(&[], [0.; 3], RANGE), None);
}

#[test]
fn layers_are_picked_by_their_mode() {
    let mut random = Random::default();
    let mut picker = Picker::default();
    let mut one = |mode, weights: &[u8]| picker.pick(mode, weights, &mut random);
    assert_eq!([0; 4].map(|_| one(0, &[1; 3])[0]), [0, 1, 2, 0]);
    assert!((0..50).all(|_| one(1, &[0, 7, 0]) == [1]));
    assert_eq!(one(1, &[0, 0]).len(), 1);
    for _ in 0..5 {
        let mut round = [0; 4].map(|_| one(2, &[1; 4])[0]);
        round.sort_unstable();
        assert_eq!(round, [0, 1, 2, 3]);
    }
    assert_eq!(one(5, &[1; 3]), [0, 1, 2]);
    assert_eq!(one(2, &[1]), [0]);
    assert!(one(0, &[]).is_empty());
}

#[test]
fn bands_pitch_and_volume_follow_their_units() {
    let band = [10, 20, 30, 50];
    let levels = [5., 15., 25., 40., 60.].map(|value| band_level(band, value));
    assert_eq!(levels, [0., 0.5, 1., 0.5, 0.]);
    assert_eq!(band_level([0, 0, 100, 100], 0.), 1.);
    assert_eq!((pitch_ratio(12.), pitch_ratio(-12.)), (2., 0.5));
    assert_eq!((volume_gain(50.), volume_gain(-3.)), (0.25, 0.));
}

#[test]
fn gains_keep_the_centre_at_one_and_favour_the_near_side() {
    for gain in Heard::CENTRE.gains() {
        assert!((gain - 1.).abs() < 1e-6);
    }
    let [left, right] = Heard {
        level: 0.5,
        pan: 0.8,
    }
    .gains();
    assert!(right > left && left > 0. && right < 0.75);
}

#[test]
fn walking_steps_by_distance_and_stops_for_jumps_crouching_and_spawns() {
    let mut feet = Footsteps::default();
    let steps: Vec<bool> = (0..=80)
        .filter_map(|frame| feet.frame([frame as f32 * 0.1, 0., 0.], true, false))
        .collect();
    assert_eq!(steps, [true, false, true, false, true]);
    let mut feet = Footsteps::default();
    for frame in 0..80 {
        let x = frame as f32 * 0.1;
        assert_eq!(feet.frame([x, 0., 0.], false, false), None);
        assert_eq!(feet.frame([x, 0., 0.], true, true), None);
    }
    assert_eq!(feet.frame([900., 0., 0.], true, false), None);
    assert_eq!(feet.frame([900., 0., f32::NAN], true, false), None);
    assert_eq!(feet.frame([900., 0., 0.], true, false), None);
}

#[test]
fn a_full_frame_drops_and_counts_the_rest() {
    let mut queue = SoundQueue::default();
    for _ in 0..MAX_FRAME_EVENTS + 3 {
        queue.push(SoundEvent::everywhere(Cue::MatchStart));
    }
    assert_eq!(queue.dropped(), 3);
    assert_eq!(queue.take().len(), MAX_FRAME_EVENTS);
    queue.push(SoundEvent::by_player(
        Cue::Footstep { left: true },
        1,
        [1., 2., 3.],
    ));
    queue.push(SoundEvent::at(Cue::WorldHit, [0.; 3]));
    assert_eq!(queue.take().len(), 2);
    assert!(queue.take().is_empty());
}
