//! Runtime seeds built from registered triggers. A seed carries only values the
//! constructors actually derived; anything else stays absent.

use anyhow::{Result, bail};

use super::{ItemHandle, Link, Node, flags};
use crate::mission::triggers::{
    AnimatorId, AnimatorState, FactoryStatus, MapContext, Reference, Trigger, TriggerId,
    TriggerKind,
};

/// Kind values the runtime handlers read beyond the common record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KindSeed {
    Generic {
        /// The original's +0x98 radius (f32 bits).
        radius_bits: u32,
        /// Numbered flag that remembers this trigger, zero when absent.
        resource: u32,
    },
    /// No kind-specific runtime fields beyond the common record.
    Common,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NodeSeed {
    pub id: TriggerId,
    pub kind: TriggerKind,
    pub map: MapContext,
    pub zone: u16,
    pub ordinal: u16,
    pub factory_status: FactoryStatus,
    pub header: u32,
    pub property_mask: u32,
    pub position_bits: [u32; 4],
    /// `None` when the kind's constructor has not been shown to derive it.
    pub radius_squared_bits: Option<u32>,
    pub numeric: [u32; 16],
    pub word74: u32,
    pub word78: u32,
    pub animator_index_raw: i32,
    pub animator: Option<AnimatorId>,
    pub attached: Option<ItemHandle>,
    pub mode_byte: u8,
    pub variant_byte: u8,
    pub links: [Link; 7],
    pub parent: Option<TriggerId>,
    pub kind_seed: KindSeed,
    /// State word bits the constructor set besides active.
    pub runtime_flags: u32,
    /// A shape with a live payload is bound.
    pub shape_attached: bool,
}

impl NodeSeed {
    /// The node's activation bit comes from the constructor status.
    pub fn starts_active(&self) -> bool {
        matches!(self.factory_status, FactoryStatus::Status2)
    }

    /// Builds a seed from a registered, reference-fixed trigger. Status 2 rows
    /// start active; their registration-time animator start is already part of
    /// the registry's animator state. Resource providers that were not
    /// resolved leave the mode bytes unknown and are rejected here.
    pub fn from_trigger(trigger: &Trigger) -> Result<Self> {
        if !trigger.is_registered() {
            bail!("unregistered trigger has no runtime node");
        }
        let animator = match trigger.animator() {
            AnimatorState::Initialized(id) => Some(id),
            AnimatorState::NotRequired | AnimatorState::Failed | AnimatorState::StoppedAbsent => {
                None
            }
            AnimatorState::Pending => bail!("trigger animator start is still pending"),
        };
        let mut links = [Link::Null; 7];
        for (slot, reference) in trigger.references()[..7].iter().enumerate() {
            links[slot] = match *reference {
                Reference::Null => Link::Null,
                Reference::Trigger(id) => Link::Trigger(id),
                Reference::Blocked { ordinal } => Link::Blocked { ordinal },
                Reference::Unresolved => bail!("trigger references are not fixed"),
            };
        }
        let common = trigger.common();
        let (radius_squared_bits, kind_seed, mode, numeric) = match trigger.kind() {
            TriggerKind::Generic | TriggerKind::Object96 => {
                let state = trigger
                    .generic()
                    .ok_or_else(|| anyhow::anyhow!("generic trigger lacks derived state"))?;
                let Some([mode, variant]) = state.mode_bytes() else {
                    bail!("generic flag bytes are unresolved");
                };
                (
                    Some(state.radius_squared_bits()),
                    KindSeed::Generic {
                        radius_bits: state.radius_bits(),
                        resource: state.resource_reference(),
                    },
                    [mode, variant],
                    *trigger.runtime_numeric(),
                )
            }
            // Kinds without a derived radius² or provider byte keep the
            // common record's values unset.
            _ => {
                let (radius_squared_bits, mode) = derived(trigger)?;
                (
                    radius_squared_bits,
                    KindSeed::Common,
                    mode,
                    *trigger.runtime_numeric(),
                )
            }
        };
        let status = trigger
            .registration_status()
            .unwrap_or(trigger.factory_status());
        Ok(Self {
            id: trigger.id(),
            kind: trigger.kind(),
            map: trigger.map(),
            zone: trigger.zone(),
            ordinal: trigger.ordinal(),
            factory_status: status,
            header: trigger.runtime_header_flags_raw(),
            property_mask: common.property_mask_raw,
            position_bits: common.position_bits,
            radius_squared_bits,
            numeric,
            word74: common.word_74_raw,
            word78: common.word_78_raw,
            animator_index_raw: common.animator_index_raw,
            animator,
            // +0x0c, already linked when phase 21 attached an item.
            attached: trigger.attached_item().map(|item| ItemHandle(item.get())),
            mode_byte: mode[0],
            variant_byte: mode[1],
            links,
            parent: trigger.parent(),
            kind_seed,
            runtime_flags: trigger.runtime_flags_raw() & !flags::state::ACTIVE,
            shape_attached: trigger.common_shape().is_some(),
        })
    }

    pub(super) fn into_node(self) -> Node {
        let state = match self.factory_status {
            FactoryStatus::Status2 => flags::state::ACTIVE,
            FactoryStatus::Status1 => 0,
        };
        Node {
            id: self.id,
            kind: self.kind,
            map: self.map,
            zone: self.zone,
            ordinal: self.ordinal,
            room: self.zone,
            header: self.header,
            property_mask: self.property_mask,
            state: state | self.runtime_flags,
            position_bits: self.position_bits,
            radius_squared_bits: self.radius_squared_bits,
            numeric: self.numeric,
            word74: self.word74,
            word78: self.word78,
            animator_index_raw: self.animator_index_raw,
            animator: self.animator,
            attached: self.attached,
            mode_byte: self.mode_byte,
            variant_byte: self.variant_byte,
            links: self.links,
            parent: self.parent,
            children: Vec::new(),
            kind_seed: self.kind_seed,
            shape_attached: self.shape_attached,
            script: None,
            script_halted: false,
        }
    }
}

/// radius² and the `+0x8e`/`+0x8f` bytes each non-Generic constructor derived.
fn derived(trigger: &Trigger) -> Result<(Option<u32>, [u8; 2])> {
    fn built<T: Copy>(state: Option<&T>) -> Result<T> {
        state
            .copied()
            .ok_or_else(|| anyhow::anyhow!("trigger lacks derived state"))
    }
    fn resolved(low: Option<u8>) -> Result<u8> {
        low.ok_or_else(|| anyhow::anyhow!("trigger provider byte is unresolved"))
    }
    let none = [0, 0];
    Ok(match trigger.kind() {
        TriggerKind::A3 => (Some(built(trigger.a3())?.radius_squared_bits()), none),
        TriggerKind::Actor12 => (
            trigger
                .actor12()
                .and_then(|state| state.radius_squared_bits()),
            none,
        ),
        TriggerKind::Ad => (Some(built(trigger.ad())?.radius_squared_bits()), none),
        TriggerKind::AuxAc => (
            trigger.aux_ac().map(|state| state.radius_squared_bits()),
            none,
        ),
        TriggerKind::Radius03 => {
            let state = built(trigger.radius03())?;
            (
                Some(state.radius_squared_bits()),
                [state.mode_high_byte(), resolved(state.mode_low_byte())?],
            )
        }
        TriggerKind::Radius06 => (Some(built(trigger.radius06())?.radius_squared_bits()), none),
        TriggerKind::Radius1b => (Some(built(trigger.radius1b())?.radius_squared_bits()), none),
        TriggerKind::Radius74 => (Some(built(trigger.radius74())?.radius_squared_bits()), none),
        TriggerKind::Radius88 => (Some(built(trigger.radius88())?.radius_squared_bits()), none),
        TriggerKind::Shape71 => (
            trigger.shape71().map(|state| state.radius_squared_bits()),
            none,
        ),
        TriggerKind::ZoneB3 => {
            let radius = super::super::numeric::signed_tenths(trigger.common().numeric[0]);
            (Some((radius * radius).to_bits()), none)
        }
        TriggerKind::Doorway99 => (
            Some(super::super::area::doorway_radius_squared_bits(
                trigger.common().numeric[0],
            )),
            [0, crate::mission::trigger_handlers::area::NO_SIDE],
        ),
        TriggerKind::Range0c => {
            let state = built(trigger.range0c())?;
            (
                Some(state.radius_squared_bits()),
                [state.mode_high_byte(), resolved(state.mode_low_byte())?],
            )
        }
        TriggerKind::Range27 => {
            let state = built(trigger.range27())?;
            (
                Some(state.radius_squared_bits()),
                [state.mode_high_byte(), resolved(state.mode_low_byte())?],
            )
        }
        TriggerKind::Range82 => {
            let state = built(trigger.range82())?;
            (
                Some(state.radius_squared_bits()),
                [state.mode_high_byte(), resolved(state.mode_low_byte())?],
            )
        }
        TriggerKind::Resource08 => {
            let state = built(trigger.resource08())?;
            (
                None,
                [state.mode_high_byte(), resolved(state.mode_low_byte())?],
            )
        }
        TriggerKind::Generic
        | TriggerKind::SmartObjectA4
        | TriggerKind::CoverA5
        | TriggerKind::PositionA9
        | TriggerKind::Object96
        | TriggerKind::StartPoint
        | TriggerKind::CommonBe
        | TriggerKind::Active91
        | TriggerKind::Common09
        | TriggerKind::Common8A
        | TriggerKind::Switch9a => (None, none),
    })
}
