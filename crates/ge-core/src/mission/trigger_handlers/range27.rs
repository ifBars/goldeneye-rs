//! Range27 (`80573070`), the pickup volume. The poll `800c81c0` spawns the
//! pickup item, the update `800c8090` offers it within a second, tighter
//! radius, and the exit `800c7fb0` releases it and drops the trigger from the
//! native pickup list. The receive slot is Range0c's.
//!
//! The spawn (`800c7d20`) and the take routine (`800c8270`) read the item
//! definition and the player's inventory, so they stay host operations.
use super::contract::*;
use super::range;

/// Numeric3 bit31: the pickup has been taken. The next call finishes it.
pub const TAKEN: u32 = 0x8000_0000;
/// Numeric3 bit8, set by message 0x8f: the take routine is not called.
pub const NO_TAKE: u32 = range::TOGGLE;
/// Largest vertical distance (exclusive) at which the pickup is offered.
pub const TAKE_HEIGHT: f32 = 1.5;

/// The stored state the update writes for a taken pickup.
const TAKEN_RESOURCE_VALUE: u32 = 1;

/// Exit slot `800c7fb0`: the Range0c exit, then ordered removal from the
/// pickup list (`805d19a8`).
pub fn exit<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H) {
    range::exit(rt, host);
    // No result. A host that has stopped answering records nothing further.
    let _ = host.kind_effect(KindEffect::PickupUnregister);
}

/// Inactive poll `800c81c0`. It refreshes no shape, unlike Range0c.
pub fn inactive_poll<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H) -> Outcome {
    let slot = Slot::InactivePoll;
    if rt.numeric[3] & TAKEN != 0 {
        exit(rt, host);
        return Ok(Status::Finish);
    }
    let token = rt.numeric[13];
    if token != 0 && resource(host, slot, token)? != 0 {
        return Ok(Status::Unchanged);
    }
    if rt.disabled() || !inside(host, slot, InsideQuery::Plain)? {
        return Ok(Status::Unchanged);
    }
    effect(host, slot, KindEffect::RangeSpawn)?;
    Ok(Status::Activate)
}

/// Active update `800c8090`.
pub fn active_update<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H) -> Outcome {
    let slot = Slot::ActiveUpdate;
    if rt.numeric[3] & TAKEN != 0 {
        let token = rt.numeric[13];
        if token != 0 {
            // Sent without the sender, so the exit's mute byte does not apply.
            // The exit below then stores the variation byte over it.
            host.resource_notify(token, TAKEN_RESOURCE_VALUE, false);
        }
        exit(rt, host);
        return Ok(Status::Finish);
    }
    if rt.disabled() || !inside(host, slot, InsideQuery::WithDepth)? {
        exit(rt, host);
        return Ok(Status::Deactivate);
    }
    if rt.numeric[3] & NO_TAKE == 0 {
        offer(rt, host)?;
    }
    if rt.item.is_some() && rt.header & range::ITEM_LINK_SEND != 0 {
        effect(host, slot, KindEffect::RangeLinkSend)?;
    }
    host.update_tail();
    Ok(Status::Unchanged)
}

/// Calls the take routine when both ordered `<` tests pass; NaN fails either.
fn offer<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H) -> Result<(), Pending> {
    let slot = Slot::ActiveUpdate;
    let reach = host.reach().ok_or(pending(slot, Missing::InsideTest))?;
    // Native +0x118: numeric2, already an f32 radius, squared.
    let radius = f32::from_bits(rt.numeric[2]);
    let distance = f32::from_bits(reach.distance_squared_bits);
    let height = f32::from_bits(reach.point_y_bits) - f32::from_bits(reach.position_y_bits);
    let near = distance < radius * radius && height.abs() < TAKE_HEIGHT;
    if !near {
        return Ok(());
    }
    let request = KindEffect::PickupTake {
        definition: rt.w78,
        options: rt.numeric[5],
        reserve: rt.numeric[9],
        distance_squared_bits: reach.distance_squared_bits,
        state: PickupState {
            flags: rt.numeric[3],
            stock: [rt.numeric[6], rt.numeric[7], rt.numeric[8]],
        },
    };
    let KindReply::Pickup(state) = effect(host, slot, request)? else {
        return Err(pending(slot, Missing::KindStep));
    };
    rt.numeric[3] = state.flags;
    rt.numeric[6..9].copy_from_slice(&state.stock);
    Ok(())
}
