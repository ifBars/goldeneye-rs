//! The narrow boundary between trigger rules and the rest of the game. Queries
//! return `None` when the host cannot answer; effects return `Unavailable`.
//! Either stops the trigger operation with a pending reason.

use std::sync::Arc;

use super::{Message, Work};
use crate::mission::objectives::ObjectiveRegistry;
use crate::mission::trigger_handlers::{KindEffect, KindReply, Occupant, OccupantQuery};
use crate::mission::trigger_scripts::{CreateGate, Program, ScriptQuery};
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

/// The instance a trigger owns at +0x84 is its script VM.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnimatorStart {
    /// The map data lookup failed. The original returns and keeps any old
    /// animator.
    MapDataMissing,
    /// An instance the host runs itself; signals and messages go back to it.
    Created(AnimatorId),
    /// The script program for the requested index. The runtime builds and
    /// runs the VM. `id` must be unique per instance.
    Script {
        id: AnimatorId,
        program: Arc<Program>,
    },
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
    /// The application byte that stops a trigger's exit from writing its flag.
    fn flag_writes_muted(&mut self) -> Option<bool>;
    /// Value of a row's numbered flag (`4200xxxx`), the store scripts use.
    fn flag_value(&mut self, resource: u32) -> Option<u32>;
}

/// Side effects requested by trigger rules.
pub trait Effects {
    fn store_flag(&mut self, trigger: TriggerId, resource: u32, value: i32) -> Applied;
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
}

/// Inputs the per-kind handlers and trigger scripts need beyond the trigger
/// core's own. Every method defaults to unavailable, which stops the operation
/// that needed it, so a host supplies only what it can really answer.
pub trait Services {
    /// Native work with no result, offered at the point the original does it.
    /// `Done` means the host has performed it. `Unavailable` returns it in the
    /// report as a pending request. A host that answers `resource_query` should
    /// perform `ResourceNotify` here, so a later query in the same pass sees
    /// the write. Level changes are retained by the runtime and never offered.
    fn perform(&mut self, _: TriggerId, _: Work) -> Applied {
        Applied::Unavailable
    }
    /// Resource-state provider `800c6d10(805d1958, token, 0)`.
    fn resource_query(&mut self, _token: u32) -> Option<u32> {
        None
    }
    /// The retained objective owner (`805d1930`).
    fn objectives(&mut self) -> Option<&mut ObjectiveRegistry> {
        None
    }
    /// Volume occupant queries `80024e80` and `800250a0`.
    fn occupant(&mut self, _: TriggerId, _: OccupantQuery) -> Option<Option<Occupant>> {
        None
    }
    /// Line of sight `800256e0(trigger, occupant, 1)`.
    fn line_of_sight(&mut self, _: TriggerId, _: Occupant) -> Option<bool> {
        None
    }
    /// The kind operations whose result steers the handler: the AD, Actor12
    /// and Radius03 spawns, the Actor12 gates, actor tests and fade read, the
    /// Radius74 step and the Range27 take routine.
    fn kind_query(&mut self, _: TriggerId, _: KindEffect) -> Option<KindReply> {
        None
    }
    /// Position of the actor a trigger owns (actor +0xf8).
    fn actor_position(&mut self, _: TriggerId) -> Option<[f32; 3]> {
        None
    }
    fn player_exists(&mut self) -> Option<bool> {
        None
    }
    /// See `trigger_handlers::Host::sequence_blocked_by_player`.
    fn sequence_blocked_by_player(&mut self) -> Option<bool> {
        None
    }
    fn prompt_fade_bits(&mut self) -> Option<u32> {
        None
    }
    /// Level hash of the map owning the trigger.
    fn trigger_level(&mut self, _: TriggerId) -> Option<Option<u32>> {
        None
    }
    fn level_resident(&mut self, _token: u32) -> Option<bool> {
        None
    }
    fn frame_seconds_bits(&mut self) -> Option<u32> {
        None
    }
    fn time_scale_bits(&mut self) -> Option<u32> {
        None
    }
    fn active_difficulty(&mut self) -> Option<u8> {
        None
    }
    fn script_query(&mut self, _: TriggerId, _: ScriptQuery) -> Option<u32> {
        None
    }
    fn create_gate(&mut self, _: TriggerId) -> Option<CreateGate> {
        None
    }
    fn context_locked(&mut self) -> Option<bool> {
        None
    }
    /// The script system's per-VM tick hook.
    fn script_system_tick(&mut self, _: TriggerId) -> Option<()> {
        None
    }
}

pub trait Host: Environment + Effects + Services {}
impl<T: Environment + Effects + Services> Host for T {}
