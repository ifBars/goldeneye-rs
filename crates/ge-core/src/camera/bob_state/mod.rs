//! Per-update view bob and dip state (0x80138900, called from the PlayerNew
//! update at 0x80131e9c) and its constructor values (0x8012f050). The state
//! feeds [`ViewBob`], which the eye producer applies.
//!
//! The five posture presets come from the player tuning table at 0x80574548
//! (+0x00/+0x0c/+0x18/+0x24/+0x30); they are supplied data, not constants of
//! this rule set. Posture bytes and the per-update step belong to the player
//! movement owner.
use super::bob::ViewBob;

/// Player fields +0xeb0..+0xed0.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BobState {
    /// +0xeb0.
    pub horizontal: f32,
    /// +0xeb4.
    pub vertical: f32,
    /// +0xeb8.
    pub gain: f32,
    /// +0xebc, kept in [0, 1) by `fmod`.
    pub phase: f32,
    /// +0xec0.
    pub gain_scale: f32,
    /// +0xec4 (initialized with +0xec0; not read by the update).
    pub gain_scale_initial: f32,
    /// Byte +0xec8.
    pub dip_active: bool,
    /// +0xecc.
    pub dip_phase: f32,
    /// +0xed0: nonzero while the dip is rising.
    pub dip_rising: f32,
}

/// Supplied tuning presets (x = horizontal, y = vertical, z = gain).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BobPresets {
    /// +0x00: default posture.
    pub standing: [f32; 3],
    /// +0x0c: byte +0xc54 set, +0xd00 clear.
    pub c54: [f32; 3],
    /// +0x18: +0xd00 set, +0xc54 clear.
    pub d00: [f32; 3],
    /// +0x24: both +0xc54 and +0xd00 set.
    pub c54_d00: [f32; 3],
    /// +0x30: byte +0xe59 set (overrides the others).
    pub e59: [f32; 3],
}

/// Initialized small-data globals read by the update.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BobGlobals {
    /// 0x806e949d.
    pub enabled: bool,
    /// 0x806e947c: divisor of the posture phase rates.
    pub rate_divisor: f32,
    /// 0x806e9480: +0xd00 only.
    pub d00_rate: f32,
    /// 0x806e9484: +0xc54 only.
    pub c54_rate: f32,
    /// 0x806e9488: +0xc54 and +0xd00.
    pub c54_d00_rate: f32,
    /// 0x806e94a8: dip rise duration.
    pub dip_rise: f32,
    /// 0x806e94ac: dip fall duration.
    pub dip_fall: f32,
}

impl BobGlobals {
    pub fn initial() -> Self {
        Self {
            enabled: true,
            rate_divisor: f32::from_bits(0x4086_6666),
            d00_rate: f32::from_bits(0x4026_6666),
            c54_rate: f32::from_bits(0x400c_cccd),
            c54_d00_rate: f32::from_bits(0x3ff3_3333),
            dip_rise: f32::from_bits(0x3e19_999a),
            dip_fall: f32::from_bits(0x3e80_0000),
        }
    }
}

/// Player inputs owned by movement/state code.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BobPosture {
    /// Signed byte +0xe59 nonzero.
    pub e59: bool,
    /// Signed byte +0xc54 nonzero.
    pub c54: bool,
    /// Signed byte +0xd00 nonzero.
    pub d00: bool,
    /// +0x99c.
    pub speed_scale: f32,
    /// Word +0x704; 2 or 3 drives the gain scale toward one.
    pub state_704: u32,
    /// +0x578: per-update step.
    pub step: f32,
}

/// Constructor values (0x8012f050).
pub fn initial_bob_state(presets: &BobPresets) -> BobState {
    BobState {
        horizontal: presets.standing[0],
        vertical: presets.standing[1],
        gain: presets.standing[2],
        phase: 0.0,
        gain_scale: 1.0,
        gain_scale_initial: 1.0,
        dip_active: false,
        dip_phase: 0.0,
        dip_rising: 1.0,
    }
}

fn ordered_at_least(a: f32, b: f32) -> bool {
    matches!(
        a.partial_cmp(&b),
        Some(std::cmp::Ordering::Greater | std::cmp::Ordering::Equal)
    )
}

/// 0x80104a60 / 0x80104bf0: move `current` toward `target` by `step`,
/// landing exactly on the target once the step covers the difference.
fn approach(current: f32, target: f32, step: f32) -> f32 {
    let difference = target - current;
    if ordered_at_least(step, difference.abs()) {
        target
    } else if ordered_at_least(difference, 0.0) {
        current + step
    } else {
        current - step
    }
}

fn update_dip(state: &mut BobState, step: f32, globals: &BobGlobals) {
    if !state.dip_active {
        return;
    }
    // `fcmpu ... beq`: only an ordered zero takes the falling branch (NaN
    // compares unequal and keeps rising).
    if state.dip_rising != 0.0 {
        state.dip_phase += step / globals.dip_rise;
        if !matches!(
            state.dip_phase.partial_cmp(&1.0),
            Some(std::cmp::Ordering::Less | std::cmp::Ordering::Equal)
        ) {
            state.dip_phase = 1.0;
            state.dip_rising = 0.0;
        }
    } else {
        state.dip_phase -= step / globals.dip_fall;
        if !ordered_at_least(state.dip_phase, 0.0) {
            state.dip_active = false;
            state.dip_phase = 0.0;
            state.dip_rising = 1.0;
        }
    }
}

/// One 0x80138900 update.
pub fn update_bob_state(
    state: &BobState,
    posture: &BobPosture,
    presets: &BobPresets,
    globals: &BobGlobals,
) -> BobState {
    let mut next = *state;
    let step = posture.step;
    update_dip(&mut next, step, globals);
    if !globals.enabled {
        return next;
    }
    let preset = if posture.e59 {
        presets.e59
    } else if posture.c54 {
        if posture.d00 {
            presets.c54_d00
        } else {
            presets.c54
        }
    } else if posture.d00 {
        presets.d00
    } else {
        presets.standing
    };
    let half = f32::from_bits(0x3f00_0000);
    next.horizontal = approach(next.horizontal, preset[0], half * step);
    next.vertical = approach(next.vertical, preset[1], half * step);
    next.gain = approach(next.gain, preset[2], half * step);

    let rate = if posture.e59 {
        1.0
    } else if globals.rate_divisor == 0.0 {
        0.0
    } else if posture.c54 {
        let numerator = if posture.d00 {
            globals.c54_d00_rate
        } else {
            globals.c54_rate
        };
        numerator / globals.rate_divisor
    } else if posture.d00 {
        globals.d00_rate / globals.rate_divisor
    } else {
        1.0
    };
    let multiplier = if posture.e59 { 2.0 } else { 1.5 };
    let advance = rate * posture.speed_scale * multiplier;
    let phase = next.phase + step * advance;
    // Wide fmod against 1.0 (host remainder; exact for finite inputs).
    next.phase = (f64::from(phase) % 1.0) as f32;

    let target = if posture.state_704.wrapping_sub(2) <= 1 {
        1.0
    } else {
        0.0
    };
    next.gain_scale = approach(next.gain_scale, target, f32::from_bits(0x3fc0_0000) * step);
    next
}

/// Fields read by the view bob from this state (lane-C [`ViewBob`]).
pub fn view_bob(
    state: &BobState,
    posture: &BobPosture,
    globals: &BobGlobals,
    dip_scale: f32,
) -> ViewBob {
    ViewBob {
        enabled: globals.enabled,
        scale: posture.speed_scale,
        horizontal: state.horizontal,
        vertical: state.vertical,
        gain: state.gain,
        phase: state.phase,
        gain_scale: state.gain_scale,
        dip_active: state.dip_active,
        dip_phase: state.dip_phase,
        dip_scale,
    }
}

#[cfg(test)]
mod tests;
