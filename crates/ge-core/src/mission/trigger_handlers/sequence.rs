//! How a world sequence created by a trigger acts back on it. This is the hop
//! from the Tutorial's Radius03 to the exit Radius1b: sequence command
//! `0x16000060` (handled at `8017c510`) posts its message word to a trigger
//! chosen by its selector word, and ending the sequence (`80019760`) marks the
//! owning trigger done.
//!
//! Playing sequences, and deciding when a command is reached or suppressed, is
//! host work.
use super::contract::*;
use super::radius03::{DONE, FADE_AFTER, NO_BUSY};

/// Sequence command id that posts a trigger message.
pub const MESSAGE_COMMAND: u32 = 0x1600_0060;
/// Selector of the first link; the next seven follow and the ninth is the
/// trigger itself.
const FIRST_LINK_SELECTOR: u32 = 0x4901_0000;

/// The recipient a selector names. `None` where the original prints a
/// diagnostic or ignores the command.
pub fn recipient(selector: u32) -> Option<Target> {
    match selector.wrapping_sub(FIRST_LINK_SELECTOR) {
        8 => Some(Target::SelfTrigger),
        link @ 0..=6 => Some(Target::Link(link as usize)),
        _ => None,
    }
}

/// Command `8017c510`: deliver `message` if the selected link is bound.
/// Returns whether a delivery was issued.
pub fn post<H: Host + ?Sized>(
    rt: &mut Runtime,
    host: &mut H,
    message: Message,
    selector: u32,
) -> bool {
    let Some(target) = recipient(selector) else {
        return false;
    };
    if let Target::Link(index) = target
        && !rt.relay_links().any(|link| link == index)
    {
        return false;
    }
    host.deliver(rt, target, message);
    true
}

/// End of the owned sequence (`80019760`). The original also runs this when
/// the sequence object is destroyed early.
pub fn finished<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H) {
    rt.numeric[1] |= DONE;
    let word = rt.numeric[1];
    if word & NO_BUSY == 0 {
        host.request(Request::PromptFade(if word & FADE_AFTER != 0 {
            PromptFade::Begin {
                seconds_bits: 1.0f32.to_bits(),
                mode: 1,
            }
        } else {
            PromptFade::Reset
        }));
        host.request(Request::SequenceBusy(false));
    }
}
