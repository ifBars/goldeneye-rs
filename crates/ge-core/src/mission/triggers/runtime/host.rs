//! The narrow boundary between trigger rules and the rest of the game. Queries
//! return `None` when the host cannot answer; effects return `Unavailable`.
//! Either stops the trigger operation with a pending reason.

use super::Message;
use crate::mission::triggers::{AnimatorId, AnimatorRequest, TriggerId};

/// Identity of an item attached to a trigger (the original's +0xc pointer).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ItemHandle(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Applied {
    Done,
    Unavailable,
}

/// Result of a tutorial hint request made through the local user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HintOutcome {
    /// The local user exists and the hint call ran.
    Done,
    /// No local user: the original skips the call.
    NoLocalUser,
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimatorStart {
    /// The map data lookup failed. The original returns and keeps any old
    /// animator.
    MapDataMissing,
    Created(AnimatorId),
    /// Allocation or construction failed after the old animator was released.
    CreateFailed,
    Unavailable,
}

/// Attached-item operations. Each variant names the original routine whose
/// item-side effects the host must perform in full.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AttachedOp {
    /// Base-handler item reactions for this message (the component key slots,
    /// the 3..=0xc selection, 0x76/0x77 flags). Reply `KeyMatched` when the
    /// item's key word equals the message.
    Message(Message),
    /// Generic enter: create the attached item from a nonzero model token.
    /// `variant` is `None` when the map default applies.
    Spawn { model: u32, variant: Option<u32> },
    /// Generic active update with header 0x20.
    Hide,
    /// Generic active update with header 0x40.
    Wake,
    /// Distance fade with the alpha already computed by [`super::fade_alpha`].
    Fade { alpha: f32 },
    /// Common exit, before child exits: unlink the item's lists.
    Detach,
    /// Common exit, after child exits: mark the item for deferred deletion.
    Release,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttachedOutcome {
    Done,
    KeyMatched,
    Spawned(ItemHandle),
    NotSpawned,
    Unavailable,
}

/// Objective command family (ops 0..=3 set state, 0x7f resets all). No
/// reconstructed handler in the trigger core issues it yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ObjectiveCommand {
    pub op: u8,
    pub key_raw: u32,
}

/// Inputs read by trigger rules.
pub trait Environment {
    /// The point the inside test measures from (an application-owned vector;
    /// its writer is not yet identified).
    fn reference_point(&mut self) -> Option<[f32; 3]>;
    /// Room visibility gate. `attached` is the trigger's attached item, whose
    /// own room pair the original consults when that item is room-tracked.
    fn room_visible(
        &mut self,
        trigger: TriggerId,
        room: u16,
        attached: Option<ItemHandle>,
    ) -> Option<bool>;
    /// Shape gate for triggers whose property mask has a shape selector.
    fn shape_contains(&mut self, trigger: TriggerId, point: [f32; 3]) -> Option<bool>;
    /// The application byte that suppresses Generic exit sounds.
    fn sound_muted(&mut self) -> Option<bool>;
    /// Raw provider value for a sound resource (the variant source).
    fn sound_variant(&mut self, resource: u32) -> Option<u32>;
}

/// Side effects requested by trigger rules.
pub trait Effects {
    fn play_sound(&mut self, trigger: TriggerId, resource: u32, index: i32) -> Applied;
    fn show_tutorial_hint(&mut self, token: u32) -> HintOutcome;
    /// The follow-up call the original makes after showing a hint when the
    /// local user exists. Its identity is unresolved.
    fn after_tutorial_hint(&mut self) -> Applied;
    fn hide_tutorial_hint(&mut self, token: u32) -> HintOutcome;
    fn start_animator(&mut self, request: AnimatorRequest) -> AnimatorStart;
    fn animator_signal(&mut self, animator: AnimatorId, code: u32) -> Applied;
    fn animator_message(&mut self, animator: AnimatorId, channel: u32, message: Message)
    -> Applied;
    fn destroy_animator(&mut self, animator: AnimatorId) -> Applied;
    fn attached(
        &mut self,
        trigger: TriggerId,
        item: Option<ItemHandle>,
        op: AttachedOp,
    ) -> AttachedOutcome;
    fn objective_command(&mut self, _trigger: TriggerId, _command: ObjectiveCommand) -> Applied {
        Applied::Unavailable
    }
    /// The level-change request (next level hash and flag).
    fn level_change(&mut self, _trigger: TriggerId, _next_level: u32, _flag: u32) -> Applied {
        Applied::Unavailable
    }
}

pub trait Host: Environment + Effects {}
impl<T: Environment + Effects> Host for T {}
