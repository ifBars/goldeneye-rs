//! Range0c (`8056cde0`) and Range82 (`8056cda8`) item volumes. Both share the
//! poll `80031de0`, the update `80031cc0` and the vt+0x20 tail `80031620`.
//! Range27 shares the receive slot and the vt+0x20 tail; its update and poll
//! are in [`super::range27`].
use super::contract::*;

/// Header bit5: activate a spawned item whose controller byte +0x7d is zero.
pub const ITEM_ACTIVATE: u32 = 0x20;
/// Header bit6: run the link send for a spawned item.
pub const ITEM_LINK_SEND: u32 = 0x40;
/// Numeric3 bit toggled by messages 0x8f and 0x90.
pub const TOGGLE: u32 = 0x100;

/// Numeric13 resource whose provider value seeds the variation byte.
fn resource(rt: &Runtime) -> u32 {
    rt.numeric[13]
}

/// Exit slot `80031620`: notify the resource with the variation byte, unless
/// the app suppresses it, then the base deactivation tail. The suppression byte
/// (app +0x191) is a host input folded into `resource_notify`.
pub fn exit<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H) {
    let token = resource(rt);
    if token != 0 {
        host.resource_notify(token, u32::from(rt.counter), true);
    }
    host.deactivate_tail(rt);
}

/// Inactive poll `80031de0`.
pub fn inactive_poll<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H) -> Outcome {
    let slot = Slot::InactivePoll;
    refresh_shape(rt, host);
    if rt.disabled() || !inside(host, slot, InsideQuery::Plain)? {
        return Ok(Status::Unchanged);
    }
    let token = resource(rt);
    if token != 0 {
        rt.counter = (super::contract::resource(host, slot, token)? % 10) as u8;
    }
    effect(host, slot, KindEffect::RangeSpawn)?;
    Ok(Status::Activate)
}

/// Active update `80031cc0`. Item activation and link send depend on the
/// host's live item; this lane passes them as effects.
pub fn active_update<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H) -> Outcome {
    let slot = Slot::ActiveUpdate;
    refresh_shape(rt, host);
    effect(host, slot, KindEffect::RangeRefresh)?;
    if rt.item.is_some() && rt.header & ITEM_ACTIVATE != 0 {
        effect(host, slot, KindEffect::RangeItemActivate)?;
    }
    if rt.item.is_some() && rt.header & ITEM_LINK_SEND != 0 {
        effect(host, slot, KindEffect::RangeLinkSend)?;
    }
    if rt.radius_squared_bits == f32::MAX.to_bits() {
        return Ok(Status::Unchanged);
    }
    if rt.disabled() || !inside(host, slot, InsideQuery::WithDepth)? {
        exit(rt, host);
        return Ok(Status::Deactivate);
    }
    host.update_tail();
    Ok(Status::Unchanged)
}

/// Range0c/Range27 receive slot `80031690` (also the tail of Range82's).
pub fn receive_tail<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H, msg: Message) -> Outcome {
    if base_message(host, rt, msg)? != 0 {
        effect(host, Slot::ReceiveMessage, KindEffect::RangeSpawn)?;
    }
    Ok(match msg.low() {
        0x8f => {
            rt.numeric[3] |= TOGGLE;
            Status::Unchanged
        }
        0x90 => {
            rt.numeric[3] &= !TOGGLE;
            Status::Unchanged
        }
        0 => Status::Activate,
        _ => Status::Unchanged,
    })
}

/// Range82 receive slot `80032220`: the door's own messages, then the shared
/// tail. How the panels move is the host's.
pub fn range82_receive<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H, msg: Message) -> Outcome {
    let slot = Slot::ReceiveMessage;
    if matches!(msg.low(), 0xa5 | 0xa9) {
        rt.numeric[6] &= !super::range_use::LOCKED;
    }
    match msg.low() {
        0x10 | 0xa9 => {
            effect(host, slot, KindEffect::DoorOpen)?;
        }
        0x11 => {
            effect(host, slot, KindEffect::DoorClose)?;
        }
        0xa6 => {
            effect(host, slot, KindEffect::DoorHold)?;
        }
        _ => {}
    }
    receive_tail(rt, host, msg)
}
