//! Subtype AD actor-group spawner (vtable `8056cbf0`).
//!
//! Numeric1 bit31 marks a live spawn and bit30 a spawn that has since gone;
//! either blocks further spawning. Numeric2 is an optional `4200xxxx`
//! resource gate. W78 must be an `04xxxxxx` actor definition for a spawn; mask
//! bit25 selects resource W74 as its source instead of the owning map.
use super::contract::*;
use crate::mission::objectives::typed_token;

pub const SPAWNED: u32 = 0x8000_0000;
pub const GONE: u32 = 0x4000_0000;
pub const RESOURCE_SOURCE_MASK: u32 = 0x0200_0000;
/// Header bit8: attach the spawn to link 7 when that link exists.
pub const ATTACH_LINK7: u32 = 0x100;

pub fn resource(rt: &Runtime) -> u32 {
    typed_token(rt.numeric[2], 0x4200)
}

/// Spawn body (`8002e520`). Only a definition whose bits 24..30 equal 4 is
/// attempted; a failed attempt leaves numeric1 unchanged. Link-7 attachment
/// and manager registration happen inside the host's spawn effect.
pub fn spawn<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H, slot: Slot) -> Result<(), Pending> {
    if rt.w78 & 0x7f00_0000 != 0x0400_0000 {
        return Ok(());
    }
    let request = KindEffect::AdSpawn {
        definition: rt.w78,
        resource: (rt.mask & RESOURCE_SOURCE_MASK != 0).then_some(rt.w74),
    };
    match effect(host, slot, request)? {
        KindReply::Spawned(Some(item)) => {
            rt.item = Some(item);
            rt.numeric[1] |= SPAWNED;
        }
        // Creation ran and failed: the native store still clears the item.
        KindReply::Spawned(None) => rt.item = None,
        // No source (resource or map catalog) was found: nothing is written.
        KindReply::Done => {}
        _ => return Err(pending(slot, Missing::Spawn)),
    }
    Ok(())
}

/// Receive slot `8002e370`.
pub fn receive<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H, msg: Message) -> Outcome {
    if base_message(host, rt, msg)? != 0 {
        spawn(rt, host, Slot::ReceiveMessage)?;
    }
    Ok(if msg.low() == 0 {
        Status::Activate
    } else {
        Status::Unchanged
    })
}

/// Inactive poll `8002e450`.
pub fn inactive_poll<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H) -> Outcome {
    let slot = Slot::InactivePoll;
    if rt.disabled() {
        return Ok(Status::Unchanged);
    }
    let token = resource(rt);
    if token != 0 && super::contract::resource(host, slot, token)? != 0 {
        return Ok(Status::Unchanged);
    }
    if rt.numeric[1] & (SPAWNED | GONE) != 0 {
        return Ok(Status::Unchanged);
    }
    if !inside(host, slot, InsideQuery::Plain)? {
        return Ok(Status::Unchanged);
    }
    spawn(rt, host, slot)?;
    if token != 0 {
        host.resource_notify(token, 1, false);
    }
    Ok(Status::Activate)
}

/// Active update `8002e3e0`. Its vt+0x20 is a no-op.
pub fn active_update<H: Host + ?Sized>(rt: &mut Runtime, _host: &mut H) -> Outcome {
    if rt.item.is_none() {
        rt.numeric[1] = (rt.numeric[1] & !SPAWNED) | GONE;
        return Ok(Status::Deactivate);
    }
    Ok(if rt.numeric[1] & SPAWNED != 0 {
        Status::Unchanged
    } else {
        Status::Deactivate
    })
}
