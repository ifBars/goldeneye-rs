//! Small authored noises for cues whose source sound is not identified yet.
//! Entirely synthetic: no game audio is imitated or embedded.
use ge_core::sound::{Cue, Range};

use super::program::Program;
use crate::frontend_audio::Pcm;

const RATE: u32 = 32_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Kind {
    Shot,
    Click,
    Reload,
    WorldHit,
    PlayerHit,
    Respawn,
    Footstep,
    Land,
    Pickup,
    MatchStart,
    MatchEnd,
}

/// One burst: noise and a falling tone, both dying away.
struct Burst {
    start: f32,
    decay: f32,
    noise: f32,
    /// Low-pass strength from 0 (bright) towards 1 (dull).
    dull: f32,
    tone: f32,
    pitch: f32,
    /// Pitch lost over one decay time, as a fraction.
    drop: f32,
}

const fn noise(start: f32, decay: f32, level: f32, dull: f32) -> Burst {
    Burst {
        start,
        decay,
        noise: level,
        dull,
        tone: 0.,
        pitch: 0.,
        drop: 0.,
    }
}

const fn tone(start: f32, decay: f32, level: f32, pitch: f32, drop: f32) -> Burst {
    Burst {
        start,
        decay,
        noise: 0.,
        dull: 0.,
        tone: level,
        pitch,
        drop,
    }
}

impl Kind {
    /// `None` where the original is silent too (a weapon switch, a local
    /// player's death) and for sounds the game data names.
    pub fn of(cue: Cue) -> Option<Self> {
        Some(match cue {
            Cue::Shot { .. } => Self::Shot,
            Cue::DryFire { .. } => Self::Click,
            Cue::Reload { .. } => Self::Reload,
            Cue::WorldHit => Self::WorldHit,
            Cue::PlayerHit => Self::PlayerHit,
            Cue::Respawn => Self::Respawn,
            Cue::Footstep { .. } => Self::Footstep,
            Cue::Land { .. } => Self::Land,
            Cue::Pickup { .. } | Cue::PickupAmmunition { .. } => Self::Pickup,
            Cue::MatchStart => Self::MatchStart,
            Cue::MatchEnd => Self::MatchEnd,
            Cue::PlayerDeath
            | Cue::WeaponSwitch { .. }
            | Cue::Resource { .. }
            | Cue::Music { .. }
            | Cue::StopResource { .. }
            | Cue::MatchClock => return None,
        })
    }

    pub fn program(self) -> Program {
        let bursts: &[Burst] = match self {
            Self::Shot => &[
                noise(0., 0.05, 0.7, 0.2),
                noise(0., 0.16, 0.3, 0.8),
                tone(0., 0.07, 0.5, 150., 0.6),
            ],
            Self::Click => &[noise(0., 0.006, 0.3, 0.1)],
            Self::Reload => &[
                noise(0., 0.012, 0.3, 0.3),
                noise(0.35, 0.02, 0.35, 0.5),
                noise(0.7, 0.01, 0.4, 0.2),
            ],
            Self::WorldHit => &[noise(0., 0.02, 0.35, 0.4)],
            Self::PlayerHit => &[noise(0., 0.03, 0.4, 0.8), tone(0., 0.05, 0.4, 110., 0.4)],
            Self::Respawn => &[tone(0., 0.12, 0.2, 440., 0.), tone(0.1, 0.2, 0.2, 660., 0.)],
            Self::Footstep => &[noise(0., 0.025, 0.25, 0.9)],
            Self::Land => &[noise(0., 0.06, 0.4, 0.92)],
            Self::Pickup => &[
                tone(0., 0.05, 0.2, 700., 0.),
                tone(0.07, 0.09, 0.2, 1050., 0.),
            ],
            Self::MatchStart => &[
                tone(0., 0.3, 0.25, 330., 0.),
                tone(0.25, 0.5, 0.25, 495., 0.),
            ],
            Self::MatchEnd => &[
                tone(0., 0.3, 0.25, 495., 0.),
                tone(0.25, 0.6, 0.25, 330., 0.),
            ],
        };
        let (minimum, maximum) = match self {
            Self::Shot => (4., 90.),
            Self::Footstep | Self::Click => (1., 14.),
            _ => (2., 35.),
        };
        let range = Range {
            minimum,
            maximum,
            shape: 0.,
        };
        let pcm = Pcm {
            samples: render(bursts).into(),
            rate: RATE,
            channels: 1,
        };
        Program::single(pcm, Some(range))
    }
}

fn render(bursts: &[Burst]) -> Vec<i16> {
    let length = |burst: &Burst| burst.start + burst.decay * 6.;
    let seconds = bursts.iter().map(length).fold(0., f32::max);
    let mut mix = vec![0_f32; (seconds * RATE as f32) as usize];
    let mut random = 0x1234_5678_u32;
    for burst in bursts {
        let start = (burst.start * RATE as f32) as usize;
        let mut smoothed = 0.;
        let mut phase = 0_f32;
        for (index, sample) in mix.iter_mut().skip(start).enumerate() {
            let age = index as f32 / RATE as f32 / burst.decay;
            let fade = (-age).exp();
            // xorshift32
            random ^= random << 13;
            random ^= random >> 17;
            random ^= random << 5;
            let white = random as f32 / u32::MAX as f32 * 2. - 1.;
            smoothed += (white - smoothed) * (1. - burst.dull);
            phase += burst.pitch * (1. - burst.drop * age.min(1.)) / RATE as f32;
            let ring = (phase * std::f32::consts::TAU).sin();
            // Smoothing also quietens noise; the root restores some of it.
            let hiss = smoothed / (1. - burst.dull).sqrt();
            *sample += fade * (burst.noise * hiss + burst.tone * ring);
        }
    }
    mix.into_iter()
        .map(|value| (value.clamp(-1., 1.) * 32_767.) as i16)
        .collect()
}
