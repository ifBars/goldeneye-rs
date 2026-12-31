//! Subtype 9a area switches and the subtype 99 doorways that turn them.
//!
//! A level's rows hang under area switches through link 7, and the tree pass
//! visits the children of active triggers only, so an area that is off runs
//! nothing. Both rules come from a described behavior; the native code has not
//! been compared.
use super::contract::*;
use crate::mission::objectives::typed_token;

/// `Runtime::counter` of a doorway whose side was never noted.
pub const NO_SIDE: u8 = 0xff;

/// The numbered flag of a row, or zero without one.
fn flag_token(word: u32) -> u32 {
    typed_token(word, 0x4200)
}

/// Whether the area is on: enabled, meant for this difficulty and its flag not
/// zero. An empty flag word counts as zero, and an empty difficulty fits all.
fn on<H: Host + ?Sized>(rt: &Runtime, host: &mut H, slot: Slot) -> Result<bool, Pending> {
    if rt.disabled() {
        return Ok(false);
    }
    let only = typed_token(rt.numeric[1], 0x4400);
    if only != 0 {
        let difficulty = host
            .active_difficulty()
            .ok_or(pending(slot, Missing::Difficulty))?;
        if (only & 0xffff) != u32::from(difficulty) + 1 {
            return Ok(false);
        }
    }
    let token = flag_token(rt.numeric[0]);
    Ok(token != 0 && resource(host, slot, token)? != 0)
}

pub fn switch_inactive_poll<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H) -> Outcome {
    Ok(if on(rt, host, Slot::InactivePoll)? {
        Status::Activate
    } else {
        Status::Unchanged
    })
}

/// Switching off exits everything under the area.
pub fn switch_active_update<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H) -> Outcome {
    if on(rt, host, Slot::ActiveUpdate)? {
        return Ok(Status::Unchanged);
    }
    host.deactivate_tail(rt);
    Ok(Status::Deactivate)
}

/// 1 behind the doorway or on its plane, 0 in front of it.
fn side<H: Host + ?Sized>(host: &mut H, slot: Slot) -> Result<u8, Pending> {
    flag(host, slot, KindEffect::DoorwayBehind).map(u8::from)
}

/// Notes the side the player comes in on.
pub fn doorway_inactive_poll<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H) -> Outcome {
    let slot = Slot::InactivePoll;
    if rt.disabled() || !inside(host, slot, InsideQuery::Plain)? {
        return Ok(Status::Unchanged);
    }
    rt.counter = side(host, slot)?;
    Ok(Status::Activate)
}

/// Once the player is out of range, a passage to the other side stores the
/// side they came from in the flag.
pub fn doorway_active_update<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H) -> Outcome {
    let slot = Slot::ActiveUpdate;
    if !rt.disabled() {
        if inside(host, slot, InsideQuery::Plain)? {
            return Ok(Status::Unchanged);
        }
        let from = rt.counter;
        let token = flag_token(rt.numeric[1]);
        if from != NO_SIDE && token != 0 && side(host, slot)? != from {
            host.resource_notify(token, u32::from(from), true);
        }
    }
    host.deactivate_tail(rt);
    Ok(Status::Deactivate)
}
