//! What a Range0c or Range82 offers for a press of Use (`80031730`,
//! `800324c0`). The host asks each frame for the ranges that refreshed, offers
//! the nearest one and sends what [`UsePoint`] says on a press. Numerics 2 and
//! 5 are the constructors' distances, as f32.

/// Numeric3: the press goes to the trigger itself as messages.
const MESSAGES: u32 = 0x4;
/// Numeric3: the press posts event 0x105 to the trigger's script.
const EVENT: u32 = 0x10;
/// Numeric3: the player must stand behind the trigger and look along it.
const FACING: u32 = 0x200;
/// Numeric1's low half for "nothing", next to zero.
const NO_ACTION: u16 = 0x7f;

/// Numeric6 of a Range82: locked. Message 0xa5 clears it.
pub const LOCKED: u32 = 0x1;
/// Numeric6 of a Range82: opens for an enemy in reach. Which bit does so is
/// not separated.
const ENEMIES: u32 = 0xc;

/// A range that can be used now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UsePoint {
    position: [f32; 3],
    /// Radians about the upright axis; zero looks along +z.
    yaw: f32,
    reach: f32,
    facing: bool,
    pub messages: bool,
    pub event: bool,
}

impl UsePoint {
    /// Reads a Range0c's numerics; `None` when it offers nothing. The caller
    /// checks the disabled bit.
    pub fn button(numeric: &[u32; 16], position: [f32; 3], yaw: f32) -> Option<Self> {
        let action = numeric[1] as u16;
        if action == 0 || action == NO_ACTION {
            return None;
        }
        Self::door(numeric, position, yaw)
    }

    /// The same for a Range82, whose action is not read. Whether the door is
    /// open or locked is the caller's to check.
    pub fn door(numeric: &[u32; 16], position: [f32; 3], yaw: f32) -> Option<Self> {
        if numeric[3] & super::range::TOGGLE != 0 {
            return None;
        }
        let (messages, event) = (numeric[3] & MESSAGES != 0, numeric[3] & EVENT != 0);
        if !messages && !event {
            return None;
        }
        Some(Self {
            position,
            yaw,
            reach: f32::from_bits(numeric[2]),
            facing: numeric[3] & FACING != 0,
            messages,
            event,
        })
    }

    /// The distance to a player who may use it. `None` for everybody else.
    pub fn offered(&self, player: [f32; 3], yaw: f32) -> Option<f32> {
        let distance = distance(self.position, player);
        let faces = !self.facing || (self.behind(player) && (yaw - self.yaw).cos() >= 0.);
        (distance <= self.reach && faces).then_some(distance)
    }

    /// Whether the player is on the side the trigger looks away from.
    pub fn behind(&self, player: [f32; 3]) -> bool {
        behind(self.position, self.yaw, player)
    }
}

/// Whether the player is behind a row that looks along `yaw`, or beside it.
/// Height does not count.
pub fn behind(position: [f32; 3], yaw: f32, player: [f32; 3]) -> bool {
    let (x, z) = yaw.sin_cos();
    (position[0] - player[0]) * x + (position[2] - player[2]) * z >= 0.
}

/// Whether a door that is not locked opens for an enemy standing here.
pub fn opens_for_enemy(numeric: &[u32; 16], position: [f32; 3], enemy: [f32; 3]) -> bool {
    numeric[6] & ENEMIES != 0 && distance(position, enemy) <= f32::from_bits(numeric[2])
}

/// Whether an open door closes behind a player this far away.
pub fn closes_behind(numeric: &[u32; 16], position: [f32; 3], player: [f32; 3]) -> bool {
    distance(position, player) >= f32::from_bits(numeric[5])
}

fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    let [x, y, z]: [f32; 3] = std::array::from_fn(|i| a[i] - b[i]);
    (x * x + y * y + z * z).sqrt()
}
