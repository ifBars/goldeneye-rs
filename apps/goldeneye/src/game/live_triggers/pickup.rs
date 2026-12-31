//! Guns placed in the level, given to the player by `Range27` triggers.
//!
//! The rules are `ge_core::combat::take_placed`'s. The trigger keeps the
//! remaining rounds in its own words, as the original does.
use super::Offer;
use ge_core::{
    combat::{
        Ammo, Arsenal, Ground, Gun, GunId, Reach, Taken, WeaponSpec, random_fill, take_placed,
    },
    mission::{
        trigger_handlers::{PickupState, range27},
        triggers::TriggerId,
    },
};

/// Numeric3: the rounds are drawn at random.
const RANDOM_FILL: u32 = 0x1000_0000;
/// Rounds word of a gun that never runs dry.
const UNLIMITED: u32 = 999_999;
/// The share of its rounds a randomly filled gun holds. The original reads it
/// from the weapon's row; this is what ordinary guns have there.
const SHARE: [f32; 2] = [0.25, 0.5];

/// What the first player brings to a pass.
pub(in crate::game) struct Hands<'a> {
    pub guns: &'a mut Arsenal,
    /// Where a swapped gun falls.
    pub ground: &'a mut Ground,
    pub use_pressed: bool,
    /// What the pass did, for the HUD.
    pub taken: Taken,
    /// A button or door in reach, which has Use before any gun.
    pub offer: Option<Offer>,
}

/// The gun a trigger holds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::game) struct Placed {
    pub inventory_key: u32,
    /// What the trigger is authored with.
    pub attachments: u32,
    pub spec: WeaponSpec,
}

impl Hands<'_> {
    /// The take routine `800c8270` for one frame in reach of `placed`.
    pub(super) fn take(
        &mut self,
        trigger: TriggerId,
        placed: &Placed,
        attachments: u32,
        mut state: PickupState,
        position: [f32; 3],
    ) -> PickupState {
        let spec = placed.spec;
        if state.flags & RANDOM_FILL != 0 {
            let ammo = random_fill(spec.magazine, spec.reserve, SHARE, rolls(trigger));
            state.flags &= !RANDOM_FILL;
            state.stock[..2].copy_from_slice(&[ammo.magazine, ammo.reserve]);
        }
        let id = GunId {
            inventory_key: placed.inventory_key,
            attachments,
        };
        // More rounds than the gun holds are cut to a full gun.
        let ammo = Ammo {
            magazine: state.stock[0],
            reserve: state.stock[1],
        };
        let Ok(gun) = Gun::with_ammo(id, spec, ammo) else {
            return state;
        };
        let reach = Reach {
            position,
            use_pressed: self.use_pressed,
        };
        let (taken, left) = take_placed(gun, self.guns, self.ground, reach);
        if taken != Taken::Nothing {
            self.taken = taken;
        }
        match left {
            None => state.flags |= range27::TAKEN,
            Some(left) if matches!(taken, Taken::Ammunition(_)) => {
                let ammo = left.ammo();
                state.stock[..2].copy_from_slice(&[ammo.magazine, ammo.reserve]);
            }
            Some(_) => {}
        }
        state
    }

    /// Whether the gun in hand is up and one of `keys`.
    pub(super) fn holds(&self, keys: &[u32]) -> bool {
        !self.guns.switching()
            && self
                .guns
                .held()
                .is_some_and(|gun| keys.contains(&gun.id().inventory_key))
    }
}

pub(super) fn unlimited(state: PickupState) -> bool {
    state.stock[..2].contains(&UNLIMITED)
}

/// Two numbers from 0 to 1 that depend on the trigger only (SplitMix64). They
/// are the host's own and leave the original's random sequence alone.
fn rolls(trigger: TriggerId) -> [f32; 2] {
    let mut x = trigger.get().wrapping_mul(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^= x >> 31;
    [x >> 40, x & 0xff_ffff].map(|bits| bits as f32 / 0x100_0000 as f32)
}
