use super::*;

fn run_with(host: &mut Mock, code: Vec<Instruction>) -> (Vm, Result<u8, Pending>) {
    let program = program(&[], vec![state(0, true)], code, 0);
    let mut vm = vm(program);
    vm.set_var(Current::Immediate, 0x10, 0x4200_0042);
    let result = vm.post(0, host);
    (vm, result)
}

#[test]
fn send_selectors_cover_masks_links_and_self() {
    let mut host = Mock::ready();
    let (_, result) = run_with(
        &mut host,
        vec![
            // Mask 0b111 << 5: link 2 is serialized absent and skipped.
            send(0x4108_0021, 0xe0),
            send(0x4108_0011, 2),
            send(0x4108_008f, 0),
            END,
        ],
    );
    result.unwrap();
    assert_eq!(
        host.delivered,
        [
            (Target::Link(0), 0x4108_0021),
            (Target::Link(1), 0x4108_0021),
            (Target::Link(1), 0x4108_0011),
            (Target::SelfTrigger, 0x4108_008f),
        ]
    );
    // A named link that is not ready is the invalid result, which ends a
    // synchronous run before the next instruction.
    let mut host = Mock::ready();
    let (vm, _) = run_with(&mut host, vec![send(1, 3), set(0x18, 1), END]);
    assert!(host.delivered.is_empty());
    assert_eq!(vm.globals()[0x18], 0);
}

#[test]
fn link_enable_and_resource_ops() {
    let mut host = Mock::ready();
    host.resource = Some(0x55);
    let (vm, result) = run_with(
        &mut host,
        vec![
            i(0x40, 0, 0, 1, 2, 0),
            i(0x40, 0, 0, 1, 8, 0),
            i(0x34, 0, 0x18, 0, 0x4200_05f9, 0),
            // a0 from variable 0x10, a1 literal.
            i(0x35, 0, 0, 0x0e, 0x10, 3),
            END,
        ],
    );
    result.unwrap();
    assert_eq!(
        host.delivered,
        [(Target::Link(1), ops::LINK_ENABLE_MESSAGE)]
    );
    assert_eq!(vm.globals()[0x18], 0x55);
    assert_eq!(host.notified, [(0x4200_0042, 3)]);
    let mut host = Mock::ready();
    host.resource = None;
    let (_, result) = run_with(&mut host, vec![i(0x34, 0, 0x18, 0, 7, 0), END]);
    assert_eq!(result.unwrap_err().missing, Missing::ResourceProvider(7));
}

#[test]
fn objective_ops_use_the_registry_raw_keys_and_notices() {
    const A: u32 = 0x5320_00eb;
    const B: u32 = 0x5320_0107;
    let mut host = Mock::ready().with_objectives(&[A, B]);
    let (vm, result) = run_with(
        &mut host,
        vec![
            i(0xba, 0, 0, 0x0f, 1, A),
            i(0xb7, 0, 0, 0x0f, 2, B),
            i(0xb8, 0, 0x18, 0x17, B, 0),
            END,
        ],
    );
    result.unwrap();
    assert_eq!(host.state(A), 1);
    assert_eq!(host.state(B), 2);
    assert_eq!(host.notices, [COMPLETED_NOTICE_TOKEN]);
    assert_eq!(vm.globals()[0x18], 2);
    // 0x7f resets every state without a difficulty.
    host.difficulty = None;
    let (_, result) = run_with(&mut host, vec![i(0xb7, 0, 0, 0x0f, 0x7f, 0), END]);
    result.unwrap();
    assert_eq!((host.state(A), host.state(B)), (0, 0));
    let (_, result) = run_with(&mut host, vec![i(0xba, 0, 0, 0x0f, 2, A), END]);
    assert_eq!(result.unwrap_err().missing, Missing::ActiveDifficulty);
    let mut host = Mock::ready();
    let (_, result) = run_with(&mut host, vec![i(0xb8, 0, 0x18, 0x17, A, 0), END]);
    assert_eq!(result.unwrap_err().missing, Missing::Objectives);
}

#[test]
fn player_queries_and_strip_effect() {
    let mut host = Mock::ready();
    host.query_value = Some(1);
    let (vm, result) = run_with(
        &mut host,
        vec![
            i(0x71, 0, 0x18, 0x17, 0, 0),
            i(0x72, 0, 0x19, 0x17, 0, 0),
            i(0x7f, 0, 0x1a, 0x17, 0, 0),
            i(0xbb, 0, 0x1b, 0x17, 0, 0),
            i(0x79, 0, 0, 0x0f, 0, 0),
            END,
        ],
    );
    result.unwrap();
    assert_eq!(&vm.globals()[0x18..0x1c], [1, 1, 1, 1]);
    assert_eq!(
        host.queries,
        [
            ScriptQuery::PlayerByteC54,
            ScriptQuery::PlayerByteD00,
            ScriptQuery::PlayerHoldsDefaultWeapon,
            ScriptQuery::ProfileWord,
        ]
    );
    assert_eq!(host.effects, [ScriptEffect::StripToDefaultWeapon]);
    host.query_value = None;
    let (_, result) = run_with(&mut host, vec![i(0x71, 0, 0x18, 0x17, 0, 0), END]);
    assert_eq!(
        result.unwrap_err().missing,
        Missing::Query(ScriptQuery::PlayerByteC54)
    );
}

#[test]
fn unhandled_invalid_and_undecoded_trigger_ops() {
    let mut host = Mock::ready();
    let (vm, result) = run_with(&mut host, vec![i(0x3d, 0, 0, 0, 0, 0), set(0x18, 1), END]);
    result.unwrap();
    assert_eq!(vm.globals()[0x18], 1);
    assert_eq!(
        host.diagnostics,
        [ScriptDiagnostic::UnhandledTriggerOp(0x3d)]
    );
    let (vm, _) = run_with(&mut host, vec![i(0xc2, 0, 0, 0, 0, 0), set(0x18, 1), END]);
    assert_eq!(vm.globals()[0x18], 0);
    let (_, result) = run_with(&mut host, vec![i(0x5e, 0, 0, 0x0f, 0, 0), END]);
    assert_eq!(result.unwrap_err().missing, Missing::UndecodedOp(0x5e));
}

#[test]
fn decoded_lists_exactly_the_opcodes_the_step_function_runs() {
    for op in 0..=u8::MAX {
        // Both words are one, so every jump lands on the END after the opcode.
        let mut host = Mock::ready();
        let (_, result) = run_with(&mut host, vec![i(op, 0, 0, 0x0f, 1, 1), END, END]);
        let undecoded = result.is_err_and(|pending| pending.missing == Missing::UndecodedOp(op));
        assert_eq!(decoded(op), !undecoded, "opcode {op:#04x}");
    }
}

#[test]
fn operand_decoder_reads_variables_and_negates_literals() {
    let program = program(&[], vec![state(0, true)], vec![END], 0);
    let mut vm = vm(program);
    vm.set_var(Current::Immediate, 0x10, 11);
    vm.set_var(Current::Immediate, 0x11, 22);
    vm.set_var(Current::Immediate, 0x12, 33);
    let all_vars = i(0x90, 0x12, 0x10, 0, 0x10, 0x11);
    assert_eq!(
        vm.operands(Current::Immediate, all_vars).unwrap(),
        [11, 22, 33, 11]
    );
    let negated = i(0x90, 3, 4, 0x6c, 0, 0);
    assert_eq!(
        vm.operands(Current::Immediate, negated).unwrap(),
        [0, 0, 3u32.wrapping_neg(), 4u32.wrapping_neg()]
    );
    let raw_fourth = i(0x90, 3, 0x18, 0x17, 9, 8);
    assert_eq!(
        vm.operands(Current::Immediate, raw_fourth).unwrap(),
        [9, 8, 3, 0x18]
    );
}

#[test]
fn loading_ahead_and_character_commands_go_to_the_host_in_order() {
    let mut host = Mock::ready();
    let (vm, result) = run_with(
        &mut host,
        vec![
            i(0x60, 0, 0, 0x0f, 0, 0),
            i(0x64, 0, 0, 0x0f, 0x0106_0001, 0x0800_0002),
            i(0x65, 0, 0, 0x0f, 0, 0),
            i(0x6f, 0, 0, 0x0f, 0x5470_0002, 0),
            i(0x4f, 0, 0, 0x0f, 0x0900_0003, 0),
            i(0x6b, 4, 0, 0x0f, 1, 0x0b00_0005),
            i(0x6d, 0, 0, 0x0f, 0x5270_0008, 0),
            // The wrong type of key is reported and skipped.
            i(0x4f, 0, 0, 0x0f, 0x0b00_0005, 0),
            set(0x18, 1),
            END,
        ],
    );
    result.unwrap();
    assert_eq!(vm.globals()[0x18], 1, "none of them waits");
    assert_eq!(
        host.effects,
        [
            ScriptEffect::PreloadClear,
            ScriptEffect::PreloadAdd {
                file: 0x0106_0001,
                item: 0x0800_0002,
            },
            ScriptEffect::PreloadSend,
            ScriptEffect::CharacterBank(0x5470_0002),
            ScriptEffect::CharacterMode(0x0900_0003),
            ScriptEffect::CharacterPath {
                path: 0x0b00_0005,
                from: 4,
            },
            ScriptEffect::CharacterSmartObject(0x5270_0008),
        ]
    );
    assert_eq!(
        host.diagnostics,
        [ScriptDiagnostic::WrongKey {
            op: 0x4f,
            key: 0x0b00_0005,
        }]
    );
    let (_, result) = run_with(&mut host, vec![i(0x6b, 0, 0, 0x0f, 4, 0), END]);
    assert_eq!(result.unwrap_err().missing, Missing::UndecodedOp(0x6b));
}

#[test]
fn an_objective_count_is_shown_and_the_difficulty_is_read() {
    let mut host = Mock::ready();
    host.difficulty = Some(2);
    let (vm, result) = run_with(
        &mut host,
        vec![
            i(0xbc, 3, 0, 0x0f, 0x4110_0001, 2),
            i(0xbd, 0, 0x18, 0x0f, 0, 0),
            END,
        ],
    );
    result.unwrap();
    let (key, count, total) = (0x4110_0001, 2, 3);
    assert_eq!(
        host.effects,
        [ScriptEffect::ObjectiveCount { key, count, total }]
    );
    assert_eq!(vm.globals()[0x18], 2);

    host.difficulty = None;
    let (_, result) = run_with(&mut host, vec![i(0xbd, 0, 0x18, 0x0f, 0, 0), END]);
    assert_eq!(result.unwrap_err().missing, Missing::ActiveDifficulty);
}
