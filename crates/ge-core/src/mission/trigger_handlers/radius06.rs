//! Subtype 06 proximity volume (vtable `8056da30`). Uses the default receive
//! slot. Numeric1 holds query flags; numeric4 an optional `4200xxxx` resource.
use super::contract::*;
use crate::mission::objectives::typed_token;

/// Numeric1 bit selecting the alternate occupant query.
pub const ALTERNATE_QUERY: u32 = 0x100;
/// Numeric1 bit: while active, mark the occupant instead of testing it.
pub const MARK_OCCUPANT: u32 = 0x40;
/// Numeric1 bit: while active and occupied, re-arm the message send.
pub const REPEAT_SEND: u32 = 0x20;
/// Numeric1 bit: while active, skip the occupant test and stay active.
pub const HOLD: u32 = 0x10;

pub fn resource(rt: &Runtime) -> u32 {
    typed_token(rt.numeric[4], 0x4200)
}

/// Init tail of `80040530`: a present resource whose provider reports nonzero
/// starts the trigger active.
pub fn initial_activation<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H) -> Result<(), Pending> {
    let token = resource(rt);
    if token != 0 && super::contract::resource(host, Slot::InactivePoll, token)? != 0 {
        rt.flags |= FLAG_ACTIVE;
    }
    Ok(())
}

fn query(rt: &Runtime) -> OccupantQuery {
    let flags = rt.numeric[1];
    if flags & ALTERNATE_QUERY != 0 {
        OccupantQuery::Alternate(flags)
    } else {
        OccupantQuery::Primary(flags)
    }
}

fn occupant<H: Host + ?Sized>(
    rt: &Runtime,
    host: &mut H,
    slot: Slot,
) -> Result<Option<Occupant>, Pending> {
    host.occupant(query(rt))
        .ok_or(pending(slot, Missing::Occupants))
}

fn sight<H: Host + ?Sized>(host: &mut H, slot: Slot, occ: Occupant) -> Result<bool, Pending> {
    host.line_of_sight(occ)
        .ok_or(pending(slot, Missing::LineOfSight))
}

/// `80040620`.
pub fn inactive_poll<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H) -> Outcome {
    let slot = Slot::InactivePoll;
    if rt.disabled() {
        return Ok(Status::Unchanged);
    }
    refresh_shape(rt, host);
    let Some(occ) = occupant(rt, host, slot)? else {
        return Ok(Status::Unchanged);
    };
    if rt.w78 != 0 && !sight(host, slot, occ)? {
        return Ok(Status::Unchanged);
    }
    let token = resource(rt);
    if token != 0 {
        host.resource_notify(token, 1, true);
    }
    Ok(Status::Activate)
}

/// `80040700`.
pub fn active_update<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H) -> Outcome {
    let slot = Slot::ActiveUpdate;
    if rt.disabled() {
        host.deactivate_tail(rt);
        return Ok(Status::Deactivate);
    }
    refresh_shape(rt, host);
    let flags = rt.numeric[1];
    let mut status = Status::Unchanged;
    if flags & HOLD == 0 {
        match occupant(rt, host, slot)? {
            None => status = Status::Deactivate,
            Some(occ) if flags & MARK_OCCUPANT != 0 => host.mark_occupant(occ),
            Some(occ) => {
                if rt.w78 != 0 && !sight(host, slot, occ)? {
                    status = Status::Deactivate;
                }
            }
        }
    }
    match status {
        Status::Unchanged if flags & REPEAT_SEND != 0 => rt.flags |= FLAG_SEND_PENDING,
        Status::Deactivate => host.deactivate_tail(rt),
        _ => {}
    }
    Ok(status)
}
