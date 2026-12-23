//! Subtype 08 message counter (vtable `8056d9e0`). Update and poll slots are
//! the constant relay results. Numeric0 is the target count; numeric1 an
//! optional `4200xxxx` resource that seeds and observes the counter.
use super::contract::*;
use crate::mission::objectives::typed_token;

pub const DECREMENT: u16 = 0x53;
pub const RESET: u16 = 0x64;

pub fn resource(rt: &Runtime) -> u32 {
    typed_token(rt.numeric[1], 0x4200)
}

/// Init tail of `80040840`: the counter starts at the provider's value, or
/// zero without a resource. The provider value is truncated to a byte.
pub fn initial_counter<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H) -> Result<(), Pending> {
    let token = resource(rt);
    rt.counter = if token == 0 {
        0
    } else {
        super::contract::resource(host, Slot::InactivePoll, token)? as u8
    };
    Ok(())
}

/// The counter rule alone: 0x53 decrements without underflow, 0x64 resets,
/// anything else increments with byte wrap.
pub fn next_count(count: u8, low: u16) -> u8 {
    match low {
        DECREMENT => count.saturating_sub(1),
        RESET => 0,
        _ => count.wrapping_add(1),
    }
}

/// Receive slot `80040900`.
pub fn receive<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H, msg: Message) -> Outcome {
    base_message(host, rt, msg)?;
    let low = msg.low();
    let next = next_count(rt.counter, low);
    let token = resource(rt);
    if token != 0 {
        host.resource_notify(token, u32::from(next), true);
    }
    let was_active = rt.active();
    rt.counter = next;
    if was_active && low == RESET {
        return Ok(Status::Deactivate);
    }
    if i32::from(next) == rt.numeric[0] as i32 && !was_active {
        rt.flags |= FLAG_SEND_PENDING;
        return Ok(Status::Activate);
    }
    Ok(Status::Unchanged)
}
