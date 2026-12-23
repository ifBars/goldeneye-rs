//! Subtype 12 actor spawner (vtable `8056cfdc`).
//!
//! Header bit0 doubles as a "held" flag that messages 0 and 0x22 clear.
//! Numeric10 is an optional resource gate. Runtime flag 0x400 makes a lost
//! actor finish instead of deactivate; 0x1800 records that loss; 0x1000 also
//! blocks respawning.
use super::contract::*;

pub const FINISH_ON_LOSS: u32 = 0x400;
pub const LOST: u32 = 0x1800;
pub const RESPAWN_BLOCK: u32 = 0x1000;

fn gate(rt: &Runtime) -> u32 {
    rt.numeric[10]
}

/// Receive slot `80035e30`.
pub fn receive<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H, msg: Message) -> Outcome {
    let slot = Slot::ReceiveMessage;
    base_message(host, rt, msg)?;
    match msg.low() {
        0 => {
            rt.header &= !HEADER_DISABLED;
            return Ok(if rt.item.is_some() {
                Status::Activate
            } else {
                Status::Unchanged
            });
        }
        0x22 => rt.header &= !HEADER_DISABLED,
        0x9d if !rt.disabled() && rt.item.is_some() => {
            effect(host, slot, KindEffect::Actor12OrderPlayer)?;
        }
        0xb0 if !rt.disabled() && rt.item.is_some() => {
            effect(host, slot, KindEffect::Actor12ControllerCommand)?;
        }
        _ => {}
    }
    Ok(Status::Unchanged)
}

/// Inactive poll `80036450`.
pub fn inactive_poll<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H) -> Outcome {
    let slot = Slot::InactivePoll;
    if !flag(host, slot, KindEffect::Actor12VariantMatches)? || rt.disabled() {
        return Ok(Status::Unchanged);
    }
    let token = gate(rt);
    if token != 0 && super::contract::resource(host, slot, token)? != 0 {
        return Ok(Status::Unchanged);
    }
    if !flag(host, slot, KindEffect::Actor12InWindow)? {
        return Ok(Status::Deactivate);
    }
    if rt.flags & RESPAWN_BLOCK != 0 {
        return Ok(Status::Unchanged);
    }
    Ok(if flag(host, slot, KindEffect::Actor12Spawn)? {
        Status::Activate
    } else {
        Status::Unchanged
    })
}

/// Active update `800365e0`. The branch after the variant check calls a
/// constant-zero helper, so its body is unreachable; the remaining
/// distance/despawn tail is not decoded and reports pending.
pub fn active_update<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H) -> Outcome {
    let slot = Slot::ActiveUpdate;
    if rt.disabled() {
        if rt.item.is_some() {
            effect(host, slot, KindEffect::Actor12MarkActor)?;
        }
        return Ok(Status::Deactivate);
    }
    if rt.item.is_none() {
        let status = if rt.flags & FINISH_ON_LOSS != 0 {
            Status::Finish
        } else {
            Status::Deactivate
        };
        rt.flags |= LOST;
        let token = gate(rt);
        if token != 0 {
            host.resource_notify(token, 1, true);
        }
        return Ok(status);
    }
    if flag(host, slot, KindEffect::Actor12ActorIdle)? {
        return Ok(Status::Unchanged);
    }
    Err(pending(slot, Missing::UndecodedPath(0x8003_6744)))
}
