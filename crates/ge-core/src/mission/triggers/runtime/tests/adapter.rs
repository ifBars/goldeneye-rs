//! Authored walkthroughs over the registry, handlers and script VM together.
//! Every identity, position, key and program here is invented.
use std::collections::HashMap;
use std::sync::Arc;

use super::*;
use crate::mission::objectives::{
    COMPLETED_NOTICE_TOKEN, LoadSource, ObjectiveRegistry, ObjectiveRow,
};
use crate::mission::trigger_handlers::{
    self as handlers, KindEffect, KindReply, LevelChange, Occupant, OccupantQuery, Request,
    radius1b, radius03, range27,
};
use crate::mission::trigger_scripts::program::{EVENT_SLOTS, PROGRAM_VERSION, events};
use crate::mission::trigger_scripts::{self as scripts, CreateGate, Instruction, Program, State};

const GOAL_KEY: u32 = 0x5320_0001;
const NEXT_KEY: u32 = 0x5320_0002;
const NEXT_TITLE: u32 = 0x6100_0002;
const HINT: u32 = 0x4700_0009;
const EXIT_LEVEL: u32 = 0x0100_0042;
const THIS_LEVEL: u32 = 0x0100_0007;
const DEFINITION: u32 = 0x8400_00aa;
const ENABLE: u32 = 0x4108_0022;
const FIRST_LINK: u32 = 0x4901_0000;

const GOAL: u64 = 1;
const CUE: u64 = 2;
const EXIT: u64 = 3;
const MARKER: u64 = 4;
const TIP: u64 = 5;

struct World {
    player: [f32; 3],
    objectives: Option<ObjectiveRegistry>,
    programs: HashMap<u64, Arc<Program>>,
    gate: Option<CreateGate>,
    spawn: Option<KindReply>,
    stored: Option<u32>,
    resident: bool,
    actor: Option<[f32; 3]>,
    level: Option<Option<u32>>,
    hints: Vec<u32>,
    instances: u64,
    performs: bool,
    performed: Vec<Work>,
}

impl World {
    fn new() -> Self {
        let rows: Vec<ObjectiveRow> = [GOAL_KEY, NEXT_KEY]
            .into_iter()
            .map(|key| ObjectiveRow {
                key,
                level_resource_raw: THIS_LEVEL,
                title_text_raw: 0x6100_0000 | (key & 0xffff),
                detail_text_raw: 0,
                hint_raw: u32::MAX,
                flag_raw: 1,
                difficulty_raw: 0,
                state_raw: 0,
            })
            .collect();
        let mut objectives = ObjectiveRegistry::new(8, 8);
        objectives.load(LoadSource::Rows(&rows)).unwrap();
        Self {
            player: [50.0, 0.0, 0.0],
            objectives: Some(objectives),
            programs: HashMap::new(),
            gate: Some(CreateGate::NotHandled),
            spawn: Some(KindReply::Spawned(Some(handlers::ItemHandle(70)))),
            stored: None,
            resident: false,
            actor: None,
            level: Some(Some(THIS_LEVEL)),
            hints: Vec::new(),
            instances: 0,
            performs: false,
            performed: Vec::new(),
        }
    }

    fn with_program(mut self, trigger: u64, program: Program) -> Self {
        self.programs.insert(trigger, Arc::new(program));
        self
    }

    fn state(&mut self, key: u32) -> u16 {
        self.objectives.as_mut().unwrap().state(key)
    }
}

impl Environment for World {
    fn reference_point(&mut self) -> Option<[f32; 3]> {
        Some(self.player)
    }
    fn room_visible(&mut self, _: TriggerId, _: u16, _: Option<ItemHandle>) -> Option<bool> {
        Some(true)
    }
    fn shape_contains(&mut self, _: TriggerId, _: [f32; 3]) -> Option<bool> {
        None
    }
    fn flag_writes_muted(&mut self) -> Option<bool> {
        Some(false)
    }
    fn flag_value(&mut self, _: u32) -> Option<u32> {
        None
    }
}

impl Effects for World {
    fn store_flag(&mut self, _: TriggerId, _: u32, _: i32) -> Applied {
        Applied::Unavailable
    }
    fn show_tutorial_hint(&mut self, token: u32) -> HintOutcome {
        self.hints.push(token);
        HintOutcome::Done
    }
    fn after_tutorial_hint(&mut self) -> Applied {
        Applied::Done
    }
    fn hide_tutorial_hint(&mut self, _: u32) -> HintOutcome {
        HintOutcome::Done
    }
    fn start_animator(&mut self, request: AnimatorRequest) -> AnimatorStart {
        let Some(program) = self.programs.get(&request.trigger.get()) else {
            return AnimatorStart::MapDataMissing;
        };
        self.instances += 1;
        AnimatorStart::Script {
            id: AnimatorId::new(self.instances).unwrap(),
            program: Arc::clone(program),
        }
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
        AttachedOutcome::Done
    }
}

impl Services for World {
    fn perform(&mut self, _: TriggerId, work: Work) -> Applied {
        if !self.performs {
            return Applied::Unavailable;
        }
        self.performed.push(work);
        Applied::Done
    }
    fn objectives(&mut self) -> Option<&mut ObjectiveRegistry> {
        self.objectives.as_mut()
    }
    fn occupant(&mut self, _: TriggerId, _: OccupantQuery) -> Option<Option<Occupant>> {
        // The only occupant query in these fixtures is the exit volume's.
        Some((distance_squared([20.0, 0.0, 0.0], self.player) <= 9.0).then_some(Occupant(1)))
    }
    fn resource_query(&mut self, _: u32) -> Option<u32> {
        self.stored
    }
    fn kind_query(&mut self, _: TriggerId, effect: KindEffect) -> Option<KindReply> {
        match effect {
            KindEffect::Actor12ActorResident => Some(KindReply::Flag(self.resident)),
            _ => self.spawn,
        }
    }
    fn actor_position(&mut self, _: TriggerId) -> Option<[f32; 3]> {
        self.actor
    }
    fn player_exists(&mut self) -> Option<bool> {
        Some(true)
    }
    fn sequence_blocked_by_player(&mut self) -> Option<bool> {
        Some(false)
    }
    fn trigger_level(&mut self, _: TriggerId) -> Option<Option<u32>> {
        self.level
    }
    fn active_difficulty(&mut self) -> Option<u8> {
        Some(0)
    }
    fn create_gate(&mut self, _: TriggerId) -> Option<CreateGate> {
        self.gate
    }
}

fn op(code: u8, w4: u32, w8: u32) -> Instruction {
    Instruction::new(code, 0, 0, 0x0f, w4, w8)
}

const END: Instruction = Instruction::new(0x17, 0, 0, 0, 0, 0);

/// Each entry is (event, instructions run synchronously for it).
fn program(entries: &[(u32, &[Instruction])]) -> Program {
    let mut event_states = [0xff; EVENT_SLOTS];
    let mut states = Vec::new();
    let mut instructions = Vec::new();
    for (index, (event, code)) in entries.iter().enumerate() {
        event_states[(event - events::MAIN) as usize] = index as u8;
        states.push(State {
            entry: instructions.len() as u16,
            immediate: 1,
            thread_flag: 0,
            argument_vars: [0xff, 0xff],
        });
        instructions.extend_from_slice(code);
        instructions.push(END);
    }
    Program {
        event_states,
        variable_count: 32,
        global_count: 32,
        version: PROGRAM_VERSION,
        states,
        instructions,
    }
}

/// Completes the goal, activates the next objective, enables link 0 and
/// link 1.
fn goal_program() -> Program {
    program(&[(
        events::MAIN,
        &[
            op(0xb7, 2, GOAL_KEY),
            op(0xb7, 1, NEXT_KEY),
            op(0x43, ENABLE, 1),
            op(0x43, ENABLE, 2),
        ],
    )])
}

fn scripted(value: u64, kind: TriggerKind) -> NodeSeed {
    let mut seed = seed(value, kind);
    seed.header = header::SKIP_ROOM_GATE;
    seed.property_mask = property::ANIMATOR;
    seed
}

fn exit_path() -> Runtime {
    let mut goal = scripted(GOAL, TriggerKind::Range0c);
    goal.radius_squared_bits = Some(25.0f32.to_bits());
    goal.links[0] = Link::Trigger(id(CUE));
    goal.links[1] = Link::Trigger(id(TIP));

    let mut cue = seed(CUE, TriggerKind::Radius03);
    cue.header = header::SKIP_ROOM_GATE | header::DISABLED;
    cue.radius_squared_bits = Some(0.0f32.to_bits());
    cue.numeric[1] = radius03::KEEP_DONE | radius03::NO_BUSY;
    cue.word78 = DEFINITION;
    cue.links[0] = Link::Trigger(id(EXIT));

    let mut exit = seed(EXIT, TriggerKind::Radius1b);
    exit.header = header::SKIP_ROOM_GATE | header::DISABLED;
    exit.position_bits[0] = 20.0f32.to_bits();
    exit.radius_squared_bits = Some(9.0f32.to_bits());
    exit.numeric[1] = EXIT_LEVEL;
    exit.numeric[2] = 1;
    exit.numeric[3] = radius1b::FORCE;

    let mut marker = seed(MARKER, TriggerKind::A3);
    marker.numeric[1] = NEXT_KEY;

    let mut tip = seed(TIP, TriggerKind::CommonBe);
    tip.header = header::SKIP_ROOM_GATE | header::DISABLED;
    tip.numeric[0] = HINT;

    Runtime::new(
        Graph::new(vec![goal, cue, exit, marker, tip]).unwrap(),
        Kinds::tutorial(),
    )
}

fn work(report: &PassReport) -> Vec<(u64, Work)> {
    report
        .requests
        .iter()
        .map(|request| (request.trigger.get(), request.work))
        .collect()
}

#[test]
fn walkthrough_from_entry_through_objectives_to_the_level_change() {
    let mut world = World::new().with_program(GOAL, goal_program());
    let mut rt = exit_path();

    let report = rt.tree_pass(&mut world);
    assert!(report.complete(), "{:?}", report.halted);
    assert!(report.requests.is_empty());
    assert!(rt.graph().nodes().iter().all(|node| !node.is_active()));

    // Entering the goal volume runs its script.
    world.player = [0.0; 3];
    let report = rt.tree_pass(&mut world);
    assert!(report.complete(), "{:?}", report.halted);
    assert_eq!(world.state(GOAL_KEY), 2);
    assert_eq!(world.state(NEXT_KEY), 1);
    assert_eq!(world.hints, vec![HINT]);
    assert_eq!(
        work(&report),
        vec![
            (GOAL, Work::Kind(KindEffect::RangeSpawn)),
            (GOAL, Work::Notice(COMPLETED_NOTICE_TOKEN)),
            (GOAL, Work::Notice(NEXT_TITLE)),
        ]
    );
    // The enabled cue activated and created its sequence in the same pass.
    assert!(node(&rt, CUE).is_active());
    assert_eq!(node(&rt, CUE).attached(), Some(ItemHandle(70)));
    assert!(node(&rt, MARKER).is_active());
    assert_eq!(
        node(&rt, EXIT).header() & header::DISABLED,
        header::DISABLED
    );

    let report = rt.tree_pass(&mut world);
    assert!(report.complete(), "{:?}", report.halted);
    assert!(work(&report).contains(&(
        MARKER,
        Work::Kind(KindEffect::A3Marker {
            token: 0,
            scaled_bits: 0
        })
    )));

    // The sequence's message command enables the exit, which stays idle.
    let report = rt.sequence_message(&mut world, id(CUE), Message::new(ENABLE), FIRST_LINK);
    assert!(report.complete(), "{:?}", report.halted);
    assert_eq!(node(&rt, EXIT).header() & header::DISABLED, 0);
    assert_eq!(state_of(&rt, EXIT) & state::ACTIVE, 0);
    assert_eq!(rt.pending_level_change(), None);

    // Walking into the exit volume requests the level.
    world.player = [20.0, 0.0, 0.0];
    let report = rt.tree_pass(&mut world);
    assert!(report.complete(), "{:?}", report.halted);
    let change = LevelChange {
        level: EXIT_LEVEL,
        entrance: 1,
        stored: false,
        extra: 0,
    };
    let exit_work: Vec<Work> = work(&report)
        .into_iter()
        .filter_map(|(trigger, work)| (trigger == EXIT).then_some(work))
        .collect();
    assert_eq!(
        exit_work,
        vec![
            Work::Trigger(Request::HoldPlayer {
                at_least_bits: 1.0f32.to_bits()
            }),
            Work::Trigger(Request::RecordCurrentLevel(THIS_LEVEL)),
            Work::Trigger(Request::LevelChange(change)),
        ]
    );
    assert_eq!(rt.pending_level_change(), Some(change));
    // Leaving the goal volume deactivated it and dropped its script.
    assert!(!node(&rt, GOAL).is_active());
    assert!(node(&rt, GOAL).script().is_none());

    // The sequence ends and the host removes it.
    assert!(rt.sequence_finished(&mut world, id(CUE)).complete());
    assert!(rt.item_gone(id(CUE), ItemHandle(70)));
    assert!(rt.tree_pass(&mut world).complete());
    assert!(!node(&rt, CUE).is_active());

    assert_eq!(rt.take_level_change(), Some(change));
    let report = rt.tree_pass(&mut world);
    assert!(report.complete());
    assert_eq!(rt.pending_level_change(), None, "the latch holds");
}

#[test]
fn a_missing_objective_owner_stops_the_script_and_keeps_earlier_state() {
    let mut world = World::new().with_program(GOAL, goal_program());
    world.objectives = None;
    world.player = [0.0; 3];
    let mut rt = exit_path();
    let report = rt.tree_pass(&mut world);
    assert_eq!(
        report.halted,
        Some(Halt {
            trigger: id(GOAL),
            reason: Pending::Script(scripts::Missing::Objectives)
        })
    );
    assert!(node(&rt, GOAL).is_active());
    assert!(node(&rt, GOAL).script().is_some(), "partial instance kept");
    assert!(
        !node(&rt, CUE).is_active(),
        "later instructions did not run"
    );
    assert_eq!(
        work(&report),
        vec![(GOAL, Work::Kind(KindEffect::RangeSpawn))],
        "work issued before the halt is still reported"
    );
}

#[test]
fn unavailable_script_gate_spawn_and_level_are_explicit() {
    let mut world = World::new().with_program(GOAL, goal_program());
    world.gate = None;
    world.player = [0.0; 3];
    let report = exit_path().tree_pass(&mut world);
    assert_eq!(
        report.halted.unwrap().reason,
        Pending::Script(scripts::Missing::CreateGate)
    );

    let mut world = World::new().with_program(GOAL, goal_program());
    world.spawn = None;
    world.player = [0.0; 3];
    let mut rt = exit_path();
    let report = rt.tree_pass(&mut world);
    assert_eq!(report.halted.unwrap().trigger, id(CUE));
    assert_eq!(
        report.halted.unwrap().reason,
        Pending::Handler(handlers::Pending {
            slot: handlers::Slot::ActiveUpdate,
            missing: handlers::Missing::KindStep
        })
    );
    assert_eq!(node(&rt, CUE).attached(), None);

    let mut world = World::new();
    world.level = None;
    world.player = [20.0, 0.0, 0.0];
    let mut rt = exit_path();
    rt.post_message(&mut world, id(CUE), id(EXIT), Message::new(ENABLE));
    let report = rt.tree_pass(&mut world);
    assert_eq!(report.halted.unwrap().trigger, id(EXIT));
    assert_ne!(node(&rt, EXIT).numeric()[3] & radius1b::FIRED, 0);
    assert_eq!(rt.pending_level_change(), None);
}

#[test]
fn a_script_message_to_its_own_trigger_reenters_the_same_vm() {
    let program = program(&[
        (events::MAIN, &[op(0x43, 0x4108_0010, 0)]),
        (events::MESSAGE, &[op(0xb7, 2, GOAL_KEY)]),
    ]);
    let mut world = World::new().with_program(GOAL, program);
    let mut rt = Runtime::new(
        Graph::new(vec![scripted(GOAL, TriggerKind::Range0c)]).unwrap(),
        Kinds::tutorial(),
    );
    let report = rt.force_activate(&mut world, id(GOAL));
    assert!(report.complete(), "{:?}", report.halted);
    assert_eq!(world.state(GOAL_KEY), 2);
    let vm = node(&rt, GOAL).script().unwrap();
    assert_eq!(vm.globals()[7], 0x4108_0010);
    assert_ne!(state_of(&rt, GOAL) & state::MESSAGE_10, 0);
}

#[test]
fn a_script_that_destroys_itself_through_a_delivery_stops() {
    let program = program(&[(events::MAIN, &[op(0x43, 0x21, 0), op(0xb7, 2, GOAL_KEY)])]);
    let mut world = World::new().with_program(GOAL, program);
    let mut rt = Runtime::new(
        Graph::new(vec![scripted(GOAL, TriggerKind::Active91)]).unwrap(),
        Kinds::tutorial(),
    );
    let report = rt.force_activate(&mut world, id(GOAL));
    assert_eq!(report.halted.unwrap().reason, Pending::ScriptReplaced);
    assert!(node(&rt, GOAL).script().is_none());
    assert_eq!(world.state(GOAL_KEY), 0);
}

#[test]
fn a_relay_cycle_halts_at_the_delivery_bound() {
    let mut first = seed(1, TriggerKind::Active91);
    first.links[0] = Link::Trigger(id(2));
    let mut second = seed(2, TriggerKind::Active91);
    second.links[0] = Link::Trigger(id(1));
    let mut rt = Runtime::new(Graph::new(vec![first, second]).unwrap(), Kinds::tutorial());
    let report = rt.post_message(&mut World::new(), id(1), id(2), Message::new(0x22));
    assert_eq!(report.halted.unwrap().reason, Pending::DeliveryDepth);
}

#[test]
fn a_handler_self_delivery_keeps_what_the_receive_slot_wrote() {
    let mut marker = seed(MARKER, TriggerKind::A3);
    marker.header = header::SKIP_ROOM_GATE;
    marker.factory_status = FactoryStatus::Status2;
    marker.numeric[0] = 100;
    marker.numeric[1] = NEXT_KEY;
    let mut rt = Runtime::new(Graph::new(vec![marker]).unwrap(), Kinds::tutorial());
    let mut world = World::new();
    world.player = [0.0; 3];
    world.objectives.as_mut().unwrap().set_state(NEXT_KEY, 1, 0);
    let report = rt.tree_pass(&mut world);
    assert!(report.complete(), "{:?}", report.halted);
    assert_eq!(state_of(&rt, MARKER), state::ACTIVE | state::MESSAGED);
    let delivered = report
        .events
        .iter()
        .filter(|event| matches!(event, Event::Delivered { .. }))
        .count();
    assert_eq!(delivered, 2);
}

#[test]
fn registration_starts_scripts_and_their_threads_tick_after_the_pass() {
    // A spawned (not synchronous) state that waits one frame, then completes.
    let mut program = program(&[(
        events::MAIN,
        &[Instruction::new(0x23, 0, 1, 0, 1, 0), op(0xb7, 2, GOAL_KEY)],
    )]);
    program.states[0].immediate = 0;
    let mut goal = scripted(GOAL, TriggerKind::Active91);
    goal.factory_status = FactoryStatus::Status2;
    let mut rt = Runtime::new(Graph::new(vec![goal]).unwrap(), Kinds::tutorial());
    let mut world = World::new().with_program(GOAL, program);
    assert!(rt.start_registered_scripts(&mut world).complete());
    assert!(node(&rt, GOAL).script().unwrap().has_threads());

    let report = rt.tree_pass(&mut world);
    assert_eq!(
        report.halted.unwrap().reason,
        Pending::Script(scripts::Missing::SystemTick),
        "the script system hook has no default"
    );
}

#[test]
fn a_host_that_performs_work_leaves_nothing_pending_but_the_level() {
    let mut world = World::new().with_program(GOAL, goal_program());
    world.performs = true;
    world.player = [0.0; 3];
    let mut rt = exit_path();
    let report = rt.tree_pass(&mut world);
    assert!(report.complete(), "{:?}", report.halted);
    assert!(report.requests.is_empty());
    assert_eq!(
        world.performed,
        vec![
            Work::Kind(KindEffect::RangeSpawn),
            Work::Notice(COMPLETED_NOTICE_TOKEN),
            Work::Notice(NEXT_TITLE),
        ]
    );

    rt.sequence_message(&mut world, id(CUE), Message::new(ENABLE), FIRST_LINK);
    world.player = [20.0, 0.0, 0.0];
    let report = rt.tree_pass(&mut world);
    assert!(report.complete(), "{:?}", report.halted);
    assert_eq!(
        report.requests.len(),
        1,
        "the level change is always reported"
    );
    assert!(matches!(
        report.requests[0].work,
        Work::Trigger(Request::LevelChange(_))
    ));
    assert!(rt.pending_level_change().is_some());
}

const STORED: u32 = 0x4200_0031;

fn pickup(value: u64) -> NodeSeed {
    let mut seed = seed(value, TriggerKind::Range27);
    seed.header = header::SKIP_ROOM_GATE;
    seed.radius_squared_bits = Some(100.0f32.to_bits());
    seed.numeric[2] = 1.0f32.to_bits();
    seed.numeric[13] = STORED;
    seed.variant_byte = 0;
    seed
}

#[test]
fn a_pickup_spawns_offers_and_finishes_without_halting_the_pass() {
    let mut world = World::new();
    world.player = [5.0, 0.0, 0.0];
    world.stored = Some(0);
    // The second trigger is a pickup; the pass must reach the third.
    let mut rt = Runtime::new(
        Graph::new(vec![
            seed(1, TriggerKind::Active91),
            pickup(2),
            seed(3, TriggerKind::Active91),
        ])
        .unwrap(),
        Kinds::tutorial(),
    );
    let report = rt.tree_pass(&mut world);
    assert!(report.complete(), "{:?}", report.halted);
    assert!(node(&rt, 2).is_active());
    assert_eq!(work(&report), [(2, Work::Kind(KindEffect::RangeSpawn))]);
    assert!(rt.attach_item(id(2), ItemHandle(9)));

    // Outside the take radius nothing is asked of the player.
    let report = rt.tree_pass(&mut world);
    assert!(report.complete(), "{:?}", report.halted);
    assert!(report.requests.is_empty());

    // Inside it, the take routine marks the pickup.
    world.player = [0.5, 0.0, 0.0];
    world.spawn = Some(KindReply::Pickup(handlers::PickupState {
        flags: range27::TAKEN,
        stock: [0; 3],
    }));
    let report = rt.tree_pass(&mut world);
    assert!(report.complete(), "{:?}", report.halted);
    assert_eq!(node(&rt, 2).numeric()[3], range27::TAKEN);

    let report = rt.tree_pass(&mut world);
    assert!(report.complete(), "{:?}", report.halted);
    assert!(node(&rt, 2).is_dead());
    assert_eq!(node(&rt, 2).attached(), None);
    let notify = |value, with_sender| {
        (
            2,
            Work::ResourceNotify {
                token: STORED,
                value,
                with_sender,
            },
        )
    };
    assert_eq!(
        work(&report),
        [
            notify(1, false),
            notify(0, true),
            (2, Work::Kind(KindEffect::PickupUnregister)),
        ]
    );
}

#[test]
fn a_pickup_without_a_stored_state_provider_halts_at_its_poll() {
    let mut rt = Runtime::new(Graph::new(vec![pickup(1)]).unwrap(), Kinds::tutorial());
    let report = rt.tree_pass(&mut World::new());
    assert_eq!(
        report.halted.unwrap().reason,
        Pending::Handler(handlers::Pending {
            slot: handlers::Slot::InactivePoll,
            missing: handlers::Missing::ResourceProvider(STORED)
        })
    );
}

#[test]
fn a_written_off_actor_signals_the_script_of_its_trigger() {
    let program = program(&[(0x103, &[op(0xb7, 2, GOAL_KEY)])]);
    let mut actor = scripted(1, TriggerKind::Actor12);
    actor.radius_squared_bits = Some(4.0f32.to_bits());
    actor.factory_status = FactoryStatus::Status2;
    let mut rt = Runtime::new(Graph::new(vec![actor]).unwrap(), Kinds::tutorial());
    let mut world = World::new().with_program(1, program);
    world.player = [0.0; 3];
    world.spawn = Some(KindReply::Flag(false));
    assert!(rt.start_registered_scripts(&mut world).complete());
    assert!(rt.attach_item(id(1), ItemHandle(9)));

    // The actor is busy, not resident and not removable, so it stays.
    let report = rt.tree_pass(&mut world);
    assert!(report.complete(), "{:?}", report.halted);
    assert!(node(&rt, 1).is_active());

    // Resident, near its trigger and far from the player.
    world.resident = true;
    world.actor = Some([100.0, 0.0, 0.0]);
    let report = rt.tree_pass(&mut world);
    assert!(report.complete(), "{:?}", report.halted);
    assert_eq!(world.state(GOAL_KEY), 2);
    assert!(!node(&rt, 1).is_active());
}

#[test]
fn a_confined_halt_leaves_the_rest_of_the_pass_running() {
    let mut world = World::new();
    world.level = None;
    world.player = [20.0, 0.0, 0.0];
    let mut rt = exit_path();
    rt.set_halt_policy(HaltPolicy::Continue);
    // The exit cannot answer its level; a later trigger still runs.
    rt.post_message(&mut world, id(CUE), id(EXIT), Message::new(ENABLE));
    let report = rt.tree_pass(&mut world);
    assert!(report.halted.is_none());
    assert!(!report.complete());
    assert_eq!(report.stalls.len(), 1);
    assert_eq!(report.stalls[0].trigger, id(EXIT));
    assert_eq!(rt.pending_level_change(), None, "nothing was guessed");
    let visited = report
        .events
        .iter()
        .any(|event| matches!(event, Event::Updated { trigger, .. } if *trigger == id(MARKER)));
    assert!(visited, "a trigger after the halted one was visited");
}

#[test]
fn a_halted_script_never_repeats_its_earlier_work() {
    let mut thread = program(&[(events::MAIN, &[op(0xb7, 2, GOAL_KEY)])]);
    thread.states[0].immediate = 0;
    let mut goal = scripted(GOAL, TriggerKind::Active91);
    goal.factory_status = FactoryStatus::Status2;
    let mut rt = Runtime::new(Graph::new(vec![goal]).unwrap(), Kinds::tutorial());
    rt.set_halt_policy(HaltPolicy::Continue);
    let mut world = World::new().with_program(GOAL, thread);
    assert!(rt.start_registered_scripts(&mut world).complete());
    let first = rt.tree_pass(&mut world);
    assert_eq!(
        first.stalls,
        [Halt {
            trigger: id(GOAL),
            reason: Pending::Script(scripts::Missing::SystemTick)
        }]
    );
    assert!(node(&rt, GOAL).script_halted());
    assert!(node(&rt, GOAL).is_active(), "the trigger itself goes on");
    let second = rt.tree_pass(&mut world);
    assert!(second.complete(), "{:?}", second.stalls);

    // A new activation builds a new instance, which runs again.
    rt.force_deactivate(&mut world, id(GOAL));
    rt.force_activate(&mut world, id(GOAL));
    assert!(!node(&rt, GOAL).script_halted());
}

#[test]
fn a_confined_message_cycle_unwinds_once_and_is_not_resent() {
    let link = |target| Link::Trigger(id(target));
    let mut first = seed(1, TriggerKind::Active91);
    first.links = [
        link(2),
        link(3),
        link(2),
        link(3),
        link(2),
        link(3),
        link(2),
    ];
    let mut second = seed(2, TriggerKind::Active91);
    second.links = [link(1); 7];
    let mut third = seed(3, TriggerKind::Active91);
    third.links = [link(1); 7];
    let mut start = seed(4, TriggerKind::Generic);
    start.header = header::SKIP_ROOM_GATE | header::SEND_ON_ACTIVATE;
    start.numeric[15] = 0x22;
    start.links[0] = link(1);
    let mut rt = Runtime::new(
        Graph::new(vec![first, second, third, start]).unwrap(),
        Kinds::tutorial(),
    );
    rt.set_halt_policy(HaltPolicy::Continue);
    let mut world = World::new();
    rt.tree_pass(&mut world);
    let sent = rt.tree_pass(&mut world);
    assert_eq!(sent.stalls.len(), 1);
    assert_eq!(sent.stalls[0].reason, Pending::DeliveryDepth);
    assert_eq!(state_of(&rt, 4) & state::SEND_PENDING, 0);
    assert!(rt.tree_pass(&mut world).stalls.is_empty());
}

#[test]
fn a_blocked_link_does_not_stop_the_other_links() {
    let mut start = seed(1, TriggerKind::Generic);
    start.header = header::SKIP_ROOM_GATE | header::SEND_ON_ACTIVATE;
    start.numeric[15] = ENABLE;
    start.links[0] = Link::Blocked { ordinal: 44 };
    start.links[1] = Link::Trigger(id(TIP));
    let mut tip = seed(TIP, TriggerKind::CommonBe);
    tip.header = header::SKIP_ROOM_GATE | header::DISABLED;
    tip.numeric[0] = HINT;
    let mut rt = Runtime::new(Graph::new(vec![start, tip]).unwrap(), Kinds::tutorial());
    rt.set_halt_policy(HaltPolicy::Continue);
    let mut world = World::new();
    rt.tree_pass(&mut world);
    let sent = rt.tree_pass(&mut world);
    assert_eq!(
        sent.stalls,
        [Halt {
            trigger: id(1),
            reason: Pending::BlockedLink { ordinal: 44 }
        }]
    );
    assert_eq!(world.hints, [HINT]);
}

#[test]
fn an_adopted_script_gets_the_main_event_only_and_is_not_started_again() {
    let program = program(&[
        (events::CREATE, &[op(0xb7, 1, NEXT_KEY)]),
        (events::MAIN, &[op(0xb7, 2, GOAL_KEY)]),
    ]);
    let mut start = scripted(GOAL, TriggerKind::Active91);
    start.factory_status = FactoryStatus::Status2;
    let mut rt = Runtime::new(Graph::new(vec![start]).unwrap(), Kinds::tutorial());
    let mut world = World::new();
    let vm = scripts::Vm::new(program, [handlers::Link::ABSENT; 8], DEFAULT_SCRIPT_LIMITS).unwrap();
    assert!(
        rt.adopt_script(&mut world, id(GOAL), Box::new(vm))
            .complete()
    );
    assert_eq!((world.state(GOAL_KEY), world.state(NEXT_KEY)), (2, 0));
    assert!(rt.start_registered_scripts(&mut world).complete());
    assert_eq!(world.instances, 0);
}
