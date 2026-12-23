//! Subtype A3 objective watcher (vtable `8056d730`).
//!
//! Numeric1 is a `5320xxxx` objective key, numeric2 a HUD marker token and
//! numeric0 a signed marker radius in tenths. Messages use the default
//! receive slot, which the shared runtime owns.
use super::contract::*;
use crate::mission::objectives::{OBJECTIVE_PREFIX, typed_token};

/// Self-messages sent while the marked objective's volume is occupied.
pub const OCCUPIED_MESSAGES: [Message; 2] = [Message(0x4108_007d), Message(0x4108_00b1)];

fn key(rt: &Runtime) -> u32 {
    typed_token(rt.numeric[1], OBJECTIVE_PREFIX)
}

/// `800463d0`: activate when the objective's state is 1.
pub fn inactive_poll<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H) -> Outcome {
    let slot = Slot::InactivePoll;
    if rt.disabled() {
        return Ok(Status::Unchanged);
    }
    let state = host
        .objective_state(key(rt))
        .ok_or(pending(slot, Missing::ObjectiveRegistry))?;
    Ok(if state == 1 {
        Status::Activate
    } else {
        Status::Unchanged
    })
}

/// `80046450`: stay active while the objective's state is 1, drive the marker
/// and send the two occupied messages to itself while inside its radius.
pub fn active_update<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H) -> Outcome {
    let slot = Slot::ActiveUpdate;
    if rt.disabled() {
        return Ok(Status::Deactivate);
    }
    let Some((state, flag)) = host
        .objective(key(rt))
        .ok_or(pending(slot, Missing::ObjectiveRegistry))?
    else {
        return Ok(Status::Deactivate);
    };
    if state != 1 {
        return Ok(Status::Deactivate);
    }
    refresh_shape(rt, host);
    if flag != 0 {
        let scaled = tenths(rt.numeric[0]);
        effect(
            host,
            slot,
            KindEffect::A3Marker {
                token: rt.numeric[2],
                scaled_bits: scaled.to_bits(),
            },
        )?;
        if scaled != 0.0 && inside(host, slot, InsideQuery::Plain)? {
            for msg in OCCUPIED_MESSAGES {
                host.deliver(rt, Target::SelfTrigger, msg);
            }
        }
    } else {
        effect(host, slot, KindEffect::A3PlayerHook)?;
    }
    Ok(Status::Unchanged)
}
