//! StartPoint (vtable `8056d5d8`) update and receive slots. Numeric1 bits
//! 29..31 sequence a delayed link send; the spawn choice itself is separate.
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

/// Receive slot `8003f530`. Message 0xa3 without [`ARMED`] continues into a
/// checkpoint path that is not decoded.
pub fn receive<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H, msg: Message) -> Outcome {
    base_message(host, rt, msg)?;
    if msg.low() == 0xa3 {
        if rt.numeric[1] & ARMED == 0 {
            return Err(pending(
                Slot::ReceiveMessage,
                Missing::UndecodedPath(0x8003_f58c),
            ));
        }
        rt.numeric[1] &= !ARMED;
    }
    Ok(Status::Unchanged)
}
