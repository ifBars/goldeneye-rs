//! Per-kind trigger runtime handlers for the kinds the Tutorial map uses,
//! other than Generic and CommonBe (owned by the shared trigger runtime).
//!
//! Each handler is a pure rule over a [`Runtime`] snapshot plus a [`Host`]
//! that supplies the shared runtime's services (base message handler,
//! synchronous delivery, inside and occupant tests, resource provider) and
//! kind-specific opaque effects. A missing service yields [`Pending`], never a
//! default answer. Handlers do not schedule anything: the scheduler applies
//! the returned [`Status`].
//!
//! Nothing here is wired into the mission worker. Native addresses name the
//! audited SJBE52 rev 0 entries; parity with the original is unverified.
mod contract;

pub mod a3;
pub mod actor12;
pub mod ad;
pub mod area;
pub mod messages;
pub mod place;
pub mod radius03;
pub mod radius06;
pub mod radius1b;
pub mod range;
pub mod range27;
pub mod range_use;
pub mod relay;
pub mod resource08;
pub mod sequence;
pub mod start_point;
pub mod volumes;

pub use contract::{
    ActorReach, FLAG_ACTIVE, FLAG_FINISHED, FLAG_SEND_PENDING, HEADER_DISABLED, Host, InsideQuery,
    ItemHandle, KindEffect, KindReply, LevelChange, Link, Message, Missing, Occupant,
    OccupantQuery, Outcome, Pending, PickupState, PromptFade, Reach, Request, Runtime, Slot,
    Status, Target,
};

use crate::mission::triggers::TriggerKind;

/// Who owns a slot's behavior.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Coverage {
    /// Implemented by this module.
    Here,
    /// The default receive slot `80023c70`: base handler, then status 2 for a
    /// zero low halfword and 3 otherwise. Owned by the shared runtime.
    DefaultReceive,
    /// Generic and CommonBe, owned by the shared runtime.
    SharedRuntime,
}

/// Coverage for one kind's three slots, in [`Slot`] order.
pub fn coverage(kind: TriggerKind) -> [Coverage; 3] {
    use Coverage::*;
    match kind {
        TriggerKind::Generic | TriggerKind::Object96 | TriggerKind::CommonBe => [SharedRuntime; 3],
        TriggerKind::A3 | TriggerKind::Radius06 | TriggerKind::Radius74 | TriggerKind::Radius88 => {
            [Here, Here, DefaultReceive]
        }
        TriggerKind::Shape71
        | TriggerKind::CoverA5
        | TriggerKind::PositionA9
        | TriggerKind::ZoneB3
        | TriggerKind::AuxAc
        | TriggerKind::Switch9a
        | TriggerKind::Doorway99 => [Here, Here, DefaultReceive],
        TriggerKind::Active91
        | TriggerKind::SmartObjectA4
        | TriggerKind::Resource08
        | TriggerKind::Common09
        | TriggerKind::Common8A
        | TriggerKind::Ad
        | TriggerKind::Actor12
        | TriggerKind::Range0c
        | TriggerKind::Range82
        | TriggerKind::Range27 => [Here, Here, Here],
        TriggerKind::Radius1b | TriggerKind::Radius03 | TriggerKind::StartPoint => {
            [Here, Here, Here]
        }
    }
}

/// Runs one slot for one kind. `msg` is required for
/// [`Slot::ReceiveMessage`]. Slots this module does not own report pending
/// with the native entry they would need.
pub fn dispatch<H: Host + ?Sized>(
    kind: TriggerKind,
    slot: Slot,
    rt: &mut Runtime,
    host: &mut H,
    msg: Option<Message>,
) -> Outcome {
    use TriggerKind as K;
    let column = match slot {
        Slot::ActiveUpdate => 0,
        Slot::InactivePoll => 1,
        Slot::ReceiveMessage => 2,
    };
    let unowned = |entry| Err(contract::pending(slot, Missing::UndecodedPath(entry)));
    match coverage(kind)[column] {
        Coverage::Here => {}
        Coverage::DefaultReceive => return unowned(0x8002_3c70),
        Coverage::SharedRuntime => return unowned(0),
    }
    let message = || msg.ok_or(contract::pending(slot, Missing::KindStep));
    match (kind, slot) {
        (K::A3, Slot::ActiveUpdate) => a3::active_update(rt, host),
        (K::A3, Slot::InactivePoll) => a3::inactive_poll(rt, host),
        (K::Radius06, Slot::ActiveUpdate) => radius06::active_update(rt, host),
        (K::Radius06, Slot::InactivePoll) => radius06::inactive_poll(rt, host),
        (K::Radius74, Slot::ActiveUpdate) => volumes::radius74_active_update(rt, host),
        (K::Radius74, Slot::InactivePoll) => volumes::radius74_inactive_poll(rt, host),
        (K::Radius88, Slot::ActiveUpdate) => volumes::radius88_active_update(rt, host),
        (K::Radius88, Slot::InactivePoll) => volumes::radius88_inactive_poll(rt, host),
        (K::Shape71, Slot::ActiveUpdate) => volumes::shape71_active_update(rt, host),
        (K::Shape71, Slot::InactivePoll) => volumes::shape71_inactive_poll(rt, host),
        (K::AuxAc, Slot::ActiveUpdate) => volumes::aux_ac_active_update(rt, host),
        (K::AuxAc, Slot::InactivePoll) => volumes::aux_ac_inactive_poll(rt, host),
        (K::Switch9a, Slot::ActiveUpdate) => area::switch_active_update(rt, host),
        (K::Switch9a, Slot::InactivePoll) => area::switch_inactive_poll(rt, host),
        (K::Doorway99, Slot::ActiveUpdate) => area::doorway_active_update(rt, host),
        (K::SmartObjectA4 | K::CoverA5 | K::PositionA9 | K::ZoneB3, Slot::ActiveUpdate) => {
            Ok(place::active_update(rt, host))
        }
        (K::SmartObjectA4 | K::CoverA5 | K::PositionA9 | K::ZoneB3, Slot::InactivePoll) => {
            Ok(place::inactive_poll(rt))
        }
        (K::SmartObjectA4, Slot::ReceiveMessage) => {
            place::smart_object_receive(rt, host, message()?)
        }
        (K::Doorway99, Slot::InactivePoll) => area::doorway_inactive_poll(rt, host),
        (K::Active91 | K::Resource08 | K::Common09 | K::Common8A, Slot::ActiveUpdate) => {
            Ok(relay::constant_active_update())
        }
        (K::Active91 | K::Resource08 | K::Common09 | K::Common8A, Slot::InactivePoll)
        | (K::StartPoint, Slot::InactivePoll) => Ok(relay::constant_inactive_poll()),
        (K::StartPoint, Slot::ActiveUpdate) => Ok(start_point::active_update(rt)),
        (K::StartPoint, Slot::ReceiveMessage) => start_point::receive(rt, host, message()?),
        (K::Radius03, Slot::ActiveUpdate) => radius03::active_update(rt, host),
        (K::Radius03, Slot::InactivePoll) => radius03::inactive_poll(rt, host),
        (K::Radius03, Slot::ReceiveMessage) => radius03::receive(rt, host, message()?),
        (K::Radius1b, Slot::ActiveUpdate) => radius1b::active_update(rt, host),
        (K::Radius1b, Slot::InactivePoll) => radius1b::inactive_poll(rt, host),
        (K::Active91, Slot::ReceiveMessage) => relay::active91_receive(rt, host, message()?),
        (K::Common09, Slot::ReceiveMessage) => relay::common09_receive(rt, host, message()?),
        (K::Resource08, Slot::ReceiveMessage) => resource08::receive(rt, host, message()?),
        (K::Common8A, Slot::ReceiveMessage) => messages::common8a_receive(rt, host, message()?),
        (K::Radius1b, Slot::ReceiveMessage) => radius1b::receive(rt, host, message()?),
        (K::Ad, Slot::ActiveUpdate) => ad::active_update(rt, host),
        (K::Ad, Slot::InactivePoll) => ad::inactive_poll(rt, host),
        (K::Ad, Slot::ReceiveMessage) => ad::receive(rt, host, message()?),
        (K::Actor12, Slot::ActiveUpdate) => actor12::active_update(rt, host),
        (K::Actor12, Slot::InactivePoll) => actor12::inactive_poll(rt, host),
        (K::Actor12, Slot::ReceiveMessage) => actor12::receive(rt, host, message()?),
        (K::Range0c | K::Range82, Slot::ActiveUpdate) => range::active_update(rt, host),
        (K::Range0c | K::Range82, Slot::InactivePoll) => range::inactive_poll(rt, host),
        (K::Range27, Slot::ActiveUpdate) => range27::active_update(rt, host),
        (K::Range27, Slot::InactivePoll) => range27::inactive_poll(rt, host),
        (K::Range0c | K::Range27, Slot::ReceiveMessage) => {
            range::receive_tail(rt, host, message()?)
        }
        (K::Range82, Slot::ReceiveMessage) => range::range82_receive(rt, host, message()?),
        _ => unowned(0),
    }
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
