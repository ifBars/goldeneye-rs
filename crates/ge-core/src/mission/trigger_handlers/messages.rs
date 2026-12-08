//! Receive slots of kinds whose update and poll are not modeled here:
//! Common8a (`80228d50`, constant update/poll) and Radius1b (`80041fc0`).
use super::contract::*;

/// Common8a receive slot. 0xaa fires the primary action once (numeric0 bit31
/// latches it when numeric0 bit1 is set); 0x21 and 0xab run the secondary.
/// The base message handler is not called.
pub fn common8a_receive<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H, msg: Message) -> Outcome {
    let slot = Slot::ReceiveMessage;
    match msg.low() {
        0xaa if !rt.disabled() => {
            let word = rt.numeric[0];
            if word & 2 == 0 || word & 0x8000_0000 == 0 {
                effect(host, slot, KindEffect::Common8aPrimary)?;
                rt.numeric[0] |= 0x8000_0000;
            }
        }
        0x21 | 0xab => {
            effect(host, slot, KindEffect::Common8aSecondary)?;
        }
        _ => {}
    }
    Ok(Status::Unchanged)
}

/// Radius1b receive slot: 0 activates, 0x10 returns `800420d0`'s raw status.
pub fn radius1b_receive<H: Host + ?Sized>(
    _rt: &mut Runtime,
    host: &mut H,
    msg: Message,
) -> Outcome {
    let slot = Slot::ReceiveMessage;
    base_message(host, msg)?;
    match msg.low() {
        0 => Ok(Status::Activate),
        0x10 => match effect(host, slot, KindEffect::Radius1bFire)? {
            KindReply::Status(raw) => Status::from_raw(raw).ok_or(pending(slot, Missing::KindStep)),
            _ => Err(pending(slot, Missing::KindStep)),
        },
        _ => Ok(Status::Unchanged),
    }
}
