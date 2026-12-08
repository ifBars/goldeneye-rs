//! Synthetic host for handler tests. Every query answer is scripted; every
//! call is recorded in order so tests can assert native call ordering.
mod a3;
mod actors;
mod coverage;
mod radius06;
mod range;
mod relay;
mod resource08;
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
    fn base_message(&mut self, msg: Message) -> Option<u8> {
        self.calls.push(Call::Base(msg.0));
        self.base
    }
    fn deliver(&mut self, target: Target, msg: Message) {
        self.calls.push(Call::Deliver(target, msg.0));
    }
    fn inside(&mut self, query: InsideQuery) -> Option<bool> {
        self.calls.push(Call::Inside(query));
        self.inside.pop_front().flatten()
    }
    fn refresh_shape(&mut self) {
        self.calls.push(Call::Shape);
    }
    fn deactivate_tail(&mut self) {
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
