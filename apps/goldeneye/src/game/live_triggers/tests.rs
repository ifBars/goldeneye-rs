//! Authored level: every identity, key, token and program here is invented.
use std::collections::BTreeMap;

use ge_assets::mission::trigger_sequences::{
    SequenceAction, SequenceCommand, TriggerSequence, Wait,
};
use ge_core::mission::{
    objectives::{COMPLETED_NOTICE_TOKEN, LoadSource, ObjectiveRow},
    trigger_scripts::{
        Instruction, State as ProgramState,
        program::{EVENT_SLOTS, PROGRAM_VERSION},
    },
    triggers::{
        FactoryStatus, MapContext, TriggerKind,
        runtime::{KindSeed, Link, NodeSeed, header, property},
    },
    world::InstanceId,
};

use super::character::SmartObject;
use super::*;

const GOAL: u64 = 1;
const CUE: u64 = 2;
const EXIT: u64 = 3;
const TIP: u64 = 4;
const GOAL_KEY: u32 = 0x5320_0001;
const ENABLE: u32 = 0x4108_0022;
const LEVEL: u32 = 0x0181_0007;
const NEXT_LEVEL: u32 = 0x0181_0042;
const HINT: u32 = 0x4700_0009;
const DEFINITION: u32 = 0x8400_00aa;
const SECONDS: f32 = 1.0 / 60.0;

#[derive(Default)]
struct Values(BTreeMap<u32, u32>);

impl Resources for Values {
    fn read(&mut self, token: u32) -> Option<u32> {
        Some(self.0.get(&token).copied().unwrap_or(0))
    }
    fn write(&mut self, token: u32, value: u32) -> bool {
        self.0.insert(token, value);
        true
    }
}

fn id(value: u64) -> TriggerId {
    TriggerId::new(value).unwrap()
}

fn seed(value: u64, kind: TriggerKind, x: f32) -> NodeSeed {
    NodeSeed {
        id: id(value),
        kind,
        map: MapContext {
            instance: InstanceId::new(1).unwrap(),
            map_selector: 1,
        },
        zone: 1,
        ordinal: value as u16,
        factory_status: FactoryStatus::Status1,
        header: 0,
        property_mask: 0,
        position_bits: [x.to_bits(), 0, 0, 0],
        radius_squared_bits: Some(4.0f32.to_bits()),
        numeric: [0; 16],
        word74: 0,
        word78: 0,
        animator_index_raw: -1,
        animator: None,
        attached: None,
        mode_byte: 0,
        variant_byte: 0,
        links: [Link::Null; 7],
        parent: None,
        kind_seed: KindSeed::Common,
        runtime_flags: 0,
        shape_attached: false,
    }
}

/// The main event completes the objective, then enables the first two links.
fn goal_program() -> Arc<Program> {
    let mut event_states = [0xff; EVENT_SLOTS];
    event_states[0] = 0;
    Arc::new(Program {
        event_states,
        variable_count: 32,
        global_count: 32,
        version: PROGRAM_VERSION,
        states: vec![ProgramState {
            entry: 0,
            immediate: 1,
            thread_flag: 0,
            argument_vars: [0xff; 2],
        }],
        instructions: vec![
            Instruction::new(0xb7, 0, 0, 0x0f, 2, GOAL_KEY),
            Instruction::new(0x43, 0, 0, 0x0f, ENABLE, 1),
            Instruction::new(0x43, 0, 0, 0x0f, ENABLE, 2),
            Instruction::new(0x17, 0, 0, 0, 0, 0),
        ],
    })
}

/// Walking to x = 0 completes the goal, which shows a hint and starts a two
/// second sequence. At its first second the sequence opens the exit at x = 20.
fn level() -> LiveTriggers {
    let mut goal = seed(GOAL, TriggerKind::Range0c, 0.0);
    goal.property_mask = property::ANIMATOR;
    goal.animator_index_raw = 0;
    goal.links[0] = Link::Trigger(id(CUE));
    goal.links[1] = Link::Trigger(id(TIP));
    let mut cue = seed(CUE, TriggerKind::Radius03, 100.0);
    cue.header = header::DISABLED;
    cue.word78 = DEFINITION;
    cue.links[0] = Link::Trigger(id(EXIT));
    let mut exit = seed(EXIT, TriggerKind::Radius1b, 20.0);
    exit.header = header::DISABLED;
    exit.numeric[1] = NEXT_LEVEL;
    exit.numeric[2] = 1;
    let mut tip = seed(TIP, TriggerKind::CommonBe, 0.0);
    tip.header = header::DISABLED;
    tip.numeric[0] = HINT;

    let mut objectives = ObjectiveRegistry::new(4, 4);
    objectives
        .load(LoadSource::Rows(&[ObjectiveRow {
            key: GOAL_KEY,
            level_resource_raw: LEVEL,
            title_text_raw: 0,
            detail_text_raw: 0,
            hint_raw: u32::MAX,
            flag_raw: 0,
            difficulty_raw: 0,
            state_raw: 0,
        }]))
        .unwrap();
    let seeds = vec![goal, cue, exit, tip];
    let volumes = seeds
        .iter()
        .map(|seed| {
            let volume = Volume {
                row: seed.ordinal,
                position: [f32::from_bits(seed.position_bits[0]), 0.0, 0.0],
                yaw: 0.5,
                radius_squared: seed.radius_squared_bits.map(f32::from_bits),
                shape: None,
            };
            (seed.id, volume)
        })
        .collect();
    let sequence = Sequence::new(TriggerSequence {
        duration_frames: 60,
        frames_per_second: 30.0,
        commands: vec![SequenceCommand {
            frame: 30,
            action: SequenceAction::Message {
                message: ENABLE,
                selector: 0x4901_0000,
            },
        }],
        unread_commands: 0,
    })
    .unwrap();
    LiveTriggers::new(
        Graph::new(seeds).unwrap(),
        Level {
            hash: LEVEL,
            difficulty: 0,
            requested_start: 1,
            programs: HashMap::from([(id(GOAL), goal_program())]),
            unread_programs: Vec::new(),
            unread_sequences: Vec::new(),
            gaps: Default::default(),
            volumes,
            cover: Cover::default(),
            start_points: HashMap::new(),
            sequences: HashMap::from([(id(CUE), sequence)]),
            guns: HashMap::new(),
            doors: HashMap::new(),
            smart_objects: HashMap::new(),
            default_guns: Vec::new(),
        },
        Some(objectives),
    )
}

fn at(x: f32) -> Frame {
    Frame {
        player: Player {
            position: [x, 0.0, 0.0],
            yaw: 0.0,
            state_704: 0,
            word_3a8: 100.0,
            byte_5e4: false,
            byte_c54: false,
            byte_d00: false,
        },
        seconds: SECONDS,
        time_scale: 1.0,
    }
}

fn run(level: &mut LiveTriggers, x: f32, passes: usize) -> Vec<HudRequest> {
    let mut values = Values::default();
    (0..passes)
        .flat_map(|_| level.pass(&at(x), &mut values, None))
        .collect()
}

#[test]
fn the_player_walks_from_the_objective_to_the_next_level() {
    let mut level = level();
    level.start(&at(50.0), &mut Values::default(), None);
    assert!(run(&mut level, 50.0, 3).is_empty());
    assert_eq!(level.evidence().active_triggers, 0);

    let shown = run(&mut level, 0.0, 1);
    let evidence = level.evidence();
    assert_eq!(evidence.objectives_by_state, BTreeMap::from([(2, 1)]));
    assert_eq!(evidence.sequences_playing, 1);
    assert!(evidence.sequence_busy);
    assert_eq!(
        shown,
        [
            HudRequest::Notice(COMPLETED_NOTICE_TOKEN),
            HudRequest::ShowHint(HINT)
        ]
    );

    // The exit is still closed before the sequence opens it.
    run(&mut level, 20.0, 55);
    assert_eq!(level.exit, None);
    run(&mut level, 50.0, 10);
    assert_eq!(level.exit, None, "an open exit needs the player in it");

    // The change is taken by the update after the one that asked for it.
    run(&mut level, 20.0, 1);
    assert_eq!(level.exit, None);
    run(&mut level, 20.0, 1);
    let exit = level.exit.unwrap();
    assert_eq!((exit.level, exit.entrance), (NEXT_LEVEL, 1));
    let evidence = level.evidence();
    assert!(evidence.stalls.is_empty(), "{:?}", evidence.stalls);
    let passes = evidence.passes;
    run(&mut level, 20.0, 5);
    assert_eq!(level.evidence().passes, passes, "the level has ended");
}

#[test]
fn a_finished_sequence_releases_its_trigger() {
    let mut level = level();
    run(&mut level, 0.0, 1);
    run(&mut level, 50.0, 130);
    let evidence = level.evidence();
    assert_eq!(evidence.sequences_playing, 0);
    assert!(!evidence.sequence_busy);
    assert_eq!(evidence.active_triggers, 0);
}

#[test]
fn an_unreadable_sequence_stalls_its_trigger_and_never_opens_the_exit() {
    let mut level = level();
    level.level.sequences.clear();
    run(&mut level, 0.0, 1);
    run(&mut level, 20.0, 200);
    assert_eq!(level.exit, None);
    assert!(
        level
            .evidence()
            .stalls
            .contains_key("Radius03 ActiveUpdate KindStep")
    );
    assert_eq!(
        level.evidence().objectives_by_state,
        BTreeMap::from([(2, 1)]),
        "the rest of the level went on"
    );
}

/// A Generic without a radius, whose sequence messages it at frame 15,
/// past a hold. Its script then starts the objective.
#[test]
fn a_generics_sequence_drives_its_own_script() {
    const FLAG: u32 = 0x4200_0033;
    let mut level = level();
    let mut voice = seed(GOAL, TriggerKind::Generic, 0.0);
    // What the constructor derives from a zero radius.
    voice.radius_squared_bits = Some(f32::MAX.to_bits());
    voice.kind_seed = KindSeed::Generic {
        radius_bits: 0,
        resource: 0,
    };
    voice.property_mask = property::ANIMATOR;
    voice.animator_index_raw = 0;
    voice.word78 = DEFINITION;
    voice.numeric[1] = 7;
    // The program's one state answers a message, not the activation.
    let mut program = (*goal_program()).clone();
    program.event_states = [0xff; EVENT_SLOTS];
    program.event_states[5] = 0;
    program.instructions = vec![
        Instruction::new(0xba, 0, 0, 0x0f, 1, GOAL_KEY),
        Instruction::new(0x17, 0, 0, 0, 0, 0),
    ];
    level.runtime = Runtime::new(Graph::new(vec![voice]).unwrap(), Kinds::tutorial());
    level.runtime.set_halt_policy(HaltPolicy::Continue);
    level.level.programs = HashMap::from([(id(GOAL), Arc::new(program))]);
    let sequence = Sequence::new(TriggerSequence {
        duration_frames: 30,
        frames_per_second: 30.0,
        commands: vec![
            SequenceCommand {
                frame: 10,
                action: SequenceAction::Wait(Wait::Resource(FLAG)),
            },
            SequenceCommand {
                frame: 15,
                action: SequenceAction::Message {
                    message: 0x4108_007d,
                    selector: 0x4901_0008,
                },
            },
        ],
        unread_commands: 0,
    })
    .unwrap();
    level.level.sequences = HashMap::from([(id(GOAL), sequence)]);

    let mut values = Values::default();
    for _ in 0..200 {
        level.pass(&at(500.0), &mut values, None);
    }
    let evidence = level.evidence();
    assert_eq!(evidence.active_triggers, 1);
    assert_eq!(evidence.sequences_playing, 1, "the hold keeps it waiting");
    assert!(evidence.objectives_by_state.is_empty());

    values.write(FLAG, 1);
    for _ in 0..60 {
        level.pass(&at(500.0), &mut values, None);
    }
    let evidence = level.evidence();
    assert_eq!(evidence.objectives_by_state, BTreeMap::from([(1, 1)]));
    let [change] = &evidence.objective_changes[..] else {
        panic!("{:?}", evidence.objective_changes);
    };
    assert!(change.pass > 200 && change.state == 1);
    assert_eq!(evidence.sequences_playing, 0);
    let node = level.runtime.graph().get(id(GOAL)).unwrap();
    assert_eq!(node.attached(), None);
    assert_eq!(node.numeric()[1], 7, "only Radius03 records the end there");
    assert!(evidence.stalls.is_empty(), "{:?}", evidence.stalls);
}

#[test]
fn a_sequence_with_unread_messages_is_refused() {
    assert!(
        Sequence::new(TriggerSequence {
            duration_frames: 10,
            frames_per_second: 30.0,
            commands: Vec::new(),
            unread_commands: 1,
        })
        .is_none()
    );
}

#[test]
fn a_script_without_objectives_stops_once_and_is_named() {
    let mut level = level();
    level.state.objectives = None;
    run(&mut level, 0.0, 10);
    let evidence = level.evidence();
    assert_eq!(evidence.stalls.get("script Objectives"), Some(&1));
    assert_eq!(evidence.halted_scripts, 1);
    assert_eq!(evidence.sequences_playing, 0);
}

#[test]
fn a_shape_gate_narrows_the_exit_and_an_unreadable_one_keeps_it_shut() {
    let mut open = level();
    let volume = |level: &mut LiveTriggers, shape| {
        level.level.volumes.get_mut(&id(EXIT)).unwrap().shape = Some(shape);
    };
    volume(
        &mut open,
        Shape::Box(OrientedBox {
            center: [20.0, 0.0, 0.0],
            axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            half_extents: [0.5; 3],
        }),
    );
    run(&mut open, 0.0, 1);
    run(&mut open, 21.0, 100);
    assert_eq!(open.exit, None, "inside the radius, outside the box");
    run(&mut open, 20.25, 2);
    assert!(open.exit.is_some());

    let mut shut = level();
    volume(&mut shut, Shape::Unreadable);
    run(&mut shut, 0.0, 1);
    run(&mut shut, 20.0, 100);
    assert_eq!(shut.exit, None);
    assert!(
        shut.evidence()
            .stalls
            .contains_key("Radius1b InactivePoll Occupants")
    );
}

#[test]
fn the_timeline_names_each_first_step_and_the_one_that_stalled() {
    let mut level = level();
    level.level.sequences.clear();
    run(&mut level, 50.0, 2);
    run(&mut level, 0.0, 20);
    let evidence = level.evidence();
    let of = |ordinal: u64| -> Vec<(u64, &str)> {
        let moments = evidence.timeline.iter();
        moments
            .filter(|moment| u64::from(moment.trigger.ordinal) == ordinal)
            .map(|moment| (moment.pass, moment.what.as_str()))
            .collect()
    };
    assert_eq!(of(GOAL), [(3, "activated")]);
    assert_eq!(
        of(CUE),
        [
            (3, "message 41080022 from 1"),
            (3, "activated"),
            (3, "stalled: Radius03 ActiveUpdate KindStep"),
        ],
        "a stall that repeats is listed once"
    );
    assert_eq!(
        evidence.unanswered.get("Radius03Spawn"),
        evidence.stalls.get("Radius03 ActiveUpdate KindStep")
    );
    assert_eq!(evidence.timeline_dropped, 0);
}

/// The spawner asks its frame test once every four passes, and only then and
/// with the player near does it reach the spawn, which nobody can do yet.
#[test]
fn a_spawner_looks_every_fourth_frame_and_near_the_player_only() {
    let mut level = level();
    let spawner = seed(GOAL, TriggerKind::Actor12, 0.0);
    level.runtime = Runtime::new(Graph::new(vec![spawner]).unwrap(), Kinds::tutorial());
    level.runtime.set_halt_policy(HaltPolicy::Continue);
    run(&mut level, 50.0, 40);
    assert!(level.evidence().stalls.is_empty());
    run(&mut level, 0.0, 40);
    let evidence = level.evidence();
    assert_eq!(
        evidence.unanswered,
        BTreeMap::from([("Actor12Spawn".to_owned(), 10)])
    );
}

#[test]
fn an_overlay_floor_is_asked_for_only_while_the_player_is_there() {
    let mut level = level();
    let floor = seed(GOAL, TriggerKind::Radius88, 0.0);
    level.runtime = Runtime::new(Graph::new(vec![floor]).unwrap(), Kinds::tutorial());
    run(&mut level, 0.0, 6);
    run(&mut level, 50.0, 6);
    let evidence = level.evidence();
    assert_eq!(evidence.omitted.get("Radius88Draw"), Some(&5));
    assert_eq!(evidence.active_triggers, 0);
    assert!(evidence.stalls.is_empty());
}

#[test]
fn omissions_are_counted_by_name() {
    let mut level = level();
    run(&mut level, 0.0, 1);
    let evidence = level.evidence();
    assert_eq!(evidence.omitted.get("RangeSpawn"), Some(&1));
    assert_eq!(evidence.omitted.get("after tutorial hint"), Some(&1));
    let text = serde_json::to_string(&evidence).unwrap();
    assert!(text.contains("\"omitted\""));
}

/// A gun on the ground, whose script completes the goal when it ends.
#[test]
fn a_placed_gun_is_drawn_taken_once_and_completes_its_objective() {
    use ge_core::combat::{Arsenal, Ground, GunId, STAND_IN_PISTOL, Taken};
    const P99: u32 = 0x0200_0001;

    let mut level = level();
    let mut gun = seed(GOAL, TriggerKind::Range27, 0.0);
    gun.property_mask = property::ANIMATOR;
    gun.animator_index_raw = 0;
    gun.header = header::SKIP_ROOM_GATE;
    gun.numeric[2] = 1.0f32.to_bits();
    gun.numeric[5] = 6;
    gun.numeric[6] = 5;
    gun.numeric[7] = 9;
    gun.links[0] = Link::Null;
    level.runtime = Runtime::new(Graph::new(vec![gun]).unwrap(), Kinds::tutorial());
    level.runtime.set_halt_policy(HaltPolicy::Continue);
    let mut program = (*goal_program()).clone();
    program.event_states = [0xff; EVENT_SLOTS];
    // Event 0x101, which follows the trigger's end.
    program.event_states[2] = 0;
    program.instructions = vec![
        // The original asks which checkpoint the attempt began at first.
        Instruction::new(0xbb, 0, 0x1b, 0x17, 0, 0),
        Instruction::new(0xba, 0, 0, 0x0f, 2, GOAL_KEY),
        Instruction::new(0x17, 0, 0, 0, 0, 0),
    ];
    level.level.programs = HashMap::from([(id(GOAL), Arc::new(program))]);
    level.level.guns = HashMap::from([(
        id(GOAL),
        Placed {
            inventory_key: P99,
            attachments: 0,
            spec: STAND_IN_PISTOL,
        },
    )]);
    level.level.default_guns = vec![P99];

    let (mut guns, mut ground) = (Arsenal::default(), Ground::default());
    let mut values = Values::default();
    let mut walk = |level: &mut LiveTriggers, x: f32, passes: usize| {
        let mut all = Vec::new();
        for _ in 0..passes {
            let mut hands = Hands {
                guns: &mut guns,
                ground: &mut ground,
                use_pressed: false,
                taken: Taken::Nothing,
                offer: None,
            };
            level.pass(&at(x), &mut values, Some(&mut hands));
            let holds = hands.holds(&level.level.default_guns);
            if hands.taken != Taken::Nothing {
                all.push((hands.taken, holds));
            }
        }
        all
    };
    assert!(walk(&mut level, 50.0, 3).is_empty());
    assert_eq!(level.lying().count(), 0);
    // Near enough to see it, then near enough to take it.
    assert!(walk(&mut level, 1.5, 3).is_empty());
    assert_eq!(level.lying().collect::<Vec<_>>(), [[0.0; 3]]);
    assert!(level.evidence().objectives_by_state.is_empty());
    let id = GunId {
        inventory_key: P99,
        attachments: 6,
    };
    assert_eq!(walk(&mut level, 0.5, 10), [(Taken::Added(id), true)]);
    assert_eq!(level.lying().count(), 0);
    let evidence = level.evidence();
    assert_eq!(evidence.finished_triggers, 1);
    assert!(evidence.stalls.is_empty(), "{:?}", evidence.stalls);
    let ammo = guns.held().unwrap().ammo();
    assert_eq!((ammo.magazine, ammo.reserve), (5, 9));
    assert_eq!(evidence.objectives_by_state, BTreeMap::from([(2, 1)]));

    // A script takes every other gun away.
    let other = GunId {
        inventory_key: 7,
        attachments: 0,
    };
    let other = ge_core::combat::Gun::full(other, STAND_IN_PISTOL).unwrap();
    guns.pick_up(other);
    let mut level = strip_level(P99);
    let mut hands = Hands {
        guns: &mut guns,
        ground: &mut ground,
        use_pressed: false,
        taken: Taken::Nothing,
        offer: None,
    };
    level.pass(&at(0.0), &mut values, Some(&mut hands));
    assert_eq!(guns.guns().len(), 1);
    assert_eq!(guns.held().unwrap().id().inventory_key, P99);
}

/// A trigger whose script strips the player to the default gun.
fn strip_level(default_gun: u32) -> LiveTriggers {
    let mut level = level();
    let mut program = (*goal_program()).clone();
    program.instructions = vec![
        Instruction::new(0x79, 0, 0, 0, 0, 0),
        Instruction::new(0x17, 0, 0, 0, 0, 0),
    ];
    level.level.programs = HashMap::from([(id(GOAL), Arc::new(program))]);
    level.level.default_guns = vec![default_gun];
    level
}

/// A target that waits for a shot, then completes the goal.
#[test]
fn a_shot_target_reports_its_hit_once() {
    let mut level = level();
    let mut target = seed(GOAL, TriggerKind::Generic, 0.0);
    target.radius_squared_bits = Some(f32::MAX.to_bits());
    target.kind_seed = KindSeed::Generic {
        radius_bits: 0,
        resource: 0,
    };
    target.word78 = DEFINITION;
    target.links[0] = Link::Trigger(id(TIP));
    let mut tip = seed(TIP, TriggerKind::CommonBe, 0.0);
    tip.header = header::DISABLED;
    tip.numeric[0] = HINT;
    level.runtime = Runtime::new(Graph::new(vec![target, tip]).unwrap(), Kinds::tutorial());
    level.runtime.set_halt_policy(HaltPolicy::Continue);
    let command = |frame, action| SequenceCommand { frame, action };
    let sequence = Sequence::new(TriggerSequence {
        duration_frames: 30,
        frames_per_second: 30.0,
        commands: vec![
            command(5, SequenceAction::Wait(Wait::Shot(4))),
            command(
                6,
                SequenceAction::Message {
                    message: ENABLE,
                    selector: 0x4901_0000,
                },
            ),
        ],
        unread_commands: 0,
    })
    .unwrap();
    level.level.sequences = HashMap::from([(id(GOAL), sequence)]);

    run(&mut level, 0.0, 5);
    assert!(level.boards().is_empty(), "it is not up yet");
    assert!(run(&mut level, 0.0, 60).is_empty());
    let boards = level.boards();
    assert_eq!(boards.len(), 1);
    assert_eq!(boards[0].0, id(GOAL));
    level.shot(id(GOAL));
    level.shot(id(TIP));
    let shown = run(&mut level, 0.0, 10);
    assert_eq!(shown, [HudRequest::ShowHint(HINT)]);
    assert!(level.boards().is_empty());
    assert_eq!(level.evidence().targets_shot, 1);
}

fn desk() -> SmartObject {
    SmartObject {
        place: id(9),
        position: [3.0, 0.0, 1.0],
        yaw: 1.0,
        radius: 1.0,
        sort: 0x5280_0001,
        modes: [0x0900_0001, 0],
        options: 0,
        path: 0,
    }
}

/// Its script completes the goal when the character dies.
#[test]
fn a_spawned_character_is_ordered_heard_and_removed() {
    let spawner = |level: &mut LiveTriggers| {
        let mut seed = seed(GOAL, TriggerKind::Actor12, 0.0);
        seed.property_mask = property::ANIMATOR;
        seed.animator_index_raw = 0;
        level.runtime = Runtime::new(Graph::new(vec![seed]).unwrap(), Kinds::tutorial());
        level.runtime.set_halt_policy(HaltPolicy::Continue);
        let mut program = (*goal_program()).clone();
        program.event_states = [0xff; EVENT_SLOTS];
        program.event_states[4] = 0; // 0x103
        program.event_states[3] = 1; // 0x102
        let mut walk = program.states[0];
        walk.entry = 2;
        program.states.push(walk);
        program.instructions = vec![
            Instruction::new(0xba, 0, 0, 0x0f, 2, GOAL_KEY),
            Instruction::new(0x17, 0, 0, 0, 0, 0),
            Instruction::new(0x64, 0, 0, 0x0f, 0x0106_0001, 0x0800_0002),
            Instruction::new(0x6f, 0, 0, 0x0f, 0x5470_0002, 0),
            Instruction::new(0x6b, 3, 0, 0x0f, 1, 0x0b00_000c),
            Instruction::new(0x6d, 0, 0, 0x0f, 0x5270_0008, 0),
            Instruction::new(0x6d, 0, 0, 0x0f, 0x5270_0009, 0),
            Instruction::new(0x17, 0, 0, 0, 0, 0),
        ];
        level.level.programs = HashMap::from([(id(GOAL), Arc::new(program))]);
        level.level.smart_objects = HashMap::from([(0x5270_0008, desk())]);
        level.serve_characters();
    };
    let mut level = level();
    spawner(&mut level);
    run(&mut level, 0.0, 4);
    let orders = level.take_character_orders();
    let [
        CharacterOrder::Spawn {
            trigger,
            row: 1,
            position,
            yaw,
        },
    ] = orders[..]
    else {
        panic!("{orders:?}");
    };
    assert_eq!((trigger, position, yaw), (id(GOAL), [0.0; 3], 0.5));
    run(&mut level, 0.0, 20);
    assert!(level.take_character_orders().is_empty(), "one at a time");
    assert_eq!(level.evidence().active_triggers, 1);

    // Its script can tell it what to do.
    let walk = CharacterReport::Event {
        event: 0x102,
        word: 0,
    };
    level.report_character(id(GOAL), walk);
    run(&mut level, 0.0, 1);
    assert_eq!(
        level.take_character_orders(),
        [
            CharacterOrder::Bank(id(GOAL), 0x5470_0002),
            CharacterOrder::Path {
                trigger: id(GOAL),
                path: 0x0b00_000c,
                from: 3,
            },
            CharacterOrder::Use(id(GOAL), desk()),
        ]
    );

    let death = CharacterReport::Event {
        event: 0x103,
        word: 0,
    };
    level.report_character(id(GOAL), CharacterReport::Moved([1.0, 0.0, 0.0]));
    level.report_character(id(GOAL), death);
    level.report_character(id(GOAL), CharacterReport::Gone);
    level.report_character(id(GOAL), death);
    run(&mut level, 0.0, 1);
    let evidence = level.evidence();
    assert_eq!(evidence.objectives_by_state, BTreeMap::from([(2, 1)]));
    assert_eq!(evidence.active_triggers, 0);
    run(&mut level, 0.0, 20);
    assert!(level.take_character_orders().is_empty(), "it stays dead");
    let evidence = level.evidence();
    assert!(evidence.stalls.is_empty());
    assert_eq!(evidence.omitted["smart object that is not there"], 1);

    // Everybody walks away, so it fades and is taken away.
    spawner(&mut level);
    run(&mut level, 0.0, 4);
    level.take_character_orders();
    level.report_character(id(GOAL), CharacterReport::Moved([4.0, 0.0, 0.0]));
    run(&mut level, 50.0, 40);
    assert!(level.take_character_orders().is_empty());
    run(&mut level, 50.0, 20);
    let orders = level.take_character_orders();
    assert_eq!(orders, [CharacterOrder::Remove(id(GOAL))]);
}

/// A locked door across the way at z = 0, and a button beside it that unlocks
/// it through its script and turns itself off.
fn doorway() -> LiveTriggers {
    let mut level = level();
    let mut button = seed(GOAL, TriggerKind::Range0c, 0.0);
    button.property_mask = property::ANIMATOR;
    button.animator_index_raw = 0;
    button.numeric[..4].copy_from_slice(&[0, 0x4107_00ab, 1.0f32.to_bits(), 0x210]);
    button.links[0] = Link::Trigger(id(CUE));
    let mut door = seed(CUE, TriggerKind::Range82, 2.0);
    door.radius_squared_bits = Some(f32::MAX.to_bits());
    door.numeric[2] = 1.5f32.to_bits();
    door.numeric[3] = 0x4;
    door.numeric[5] = 5.0f32.to_bits();
    door.numeric[6] = 0x1;
    level.runtime = Runtime::new(Graph::new(vec![button, door]).unwrap(), Kinds::tutorial());
    level.runtime.set_halt_policy(HaltPolicy::Continue);
    let mut program = (*goal_program()).clone();
    program.event_states = [0xff; EVENT_SLOTS];
    program.event_states[6] = 0; // 0x105
    program.instructions = vec![
        Instruction::new(0xb7, 0, 0, 0x0f, 2, GOAL_KEY),
        Instruction::new(0x43, 0, 0, 0x0f, 0x4108_00a5, 1),
        Instruction::new(0x17, 0, 0, 0, 0, 0),
    ];
    level.level.programs = HashMap::from([(id(GOAL), Arc::new(program))]);
    // The button is used from the door's side.
    level.level.volumes.get_mut(&id(GOAL)).unwrap().yaw = -1.5;
    let volume = level.level.volumes.get_mut(&id(CUE)).unwrap();
    volume.position = [2.0, 0.0, 0.0];
    volume.radius_squared = Some(f32::MAX);
    let closed = door::Kind::Door.closed([2.0, 0.0, 0.0], 0.0);
    level.level.doors = HashMap::from([(id(CUE), closed)]);
    level
}

/// One pass with a gun-less player; says what is on offer afterwards.
fn reach(level: &mut LiveTriggers, x: f32, use_pressed: bool) -> (Option<Offer>, bool) {
    use ge_core::combat::{Arsenal, Ground, Taken};
    let (mut guns, mut ground) = (Arsenal::default(), Ground::default());
    let mut hands = Hands {
        guns: &mut guns,
        ground: &mut ground,
        use_pressed,
        taken: Taken::Nothing,
        offer: None,
    };
    level.pass(&at(x), &mut Values::default(), Some(&mut hands));
    (hands.offer, hands.use_pressed)
}

#[test]
fn a_button_unlocks_a_door_that_opens_and_closes_behind_the_player() {
    let mut level = doorway();
    let nothing = (None, false);
    assert_eq!(reach(&mut level, 20.0, false), nothing);
    assert_eq!(reach(&mut level, 2.0, false), nothing, "the door is locked");
    assert_eq!(
        level.barriers(),
        [door::Kind::Door.closed([2.0, 0.0, 0.0], 0.0).closed]
    );

    // A press that comes before the offer stays free for a gun.
    reach(&mut level, 20.0, false);
    assert!(reach(&mut level, 0.0, true).1);
    let mut level = doorway();
    for _ in 0..3 {
        reach(&mut level, 0.0, false);
    }
    assert_eq!(reach(&mut level, 0.0, false).0, Some(Offer::Use));
    assert_eq!(reach(&mut level, 0.0, true), nothing, "the press is taken");
    let evidence = level.evidence();
    assert_eq!(evidence.objectives_by_state, BTreeMap::from([(2, 1)]));
    assert_eq!((evidence.ranges_used, evidence.doors_open), (1, 0));

    // Both are in reach at 0.9, and the button is nearer. At 1.1 it is out.
    assert_eq!(reach(&mut level, 0.9, false).0, Some(Offer::Use));
    assert_eq!(reach(&mut level, 1.1, false).0, Some(Offer::Open));
    assert_eq!(reach(&mut level, 1.1, true), nothing);
    assert!(level.barriers().is_empty());
    assert_eq!(reach(&mut level, 1.1, false), nothing, "it is open");
    reach(&mut level, 6.9, false);
    assert!(level.barriers().is_empty());
    reach(&mut level, 7.1, false);
    assert_eq!(level.barriers().len(), 1);
    assert_eq!(reach(&mut level, 1.5, false).0, Some(Offer::Open));
    let stalls = level.evidence().stalls;
    assert!(stalls.is_empty(), "{stalls:?}");
}

#[test]
fn an_enemy_opens_its_own_door_and_the_player_cannot() {
    let mut level = doorway();
    let mut door = seed(CUE, TriggerKind::Range82, 2.0);
    door.radius_squared_bits = Some(f32::MAX.to_bits());
    door.numeric[2] = 1.0f32.to_bits();
    door.numeric[5] = 30.0f32.to_bits();
    door.numeric[6] = 0xc;
    level.runtime = Runtime::new(Graph::new(vec![door]).unwrap(), Kinds::tutorial());
    level.runtime.set_halt_policy(HaltPolicy::Continue);
    for _ in 0..3 {
        assert_eq!(reach(&mut level, 2.0, false).0, None);
    }
    let enemy = character::Character {
        item: ge_core::mission::triggers::runtime::ItemHandle(9),
        position: [2.5, 0.0, 0.0],
        fade: 1.0,
    };
    level.state.characters.living.insert(id(GOAL), enemy);
    reach(&mut level, 2.0, false);
    assert!(level.barriers().is_empty());
    // The player's distance closes it, but never on an enemy.
    reach(&mut level, 90.0, false);
    assert!(level.barriers().is_empty());
    level.state.characters.living.clear();
    reach(&mut level, 90.0, false);
    assert_eq!(level.barriers().len(), 1);
}

#[test]
fn barriers_have_the_original_size_and_turn_with_their_trigger() {
    use door::Kind;
    let near = |a: [f32; 3], b: [f32; 3]| (0..3).all(|i| (a[i] - b[i]).abs() < 1e-3);
    let door = Kind::Door.closed([1.0, 2.0, 3.0], std::f32::consts::FRAC_PI_2);
    assert!(near(door.closed.low, [0.97, 2.0, 1.75]), "{door:?}");
    assert!(near(door.closed.high, [1.03, 4.25, 4.25]), "{door:?}");
    let cover = Kind::Cover.closed([1.0, 2.0, 3.0], std::f32::consts::PI);
    assert!(near(cover.closed.low, [0.45, 1.45, 2.93]), "{cover:?}");
    assert!(near(cover.closed.high, [1.55, 2.55, 3.07]), "{cover:?}");

    let tutorial = |kind, definition| Kind::of(0x0181_016b, kind, definition);
    assert_eq!(
        tutorial(TriggerKind::Generic, 0x8400_000f),
        Some(Kind::Door)
    );
    assert_eq!(
        tutorial(TriggerKind::Generic, 0x8400_0000),
        Some(Kind::Cover)
    );
    assert_eq!(tutorial(TriggerKind::Generic, 0x8400_0001), None);
    assert_eq!(Kind::of(LEVEL, TriggerKind::Generic, 0x8400_0000), None);
    assert_eq!(Kind::of(LEVEL, TriggerKind::Range0c, 0x8400_0005), None);
}

#[test]
fn a_cover_comes_off_once_and_leaves_the_player_crouched() {
    use ge_core::mission::triggers::runtime::Message;
    let mut level = level();
    let cover = door::Kind::Cover;
    level.level.doors = HashMap::from([(id(CUE), cover.closed([0.0; 3], 0.0))]);
    let mut hear = |code: u32| {
        let doors = &mut level.state.doors;
        doors.heard(id(CUE), cover, Message::new(0x4108_0000 | code));
        (level.barriers().len(), level.take_crouch())
    };
    assert_eq!(hear(0x76), (1, false));
    assert_eq!(hear(0x11), (0, true));
    assert_eq!(hear(0x10), (0, false));
    assert_eq!(hear(0x11), (0, false), "it does not come back");
}

/// Walking through the doorway stores the side it came from in a flag, which
/// turns on an area whose own trigger then remembers itself in another flag.
#[test]
fn a_doorway_turns_on_an_area_and_a_generic_remembers_its_visit() {
    const AREA: u32 = 0x4200_0005;
    const VISIT: u32 = 0x4200_0006;
    let mut doorway = seed(GOAL, TriggerKind::Doorway99, 0.0);
    doorway.numeric[1] = AREA;
    doorway.variant_byte = 0xff;
    let mut switch = seed(CUE, TriggerKind::Switch9a, 0.0);
    switch.radius_squared_bits = None;
    switch.numeric[0] = AREA;
    let mut child = seed(TIP, TriggerKind::Generic, 1.0);
    child.parent = Some(id(CUE));
    child.mode_byte = 10;
    child.kind_seed = KindSeed::Generic {
        radius_bits: 2.0f32.to_bits(),
        resource: VISIT,
    };
    let mut level = level();
    let graph = Graph::new(vec![doorway, switch, child]).unwrap();
    level.runtime = Runtime::new(graph, Kinds::tutorial());
    level.runtime.set_halt_policy(HaltPolicy::Continue);
    // `at` looks along +Z, but these volumes look along 0.5 radians.
    let mut values = Values::default();
    let mut walk = |to: &[f32]| {
        for x in to {
            level.pass(&at(*x), &mut values, None);
        }
        (values.0.get(&AREA).copied(), values.0.get(&VISIT).copied())
    };
    // From in front to behind: side 0 is stored and the area stays off.
    assert_eq!(walk(&[9.0, 1.5, 1.5, -1.5, -9.0, -9.0]), (Some(0), None));
    // Back again: the area is on, and its trigger is entered and left.
    let back = walk(&[-1.5, 1.5, 9.0, 9.0, 1.5, 1.5, 9.0, 9.0]);
    assert_eq!(back, (Some(1), Some(10)));
}

#[test]
fn a_zone_gathers_the_cover_inside_its_parts_and_the_enemies_that_link_to_it() {
    const PART: u64 = 5;
    const OPEN: u64 = 6;
    let mut cover = seed(GOAL, TriggerKind::CoverA5, 10.0);
    cover.numeric[0] = 1; // Two ends.
    let mut open = seed(OPEN, TriggerKind::PositionA9, 90.0);
    open.numeric[1] = 15;
    let mut zone = seed(CUE, TriggerKind::ZoneB3, 90.0);
    (zone.numeric[1], zone.numeric[2]) = (3, 1);
    let mut part = seed(PART, TriggerKind::ZoneB3, 9.0);
    part.parent = Some(id(CUE));
    let mut enemy = seed(EXIT, TriggerKind::Actor12, 500.0);
    enemy.links[2] = Link::Trigger(id(GOAL));
    enemy.links[4] = Link::Trigger(id(CUE));
    let visitor = seed(TIP, TriggerKind::Actor12, 8.0);
    let seeds = vec![cover, open, zone, part, enemy, visitor];
    let mut level = level();
    let volume = |seed: &NodeSeed| Volume {
        row: seed.ordinal,
        position: [f32::from_bits(seed.position_bits[0]), 0.0, 0.0],
        yaw: 0.5,
        radius_squared: seed.radius_squared_bits.map(f32::from_bits),
        shape: None,
    };
    level.level.volumes = seeds.iter().map(|s| (s.id, volume(s))).collect();
    level.level.cover = Cover::new(&seeds, &level.level.volumes);
    level.runtime = Runtime::new(Graph::new(seeds).unwrap(), Kinds::tutorial());

    let spots = &level.cover().spots;
    let found: Vec<_> = spots.iter().map(|s| (s.row, s.end, s.radius)).collect();
    assert_eq!(found, [(1, 0, 4.0), (1, 1, 4.0), (6, 0, 1.5)]);
    let [zone] = &level.cover().zones[..] else {
        panic!("only the outer zone counts");
    };
    assert_eq!((zone.limit, zone.reacts), (3, true));
    // The outer zone's own volume, around the open position, does not count.
    assert_eq!(zone.spots, [0, 1]);
    assert_eq!(zone.enemies, [id(EXIT)]);
    let posts = &level.cover().posts;
    let post = posts[&id(EXIT)];
    assert_eq!((post.zone, post.cover), (Some(0), Some(0)));
    assert_eq!((post.position, posts.len()), (None, 1));
    assert!(level.zone_contains(0, [8.0, 0.0, 0.0]));
    assert!(!level.zone_contains(0, [90.0, 0.0, 0.0]));

    assert_eq!(level.cover_enabled().spots, [false; 3]);
    run(&mut level, 50.0, 1);
    assert_eq!(level.cover_enabled().spots, [true; 3]);
    assert_eq!(level.cover_enabled().zones, [true]);
}
