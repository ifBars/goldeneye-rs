//! Player intake of one `XNetUserCommand` (the 0x40-byte record built by the
//! controller generator `801ca8b0`), reconstructed from `80108350(player,
//! command)`. Static SJBE52 revision-zero evidence; synthetic tests only.
//!
//! The command's four stick pairs are copied to player +0x500..+0x51c and
//! three of them get a polar form with a dead zone: pair A (+0x08, raw stick)
//! → +0x558/+0x55c, pair B (+0x10, smoothed stick) → +0x560/+0x564 and pair D
//! (+0x20) → +0x568/+0x56c. Pair B is the MOVE input: `8010c880` turns
//! +0x560/+0x564 into the local velocity and `8013aa00`/`8010a260` test it for
//! "forward within 45°". Pair C (+0x18) is the aim pointer, consumed through
//! player virtual +0x1b8 (not reconstructed here).
use anyhow::{Result, ensure};

/// `806eeb94`: magnitudes at or below this are zero.
const DEAD_ZONE: f32 = 0.25;
/// `806eeb8c` / `806eeb90`: full-magnitude thresholds. Pairs A and B use 0.7
/// when the look layout (`80107a40` → `801c8530`) is 2 or 3; pair D always 1.
const FULL: f32 = 1.0;
const FULL_LAYOUT: f32 = f32::from_bits(0x3f33_3333);
/// `806eeb98`: squared lengths at or below this skip the root (magnitude 0).
const EPSILON: f32 = f32::from_bits(0x3400_0000);

/// The command fields the intake copies (offsets within the record).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Command {
    /// +0x08/+0x0c raw stick (pair A).
    pub raw: [f32; 2],
    /// +0x10/+0x14 smoothed stick (pair B, move).
    pub movement: [f32; 2],
    /// +0x18/+0x1c aim pointer (pair C).
    pub aim: [f32; 2],
    /// +0x20/+0x24 (pair D).
    pub look: [f32; 2],
    pub word28: f32,
    /// +0x2c command step.
    pub step: f32,
    pub flags: [u8; 3],
    /// +0x34/+0x38 button words.
    pub buttons: [u32; 2],
    pub word3c: u32,
}

/// Polar form of one pair.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Polar {
    /// atan2(x, y): zero points along +y, positive toward +x.
    pub angle: f32,
    /// Dead-zone remapped length in [0, 1].
    pub magnitude: f32,
}

/// Player fields written by the polar step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Intake {
    /// Player +0x500..+0x51c after the optional zeroing.
    pub raw: [f32; 2],
    pub movement: [f32; 2],
    pub aim: [f32; 2],
    pub look: [f32; 2],
    /// +0x558/+0x55c.
    pub raw_polar: Polar,
    /// +0x560/+0x564: the move direction and strength.
    pub movement_polar: Polar,
    /// +0x568/+0x56c.
    pub look_polar: Polar,
}

/// Inputs outside the command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Context {
    /// `80107a40(player)`; 2 or 3 lowers the A/B full threshold to 0.7.
    pub look_layout: u32,
    /// Byte `806eba74` (r13−0x550c): zero all four pairs before the polar step.
    pub zero_sticks: bool,
}

/// The polar section of `80108350` (from `801086c8`). The aim-pointer branch
/// before it (player virtual +0x1b8 and the 0x548..0x554 writes) is not
/// modelled; the pairs it reads are passed through unchanged.
pub fn intake(command: &Command, context: Context) -> Result<Intake> {
    let mut pairs = [command.raw, command.movement, command.aim, command.look];
    for pair in &pairs {
        ensure!(
            pair.iter().all(|v| v.is_finite()),
            "unsupported nonfinite stick value"
        );
    }
    if context.zero_sticks {
        pairs = [[0.0; 2]; 4];
    }
    let full = if matches!(context.look_layout, 2 | 3) {
        FULL_LAYOUT
    } else {
        FULL
    };
    Ok(Intake {
        raw: pairs[0],
        movement: pairs[1],
        aim: pairs[2],
        look: pairs[3],
        raw_polar: polar(pairs[0], full),
        movement_polar: polar(pairs[1], full),
        look_polar: polar(pairs[3], FULL),
    })
}

/// One pair: MSL atan2 (`804a74f4`, host stand-in) of (x, y), then the length
/// via frsqrte plus one Newton step (host sqrt stand-in, unverified below the
/// last few ulps), then the dead-zone remap.
pub fn polar([x, y]: [f32; 2], full: f32) -> Polar {
    let angle = f64::from(x).atan2(f64::from(y)) as f32;
    let squared = x * x + y * y;
    let length = if squared > EPSILON {
        squared.sqrt()
    } else {
        0.0
    };
    let magnitude = if length <= DEAD_ZONE {
        0.0
    } else if length >= full {
        1.0
    } else {
        0.0 + ((length - DEAD_ZONE) / (full - DEAD_ZONE)) * 1.0
    };
    Polar { angle, magnitude }
}

#[cfg(test)]
mod tests;
