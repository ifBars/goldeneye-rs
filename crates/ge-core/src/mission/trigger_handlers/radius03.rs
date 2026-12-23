//! Subtype 03 sequence volume (vtable `8056d120`). On the Tutorial exit path
//! the disabled Radius03 is enabled and activated by a script, creates a world
//! sequence from w78, and that sequence enables the linked Radius1b.
//!
//! Numeric1 holds control bits. Numeric0 and numeric3 are consumed by the
//! constructor. The created sequence and the player are host-owned.
use super::contract::*;

/// Numeric1 bit: keep bit [`DONE`] after the sequence, deactivating again.
pub const KEEP_DONE: u32 = 0x1;
/// Numeric1 bit: show the prompt fade before creating the sequence.
pub const FADE_FIRST: u32 = 0x2;
/// Numeric1 bit: at the end of the sequence, fade instead of reset.
pub const FADE_AFTER: u32 = 0x4;
/// Numeric1 bit: leave byte `806eb6c8` alone.
pub const NO_BUSY: u32 = 0x8;
/// Numeric1 bit set when the sequence finished (`80019760`).
pub const DONE: u32 = 0x1_0000;
/// Numeric1 bit: the prompt fade has begun.
pub const FADING: u32 = 0x2_0000;
/// Numeric1 bit: a finished sequence finishes the trigger.
pub const ONE_SHOT: u32 = 0x4_0000;
/// Header bit that skips the room visibility test.
const SKIP_ROOM_GATE: u32 = 0x200;
/// `806ed548`: the prompt fade length.
const PROMPT_FADE_BITS: u32 = 0x3f80_0000;

/// Inactive poll `8003c3a0`: an enabled trigger activates inside its volume.
pub fn inactive_poll<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H) -> Outcome {
    if rt.disabled() || !inside(host, Slot::InactivePoll, InsideQuery::Plain)? {
        return Ok(Status::Unchanged);
    }
    Ok(Status::Activate)
}

fn busy<H: Host + ?Sized>(rt: &Runtime, host: &mut H, value: bool) {
    if rt.numeric[1] & NO_BUSY == 0 {
        host.request(Request::SequenceBusy(value));
    }
}

/// Exit `8003c340`: release byte `806eb6c8` and run the base deactivation
/// tail. The diagnostic print is omitted.
pub fn exit<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H) {
    busy(rt, host, false);
    host.deactivate_tail(rt);
}

/// Active update `8003c130`.
pub fn active_update<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H) -> Outcome {
    let slot = Slot::ActiveUpdate;
    if rt.item.is_some() && rt.header & SKIP_ROOM_GATE == 0 {
        let visible = host
            .item_room_visible()
            .ok_or(pending(slot, Missing::RoomVisibility))?;
        if !visible {
            exit(rt, host);
            return Ok(Status::Unchanged);
        }
    }
    if rt.item.is_none() {
        let blocked = host
            .sequence_blocked_by_player()
            .ok_or(pending(slot, Missing::Player))?;
        if blocked {
            return Ok(Status::Deactivate);
        }
        let word = rt.numeric[1];
        if word & DONE != 0 {
            if word & ONE_SHOT != 0 {
                busy(rt, host, false);
                return Ok(Status::Finish);
            }
            if word & KEEP_DONE == 0 {
                rt.numeric[1] &= !DONE;
            }
            busy(rt, host, false);
            return Ok(Status::Deactivate);
        }
        if word & FADE_FIRST != 0 {
            if word & FADING == 0 {
                host.request(Request::PromptFade(PromptFade::Begin {
                    seconds_bits: PROMPT_FADE_BITS,
                    mode: 0,
                }));
                rt.numeric[1] |= FADING;
            }
            let remaining = host
                .prompt_fade_bits()
                .ok_or(pending(slot, Missing::PromptFade))?;
            if f32::from_bits(remaining) > 0.0 {
                return Ok(Status::Unchanged);
            }
            rt.numeric[1] &= !FADING;
        }
        create(rt, host, slot)?;
    }
    busy(rt, host, true);
    Ok(Status::Unchanged)
}

/// Enter slot `8003c3f0`. Only a `04xxxxxx` definition creates anything; an
/// untyped w74 token prints a diagnostic and continues.
fn create<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H, slot: Slot) -> Result<(), Pending> {
    if rt.w78 & 0x7f00_0000 != 0x0400_0000 {
        return Ok(());
    }
    let request = KindEffect::Radius03Spawn {
        token: rt.w74,
        definition: rt.w78,
    };
    match effect(host, slot, request)? {
        KindReply::Spawned(item) => rt.item = item,
        _ => return Err(pending(slot, Missing::Spawn)),
    }
    Ok(())
}

/// Receive slot `8003c5b0`.
pub fn receive<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H, msg: Message) -> Outcome {
    base_message(host, rt, msg)?;
    if let Some(item) = rt.item {
        match msg.low() {
            0x21 => {
                host.request(Request::ItemDelete(item));
                return Ok(Status::Unchanged);
            }
            0x9c => {
                host.request(Request::ItemSkip(item));
                return Ok(Status::Unchanged);
            }
            _ => {}
        }
    }
    Ok(match msg.low() {
        0 | 0x22 => Status::Activate,
        _ => Status::Unchanged,
    })
}
