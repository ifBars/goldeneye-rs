use super::*;

/// Runs state 0 synchronously after presetting globals.
fn run(code: Vec<Instruction>, preset: &[(u8, u32)]) -> (Vm, Result<u8, Pending>) {
    let program = program(&[], vec![state(0, true)], code, 0);
    let mut vm = vm(program);
    let mut host = Mock::ready();
    for &(var, value) in preset {
        vm.set_var(Current::Immediate, var, value);
    }
    let result = vm.post(0, &mut host);
    (vm, result)
}

fn chain() -> Vec<Instruction> {
    vec![
        if_eq(0x18, 1, 2),
        set(0x14, 0xa),
        i(0x06, 0x18, 1, 1, 2, 2),
        set(0x14, 0xb),
        i(0x05, 0, 0, 0, 0, 2),
        set(0x14, 0xc),
        i(0x07, 0, 0, 0, 0, 0),
        END,
    ]
}

#[test]
fn if_elseif_else_select_one_branch() {
    for (input, expected) in [(1, 0xa), (2, 0xb), (3, 0xc)] {
        let (vm, result) = run(chain(), &[(0x18, input)]);
        assert_eq!(result.unwrap(), 0);
        assert_eq!(vm.globals()[0x14], expected, "input {input}");
        assert_eq!(vm.immediate_context().condition_depth, 0);
    }
}

fn compound() -> Vec<Instruction> {
    vec![
        if_eq(0x18, 1, 4),
        i(0x03, 0x19, 1, 1, 2, 3),
        i(0x04, 0x1a, 1, 1, 3, 2),
        set(0x14, 1),
        i(0x07, 0, 0, 0, 0, 0),
        END,
    ]
}

#[test]
fn and_or_continuations_follow_native_skips() {
    for (a, b, c, taken) in [
        (1, 2, 0, true),
        (1, 0, 3, true),
        (0, 0, 3, true),
        (0, 0, 0, false),
        (1, 0, 0, false),
    ] {
        let (vm, result) = run(compound(), &[(0x18, a), (0x19, b), (0x1a, c)]);
        assert_eq!(result.unwrap(), 0);
        assert_eq!(vm.globals()[0x14], u32::from(taken), "{a} {b} {c}");
        assert_eq!(vm.immediate_context().compound, Some(0));
    }
}

#[test]
fn switch_cases_compare_the_pushed_variable() {
    let code = vec![
        i(0x1e, 0x18, 0, 0, 0, 0),
        i(0x1d, 0, 0, 0, 1, 3),
        set(0x19, 0xa),
        i(0x1b, 0, 0, 0, 0, 4),
        i(0x1d, 0, 0, 0, 2, 3),
        set(0x19, 0xb),
        i(0x1b, 0, 0, 0, 0, 1),
        i(0x20, 0, 0, 0, 0, 0),
        END,
    ];
    let (vm, _) = run(code.clone(), &[(0x18, 2)]);
    assert_eq!(vm.globals()[0x19], 0xb);
    assert_eq!(vm.immediate_context().switch_depth, 0);
    let (vm, _) = run(code, &[(0x18, 1)]);
    assert_eq!(vm.globals()[0x19], 0xa);
}

#[test]
fn call_passes_arguments_and_end_returns_to_the_caller_variable() {
    let program = program(
        &[],
        vec![
            state(0, true),
            State {
                entry: 3,
                immediate: 0,
                thread_flag: 0,
                argument_vars: [0x18, 0x19],
            },
        ],
        vec![
            set(0x10, 7),
            i(0x19, 1, 0x1a, 1, 5, 0x10),
            END,
            i(0x10, 0x19, 3, 0, 0x18, 0x1b),
            i(0x17, 0, 0, 0, 0x1b, 2),
        ],
        0,
    );
    let mut vm = vm(program);
    let mut host = Mock::ready();
    assert_eq!(vm.post(0, &mut host).unwrap(), 0);
    let globals = vm.globals();
    assert_eq!((globals[0x18], globals[0x19]), (5, 7));
    assert_eq!((globals[0x1b], globals[0x1a]), (12, 12));
    let ctx = vm.immediate_context();
    assert_eq!(ctx.call_depth, 0);
    // The embedded context's compound flag was never written, so the saved
    // frame and the restored flag stay unknown.
    assert_eq!(ctx.calls[0].unwrap().packed_condition, None);
    assert_eq!(ctx.compound, None);
}

#[test]
fn while_loops_yield_each_pass_and_exit_past_the_body() {
    let program = program(
        &[],
        vec![state(0, false)],
        vec![
            i(0x13, 0x18, 4, 1, 3, 2),
            i(0x10, 0x18, 3, 1, 1, 0x18),
            i(0x0f, 0, 0, 0, 0, 0),
            END,
        ],
        0,
    );
    let mut vm = vm(program);
    let mut host = Mock::ready();
    vm.post(0, &mut host).unwrap();
    for pass in 1..=3 {
        assert_eq!(vm.tick(&mut host).unwrap(), None);
        assert_eq!(vm.globals()[0x18], pass);
        assert_eq!(vm.thread(0).unwrap().in_while, Some(1));
    }
    assert_eq!(vm.tick(&mut host).unwrap(), Some(0));
}

#[test]
fn budget_limits_instructions_per_tick() {
    let code = (0..7)
        .map(|_| i(0x10, 0x18, 3, 1, 1, 0x18))
        .chain([END])
        .collect();
    let program = program(&[], vec![state(0, false)], code, 0);
    let mut vm = vm(program);
    let mut host = Mock::ready();
    vm.post(0, &mut host).unwrap();
    vm.tick(&mut host).unwrap();
    assert_eq!(vm.globals()[0x18], 5);
    assert_eq!(vm.thread(0).unwrap().pc, 5);
    assert_eq!(vm.tick(&mut host).unwrap(), Some(0));
    assert_eq!(vm.globals()[0x18], 7);
}

#[test]
fn post_op_finds_the_event_slot_and_unblock_kills_threads() {
    let program = program(
        &[(events::MAIN, 1)],
        vec![
            state(0, true),
            state(3, false),
            state(5, true),
            state(7, false),
        ],
        vec![
            // 0: post state 1 through its event; result to 0x1a.
            i(0x1a, 1, 0x1a, 0, 0, 0),
            END,
            END,
            // 3: thread body.
            i(0x23, 0, 1, 0, 9, 0),
            END,
            // 5: kill state-1 threads and unblock state 1.
            i(0x29, 0, 0, 0, 0, 1),
            END,
            // 7: a thread that kills its own state.
            i(0x29, 0, 0, 0, 0, 3),
            END,
        ],
        0,
    );
    let mut vm = vm(program);
    let mut host = Mock::ready();
    assert_eq!(vm.post(0, &mut host).unwrap(), 0);
    assert_eq!(vm.globals()[0x1a], 1);
    assert_eq!(vm.thread(0).unwrap().state, 1);
    vm.blocked.fill(1);
    vm.blocked[2] = 0;
    assert_eq!(vm.post(2, &mut host).unwrap(), 0);
    assert!(vm.thread(0).is_none());
    assert_eq!(vm.thread_count(), 0);
    assert_eq!(vm.blocked(), [1, 0, 0, 1]);
    vm.blocked.fill(0);
    vm.post(3, &mut host).unwrap();
    assert_eq!(
        vm.tick(&mut host).unwrap_err().missing,
        Missing::RunningThreadKilled
    );
}

#[test]
fn condition_stack_edges_stay_pending() {
    // ELSE with no open IF reads the aliased depth-zero byte.
    let (_, result) = run(vec![i(0x05, 0, 0, 0, 0, 1), END], &[]);
    assert_eq!(result.unwrap_err().missing, Missing::ConditionStack(0));
    let mut code: Vec<Instruction> = (0..9).map(|_| if_eq(0x18, 0, 1)).collect();
    code.push(END);
    let (_, result) = run(code, &[]);
    assert_eq!(result.unwrap_err().missing, Missing::ConditionStack(8));
    let (_, result) = run(vec![i(0x09, 0, 0, 0, 0, 0)], &[]);
    assert_eq!(result.unwrap_err().missing, Missing::UndecodedOp(0x09));
    // Invalid opcodes end a synchronous run like END does.
    let (_, result) = run(vec![i(0x0a, 0, 0, 0, 0, 0)], &[]);
    assert_eq!(result.unwrap(), 0);
}
