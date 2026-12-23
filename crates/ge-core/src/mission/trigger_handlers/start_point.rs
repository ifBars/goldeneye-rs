//! StartPoint (vtable `8056d5d8`) update and receive slots. Numeric1 bits
//! 29..31 sequence a delayed link send and gate the checkpoint store; the
//! spawn choice itself is separate.
use super::contract::*;

/// Numeric1 bit31: a send was requested.
pub const REQUESTED: u32 = 0x8000_0000;
/// Numeric1 bit30: the request is one update old.
pub const DELAYED: u32 = 0x4000_0000;
/// Numeric1 bit29: consumed by message 0xa3.
pub const ARMED: u32 = 0x2000_0000;

/// Active update `8003f4d0`: a request becomes a send two updates later.
pub fn active_update(rt: &mut Runtime) -> Status {
    if rt.disabled() {
        return Status::Unchanged;
    }
    let word = rt.numeric[1];
    if word & REQUESTED != 0 {
        rt.numeric[1] = (word & !REQUESTED) | DELAYED;
    } else if word & DELAYED != 0 {
        rt.numeric[1] = word & !DELAYED;
        rt.flags |= FLAG_SEND_PENDING;
    }
    Status::Unchanged
}

/// Numeric1 bit5: store the checkpoint without the HUD notice and its sound.
/// The host applies it, with bit6, from [`KindEffect::Checkpoint`].
pub const QUIET: u32 = 0x20;

/// The value the gate read passes to the resource provider. The original
/// passes whether numeric7 is typed, not numeric7 itself.
pub const GATE_QUERY: u32 = 1;

/// `value` when it is a typed reference of `class`, otherwise zero.
fn typed(value: u32, mask: u32, class: u32) -> u32 {
    if value & mask == class && value & 0xffff != 0 {
        value
    } else {
        0
    }
}

/// Receive slot `8003f530`. Message 0xa3 consumes [`ARMED`]; without it, it
/// stores a checkpoint (`8003f58c`).
pub fn receive<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H, msg: Message) -> Outcome {
    base_message(host, rt, msg)?;
    if msg.low() == 0xa3 {
        if rt.numeric[1] & ARMED != 0 {
            rt.numeric[1] &= !ARMED;
        } else {
            checkpoint(rt, host)?;
        }
    }
    Ok(Status::Unchanged)
}

/// A typed numeric7 makes the checkpoint a one-time store.
fn checkpoint<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H) -> Result<(), Pending> {
    let slot = Slot::ReceiveMessage;
    let token = typed(rt.numeric[7], 0xffff_0000, 0x4200_0000);
    if token != 0 {
        if resource(host, slot, GATE_QUERY)? != 0 {
            return Ok(());
        }
        host.resource_notify(token, 1, false);
    }
    let store = KindEffect::Checkpoint {
        entrance: rt.numeric[0],
        options: rt.numeric[1],
        record: typed(rt.numeric[4], 0xffff_0000, 0x4300_0000),
        sound: rt.numeric[5],
        level: rt.numeric[8],
        stream: typed(rt.numeric[9], 0xff00_0000, 0x2d00_0000),
    };
    effect(host, slot, store)?;
    Ok(())
}
