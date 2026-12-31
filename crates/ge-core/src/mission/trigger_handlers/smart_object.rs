//! Subtype a4, the game's "smart object": a place where a character does
//! something. An active one can be used. The rule comes from a described
//! behavior; the native code has not been compared. The timer that frees one
//! from its character, and activating the cover linked to a type 2, are not
//! built.
use super::contract::*;

pub fn inactive_poll(rt: &Runtime) -> Status {
    if rt.disabled() {
        Status::Unchanged
    } else {
        Status::Activate
    }
}

pub fn active_update<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H) -> Status {
    if !rt.disabled() {
        return Status::Unchanged;
    }
    host.deactivate_tail(rt);
    Status::Deactivate
}

/// Being enabled or disabled counts at once, not from the next pass.
pub fn receive<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H, msg: Message) -> Outcome {
    base_message(host, rt, msg)?;
    Ok(match msg.low() {
        0x21 if rt.active() => active_update(rt, host),
        0x22 if !rt.active() => inactive_poll(rt),
        _ => Status::Unchanged,
    })
}
