//! Small volume kinds whose slots reduce to an inside test plus one opaque
//! effect: Radius74 (`8056cf18`), Radius88, Shape71 (`8056cd34`) and AuxAc
//! (`8056cf70`). All of them use the default receive slot.
use super::contract::*;
use crate::mission::objectives::typed_token;

/// Radius74 inactive poll `800329c0`: entering clears numeric2's top two bits
/// and runs one step.
pub fn radius74_inactive_poll<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H) -> Outcome {
    let slot = Slot::InactivePoll;
    if rt.disabled() || !inside(host, slot, InsideQuery::Plain)? {
        return Ok(Status::Unchanged);
    }
    rt.numeric[2] &= 0x3fff_ffff;
    flag(host, slot, KindEffect::Radius74Step)?;
    Ok(Status::Activate)
}

/// Radius74 active update `80032960`: a running step keeps it active.
pub fn radius74_active_update<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H) -> Outcome {
    let slot = Slot::ActiveUpdate;
    if flag(host, slot, KindEffect::Radius74Step)? {
        return Ok(Status::Unchanged);
    }
    if rt.disabled() || !inside(host, slot, InsideQuery::Plain)? {
        return Ok(Status::Deactivate);
    }
    Ok(Status::Unchanged)
}

/// Radius88 inactive poll: the player's entry shows an overlay floor. Its slots
/// come from a described behaviour; that a disabled one stays out follows its
/// sibling kinds.
pub fn radius88_inactive_poll<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H) -> Outcome {
    if rt.disabled() || !inside(host, Slot::InactivePoll, InsideQuery::Plain)? {
        return Ok(Status::Unchanged);
    }
    Ok(Status::Activate)
}

/// Radius88 active update: draws every frame until the player leaves.
pub fn radius88_active_update<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H) -> Outcome {
    let slot = Slot::ActiveUpdate;
    if rt.disabled() || !inside(host, slot, InsideQuery::Plain)? {
        return Ok(Status::Deactivate);
    }
    effect(host, slot, KindEffect::Radius88Draw)?;
    Ok(Status::Unchanged)
}

/// Shape71 inactive poll `80028ec0`: an enabled shape joins the global set.
pub fn shape71_inactive_poll<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H) -> Outcome {
    if rt.disabled() {
        return Ok(Status::Unchanged);
    }
    effect(host, Slot::InactivePoll, KindEffect::Shape71Register)?;
    Ok(Status::Activate)
}

/// Shape71 active update `80028db0`: disabling leaves the set.
pub fn shape71_active_update<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H) -> Outcome {
    if !rt.disabled() {
        return Ok(Status::Unchanged);
    }
    effect(host, Slot::ActiveUpdate, KindEffect::Shape71Unregister)?;
    Ok(Status::Deactivate)
}

/// AuxAc numeric4 token with prefix `5430`.
pub fn aux_token(rt: &Runtime) -> u32 {
    typed_token(rt.numeric[4], 0x5430)
}

/// AuxAc inactive poll `80035460`.
pub fn aux_ac_inactive_poll<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H) -> Outcome {
    let slot = Slot::InactivePoll;
    if rt.disabled() {
        return Ok(Status::Unchanged);
    }
    if aux_token(rt) == 0 && !inside(host, slot, InsideQuery::WithDepth)? {
        return Ok(Status::Unchanged);
    }
    effect(host, slot, KindEffect::AuxAcStart)?;
    Ok(Status::Activate)
}

/// AuxAc active update `800353a0`.
pub fn aux_ac_active_update<H: Host + ?Sized>(rt: &mut Runtime, host: &mut H) -> Outcome {
    let slot = Slot::ActiveUpdate;
    if !rt.disabled() && (aux_token(rt) != 0 || inside(host, slot, InsideQuery::WithDepth)?) {
        return Ok(Status::Unchanged);
    }
    effect(host, slot, KindEffect::AuxAcStop)?;
    Ok(Status::Deactivate)
}
