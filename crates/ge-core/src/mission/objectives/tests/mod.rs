use super::*;

fn row(key: u32, difficulty: u8, flag: u8) -> ObjectiveRow {
    ObjectiveRow {
        key,
        level_resource_raw: 0x0100_0001,
        title_text_raw: 0x6100_0000 | (key & 0xffff),
        detail_text_raw: 0x6200_0000,
        hint_raw: u32::MAX,
        flag_raw: flag,
        difficulty_raw: difficulty,
        state_raw: 0x7777,
    }
}

const A: u32 = 0x5320_0002;
const B: u32 = 0x5320_0001;
const C: u32 = 0x5320_0003;

fn loaded() -> ObjectiveRegistry {
    let mut registry = ObjectiveRegistry::new(8, 8);
    let mut duplicate = row(A, 0, 0);
    duplicate.title_text_raw = 0xdead_beef;
    let rows = [row(A, 0, 1), row(B, 2, 0), duplicate, row(C, 0, 0)];
    assert_eq!(
        registry.load(LoadSource::Rows(&rows)).unwrap(),
        LoadOutcome::Loaded {
            inserted: 3,
            duplicates: 1
        }
    );
    registry
}

#[test]
fn typed_tokens_require_prefix_and_nonzero_low_half() {
    assert_eq!(typed_token(0x5320_00ee, OBJECTIVE_PREFIX), 0x5320_00ee);
    assert_eq!(typed_token(0x5320_0000, OBJECTIVE_PREFIX), 0);
    assert_eq!(typed_token(0x5321_00ee, OBJECTIVE_PREFIX), 0);
    assert_eq!(typed_token(0x4700_001c, HINT_PREFIX), 0x4700_001c);
    assert_eq!(typed_token(u32::MAX, HINT_PREFIX), 0);
}

#[test]
fn load_sorts_keeps_first_duplicate_and_resets_serialized_state() {
    let registry = loaded();
    let keys: Vec<u32> = registry.records().iter().map(|r| r.row.key).collect();
    assert_eq!(keys, [B, A, C]);
    assert!(registry.records().iter().all(|r| r.state == 0));
    assert_eq!(registry.records()[1].row.title_text_raw, 0x6100_0002);
    assert_eq!(registry.diagnostics(), [Diagnostic::DuplicateKey(A)]);
}

#[test]
fn reload_resets_without_rereading_and_resource_miss_changes_nothing() {
    let mut registry = loaded();
    assert_eq!(registry.set_state(A, 2, 0), SetOutcome::Written);
    let other = [row(0x5320_0009, 0, 0)];
    assert_eq!(
        registry.load(LoadSource::Rows(&other)).unwrap(),
        LoadOutcome::ResetExisting
    );
    assert_eq!(registry.records().len(), 3);
    assert_eq!(registry.state(A), 0);

    let mut empty = ObjectiveRegistry::new(4, 4);
    let outcome = empty.load(LoadSource::ResourceMissing).unwrap();
    assert!(!outcome.succeeded());
    let outcome = empty.load(LoadSource::SheetMissing).unwrap();
    assert_eq!(outcome, LoadOutcome::SheetMissing);
    assert!(outcome.succeeded() && empty.records().is_empty());
    assert_eq!(
        empty.diagnostics(),
        [Diagnostic::ResourceMissing, Diagnostic::SheetMissing]
    );
}

#[test]
fn state_writes_are_difficulty_gated_and_misses_are_diagnosed() {
    let mut registry = loaded();
    assert_eq!(registry.set_state(B, 1, 1), SetOutcome::DifficultyGated);
    assert_eq!(registry.state(B), 0);
    assert_eq!(registry.set_state(B, 1, 2), SetOutcome::Written);
    assert_eq!(registry.state(B), 1);
    assert_eq!(registry.set_state(0x5320_0099, 1, 3), SetOutcome::Missing);
    assert_eq!(registry.state(0x5320_0099), 0);
    assert_eq!(
        &registry.diagnostics()[1..],
        [
            Diagnostic::MissingKey(0x5320_0099),
            Diagnostic::MissingKey(0x5320_0099)
        ]
    );
}

#[test]
fn commands_select_notices_only_after_successful_writes() {
    let mut registry = loaded();
    let activate = registry.apply(Command::from_raw(1, A), 0);
    assert_eq!(activate.set, Some(SetOutcome::Written));
    assert_eq!(activate.notice, Some(0x6100_0002));
    let generic = registry.apply(Command::from_raw(1, C), 0);
    assert_eq!(generic.notice, Some(ACTIVATED_NOTICE_TOKEN));
    assert_eq!(
        registry.apply(Command::from_raw(2, C), 0).notice,
        Some(COMPLETED_NOTICE_TOKEN)
    );
    assert_eq!(
        registry.apply(Command::from_raw(3, A), 0).notice,
        Some(FAILED_NOTICE_TOKEN)
    );
    let gated = registry.apply(Command::from_raw(2, B), 0);
    assert_eq!(
        (gated.set, gated.notice),
        (Some(SetOutcome::DifficultyGated), None)
    );
    assert_eq!(registry.apply(Command::from_raw(0, A), 0).notice, None);
    assert_eq!(registry.state(A), 0);
    assert_eq!(registry.apply(Command::from_raw(9, A), 0).set, None);
    registry.apply(Command::from_raw(2, C), 0);
    registry.apply(Command::from_raw(0x7f, 0), 0);
    assert!(registry.records().iter().all(|r| r.state == 0));
}

#[test]
fn a3_poll_skips_when_bit0_set_and_reports_raw_status_for_state_one() {
    let mut registry = loaded();
    registry.set_state(C, 1, 0);
    assert_eq!(registry.poll_a3(true, C), 3);
    assert_eq!(registry.poll_a3(false, C), 2);
    registry.set_state(C, 2, 0);
    assert_eq!(registry.poll_a3(false, C), 3);
    // An invalid token becomes key zero: a diagnosed miss, state zero.
    assert_eq!(registry.poll_a3(false, 0x5320_0000), 3);
    assert_eq!(
        registry.diagnostics().last(),
        Some(&Diagnostic::MissingKey(0))
    );
}

#[test]
fn capacity_and_diagnostic_budgets_are_enforced() {
    let mut registry = ObjectiveRegistry::new(1, 1);
    let rows = [row(A, 0, 0), row(B, 0, 0)];
    assert!(registry.load(LoadSource::Rows(&rows)).is_err());
    registry.state(1);
    registry.state(2);
    assert_eq!(registry.diagnostics(), [Diagnostic::MissingKey(1)]);
}
