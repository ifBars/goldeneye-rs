use super::*;
use crate::frontend_audio::tests::silent_output;
use ge_assets::sound_info::Entry;

const EARS: Listener = Listener {
    player: 0,
    position: [0.; 3],
    right: [1., 0., 0.],
};

fn audio() -> GameAudio {
    GameAudio::new("no such image".into())
}

#[test]
fn every_named_cue_has_a_bounded_audible_stand_in() {
    for cue in [
        Cue::Shot { weapon: 0 },
        Cue::DryFire { weapon: 0 },
        Cue::Reload { weapon: 0 },
        Cue::WeaponSwitch { weapon: 0 },
        Cue::WorldHit,
        Cue::PlayerHit,
        Cue::PlayerDeath,
        Cue::Respawn,
        Cue::Footstep,
        Cue::Land { hard: false },
        Cue::Pickup { item: 0 },
        Cue::MatchStart,
        Cue::MatchEnd,
    ] {
        let clip = stand_in::Kind::of(cue).unwrap().clip();
        assert!(!clip.samples.is_empty() && clip.samples.len() < 8 * clip.rate as usize);
        let peak = clip.samples.iter().map(|s| s.unsigned_abs()).max().unwrap();
        assert!(peak > 1_000, "{cue:?} peaks at {peak}");
        // Ends quietly enough not to click.
        assert!(clip.samples.last().unwrap().unsigned_abs() < 400, "{cue:?}");
    }
    assert!(stand_in::Kind::of(Cue::Resource { sound: 1 }).is_none());
}

#[test]
fn events_become_voices_only_within_hearing() {
    let (mut game, mut output) = (audio(), silent_output());
    let shot = Cue::Shot { weapon: 1 };
    game.play(
        &[
            SoundEvent::by_player(shot, 0, [900., 0., 0.]),
            SoundEvent::at(shot, [10., 0., 0.]),
            SoundEvent::at(shot, [900., 0., 0.]),
            SoundEvent::everywhere(Cue::MatchStart),
        ],
        &[EARS],
        &mut output,
    );
    let evidence = game.evidence();
    assert_eq!((evidence.events, evidence.started), (4, 3));
    assert_eq!((evidence.out_of_hearing, evidence.stand_ins), (1, 3));
    assert_eq!(output.placed_voices(), 3);
}

#[test]
fn an_unreadable_source_sound_is_silent_and_reported_once() {
    let (mut game, mut output) = (audio(), silent_output());
    game.enter_level(vec![0x2d50_1234]);
    let named = SoundEvent::everywhere(Cue::Resource { sound: 0x2d70_0001 });
    game.play(&[named], &[EARS], &mut output);
    assert_eq!(game.evidence().still_loading, 1);
    for _ in 0..500 {
        game.play(&[], &[EARS], &mut output);
        if game.evidence().missing_sounds.len() == 3 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    game.play(&[named], &[EARS], &mut output);
    let evidence = game.evidence();
    assert_eq!(evidence.missing_sounds.len(), 3);
    assert_eq!((evidence.silent, evidence.started), (1, 0));
    // A known cue whose source is missing falls back to its stand-in.
    let land = SoundEvent::everywhere(Cue::Land { hard: true });
    game.play(&[land], &[EARS], &mut output);
    assert_eq!(game.evidence().stand_ins, 1);
}

#[test]
fn a_decoded_source_sound_replaces_the_stand_in_and_can_be_stopped() {
    let (mut game, mut output) = (audio(), silent_output());
    let sound = 0x2d70_0001;
    let bytes = crate::frontend_cue::tests::authored_bank(sound);
    let clip = library::decode_bank_sound(bytes.len() as u64, sound, None, |at, count| {
        Ok(bytes[at as usize..at as usize + count].to_vec())
    })
    .unwrap();
    assert_eq!((clip.rate, clip.channels), (32_000, 1));
    assert_eq!(&clip.samples[..], [1, -1]);
    game.sounds.insert(sound, Slot::Ready(clip));
    let play = SoundEvent::everywhere(Cue::Resource { sound });
    let stop = SoundEvent::everywhere(Cue::StopResource { sound });
    game.play(&[play], &[], &mut output);
    assert_eq!(output.placed_voices(), 1);
    assert_eq!(game.evidence().stand_ins, 0);
    game.play(&[stop], &[], &mut output);
    assert_eq!(output.placed_voices(), 0);
}

#[test]
fn only_flagged_rows_with_usable_ranges_are_positioned() {
    let row = |flags_raw, minimum: f32, maximum: f32| Entry {
        index: 0,
        address: 0,
        sound_hash: 1,
        minimum_range_bits: minimum.to_bits(),
        maximum_range_bits: maximum.to_bits(),
        flags_raw,
    };
    let range = library::positioned_range(&row(1 << 26, 2., 30.)).unwrap();
    assert_eq!((range.minimum, range.maximum), (2., 30.));
    assert!(library::positioned_range(&row(0, 2., 30.)).is_none());
    assert!(library::positioned_range(&row(1 << 26, 30., 30.)).is_none());
    assert!(library::positioned_range(&row(1 << 26, 2., f32::NAN)).is_none());
}
