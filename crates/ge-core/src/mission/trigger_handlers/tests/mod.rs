//! Synthetic host for handler tests. Every query answer is scripted; every
//! call is recorded in order so tests can assert native call ordering.
mod a3;
mod actors;
mod area;
mod coverage;
mod exit_path;
mod radius06;
mod range;
mod range27;
mod range_use;
mod relay;
mod resource08;
mod smart_object;
mod volumes;

use std::collections::VecDeque;

use super::*;

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Call {
    Base(u32),
    Deliver(Target, u32),
    Inside(InsideQuery),
    Shape,
    DeactivateTail,
    UpdateTail,
    Resource(u32),
    Notify(u32, u32, bool),
    Occupant(OccupantQuery),
    Sight(Occupant),
    Mark(Occupant),
    Objective(u32),
    ObjectiveState(u32),
    Effect(KindEffect),
    Reach,
    ActorReach,
    Signal(u32),
    Request(Request),
}

#[derive(Default)]
pub(super) struct FakeHost {
    pub calls: Vec<Call>,
    pub base: Option<u8>,
    pub inside: VecDeque<Option<bool>>,
    pub resource: Option<u32>,
    pub occupant: Option<Option<Occupant>>,
    pub sight: Option<bool>,
    pub objective: Option<Option<(u16, u8)>>,
    pub objective_state: Option<u16>,
    pub replies: VecDeque<Option<KindReply>>,
    pub player: Option<bool>,
    pub blocked: Option<bool>,
    pub visible: Option<bool>,
    pub fade: Option<f32>,
    pub level: Option<Option<u32>>,
    pub resident: Option<bool>,
    pub level_pending: Option<bool>,
    pub reach: Option<Reach>,
    pub actor_reach: Option<ActorReach>,
    pub frame_seconds: Option<f32>,
    pub time_scale: Option<f32>,
    pub difficulty: Option<u8>,
}

impl FakeHost {
    pub fn new() -> Self {
        Self {
            base: Some(0),
            ..Self::default()
        }
    }

    pub fn inside(mut self, answers: &[Option<bool>]) -> Self {
        self.inside = answers.iter().copied().collect();
        self
    }

    pub fn replies(mut self, answers: &[Option<KindReply>]) -> Self {
        self.replies = answers.iter().copied().collect();
        self
    }
}

impl Host for FakeHost {
    fn base_message(&mut self, _: &mut Runtime, msg: Message) -> Option<u8> {
        self.calls.push(Call::Base(msg.0));
        self.base
    }
    fn deliver(&mut self, _: &mut Runtime, target: Target, msg: Message) {
        self.calls.push(Call::Deliver(target, msg.0));
    }
    fn inside(&mut self, query: InsideQuery) -> Option<bool> {
        self.calls.push(Call::Inside(query));
        self.inside.pop_front().flatten()
    }
    fn reach(&mut self) -> Option<Reach> {
        self.calls.push(Call::Reach);
        self.reach
    }
    fn actor_reach(&mut self) -> Option<ActorReach> {
        self.calls.push(Call::ActorReach);
        self.actor_reach
    }
    fn signal_animator(&mut self, _: &mut Runtime, event: u32) {
        self.calls.push(Call::Signal(event));
    }
    fn refresh_shape(&mut self) {
        self.calls.push(Call::Shape);
    }
    fn deactivate_tail(&mut self, _: &mut Runtime) {
        self.calls.push(Call::DeactivateTail);
    }
    fn update_tail(&mut self) {
        self.calls.push(Call::UpdateTail);
    }
    fn resource_query(&mut self, token: u32) -> Option<u32> {
        self.calls.push(Call::Resource(token));
        self.resource
    }
    fn resource_notify(&mut self, token: u32, value: u32, with_sender: bool) {
        self.calls.push(Call::Notify(token, value, with_sender));
    }
    fn occupant(&mut self, query: OccupantQuery) -> Option<Option<Occupant>> {
        self.calls.push(Call::Occupant(query));
        self.occupant
    }
    fn line_of_sight(&mut self, occupant: Occupant) -> Option<bool> {
        self.calls.push(Call::Sight(occupant));
        self.sight
    }
    fn mark_occupant(&mut self, occupant: Occupant) {
        self.calls.push(Call::Mark(occupant));
    }
    fn objective(&mut self, key: u32) -> Option<Option<(u16, u8)>> {
        self.calls.push(Call::Objective(key));
        self.objective
    }
    fn objective_state(&mut self, key: u32) -> Option<u16> {
        self.calls.push(Call::ObjectiveState(key));
        self.objective_state
    }
    fn kind_effect(&mut self, effect: KindEffect) -> Option<KindReply> {
        self.calls.push(Call::Effect(effect));
        self.replies.pop_front().flatten()
    }
    fn request(&mut self, request: Request) {
        self.calls.push(Call::Request(request));
    }
    fn player_exists(&mut self) -> Option<bool> {
        self.player
    }
    fn sequence_blocked_by_player(&mut self) -> Option<bool> {
        self.blocked
    }
    fn item_room_visible(&mut self) -> Option<bool> {
        self.visible
    }
    fn prompt_fade_bits(&mut self) -> Option<u32> {
        self.fade.map(f32::to_bits)
    }
    fn trigger_level(&mut self) -> Option<Option<u32>> {
        self.level
    }
    fn level_resident(&mut self, _: u32) -> Option<bool> {
        self.resident
    }
    fn level_change_pending(&mut self) -> Option<bool> {
        self.level_pending
    }
    fn frame_seconds_bits(&mut self) -> Option<u32> {
        self.frame_seconds.map(f32::to_bits)
    }
    fn time_scale_bits(&mut self) -> Option<u32> {
        self.time_scale.map(f32::to_bits)
    }
    fn active_difficulty(&mut self) -> Option<u8> {
        self.difficulty
    }
}

pub(super) fn runtime(numeric: &[(usize, u32)]) -> Runtime {
    let mut words = [0u32; 16];
    for &(index, value) in numeric {
        words[index] = value;
    }
    Runtime::new(0, 0, words)
}

pub(super) fn linked(mut rt: Runtime, links: &[(usize, i32, bool)]) -> Runtime {
    for &(index, ordinal, bound) in links {
        rt.links[index] = Link { ordinal, bound };
    }
    rt
}
