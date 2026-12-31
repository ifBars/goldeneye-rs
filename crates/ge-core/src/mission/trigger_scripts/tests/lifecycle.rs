use super::*;

/// OnCreate (immediate) stores a global and sends; Main loops forever with
/// a timed wait; OnMessage reacts to variable 7.
fn tutorial_like() -> Program {
    program(
        &[(events::CREATE, 0), (events::MAIN, 1), (events::MESSAGE, 2)],
        vec![state(0, true), state(3, false), state(6, false)],
        vec![
            // 0: OnCreate
            set(0x18, 7),
            send(0x4108_0022, 1),
            END,
            // 3: Main: wait 0.5 s, count, loop back with a yield
            i(0x22, 0, 1, 0, 50, 0),
            i(0x10, 0x19, 3, 1, 1, 0x19),
            i(0x0f, 0, 0, 0, 3, 0),
            // 6: OnMessage
            if_eq(7, 0x4108_007d, 3),
            i(0xba, 0, 0, 0x0f, 2, 0x5320_00eb),
            i(0x07, 0, 0, 0, 0, 0),
            END,
        ],
        0,
    )
}

#[test]
fn activation_runs_create_synchronously_then_spawns_main() {
    let mut host = Mock::ready();
    let vm = Vm::activate(tutorial_like(), links(), LIMITS, &mut host)
        .unwrap()
        .unwrap();
    assert_eq!(vm.globals()[0x18], 7);
    assert_eq!(host.delivered, [(Target::Link(0), 0x4108_0022)]);
    assert_eq!(vm.thread_count(), 1);
    let main = vm.thread(0).unwrap();
    assert_eq!((main.state, main.pc, main.budget), (1, 3, 5));
    assert_eq!(vm.immediate_context().state, 0);
}

#[test]
fn timed_wait_counts_down_in_frame_seconds_and_loop_yields() {
    let mut host = Mock::ready();
    let mut vm = Vm::activate(tutorial_like(), links(), LIMITS, &mut host)
        .unwrap()
        .unwrap();
    // Tick 1: WAIT stores -1 and 0.5 s; the loop stops.
    assert_eq!(vm.tick(&mut host).unwrap(), None);
    let main = vm.thread(0).unwrap();
    assert_eq!((main.wait, main.pc, main.age), (-1, 4, 1));
    assert_eq!(f32::from_bits(main.timer_bits), 0.5);
    // Tick 2: 0.5 - 0.5 <= 0 clears the wait without running.
    vm.tick(&mut host).unwrap();
    assert_eq!(vm.thread(0).unwrap().wait, 0);
    assert_eq!(vm.globals()[0x19], 0);
    // Tick 3: count, then LOOP yields back to the WAIT.
    vm.tick(&mut host).unwrap();
    let main = vm.thread(0).unwrap();
    assert_eq!(vm.globals()[0x19], 1);
    assert_eq!((main.pc, main.wait, main.age), (3, 0, 3));
    assert_eq!(host.ticks, 3);
}

#[test]
fn message_sets_variable_seven_and_runs_a_message_thread() {
    let mut host = Mock::ready().with_objectives(&[0x5320_00eb]);
    let mut vm = Vm::activate(tutorial_like(), links(), LIMITS, &mut host)
        .unwrap()
        .unwrap();
    assert_eq!(vm.message(0x4108_007d, &mut host).unwrap(), 2);
    assert_eq!(vm.globals()[7], 0x4108_007d);
    // Main runs first (slot 0), then the message thread completes the
    // objective silently and finishes.
    assert_eq!(vm.tick(&mut host).unwrap(), Some(1));
    assert_eq!(host.state(0x5320_00eb), 2);
    assert!(host.notices.is_empty());
    assert!(vm.thread(1).is_none());
    assert_eq!(vm.thread_count(), 1);
    // The cursor resumes after the finished slot within the next call.
    assert_eq!(vm.tick(&mut host).unwrap(), None);
}

#[test]
fn a_characters_state_arrives_in_variable_four_and_its_death_carries_none() {
    let mut host = Mock::ready();
    let mut vm = Vm::activate(tutorial_like(), links(), LIMITS, &mut host)
        .unwrap()
        .unwrap();
    vm.message(0x4108_007d, &mut host).unwrap();
    vm.character_event(events::REACTION, 0x5210_0002, &mut host)
        .unwrap();
    vm.character_event(0x103, 9, &mut host).unwrap();
    assert_eq!(
        (vm.globals()[4], vm.globals()[7]),
        (0x5210_0002, 0x4108_007d)
    );
}

#[test]
fn version_and_gate_rules() {
    let mut bad = tutorial_like();
    bad.version = 0x37;
    assert_eq!(
        Vm::new(bad, links(), LIMITS).unwrap_err(),
        CreateError::Version(0x37)
    );
    let mut host = Mock::ready();
    host.gate = Some(CreateGate::Refused);
    let vm = Vm::activate(tutorial_like(), links(), LIMITS, &mut host)
        .unwrap()
        .unwrap();
    // Creation refused; Main still posts.
    assert_eq!(vm.globals()[0x18], 0);
    assert_eq!(vm.thread_count(), 1);
    let mut host = Mock::ready();
    host.gate = None;
    let (_, stop) = Vm::activate(tutorial_like(), links(), LIMITS, &mut host).unwrap_err();
    assert_eq!(stop.missing, Missing::CreateGate);
}

#[test]
fn gate_immediate_runs_a_thread_state_synchronously() {
    let program = program(
        &[(events::CREATE, 0)],
        vec![state(0, false)],
        vec![set(0x18, 3), END],
        0,
    );
    let mut host = Mock::ready();
    host.gate = Some(CreateGate::Immediate);
    let mut vm = vm(program);
    assert_eq!(vm.post(events::CREATE, &mut host).unwrap(), 0);
    assert_eq!(vm.globals()[0x18], 3);
    assert_eq!(vm.immediate_context().byte77, 1);
    assert_eq!(vm.thread_count(), 0);
}

#[test]
fn single_instance_slots_and_direct_state_posts() {
    let program = program(
        &[],
        vec![state(0, false), state(0, false)],
        vec![i(0x22, 0, 1, 0, 100, 0), END],
        0,
    );
    let mut host = Mock::ready();
    let mut vm = vm(program);
    assert_eq!(vm.post(0, &mut host).unwrap(), 1);
    assert_eq!(vm.post(0, &mut host).unwrap(), raw::REFUSED);
    vm.single_instance = false;
    for expected in 2..=16 {
        assert_eq!(vm.post(1, &mut host).unwrap(), expected);
    }
    assert_eq!(vm.post(1, &mut host).unwrap(), raw::REFUSED);
    // Out-of-range state and unmapped event.
    assert_eq!(vm.post(2, &mut host).unwrap(), raw::REFUSED);
    assert_eq!(vm.post(events::SUSPEND, &mut host).unwrap(), raw::REFUSED);
    assert_eq!(
        vm.post(0x11f, &mut host).unwrap_err().missing,
        Missing::EventSlot(0x11f)
    );
}

#[test]
fn pause_resume_block_and_context_lock() {
    let program = program(
        &[
            (events::PAUSE_ALL, 0),
            (events::RESUME_ALL, 0),
            (events::CONTEXT, 1),
            (events::SUSPEND, 1),
        ],
        vec![state(0, false), state(2, false)],
        vec![
            i(0x10, 0x18, 3, 1, 1, 0x18),
            i(0x0f, 0, 0, 0, 0, 0),
            i(0x23, 0, 1, 0, 3, 0),
            END,
        ],
        0,
    );
    let mut host = Mock::ready();
    let mut vm = vm(program);
    assert_eq!(vm.post(0, &mut host).unwrap(), 1);
    assert_eq!(vm.post(events::PAUSE_ALL, &mut host).unwrap(), raw::REFUSED);
    assert_eq!(vm.blocked(), [1, 1]);
    vm.tick(&mut host).unwrap();
    assert_eq!(vm.globals()[0x18], 0);
    // RESUME_ALL unblocks and unpauses, then posts state 0, which already
    // runs: the single-instance rule refuses it.
    assert_eq!(
        vm.post(events::RESUME_ALL, &mut host).unwrap(),
        raw::REFUSED
    );
    assert_eq!(vm.blocked(), [0, 0]);
    vm.tick(&mut host).unwrap();
    assert_eq!(vm.globals()[0x18], 1);
    host.locked = Some(true);
    assert_eq!(vm.post(events::CONTEXT, &mut host).unwrap(), raw::REFUSED);
    host.locked = Some(false);
    assert_eq!(vm.post(events::CONTEXT, &mut host).unwrap(), 2);
    // The context thread waits three frames, then ends; it runs the state
    // mapped to 0x101, so its kill clears the context lock.
    for _ in 0..4 {
        assert_eq!(vm.tick(&mut host).unwrap(), None);
    }
    assert_eq!(vm.tick(&mut host).unwrap(), Some(1));
    assert_eq!(host.lock_clears, 1);
}

#[test]
fn reaction_end_value_reaches_variable_four() {
    let program = program(
        &[(events::REACTION, 0)],
        vec![state(0, false)],
        vec![i(0x17, 0, 0, 0, 0x1234, 1)],
        0,
    );
    let mut host = Mock::ready();
    let mut vm = vm(program);
    assert_eq!(vm.post(events::REACTION, &mut host).unwrap(), 0);
    assert_eq!(vm.globals()[4], 0x1234);
}

#[test]
fn unknown_inputs_stop_with_pending_and_keep_earlier_writes() {
    let program = program(
        &[(events::MAIN, 0)],
        vec![state(0, false)],
        vec![set(0x10, 9), i(0x0b, 0x20, 0, 0, 0, 0x11)],
        1,
    );
    let mut host = Mock::ready();
    let mut vm = vm(program);
    vm.post(events::MAIN, &mut host).unwrap();
    // Frame variable 0x20 was never written.
    assert_eq!(
        vm.tick(&mut host).unwrap_err().missing,
        Missing::Uninitialized
    );
    assert_eq!(vm.globals()[0x10], 9);
    // Running past the end of the program.
    let program = program_end_less();
    let mut vm = Vm::new(program, links(), LIMITS).unwrap();
    vm.post(0, &mut host).unwrap();
    assert_eq!(
        vm.tick(&mut host).unwrap_err().missing,
        Missing::ProgramCounter(1)
    );
    host.frame_seconds = None;
    let mut vm = vm_with_timed_wait();
    vm.tick(&mut host).unwrap();
    assert_eq!(vm.tick(&mut host).unwrap_err().missing, Missing::FrameTime);
}

fn program_end_less() -> Program {
    program(&[], vec![state(0, false)], vec![set(0x10, 1)], 0)
}

fn vm_with_timed_wait() -> Vm {
    let mut vm = vm(program(
        &[],
        vec![state(0, false)],
        vec![i(0x22, 0, 1, 0, 10, 0), END],
        0,
    ));
    vm.post(0, &mut Mock::ready()).unwrap();
    vm
}

#[test]
fn immediate_runs_are_bounded_by_the_host_limit() {
    let program = program(
        &[(events::CREATE, 0)],
        vec![state(0, true)],
        vec![i(0x0f, 0, 0, 0, 0, 0)],
        0,
    );
    let mut host = Mock::ready();
    let mut vm = vm(program);
    assert_eq!(
        vm.post(events::CREATE, &mut host).unwrap_err().missing,
        Missing::StepLimit
    );
}
