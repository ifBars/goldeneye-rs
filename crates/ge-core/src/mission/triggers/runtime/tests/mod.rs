//! Synthetic fixtures only: authored identities, positions and tokens.
mod adapter;
mod base;
mod common_be;
mod dispatch;
mod generic;
mod volume;

use super::*;
use crate::mission::triggers::{
    AnimatorId, AnimatorRequest, FactoryStatus, MapContext, TriggerId, TriggerKind,
};
use crate::mission::world::InstanceId;

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Call {
    Sound {
        trigger: u64,
        resource: u32,
        index: i32,
    },
    Show(u32),
    AfterShow,
    Hide(u32),
    StartAnimator {
        trigger: u64,
        index: i32,
    },
    Signal {
        animator: u64,
        code: u32,
    },
    AnimatorMessage {
        animator: u64,
        channel: u32,
        message: u32,
    },
    Destroy(u64),
    Attached {
        trigger: u64,
        op: AttachedOp,
    },
}

pub(super) struct FakeHost {
    pub point: Option<[f32; 3]>,
    pub room: Option<bool>,
    pub shape: Option<bool>,
    pub muted: Option<bool>,
    pub variant: Option<u32>,
    pub hint: HintOutcome,
    pub after_hint: Applied,
    pub sound: Applied,
    pub animator: AnimatorStart,
    pub attached: AttachedOutcome,
    pub rooms_asked: Vec<u16>,
    pub calls: Vec<Call>,
}

impl Default for FakeHost {
    fn default() -> Self {
        Self {
            point: Some([0.0; 3]),
            room: Some(true),
            shape: Some(true),
            muted: Some(false),
            variant: Some(0),
            hint: HintOutcome::Done,
            after_hint: Applied::Done,
            sound: Applied::Done,
            animator: AnimatorStart::Unavailable,
            attached: AttachedOutcome::Unavailable,
            rooms_asked: Vec::new(),
            calls: Vec::new(),
        }
    }
}

impl Services for FakeHost {}

impl Environment for FakeHost {
    fn reference_point(&mut self) -> Option<[f32; 3]> {
        self.point
    }
    fn room_visible(&mut self, _: TriggerId, room: u16, _: Option<ItemHandle>) -> Option<bool> {
        self.rooms_asked.push(room);
        self.room
    }
    fn shape_contains(&mut self, _: TriggerId, _: [f32; 3]) -> Option<bool> {
        self.shape
    }
    fn flag_writes_muted(&mut self) -> Option<bool> {
        self.muted
    }
    fn flag_value(&mut self, _: u32) -> Option<u32> {
        self.variant
    }
}

impl Effects for FakeHost {
    fn store_flag(&mut self, trigger: TriggerId, resource: u32, index: i32) -> Applied {
        self.calls.push(Call::Sound {
            trigger: trigger.get(),
            resource,
            index,
        });
        self.sound
    }
    fn show_tutorial_hint(&mut self, token: u32) -> HintOutcome {
        self.calls.push(Call::Show(token));
        self.hint
    }
    fn after_tutorial_hint(&mut self) -> Applied {
        self.calls.push(Call::AfterShow);
        self.after_hint
    }
    fn hide_tutorial_hint(&mut self, token: u32) -> HintOutcome {
        self.calls.push(Call::Hide(token));
        self.hint
    }
    fn start_animator(&mut self, request: AnimatorRequest) -> AnimatorStart {
        self.calls.push(Call::StartAnimator {
            trigger: request.trigger.get(),
            index: request.index,
        });
        self.animator.clone()
    }
    fn animator_signal(&mut self, animator: AnimatorId, code: u32) -> Applied {
        self.calls.push(Call::Signal {
            animator: animator.get(),
            code,
        });
        Applied::Done
    }
    fn animator_message(
        &mut self,
        animator: AnimatorId,
        channel: u32,
        message: Message,
    ) -> Applied {
        self.calls.push(Call::AnimatorMessage {
            animator: animator.get(),
            channel,
            message: message.raw(),
        });
        Applied::Done
    }
    fn destroy_animator(&mut self, animator: AnimatorId) -> Applied {
        self.calls.push(Call::Destroy(animator.get()));
        Applied::Done
    }
    fn attached(
        &mut self,
        trigger: TriggerId,
        _: Option<ItemHandle>,
        op: AttachedOp,
    ) -> AttachedOutcome {
        self.calls.push(Call::Attached {
            trigger: trigger.get(),
            op,
        });
        self.attached
    }
}

pub(super) fn id(value: u64) -> TriggerId {
    TriggerId::new(value).unwrap()
}

/// An inactive, enabled seed at the origin with no links.
pub(super) fn seed(value: u64, kind: TriggerKind) -> NodeSeed {
    let kind_seed = match kind {
        TriggerKind::Generic => KindSeed::Generic {
            radius_bits: 0,
            resource: 0,
        },
        _ => KindSeed::Common,
    };
    NodeSeed {
        id: id(value),
        kind,
        map: MapContext {
            instance: InstanceId::new(1).unwrap(),
            map_selector: 1,
        },
        zone: 0x0102,
        ordinal: value as u16,
        factory_status: FactoryStatus::Status1,
        header: 0,
        property_mask: 0,
        position_bits: [0; 4],
        radius_squared_bits: Some(f32::MAX.to_bits()),
        numeric: [0; 16],
        word74: 0,
        word78: 0,
        animator_index_raw: 0,
        animator: None,
        attached: None,
        mode_byte: 0,
        variant_byte: 0,
        links: [Link::Null; 7],
        parent: None,
        kind_seed,
        runtime_flags: 0,
        shape_attached: false,
    }
}

pub(super) fn runtime(seeds: Vec<NodeSeed>) -> Runtime {
    Runtime::new(Graph::new(seeds).unwrap(), Kinds::reconstructed())
}

pub(super) fn state_of(runtime: &Runtime, value: u64) -> u32 {
    runtime.graph().get(id(value)).unwrap().state()
}

pub(super) fn node(runtime: &Runtime, value: u64) -> &Node {
    runtime.graph().get(id(value)).unwrap()
}
