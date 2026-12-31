//! Rows that only mark a place for characters, and count while enabled: smart
//! objects (subtype a4), cover (a5), open positions to fight from (a9) and
//! combat zones (b3). An active one can be used. The rules come from described
//! behavior; the native code has not been compared.
//!
//! Not built: a smart object's timer, which frees it from its character, and
//! the way one of type 2 opens the cover linked to it.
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

/// A smart object that is enabled or disabled changes at once, not in the next
/// pass. The other three have the default receive slot.
pub fn smart_object_receive<H: Host + ?Sized>(
    rt: &mut Runtime,
    host: &mut H,
    msg: Message,
) -> Outcome {
    base_message(host, rt, msg)?;
    Ok(match msg.low() {
        0x21 if rt.active() => active_update(rt, host),
        0x22 if !rt.active() => inactive_poll(rt),
        _ => Status::Unchanged,
    })
}
