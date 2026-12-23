use super::program::{EVENT_SLOTS, PROGRAM_VERSION, events};
use super::*;
use crate::mission::objectives::{
    COMPLETED_NOTICE_TOKEN, LoadSource, ObjectiveRegistry, ObjectiveRow,
};
use crate::mission::trigger_handlers::{Link, Message, Target};

mod control;
mod lifecycle;
mod trigger_ops;

const LIMITS: Limits = Limits {
    immediate_steps: 256,
    nesting: 4,
};

#[derive(Default)]
struct Mock {
    delivered: Vec<(Target, u32)>,
    notified: Vec<(u32, u32)>,
    notices: Vec<u32>,
    queries: Vec<ScriptQuery>,
    effects: Vec<ScriptEffect>,
    diagnostics: Vec<ScriptDiagnostic>,
    registry: Option<ObjectiveRegistry>,
    difficulty: Option<u8>,
    resource: Option<u32>,
    query_value: Option<u32>,
    gate: Option<CreateGate>,
    locked: Option<bool>,
    lock_clears: u32,
    frame_seconds: Option<f32>,
    ticks: u32,
}

impl Mock {
    fn ready() -> Self {
        Self {
            gate: Some(CreateGate::NotHandled),
            locked: Some(false),
            frame_seconds: Some(0.5),
            difficulty: Some(0),
            resource: Some(0),
            query_value: Some(1),
            ..Self::default()
        }
    }

    fn with_objectives(mut self, keys: &[u32]) -> Self {
        let rows: Vec<ObjectiveRow> = keys
            .iter()
            .map(|&key| ObjectiveRow {
                key,
                level_resource_raw: 0x0100_0001,
                title_text_raw: 0x6100_0000 | (key & 0xffff),
                detail_text_raw: 0,
                hint_raw: u32::MAX,
                flag_raw: 1,
                difficulty_raw: 0,
                state_raw: 0,
            })
            .collect();
        let mut registry = ObjectiveRegistry::new(16, 16);
        registry.load(LoadSource::Rows(&rows)).unwrap();
        self.registry = Some(registry);
        self
    }

    fn state(&mut self, key: u32) -> u16 {
        self.registry.as_mut().unwrap().state(key)
    }
}

impl ScriptHost for Mock {
    fn deliver(&mut self, _: &mut Vm, target: Target, msg: Message) -> Option<()> {
        self.delivered.push((target, msg.0));
        Some(())
    }
    fn resource_query(&mut self, _token: u32) -> Option<u32> {
        self.resource
    }
    fn resource_notify(&mut self, token: u32, value: u32) {
        self.notified.push((token, value));
    }
    fn objectives(&mut self) -> Option<&mut ObjectiveRegistry> {
        self.registry.as_mut()
    }
    fn active_difficulty(&mut self) -> Option<u8> {
        self.difficulty
    }
    fn notice(&mut self, token: u32) {
        self.notices.push(token);
    }
    fn query(&mut self, query: ScriptQuery) -> Option<u32> {
        self.queries.push(query);
        self.query_value
    }
    fn effect(&mut self, effect: ScriptEffect) -> Option<()> {
        self.effects.push(effect);
        Some(())
    }
    fn create_gate(&mut self) -> Option<CreateGate> {
        self.gate
    }
    fn context_locked(&mut self) -> Option<bool> {
        self.locked
    }
    fn clear_context_lock(&mut self) {
        self.lock_clears += 1;
    }
    fn system_tick(&mut self) -> Option<()> {
        self.ticks += 1;
        Some(())
    }
    fn frame_seconds_bits(&mut self) -> Option<u32> {
        self.frame_seconds.map(f32::to_bits)
    }
    fn diagnostic(&mut self, diagnostic: ScriptDiagnostic) {
        self.diagnostics.push(diagnostic);
    }
}

fn i(op: u8, b1: u8, b2: u8, b3: u8, w4: u32, w8: u32) -> Instruction {
    Instruction::new(op, b1, b2, b3, w4, w8)
}

fn state(entry: u16, immediate: bool) -> State {
    State {
        entry,
        immediate: u8::from(immediate),
        thread_flag: 0,
        argument_vars: [0xff, 0xff],
    }
}

/// A program with 32 globals plus `frame` frame variables.
fn program(map: &[(u32, u8)], states: Vec<State>, code: Vec<Instruction>, frame: u8) -> Program {
    let mut event_states = [0xff; EVENT_SLOTS];
    for &(event, state) in map {
        event_states[(event - 0xff) as usize] = state;
    }
    Program {
        event_states,
        variable_count: 32 + frame,
        global_count: 32,
        version: PROGRAM_VERSION,
        states,
        instructions: code,
    }
}

fn links() -> [Link; 8] {
    let mut links = [Link::ABSENT; 8];
    links[0] = Link {
        ordinal: 5,
        bound: true,
    };
    links[1] = Link {
        ordinal: 9,
        bound: true,
    };
    // Bound but serialized absent: never ready.
    links[2] = Link {
        ordinal: -1,
        bound: true,
    };
    links
}

fn vm(program: Program) -> Vm {
    Vm::new(program, links(), LIMITS).unwrap()
}

// Common opcodes.
const END: Instruction = Instruction::new(0x17, 0, 0, 0, 0, 0);
fn send(message: u32, selector: u32) -> Instruction {
    i(0x43, 0, 0, 0x0f, message, selector)
}
fn set(var: u8, value: u32) -> Instruction {
    i(0x0b, 0, 1, 0, value, u32::from(var))
}
fn if_eq(var: u8, value: u32, skip: u32) -> Instruction {
    i(0x02, var, 1, 1, value, skip)
}

#[test]
fn arithmetic_and_comparison_follow_the_native_tables() {
    assert_eq!(arithmetic(3, 5, 7), 12);
    assert_eq!(arithmetic(4, 5, 7), (-2i32) as u32);
    assert_eq!(arithmetic(1, 3, 4), 12);
    assert_eq!(arithmetic(2, 9, 0), 9);
    assert_eq!(arithmetic(2, (-9i32) as u32, 2), (-4i32) as u32);
    assert_eq!(arithmetic(5, 1, 33), 0);
    assert_eq!(arithmetic(6, 0x8000_0000, 40), u32::MAX);
    assert_eq!(arithmetic(10, 3, 4), (-12i32) as u32);
    assert_eq!(arithmetic(11, 8, 0), (-8i32) as u32);
    assert_eq!(arithmetic(0, 8, 8), 0);
    assert_eq!(arithmetic(12, 8, 8), 0);
    assert!(compare(1, 4, 4));
    assert!(!compare(9, 4, 4));
    assert!(compare(2, 5, 4) && compare(4, 3, 4) && compare(3, 4, 4) && compare(5, 4, 4));
    assert!(compare(6, 1, 2) && compare(0x10, 6, 2));
    // Comparisons are signed.
    assert!(compare(4, (-1i32) as u32, 2));
    // Unknown tests return only the inversion bit.
    assert!(!compare(7, 1, 1) && compare(15, 1, 1));
}
