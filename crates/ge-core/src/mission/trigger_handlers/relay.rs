//! Relay kinds whose update and poll slots return constants (2 and 1): an
//! active trigger stays active and an idle one stays idle until a message
//! changes it.
//!
//! - Active91 (`8056d7d0`): starts active unless disabled; toggles on
//!   messages 0x22/0x21 and relays messages to its links.
//! - Common09 (`8056d9b8`): message 0x10 delivers numeric0 to link 0, numeric1 to
//!   link 1 and so on.
use super::contract::*;

/// Constant active-update result shared by these kinds (`8001bf00`).
pub fn constant_active_update() -> Status {
    Status::Activate
}

/// Constant inactive-poll result shared by these kinds (`80008ba0`).
pub fn constant_inactive_poll() -> Status {
    Status::Deactivate
}

/// Active91 init tail (`80044fb0`).
pub fn active91_initial_flags(rt: &mut Runtime) {
    if !rt.disabled() {
        rt.flags |= FLAG_ACTIVE;
    }
}

/// Active91 receive slot (`80045000`). The base message handler is not
/// called. A 0x21 that cannot deactivate suppresses the relay.
pub fn active91_receive<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H, msg: Message) -> Outcome {
    let mut status = Status::Unchanged;
    let mut relay = true;
    match msg.low() {
        0x22 => {
            if !rt.disabled() && !rt.active() {
                status = Status::Activate;
            }
        }
        0x21 => {
            if !rt.disabled() && rt.active() {
                status = Status::Deactivate;
            } else {
                relay = false;
            }
        }
        _ => {}
    }
    if relay {
        let links: Vec<usize> = rt.relay_links().collect();
        for index in links {
            host.deliver(rt, Target::Link(index), msg);
        }
    }
    Ok(status)
}

/// Common09 receive slot (`80040a60`).
pub fn common09_receive<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H, msg: Message) -> Outcome {
    base_message(host, rt, msg)?;
    if msg.low() == 0x10 {
        let links: Vec<usize> = rt.relay_links().collect();
        for index in links {
            let out = Message(rt.numeric[index]);
            host.deliver(rt, Target::Link(index), out);
        }
    }
    Ok(Status::Unchanged)
}
