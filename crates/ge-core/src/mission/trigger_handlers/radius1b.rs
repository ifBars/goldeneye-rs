//! Subtype 1b exit volume (vtable `8056d910`). Numeric1 is the typed level
//! hash, numeric2 the entrance, numeric3 the behaviour bits and numeric14 an
//! f32 delay that only an active trigger counts down.
//!
//! Firing (`800420d0`) latches numeric3 bit31 and either writes a pending
//! level on the application owner or teleports within the level. The level
//! change itself happens on a later application update.
use super::contract::*;

/// Numeric3 latch set by every fire; the inactive poll then does nothing.
pub const FIRED: u32 = 0x8000_0000;
/// Numeric3 bit: the target level must already be resident (`802ec760`).
pub const RESIDENT_TARGET: u32 = 0x4;
/// Numeric3 bit: run `800c0850(805d1804)`.
pub const SERVICE: u32 = 0x8;
/// Numeric3 bit: store level and entrance on the application owner too.
pub const STORE: u32 = 0x10;
/// Numeric3 bit: change level even when the target is the current one.
pub const FORCE: u32 = 0x80;
/// Numeric3 bit: set byte `805e0590+0x19`.
pub const FLOW_FLAG: u32 = 0x100;
/// `806e9048`: the floor written to the player's +0x1004.
const PLAYER_HOLD_BITS: u32 = 0x3f80_0000;
const PLAYER_QUERY: OccupantQuery = OccupantQuery::Primary(1);

fn hold_player<H: Host + ?Sized>(host: &mut H, slot: Slot) -> Result<(), Pending> {
    if host.player_exists().ok_or(pending(slot, Missing::Player))? {
        host.request(Request::HoldPlayer {
            at_least_bits: PLAYER_HOLD_BITS,
        });
    }
    Ok(())
}

/// Receive slot `80041fc0`: 0 activates, 0x10 returns the fire result.
pub fn receive<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H, msg: Message) -> Outcome {
    base_message(host, rt, msg)?;
    match msg.low() {
        0 => Ok(Status::Activate),
        0x10 => fire(rt, host, Slot::ReceiveMessage),
        _ => Ok(Status::Unchanged),
    }
}

/// Inactive poll `80042440`: an enabled, unfired trigger fires when occupied.
/// The fire result is discarded and the trigger stays idle.
pub fn inactive_poll<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H) -> Outcome {
    let slot = Slot::InactivePoll;
    if rt.disabled() || rt.numeric[3] & FIRED != 0 {
        return Ok(Status::Unchanged);
    }
    if host
        .occupant(PLAYER_QUERY)
        .ok_or(pending(slot, Missing::Occupants))?
        .is_some()
    {
        hold_player(host, slot)?;
        fire(rt, host, slot)?;
    }
    Ok(Status::Unchanged)
}

/// Active update `80042030`: count numeric14 down and fire at zero.
pub fn active_update<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H) -> Outcome {
    let slot = Slot::ActiveUpdate;
    hold_player(host, slot)?;
    let scale = host
        .time_scale_bits()
        .ok_or(pending(slot, Missing::FrameTime))?;
    let step = host
        .frame_seconds_bits()
        .ok_or(pending(slot, Missing::FrameTime))?;
    let remaining = f32::from_bits(rt.numeric[14]) - f32::from_bits(step) * f32::from_bits(scale);
    rt.numeric[14] = remaining.to_bits();
    if remaining <= 0.0 {
        return fire(rt, host, slot);
    }
    Ok(Status::Unchanged)
}

/// `800420d0`. Returns status 1 on every completed path.
pub fn fire<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H, slot: Slot) -> Outcome {
    rt.numeric[3] |= FIRED;
    let current = host.trigger_level().ok_or(pending(slot, Missing::Level))?;
    if let Some(level) = current {
        host.request(Request::RecordCurrentLevel(level));
    }
    let bits = rt.numeric[3];
    let level = typed_level(rt.numeric[1]);
    if bits & STORE != 0 {
        host.request(Request::RecordLevelToken(level));
    }
    let change = if bits & (STORE | FORCE) != 0 {
        true
    } else if bits & RESIDENT_TARGET != 0 {
        // A target that is not resident makes the original spin forever.
        let resident = host
            .level_resident(level)
            .ok_or(pending(slot, Missing::Level))?;
        if !resident {
            return Err(pending(slot, Missing::Level));
        }
        false
    } else {
        current.is_none_or(|current| level != current)
    };
    if bits & SERVICE != 0 {
        host.request(Request::Radius1bService);
    }
    let entrance = rt.numeric[2];
    if !change {
        host.request(Request::Teleport { entrance });
        return Ok(Status::Deactivate);
    }
    if entrance != 0x259f && entrance as i32 > 1 {
        host.request(Request::EntranceFlags);
    }
    if host
        .level_change_pending()
        .ok_or(pending(slot, Missing::Level))?
    {
        return Ok(Status::Deactivate);
    }
    if bits & FLOW_FLAG != 0 {
        host.request(Request::FlowFlag19);
    }
    let stored = bits & STORE != 0;
    host.request(Request::LevelChange(LevelChange {
        level,
        entrance,
        stored,
        extra: if stored { rt.numeric[4] } else { 0 },
    }));
    Ok(Status::Deactivate)
}

/// Numeric1 is accepted only as a `01xxxxxx` hash with a nonzero low half.
fn typed_level(raw: u32) -> u32 {
    if raw >> 24 == 0x01 && raw & 0xffff != 0 {
        raw
    } else {
        0
    }
}
