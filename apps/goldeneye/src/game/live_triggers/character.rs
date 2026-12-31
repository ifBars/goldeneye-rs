//! The characters `Actor12` triggers spawn. The triggers decide when one
//! exists; whoever plays them reports back what happened.
use std::collections::HashMap;

use ge_core::mission::triggers::{TriggerId, runtime::ItemHandle};

/// What a pass wants done, in order.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::game) enum CharacterOrder {
    Spawn {
        trigger: TriggerId,
        /// Row number in the source map.
        row: u16,
        position: [f32; 3],
        /// Radians, as the map stores it.
        yaw: f32,
    },
    /// Its trigger was removed or disabled, or the player went far away.
    Remove(TriggerId),
    /// Message 0x9d: go for the player.
    FacePlayer(TriggerId),
    /// Play this animation mode, `0900xxxx`.
    Mode(TriggerId, u32),
    /// Change to this animation bank, `5470xxxx`.
    Bank(TriggerId, u32),
    /// Follow a path, `0b00xxxx`. `from` is taken to be the point to start at.
    Path {
        trigger: TriggerId,
        path: u32,
        from: u32,
    },
    /// Go to this place and do what it says.
    Use(TriggerId, SmartObject),
}

/// A place where a character does something, as its row (kind a4) describes it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::game) struct SmartObject {
    /// Its own trigger. The place can be used while this is active.
    pub place: TriggerId,
    pub position: [f32; 3],
    /// Radians, as the map stores it.
    pub yaw: f32,
    pub radius: f32,
    /// `5280000N`. Type 3 is for the helicopter boss.
    pub sort: u32,
    /// Animation modes, `0900xxxx`.
    pub modes: [u32; 2],
    pub options: u32,
    /// `0b00xxxx`, or zero.
    pub path: u32,
}

/// What a living character did since the last pass.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(not(test), expect(dead_code, reason = "The enemies will send these."))]
pub(in crate::game) enum CharacterReport {
    Moved([f32; 3]),
    /// A script event of its trigger, with the state it is about,
    /// which only 0x10c passes on.
    Event {
        event: u32,
        word: u32,
    },
    /// It no longer exists. Report a death's event first: this ends the
    /// trigger's script.
    Gone,
}

pub(super) struct Character {
    pub item: ItemHandle,
    pub position: [f32; 3],
    /// How visible it is, from 1 to 0, once the player has left.
    pub fade: f32,
}

#[derive(Default)]
pub(super) struct Characters {
    /// Somebody carries the orders out. Without them no spawn succeeds.
    pub served: bool,
    pub living: HashMap<TriggerId, Character>,
    pub orders: Vec<CharacterOrder>,
    pub reports: Vec<(TriggerId, CharacterReport)>,
    pub spawned: u64,
}

impl Characters {
    /// Forgets a living character and asks for its removal.
    pub fn remove(&mut self, trigger: TriggerId) -> bool {
        let lived = self.living.remove(&trigger).is_some();
        if lived {
            self.orders.push(CharacterOrder::Remove(trigger));
        }
        lived
    }
}
