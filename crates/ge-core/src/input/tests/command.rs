//! Command assembly from synthetic reader outputs.
use crate::input::*;

fn movement() -> MoveFrame {
    MoveFrame {
        raw: [0.25, 0.5],
        smoothed: [0.125, 0.25],
    }
}

fn look_frame(cursor: Option<[f32; 2]>) -> LookOutcome {
    LookOutcome::Frame(LookFrame {
        look: [0.75, -0.5],
        cursor,
        cursor_active: cursor.map(|_| true),
        cursor_is_position: true,
        pointer_byte: cursor.map(|_| false),
        state: LookState {
            look: [0.75, -0.5],
            cursor,
            reset_smoothing: false,
        },
    })
}

fn actions(unresolved: u32) -> CommandActions {
    CommandActions {
        pressed: ActionBits(0x10),
        held: ActionBits(0x50),
        unresolved: ActionBits(unresolved),
    }
}

fn extras() -> CommandExtras {
    CommandExtras {
        word28: Some(2.0),
        step: Some(1.0 / 60.0),
        word3c: Some(7),
    }
}

#[test]
fn fields_land_in_record_order() {
    let c = PlayerCommand::build(
        movement(),
        look_frame(Some([0.5, 0.5])),
        actions(0),
        extras(),
    );
    assert_eq!(
        c.stick_pairs(),
        Ok([[0.25, 0.5], [0.125, 0.25], [0.5, 0.5], [0.75, -0.5]])
    );
    assert!(c.missing().is_empty());
    let record = c.intake_command().unwrap();
    assert_eq!(record.raw, [0.25, 0.5]);
    assert_eq!(record.movement, [0.125, 0.25]);
    assert_eq!(record.aim, [0.5, 0.5]);
    assert_eq!(record.look, [0.75, -0.5]);
    assert_eq!(record.flags, [1, 1, 0]);
    assert_eq!(record.buttons, [0x10, 0x50]);
    assert_eq!(record.word3c, 7);
}

#[test]
fn unknown_fields_block_the_full_record_but_not_the_pairs() {
    let c = PlayerCommand::build(
        movement(),
        look_frame(Some([0.5, 0.5])),
        actions(ACTION_PENDING_HELPER),
        CommandExtras::default(),
    );
    assert_eq!(
        c.intake_command().unwrap_err(),
        vec![
            CommandField::Word28,
            CommandField::Step,
            CommandField::Actions,
            CommandField::Word3c
        ]
    );
    assert!(c.stick_pairs().is_ok());
}

#[test]
fn pending_pointer_blocks_the_pairs() {
    let c = PlayerCommand::build(movement(), look_frame(None), actions(0), extras());
    assert_eq!(c.stick_pairs(), Err(CommandField::Cursor));
    assert_eq!(
        c.missing(),
        vec![
            CommandField::Cursor,
            CommandField::CursorActive,
            CommandField::PointerAutoCentred
        ]
    );
}

#[test]
fn no_actor_writes_zero_look_and_cursor() {
    let c = PlayerCommand::build(movement(), LookOutcome::NoActor, actions(0), extras());
    assert_eq!(c.look, [0.0; 2]);
    assert_eq!(c.cursor, Some([0.0; 2]));
    assert_eq!(c.intake_command().unwrap().flags, [0, 0, 0]);
}

#[test]
fn intake_accepts_the_built_pairs() {
    let c = PlayerCommand::build(
        movement(),
        look_frame(Some([0.5, 0.5])),
        actions(0),
        extras(),
    );
    let record = c.intake_command().unwrap();
    let intake = crate::movement::stick::intake(
        &record,
        crate::movement::stick::Context {
            look_layout: 0,
            zero_sticks: false,
        },
    )
    .unwrap();
    assert_eq!(intake.movement, [0.125, 0.25]);
}
