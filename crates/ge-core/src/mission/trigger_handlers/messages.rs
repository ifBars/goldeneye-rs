//! Receive slot of Common8a (`80228d50`), whose update and poll are constant.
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
