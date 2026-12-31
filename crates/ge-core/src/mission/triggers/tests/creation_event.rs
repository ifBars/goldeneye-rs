use crate::mission::trigger_scripts::{
    CreateGate, Instruction, Program, ScriptQuery, State as ScriptState,
};
use crate::mission::triggers::runtime::{
    AnimatorStart, Applied, AttachedOp, AttachedOutcome, Effects, Environment, Event, HintOutcome,
    ItemHandle, Message, Services, creation_gate, header, post_creation_event, state,
};
use crate::mission::triggers::*;

use super::registry::{FactoryProbe, budget, common, finish, map, row};

/// Answers only the creation gate and the profile word; every world service
/// stays unavailable.
struct Host {
    linked: bool,
    word: Option<u32>,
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
        Some(creation_gate(true, self.linked, 1, 1))
    }
    fn script_query(&mut self, _: TriggerId, query: ScriptQuery) -> Option<u32> {
        (query == ScriptQuery::ProfileWord)
            .then_some(self.word)
            .flatten()
    }
}

/// Query the profile word; when it is one, send ENABLE to the first link.
fn program() -> Program {
    let mut event_states = [0xff; 32];
    event_states[1] = 0;
    Program {
        event_states,
        variable_count: 2,
        global_count: 1,
        version: 0x38,
        states: vec![ScriptState {
            entry: 0,
            immediate: 0,
            thread_flag: 0,
            argument_vars: [0xff; 2],
        }],
        instructions: vec![
            Instruction::new(0xbb, 0, 0, 0x17, 0, 0),
            Instruction::new(0x02, 0, 1, 1, 1, 2),
            Instruction::new(0x43, 0, 0, 0x0f, 0x4108_0022, 1),
            Instruction::new(0x07, 0, 0, 0, 0, 0),
            Instruction::new(0x17, 0, 0, 0, 0, 0),
        ],
    }
}

fn registry() -> (Registry, TriggerId, TriggerId) {
    let mut registry = Registry::new(budget());
    registry.begin_map(map(1), 2, None).unwrap();
    let mut factory = FactoryProbe::default();
    let mut start = common(1);
    start.property_mask_raw = 1 | 0x0400_0000;
    start.animator_present = true;
    start.reference_ordinals[0] = 1;
    registry.visit(row(0), || Ok(start), &mut factory).unwrap();
    let mut generic = row(1);
    generic.descriptor.native_type_index = 0;
    generic.descriptor.class = 0x1e00_0001;
    generic.descriptor.subtype = 0x1f00_0001;
    let mut payload = common(0);
    payload.header_flags_raw = 0x201;
    registry
        .visit(generic, || Ok(payload), &mut factory)
        .unwrap();
    finish(&mut registry);
    let ids: Vec<_> = registry.objects().iter().map(Trigger::id).collect();
    (registry, ids[0], ids[1])
}

#[test]
fn a_linked_requested_start_point_enables_its_link() {
    let (mut registry, start, target) = registry();
    let mut host = Host {
        linked: true,
        word: Some(1),
    };
    let creation = post_creation_event(&mut registry, start, program(), &mut host).unwrap();
    assert_eq!(creation.report.halted, None);
    assert!(creation.report.requests.is_empty());
    assert!(creation.report.events.iter().any(
        |event| matches!(event, Event::Delivered { from, to, .. } if *from == start && *to == target)
    ));
    assert!(creation.script.is_some());
    let object = registry.trigger(target).unwrap();
    assert_eq!(object.runtime_header_flags_raw() & header::DISABLED, 0);
    assert_ne!(object.runtime_flags_raw() & state::MESSAGED, 0);
    assert_eq!(object.generic().unwrap().mode_bytes(), Some([10, 0]));
}

#[test]
fn a_refused_gate_or_another_word_leaves_the_link_disabled() {
    for (linked, word) in [(false, Some(1)), (true, Some(2))] {
        let (mut registry, start, target) = registry();
        let mut host = Host { linked, word };
        post_creation_event(&mut registry, start, program(), &mut host).unwrap();
        let object = registry.trigger(target).unwrap();
        assert_ne!(object.runtime_header_flags_raw() & header::DISABLED, 0);
    }
}

#[test]
fn a_missing_word_stops_before_the_send() {
    let (mut registry, start, target) = registry();
    let mut host = Host {
        linked: true,
        word: None,
    };
    let creation = post_creation_event(&mut registry, start, program(), &mut host).unwrap();
    assert!(creation.report.halted.is_some());
    let object = registry.trigger(target).unwrap();
    assert_ne!(object.runtime_header_flags_raw() & header::DISABLED, 0);
}

#[test]
fn the_gate_handles_start_points_only() {
    assert_eq!(creation_gate(false, true, 1, 1), CreateGate::NotHandled);
    assert_eq!(creation_gate(true, true, 1, 1), CreateGate::Immediate);
    assert_eq!(creation_gate(true, false, 1, 1), CreateGate::Refused);
    assert_eq!(creation_gate(true, true, 2, 1), CreateGate::Refused);
}
