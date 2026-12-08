//! Per-actor turn settings record (actor virtual `+0x1d4`, `8012a570` for the
//! player actor class).
//!
//! The record has nine floats and one byte. Two consumers are known:
//!
//! - the turn update (`8010c880`) scales fields 6 and 7 into the yaw/pitch
//!   rate pair (see [`turn_rate`]);
//! - the pointer filter uses field 8 as its smoothing fraction.
//!
//! The other fields are kept raw; their consumers are not identified.
//!
//! The player copies two sets from its profile: an unaimed set (player
//! `+0x168`, `801cdc30`) and an aimed set (`+0x190`, `801cde70`). On
//! dual-analog play fields 6 and 7 come from a different profile pair.
use serde::{Deserialize, Serialize};

/// Field 6 is multiplied by this in the turn update (`806eec04`).
pub const TURN_RATE_SCALE_X: f32 = f32::from_bits(0x3ed3_3333);
/// Field 7 is multiplied by this in the turn update (`806eec08`).
pub const TURN_RATE_SCALE_Y: f32 = f32::from_bits(0x3f05_c28f);
/// Field 3 value written by the pointer-mode override (`806eedf0`).
pub const POINTER_OVERRIDE_FIELD3: f32 = f32::from_bits(0x3f81_47ae);

/// One turn settings record.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TurnSettings {
    pub fields: [f32; 9],
    pub byte: u8,
}

impl TurnSettings {
    /// Constants the provider writes when the actor has no player input
    /// owner and is not aiming.
    pub const UNAIMED_FALLBACK: Self = Self {
        fields: [
            f32::from_bits(0x3ecc_cccd),
            0.5,
            1.0,
            1.0,
            f32::from_bits(0x3d75_c28f),
            f32::from_bits(0x3d4c_cccd),
            0.75,
            f32::from_bits(0x3e99_999a),
            f32::from_bits(0x3ea6_6666),
        ],
        byte: 4,
    };
    /// Constants the provider writes when the actor has no player input
    /// owner and is aiming.
    pub const AIMED_FALLBACK: Self = Self {
        fields: [
            f32::from_bits(0x3f2c_cccd),
            f32::from_bits(0x3f33_3333),
            1.0,
            1.0,
            f32::from_bits(0x3d23_d70a),
            0.0,
            f32::from_bits(0x3e99_999a),
            f32::from_bits(0x3dcc_cccd),
            f32::from_bits(0x3e99_999a),
        ],
        byte: 4,
    };

    /// Turn rate pair the turn update reads (fields 6 and 7).
    pub const fn rate(self) -> [f32; 2] {
        [self.fields[6], self.fields[7]]
    }

    /// Pointer filter smoothing fraction (field 8).
    pub const fn pointer_smoothing(self) -> f32 {
        self.fields[8]
    }
}

/// Profile floats `0xec..=0x148` in source order, kept raw.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ProfileControlFloats {
    pub words: [f32; 24],
}

impl ProfileControlFloats {
    /// First profile offset held.
    pub const BASE: usize = 0xec;

    /// New-profile values written by `8022c160`.
    pub const PROFILE_DEFAULT: Self = Self {
        words: [
            f32::from_bits(0x3ecc_cccd), // 0xec
            0.5,                         // 0xf0
            1.0,                         // 0xf4
            1.0,                         // 0xf8
            0.75,                        // 0xfc
            f32::from_bits(0x3e99_999a), // 0x100
            0.75,                        // 0x104
            f32::from_bits(0x3e99_999a), // 0x108
            f32::from_bits(0x3d75_c28f), // 0x10c
            f32::from_bits(0x3d4c_cccd), // 0x110
            f32::from_bits(0x3f2c_cccd), // 0x114
            f32::from_bits(0x3f33_3333), // 0x118
            1.0,                         // 0x11c
            1.0,                         // 0x120
            f32::from_bits(0x3e99_999a), // 0x124
            f32::from_bits(0x3dcc_cccd), // 0x128
            f32::from_bits(0x3f06_6666), // 0x12c
            f32::from_bits(0x3e4c_cccd), // 0x130
            f32::from_bits(0x3d23_d70a), // 0x134
            0.0,                         // 0x138
            f32::from_bits(0x3ea6_6666), // 0x13c
            f32::from_bits(0x3e99_999a), // 0x140
            0.25,                        // 0x144
            0.75,                        // 0x148
        ],
    };

    /// The float at a profile offset, if held.
    pub fn at(&self, offset: usize) -> Option<f32> {
        if offset < Self::BASE || !(offset - Self::BASE).is_multiple_of(4) {
            return None;
        }
        self.words.get((offset - Self::BASE) / 4).copied()
    }

    fn take(&self, offsets: [usize; 9]) -> [f32; 9] {
        offsets.map(|offset| self.at(offset).unwrap_or(f32::NAN))
    }

    /// The unaimed set (`801cdc30`): profile `0xec, 0xf0, 0xf4, 0xf8, 0x10c,
    /// 0x110`, then `0x104/0x108` on dual-analog or `0xfc/0x100` otherwise,
    /// then `0x13c` and byte `0x15f`.
    pub fn unaimed(&self, dual_analog: bool, byte_15f: u8) -> TurnSettings {
        let (rate_x, rate_y) = if dual_analog {
            (0x104, 0x108)
        } else {
            (0xfc, 0x100)
        };
        TurnSettings {
            fields: self.take([0xec, 0xf0, 0xf4, 0xf8, 0x10c, 0x110, rate_x, rate_y, 0x13c]),
            byte: byte_15f,
        }
    }

    /// The aimed set (`801cde70`): profile `0x114, 0x118, 0x11c, 0x120,
    /// 0x134, 0x138`, then `0x12c/0x130` on dual-analog or `0x124/0x128`
    /// otherwise, then `0x140` and byte `0x15e`.
    pub fn aimed(&self, dual_analog: bool, byte_15e: u8) -> TurnSettings {
        let (rate_x, rate_y) = if dual_analog {
            (0x12c, 0x130)
        } else {
            (0x124, 0x128)
        };
        TurnSettings {
            fields: self.take([
                0x114, 0x118, 0x11c, 0x120, 0x134, 0x138, rate_x, rate_y, 0x140,
            ]),
            byte: byte_15e,
        }
    }
}

/// New-profile values of bytes `0x15e` and `0x15f`.
pub const PROFILE_DEFAULT_SETTINGS_BYTE: u8 = 4;

/// The aimed-rate zoom scale: the actor's zoom value (`+0x71c`) is clamped
/// into `range`, mapped linearly onto `scale` and multiplied into fields 6
/// and 7. Range and scale are globals (`805e04a8..805e04b4`) whose writers
/// are not identified.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ZoomScale {
    pub zoom: f32,
    pub range: [f32; 2],
    pub scale: [f32; 2],
}

impl ZoomScale {
    /// The multiplier. Clamp tests the upper bound first.
    pub fn factor(self) -> f32 {
        let [lo, hi] = self.range;
        let z = if self.zoom >= hi {
            hi
        } else if self.zoom <= lo {
            lo
        } else {
            self.zoom
        };
        let t = (z - lo) / (hi - lo);
        self.scale[0] + t * (self.scale[1] - self.scale[0])
    }
}

/// Inputs to the provider. Predicates whose routines are not reconstructed
/// are `Option`; `None` is reported as pending only if the rule reaches it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TurnSettingsInputs {
    /// Actor aim byte `+0xd00`.
    pub aiming: bool,
    /// Pointer aim mode from `801c8430` (0 without a player input owner).
    pub aim_mode: u8,
    /// `8014c220(actor)`, read only while aiming.
    pub alternate_aim: Option<bool>,
    /// The player input owner's two sets, or `None` when the actor has no
    /// player input owner.
    pub player_sets: Option<PlayerTurnSets>,
    /// Global set used while aiming with `alternate_aim` (`805e0458..`).
    pub alternate_aim_set: Option<TurnSettings>,
    /// Global set used in pointer aim mode 2 while not aiming
    /// (`805e0480..`). Its byte precedes field 8 in storage.
    pub pointer_mode_set: Option<TurnSettings>,
    /// Applied after the player or fallback aimed set.
    pub zoom: Option<ZoomScale>,
    /// Actor virtual `+0x144`.
    pub override_blocked: Option<bool>,
    /// `80107b00(actor)`.
    pub override_exempt: Option<bool>,
}

/// The player input owner's copied sets.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PlayerTurnSets {
    pub unaimed: TurnSettings,
    pub aimed: TurnSettings,
}

/// A provider input that the rule reached but the caller did not supply.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TurnSettingsPending {
    AlternateAim,
    AlternateAimSet,
    PointerModeSet,
    Zoom,
    OverrideBlocked,
    OverrideExempt,
}

/// Runs the provider in source order.
pub fn turn_settings(inputs: TurnSettingsInputs) -> Result<TurnSettings, TurnSettingsPending> {
    let mut settings = if inputs.aiming {
        if inputs
            .alternate_aim
            .ok_or(TurnSettingsPending::AlternateAim)?
        {
            inputs
                .alternate_aim_set
                .ok_or(TurnSettingsPending::AlternateAimSet)?
        } else {
            let mut set = inputs
                .player_sets
                .map_or(TurnSettings::AIMED_FALLBACK, |sets| sets.aimed);
            let factor = inputs.zoom.ok_or(TurnSettingsPending::Zoom)?.factor();
            set.fields[6] *= factor;
            set.fields[7] *= factor;
            set
        }
    } else if inputs.aim_mode == 2 {
        inputs
            .pointer_mode_set
            .ok_or(TurnSettingsPending::PointerModeSet)?
    } else {
        inputs
            .player_sets
            .map_or(TurnSettings::UNAIMED_FALLBACK, |sets| sets.unaimed)
    };

    let blocked = inputs
        .override_blocked
        .ok_or(TurnSettingsPending::OverrideBlocked)?;
    if !blocked {
        let mode_applies = match inputs.aim_mode {
            1 => !inputs.aiming,
            2 => true,
            _ => false,
        };
        if mode_applies
            && !inputs
                .override_exempt
                .ok_or(TurnSettingsPending::OverrideExempt)?
        {
            settings.fields[1] = 1.0;
            settings.fields[3] = POINTER_OVERRIDE_FIELD3;
            settings.fields[5] = 0.0;
            settings.fields[7] = 0.0;
        }
    }
    Ok(settings)
}

/// The turn update's rate pair (`8010c880`): fields 6 and 7 scaled when the
/// actor's look-lock byte `+0xf58` is clear or the pointer aim mode is 2,
/// otherwise zero.
pub fn turn_rate(settings: TurnSettings, look_lock: bool, aim_mode: u8) -> [f32; 2] {
    if !look_lock || aim_mode == 2 {
        let [x, y] = settings.rate();
        [TURN_RATE_SCALE_X * x, TURN_RATE_SCALE_Y * y]
    } else {
        [0.0; 2]
    }
}
