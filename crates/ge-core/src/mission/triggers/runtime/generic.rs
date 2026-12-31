//! Generic (class 1e000001/subtype 1f000001) runtime: a radius volume that
//! activates while the reference point is inside, keeps its state in an
//! optional numbered flag, and spawns an attached item from its model token on entry.
//!
//! Kind 96, a destructible object, runs the same way. Its damage and the
//! distance at which it has collision are not built.

use super::{
    AttachedOp, Cx, Halt, Inside, KindRuntime, KindSeed, Message, Pending, Response, code, flags,
};
use crate::mission::triggers::TriggerId;

/// Attached-item alpha for a squared distance. Beyond 80% of radius² the
/// alpha falls linearly to zero at the edge; it is never negative. NaN
/// propagates as in the original comparison order.
pub fn fade_alpha(distance_squared: f32, radius_squared: f32) -> f32 {
    if distance_squared > 0.8f32 * radius_squared {
        let alpha = 5.0f32 * ((radius_squared - distance_squared) / radius_squared);
        if 0.0f32 >= alpha { 0.0 } else { alpha }
    } else {
        1.0
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct GenericRuntime {
    /// Kind 96, a destructible object. It is there or gone, without the fade
    /// or the header bits Generic applies to its item.
    pub object: bool,
}

fn generic_fields(cx: &Cx<'_>, id: TriggerId) -> Result<(u32, u32), Halt> {
    match cx.graph.node(id).kind_seed {
        KindSeed::Generic {
            radius_bits,
            resource,
        } => Ok((radius_bits, resource)),
        KindSeed::Common => Err(Halt {
            trigger: id,
            reason: Pending::NotDerived("generic runtime fields"),
        }),
    }
}

fn store(cx: &mut Cx<'_>, id: TriggerId, resource: u32, value: i32) -> Result<(), Halt> {
    cx.applied(
        id,
        |host| host.store_flag(id, resource, value),
        "trigger flag",
    )
}

impl GenericRuntime {
    /// The enter slot (+0x28) reached from a successful inactive poll.
    fn enter(&self, cx: &mut Cx<'_>, id: TriggerId, radius_bits: u32) -> Result<(), Halt> {
        let node = cx.graph.node(id);
        let model = node.word78;
        let variant = (node.property_mask & flags::property::WORD74 != 0).then_some(node.word74);
        // A zero model returns before any item lookup or creation.
        if model != 0
            && let super::AttachedOutcome::Spawned(item) =
                cx.attached_op(id, AttachedOp::Spawn { model, variant })?
        {
            cx.graph.node_mut(id).attached = Some(item);
        }
        let node = cx.graph.node(id);
        if !self.object && node.attached.is_some() && f32::from_bits(radius_bits) != 0.0 {
            let radius_squared = node.radius_squared_bits.ok_or(Halt {
                trigger: id,
                reason: Pending::NotDerived("radius squared"),
            })?;
            let alpha = fade_alpha(f32::MAX, f32::from_bits(radius_squared));
            cx.attached_op(id, AttachedOp::Fade { alpha })?;
        }
        Ok(())
    }
}

impl KindRuntime for GenericRuntime {
    fn active_update(&self, cx: &mut Cx<'_>, id: TriggerId) -> Result<Response, Halt> {
        let inside = if cx.graph.node(id).header & flags::header::DISABLED != 0 {
            Inside::Outside
        } else {
            cx.inside(id)?
        };
        let Inside::Inside { distance_squared } = inside else {
            cx.exit(id)?;
            return Ok(Response::Deactivate);
        };
        if self.object {
            return Ok(Response::Keep);
        }
        let header = cx.graph.node(id).header;
        if cx.graph.node(id).attached.is_some() && header & flags::header::ATTACHED_HIDE != 0 {
            cx.attached_op(id, AttachedOp::Hide)?;
        }
        if cx.graph.node(id).attached.is_some() && header & flags::header::ATTACHED_WAKE != 0 {
            cx.attached_op(id, AttachedOp::Wake)?;
        }
        if cx.graph.node(id).attached.is_some() {
            let radius_squared = cx.graph.node(id).radius_squared_bits.ok_or(Halt {
                trigger: id,
                reason: Pending::NotDerived("radius squared"),
            })?;
            let alpha = fade_alpha(distance_squared, f32::from_bits(radius_squared));
            cx.attached_op(id, AttachedOp::Fade { alpha })?;
        }
        Ok(Response::Keep)
    }

    fn inactive_update(&self, cx: &mut Cx<'_>, id: TriggerId) -> Result<Response, Halt> {
        if cx.graph.node(id).header & flags::header::DISABLED != 0 {
            return Ok(Response::Keep);
        }
        if cx.inside(id)? == Inside::Outside {
            return Ok(Response::Keep);
        }
        let (radius_bits, resource) = generic_fields(cx, id)?;
        if resource != 0 {
            let value = cx
                .host
                .flag_value(resource)
                .ok_or_else(|| Halt::unavailable(id, "trigger flag provider"))?;
            cx.graph.node_mut(id).variant_byte = (value % 10) as u8;
        }
        self.enter(cx, id, radius_bits)?;
        Ok(Response::Activate)
    }

    fn message(&self, cx: &mut Cx<'_>, id: TriggerId, message: Message) -> Result<Response, Halt> {
        cx.base_message(id, message)?;
        let (_, resource) = generic_fields(cx, id)?;
        let (mode, offset) = match message.code() {
            code::ACTIVATE => return Ok(Response::Activate),
            code::ENABLE => (10u8, 10i32),
            code::DISABLE => (20u8, 20i32),
            _ => return Ok(Response::Keep),
        };
        cx.graph.node_mut(id).mode_byte = mode;
        if resource != 0 {
            let value = i32::from(cx.graph.node(id).variant_byte) + offset;
            store(cx, id, resource, value)?;
        }
        Ok(Response::Keep)
    }

    fn exit(&self, cx: &mut Cx<'_>, id: TriggerId) -> Result<(), Halt> {
        let (_, resource) = generic_fields(cx, id)?;
        if resource != 0 {
            let muted = cx
                .host
                .flag_writes_muted()
                .ok_or_else(|| Halt::unavailable(id, "flag mute byte"))?;
            if !muted {
                let node = cx.graph.node(id);
                let value = i32::from(node.variant_byte) + i32::from(node.mode_byte as i8);
                store(cx, id, resource, value)?;
            }
        }
        cx.common_exit(id)
    }
}
