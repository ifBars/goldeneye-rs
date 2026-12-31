use super::*;

const RANGE: Range = Range {
    minimum: 2.,
    maximum: 12.,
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
    let level = |x| hear(&[ears(0, 0.)], None, Some([x, 0., 0.]), RANGE).map(|h| h.level);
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
    };
    let at = |x| hear(&[ears(0, 0.)], None, Some([x, 0., 0.]), range);
    assert_eq!(at(5.).unwrap().level, 1.);
    assert_eq!(at(6.), None);
}

#[test]
fn two_players_hear_a_sound_once_as_the_nearer_one_does() {
    let both = [ears(0, 0.), ears(1, 10.)];
    let heard = hear(&both, None, Some([13., 0., 0.]), RANGE).unwrap();
    let alone = hear(&both[1..], None, Some([13., 0., 0.]), RANGE).unwrap();
    assert_eq!(heard.level, alone.level);
    assert!(heard.pan > 0. && heard.pan < alone.pan);
    let together = [ears(0, 0.), ears(1, 0.)];
    let beside = hear(&together, None, Some([1., 0., 0.]), RANGE).unwrap();
    assert_eq!(beside.level, 1.);
}

#[test]
fn own_and_unplaced_sounds_are_centred_at_full_level() {
    let both = [ears(0, 0.), ears(1, 500.)];
    let own = hear(&both, Some(1), Some([500., 0., 0.]), RANGE);
    assert_eq!(own, Some(Heard::CENTRE));
    assert_eq!(hear(&[], None, None, RANGE), Some(Heard::CENTRE));
    // Another machine's player is only as near as they stand.
    assert_eq!(hear(&both, Some(7), Some([100., 0., 0.]), RANGE), None);
    assert_eq!(hear(&[], Some(0), Some([0.; 3]), RANGE), None);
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
    let steps = (0..=80)
        .filter(|&frame| feet.frame([frame as f32 * 0.1, 0., 0.], true, false))
        .count();
    assert_eq!(steps, 5);
    let mut feet = Footsteps::default();
    for frame in 0..80 {
        let x = frame as f32 * 0.1;
        assert!(!feet.frame([x, 0., 0.], false, false));
        assert!(!feet.frame([x, 0., 0.], true, true));
    }
    assert!(!feet.frame([900., 0., 0.], true, false));
    assert!(!feet.frame([900., 0., f32::NAN], true, false));
    assert!(!feet.frame([900., 0., 0.], true, false));
}

#[test]
fn a_full_frame_drops_and_counts_the_rest() {
    let mut queue = SoundQueue::default();
    for _ in 0..MAX_FRAME_EVENTS + 3 {
        queue.push(SoundEvent::everywhere(Cue::MatchStart));
    }
    assert_eq!(queue.dropped(), 3);
    assert_eq!(queue.take().len(), MAX_FRAME_EVENTS);
    queue.push(SoundEvent::by_player(Cue::Footstep, 1, [1., 2., 3.]));
    queue.push(SoundEvent::at(Cue::WorldHit, [0.; 3]));
    assert_eq!(queue.take().len(), 2);
    assert!(queue.take().is_empty());
}
