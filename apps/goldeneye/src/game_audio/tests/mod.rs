use super::*;
use crate::frontend_audio::{Pcm, tests::silent_output};
use ge_assets::{
    sound_bank::{Bank, Budget},
    weapon_metadata::WeaponSounds,
};
use ge_core::sound::Range;

const EARS: Listener = Listener {
    player: 0,
    position: [0.; 3],
    right: [1., 0., 0.],
};

/// Landing, being hit, wall hits and steps, two each, and the pistol's reload
/// need no sheet.
const PRELOADED: usize = 13;

fn audio() -> GameAudio {
    GameAudio::new("no such image".into())
}

#[test]
fn every_named_cue_has_a_bounded_audible_stand_in() {
    for cue in [
        Cue::Shot { weapon: 0 },
        Cue::DryFire { weapon: 0 },
        Cue::Reload { weapon: 0 },
        Cue::WorldHit,
        Cue::PlayerHit,
        Cue::Respawn,
        Cue::Footstep { left: true },
        Cue::Land { hard: false },
        Cue::Pickup { item: 0 },
        Cue::MatchStart,
        Cue::MatchEnd,
    ] {
        let mut program = stand_in::Kind::of(cue).unwrap().program();
        assert!(program.range.is_some());
        let voices = program.play([1.; 2], 0., &mut Random::default());
        let clip = pcm(&voices[0]);
        assert!(!clip.samples.is_empty() && clip.samples.len() < 8 * clip.rate as usize);
        let peak = clip.samples.iter().map(|s| s.unsigned_abs()).max().unwrap();
        assert!(peak > 1_000, "{cue:?} peaks at {peak}");
        // Ends quietly enough not to click.
        assert!(clip.samples.last().unwrap().unsigned_abs() < 400, "{cue:?}");
    }
    for silent in [
        Cue::Resource { sound: 1 },
        Cue::PlayerDeath,
        Cue::WeaponSwitch { weapon: 0 },
    ] {
        assert!(stand_in::Kind::of(silent).is_none());
    }
}

#[test]
fn events_become_voices_only_within_hearing() {
    let (mut game, mut output) = (audio(), silent_output());
    let shot = Cue::Shot { weapon: 1 };
    game.play(
        &[
            SoundEvent::by_player(shot, 0, [1., 0., 0.]),
            SoundEvent::at(shot, [10., 0., 0.]),
            SoundEvent::at(shot, [900., 0., 0.]),
            SoundEvent::everywhere(Cue::MatchStart),
        ],
        &[EARS],
        Some(&mut output),
    );
    let evidence = game.evidence();
    assert_eq!((evidence.events, evidence.started), (4, 3));
    assert_eq!((evidence.out_of_hearing, evidence.stand_ins), (1, 4));
    assert_eq!(output.placed_voices(), 3);
}

#[test]
fn an_unreadable_source_sound_is_silent_and_reported_once() {
    let (mut game, mut output) = (audio(), silent_output());
    game.enter_level(vec![0x2d50_1234]);
    let named = SoundEvent::everywhere(Cue::Resource { sound: 0x2d70_0001 });
    game.play(&[named], &[EARS], Some(&mut output));
    assert_eq!(game.evidence().still_loading, 1);
    for _ in 0..500 {
        game.play(&[], &[EARS], Some(&mut output));
        if game.evidence().missing_sounds.len() == PRELOADED + 1 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    game.play(&[named], &[EARS], Some(&mut output));
    let evidence = game.evidence();
    assert_eq!(evidence.missing_sounds.len(), PRELOADED + 1);
    assert_eq!((evidence.silent, evidence.started), (1, 0));
    // A known cue whose source is missing falls back to its stand-in.
    let land = SoundEvent::everywhere(Cue::Land { hard: true });
    game.play(&[land], &[EARS], Some(&mut output));
    assert_eq!(game.evidence().stand_ins, 1);
}

fn pcm(voice: &program::Voice) -> &crate::frontend_audio::Pcm {
    match &voice.content {
        Content::Pcm(pcm) => pcm,
        Content::Stream(stream) => panic!("stream {stream:#x}"),
    }
}

fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_be_bytes());
}

/// The authored bank with a program: positioned, half volume, one layer an
/// octave up after ten milliseconds.
fn programmed_bank(sound: u32) -> Vec<u8> {
    let mut bytes = crate::frontend_cue::tests::authored_bank(sound);
    let (record, layer) = (0xa00, 0x920);
    put(&mut bytes, 0x858, record - 0x858);
    let record = record as usize;
    put(&mut bytes, record, 0x0100_0000);
    bytes[record + 0x1d] = 50;
    bytes[record + 0x20] = 100;
    bytes[layer + 3] = 1;
    bytes[layer + 5] = 1;
    bytes[layer + 0xc] = 60;
    bytes[layer + 0xe] = 1;
    bytes[layer + 0x10] = 100;
    bytes
}

fn decoded(sound: u32) -> Program {
    let bytes = programmed_bank(sound);
    let bank = Bank::read(&bytes, 0x2d50_0001, Budget::default()).unwrap();
    let sound = bank.find_sound(sound).unwrap().unwrap();
    Program::decode(bank, sound, [2., 30.]).unwrap()
}

#[test]
fn a_source_program_sets_level_pitch_delay_and_range() {
    let mut program = decoded(0x2d70_0001);
    let range = program.range.unwrap();
    assert_eq!((range.minimum, range.maximum, range.shape), (2., 30., 0.));
    assert_eq!(program.samples(), 2);
    let voices = program.play([1., 0.5], 0., &mut Random::default());
    assert_eq!(voices.len(), 1);
    assert_eq!(&pcm(&voices[0]).samples[..], [1, -1]);
    assert_eq!((pcm(&voices[0]).rate, voices[0].delay), (64_000, 0.01));
    assert_eq!(voices[0].gains, [0.25, 0.125]);
}

#[test]
fn a_layer_that_names_another_sound_ignores_its_stored_volume_of_zero() {
    let (inner, outer) = (0x2d70_0001, 0x2d70_0002);
    let mut bytes = programmed_bank(inner);
    let (row, pair, layer) = (0x864, 0xb00, 0xb10);
    put(&mut bytes, 0x814, 2);
    put(&mut bytes, row, outer);
    put(&mut bytes, row + 4, 0xa00 - (row as u32 + 4));
    put(&mut bytes, row + 8, pair - (row as u32 + 8));
    bytes[row + 12] = 1;
    put(&mut bytes, pair as usize, layer - pair);
    put(&mut bytes, pair as usize + 4, inner);
    bytes[layer as usize + 0xb] = 2;
    bytes[layer as usize + 0xe] = 1;
    let bank = Bank::read(&bytes, 0x2d50_0001, Budget::default()).unwrap();
    let sound = bank.find_sound(outer).unwrap().unwrap();
    assert_eq!(sound.program().unwrap().layers[0].channel_volumes, [[0, 0]]);
    let mut program = Program::decode(bank, sound, [2., 30.]).unwrap();
    let voices = program.play([1.; 2], 0., &mut Random::default());
    // Both sounds are at half volume, a quarter in gain.
    assert_eq!(voices[0].gains, [0.0625; 2]);
}

#[test]
fn voices_mixed_at_no_volume_are_reported() {
    let sound = 0x2d70_0001;
    let mut bytes = programmed_bank(sound);
    bytes[0x930] = 0;
    let bank = Bank::read(&bytes, 0x2d50_0001, Budget::default()).unwrap();
    let source = bank.find_sound(sound).unwrap().unwrap();
    let mut game = audio();
    let silent = Program::decode(bank, source, [2., 30.]).unwrap();
    game.sounds.insert(sound, Slot::Ready(silent));
    let event = SoundEvent::everywhere(Cue::Resource { sound });
    game.play(&[event], &[EARS], None);
    assert_eq!(game.evidence().sounds["0x2d700001"].inaudible, 1);
}

#[test]
fn a_decoded_source_sound_replaces_the_stand_in_and_can_be_stopped() {
    let (mut game, mut output) = (audio(), silent_output());
    let sound = 0x2d70_0001;
    game.sounds.insert(sound, Slot::Ready(decoded(sound)));
    let play = SoundEvent::everywhere(Cue::Resource { sound });
    let stop = SoundEvent::everywhere(Cue::StopResource { sound });
    game.play(&[play], &[], Some(&mut output));
    assert_eq!(output.placed_voices(), 1);
    assert_eq!(game.evidence().stand_ins, 0);
    game.play(&[stop], &[], Some(&mut output));
    assert_eq!(output.placed_voices(), 0);
}

#[test]
fn a_shot_plays_its_whole_set_and_unknown_weapons_use_the_default() {
    let (mut game, mut output) = (audio(), silent_output());
    let row = WeaponSounds {
        split_screen_shot: vec![1, 2, 3],
        dry_fire: Some(4),
        ..WeaponSounds::default()
    };
    game.choices.weapons.insert(0x4b00_0009, row);
    for sound in [1, 2] {
        let pcm = Pcm {
            samples: [9; 4].into(),
            rate: 32_000,
            channels: 1,
        };
        let program = Program::single(pcm, None::<Range>);
        game.sounds.insert(sound, Slot::Ready(program));
    }
    game.sounds.insert(3, Slot::Missing);
    let shot = SoundEvent::by_player(Cue::Shot { weapon: 0 }, 1, [0.; 3]);
    game.play(&[shot], &[EARS], Some(&mut output));
    let evidence = game.evidence();
    assert_eq!((evidence.started, evidence.stand_ins), (2, 0));
    let timed = |cue| game.choices.timed(cue);
    assert_eq!(timed(Cue::DryFire { weapon: 7 }), [(0., 4)]);
    assert!(timed(Cue::Pickup { item: 7 }).is_empty());
    let reload = timed(Cue::Reload { weapon: 7 });
    assert_eq!(reload.len(), 4);
    assert!(reload.is_sorted_by(|a, b| a.0 < b.0) && reload[3].0 < 1.5);
}

#[test]
fn a_muted_game_reports_what_it_would_have_played() {
    let mut game = audio();
    let (ready, missing) = (0x2d70_0001, 0x2d70_0002);
    game.sounds.insert(ready, Slot::Ready(decoded(ready)));
    game.sounds.insert(missing, Slot::Missing);
    let events =
        [ready, ready, missing].map(|sound| SoundEvent::everywhere(Cue::Resource { sound }));
    game.play(&events, &[EARS], None);
    let evidence = game.evidence();
    assert_eq!((evidence.started, evidence.silent), (2, 1));
    let cue = evidence.cues["Resource 0x2d700001"];
    assert_eq!((cue.events, cue.source), (2, 2));
    assert_eq!(evidence.sounds["0x2d700001"].triggered, 2);
    assert_eq!(evidence.sounds["0x2d700002"].triggered, 1);
}

#[test]
fn a_sound_missing_from_the_last_levels_banks_is_asked_for_again() {
    let mut game = audio();
    let sound = 0x2d70_0001;
    let missing = |epoch| Reply::Sound {
        sound,
        epoch,
        program: Err(anyhow::anyhow!("absent")),
    };
    game.sounds.insert(sound, Slot::Loading);
    game.library.use_banks(vec![0x2d50_1234]);
    game.accept(missing(0));
    assert!(matches!(game.sounds[&sound], Slot::Loading));
    game.accept(missing(1));
    assert!(matches!(game.sounds[&sound], Slot::Missing));
}

/// The authored bank whose one sound leads to a stream's record.
fn track(sound: u32) -> Slot {
    let mut bytes = programmed_bank(sound);
    let record = 0xb00;
    put(&mut bytes, record, 0x2d40_21c5);
    put(&mut bytes, 0x904, record as u32 - 0x904);
    let bank = Bank::read(&bytes, 0x2d50_0001, Budget::default()).unwrap();
    let source = bank.find_sound(sound).unwrap().unwrap();
    Slot::Ready(Program::decode(bank, source, [2., 30.]).unwrap())
}

#[test]
fn a_background_track_starts_once_and_another_takes_over() {
    let mut game = audio();
    let [first, second] = [0x2d70_1009, 0x2d70_2458];
    for sound in [first, second] {
        game.sounds.insert(sound, track(sound));
    }
    let mut change = |sound| {
        game.play(&[SoundEvent::everywhere(Cue::Music { sound })], &[], None);
        // Starts the track without giving its reader time to fail.
        if let Track::Waiting(_) = game.track {
            game.update(None);
        }
        (
            game.streams
                .reports
                .get(&0x2d40_21c5)
                .map_or(0, |r| r.started),
            game.track,
        )
    };
    assert_eq!(change(first), (1, Track::Settled(first)));
    assert_eq!(change(first), (1, Track::Settled(first)));
    assert_eq!(change(second), (2, Track::Settled(second)));
    assert_eq!(change(NO_SOUND), (2, Track::None));
    assert!(game.streams.live().is_empty());
    assert_eq!(game.evidence().music.len(), 3);
}
