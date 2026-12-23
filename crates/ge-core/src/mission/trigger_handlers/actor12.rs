//! Subtype 12 actor spawner (vtable `8056cfdc`).
//!
//! Header bit0 doubles as a "held" flag that messages 0 and 0x22 clear.
//! Numeric10 is an optional resource gate. Runtime flag 0x400 makes a lost
//! actor finish instead of deactivate; 0x1800 records that loss; 0x1000 also
//! blocks respawning.
use std::cmp::Ordering;

use super::contract::*;

pub const FINISH_ON_LOSS: u32 = 0x400;
pub const LOST: u32 = 0x1800;
pub const RESPAWN_BLOCK: u32 = 0x1000;
/// Animator event posted when a distant actor is written off.
pub const LOSS_EVENT: u32 = 0x103;
/// Step the active update takes off the controller's +0x90 value.
pub const FADE_STEP: f32 = 0.02;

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
/// constant-zero helper, so its body is unreachable.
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
    distance_tail(rt, host)
}

/// The distance and despawn tail (`80036744`).
fn distance_tail<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H) -> Outcome {
    let slot = Slot::ActiveUpdate;
    if !flag(host, slot, KindEffect::Actor12ActorResident)? {
        if !flag(host, slot, KindEffect::Actor12ActorRemovable)? {
            return Ok(Status::Unchanged);
        }
        effect(host, slot, KindEffect::Actor12MarkActor)?;
        return Ok(Status::Deactivate);
    }
    let radius = f32::from_bits(rt.radius_squared_bits);
    // An unbounded radius, or a NaN, skips the distance rules.
    if radius.partial_cmp(&f32::MAX) != Some(Ordering::Less) {
        return Ok(Status::Unchanged);
    }
    let reach = host
        .actor_reach()
        .ok_or(pending(slot, Missing::ActorWindow))?;
    let bound = 1.0 + radius;
    let trigger = f32::from_bits(reach.trigger_squared_bits);
    let actor = f32::from_bits(reach.actor_squared_bits);
    // Only two ordered `>` results reach the fade.
    if trigger > bound && actor > bound {
        return fade(rt, host);
    }
    if actor.partial_cmp(&(4.0 * bound)) != Some(Ordering::Greater) {
        return Ok(Status::Unchanged);
    }
    effect(host, slot, KindEffect::Actor12MarkActor)?;
    rt.flags |= LOST;
    let token = gate(rt);
    if token != 0 {
        host.resource_notify(token, 1, true);
    }
    host.signal_animator(rt, LOSS_EVENT);
    Ok(Status::Deactivate)
}

/// Both positions are outside the radius: step the controller value towards
/// zero and remove the actor when it gets there.
fn fade<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H) -> Outcome {
    let slot = Slot::ActiveUpdate;
    let KindReply::Value(current) = effect(host, slot, KindEffect::Actor12Fade)? else {
        return Err(pending(slot, Missing::KindStep));
    };
    let stepped = f32::from_bits(current) - FADE_STEP;
    // Anything that is not `>= 0`, NaN included, stores zero.
    let next = if stepped >= 0.0 { stepped } else { 0.0 };
    effect(
        host,
        slot,
        KindEffect::Actor12SetFade {
            value_bits: next.to_bits(),
        },
    )?;
    if next != 0.0 {
        return Ok(Status::Activate);
    }
    effect(host, slot, KindEffect::Actor12MarkActor)?;
    Ok(if rt.flags & FINISH_ON_LOSS != 0 {
        Status::Finish
    } else {
        Status::Deactivate
    })
}
