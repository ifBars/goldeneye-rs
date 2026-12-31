//! What the host can answer while the StartPoint's creation script runs: the
//! creation gate and the profile word. Every world service stays unavailable,
//! so a script or delivery that needs one halts.
use ge_core::mission::{
    trigger_scripts::{CreateGate, ScriptQuery},
    triggers::{
        AnimatorId, AnimatorRequest, TriggerId,
        runtime::{
            AnimatorStart, Applied, AttachedOp, AttachedOutcome, Effects, Environment, HintOutcome,
            ItemHandle, Message, Services, creation_gate,
        },
    },
};

pub(super) struct Host {
    /// The StartPoint's item handler is the player.
    pub linked: bool,
    /// The posting StartPoint's numeric 0.
    pub identity: u32,
    /// Game owner +0x338.
    pub requested: u32,
}

impl Environment for Host {
    fn reference_point(&mut self) -> Option<[f32; 3]> {
        None
    }
    fn room_visible(&mut self, _: TriggerId, _: u16, _: Option<ItemHandle>) -> Option<bool> {
        None
    }
    fn shape_contains(&mut self, _: TriggerId, _: [f32; 3]) -> Option<bool> {
        None
    }
    fn flag_writes_muted(&mut self) -> Option<bool> {
        None
    }
    fn flag_value(&mut self, _: u32) -> Option<u32> {
        None
    }
}

impl Effects for Host {
    fn store_flag(&mut self, _: TriggerId, _: u32, _: i32) -> Applied {
        Applied::Unavailable
    }
    fn show_tutorial_hint(&mut self, _: u32) -> HintOutcome {
        HintOutcome::Unavailable
    }
    fn after_tutorial_hint(&mut self) -> Applied {
        Applied::Unavailable
    }
    fn hide_tutorial_hint(&mut self, _: u32) -> HintOutcome {
        HintOutcome::Unavailable
    }
    fn start_animator(&mut self, _: AnimatorRequest) -> AnimatorStart {
        AnimatorStart::Unavailable
    }
    fn animator_signal(&mut self, _: AnimatorId, _: u32) -> Applied {
        Applied::Unavailable
    }
    fn animator_message(&mut self, _: AnimatorId, _: u32, _: Message) -> Applied {
        Applied::Unavailable
    }
    fn destroy_animator(&mut self, _: AnimatorId) -> Applied {
        Applied::Unavailable
    }
    fn attached(&mut self, _: TriggerId, _: Option<ItemHandle>, _: AttachedOp) -> AttachedOutcome {
        AttachedOutcome::Unavailable
    }
}

impl Services for Host {
    fn create_gate(&mut self, _: TriggerId) -> Option<CreateGate> {
        // Only the posting StartPoint runs a creation event here.
        Some(creation_gate(
            true,
            self.linked,
            self.identity,
            self.requested,
        ))
    }
    fn script_query(&mut self, _: TriggerId, query: ScriptQuery) -> Option<u32> {
        // 0x801752e0: XApp::StartLevelChange (0x8000c370) sets app+0x12e
        // until the load ends, so the word is game+0x338.
        (query == ScriptQuery::ProfileWord).then_some(self.requested)
    }
}
