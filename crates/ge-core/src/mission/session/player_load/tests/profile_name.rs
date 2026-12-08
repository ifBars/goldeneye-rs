use super::super::*;
use super::fixtures::registry;
use crate::mission::{
    Difficulty,
    loader::phase::{AttemptId, PhaseState},
    session::{NewGameRequest, OperationResult, SessionId, UserId, local_users::name::Selection},
    spawn,
};

fn creating(id: u64) -> Session {
    let mut session = Session::begin(
        NewGameRequest::new(Difficulty::Agent),
        SessionId::new(id).unwrap(),
        UserId::new(17).unwrap(),
    );
    session.mode_result(OperationResult::Succeeded).unwrap();
    session.begin_create().unwrap();
    session
}

fn dispatch(session: &mut Session, generation: u64) -> PlayerRequest {
    session.create_result(OperationResult::Succeeded).unwrap();
    session.select_pending(session.identity()).unwrap();
    session
        .admission_result(OperationResult::Succeeded)
        .unwrap();
    let id = AttemptId::new(generation).unwrap();
    let binding = session.bind_loader(id).unwrap();
    session
        .finish_tutorial_phase19(&binding, &mut PhaseState::new(id, 19).unwrap())
        .unwrap();
    let PlayerAttemptOutcome::Started(request) = session
        .begin_player_attempt(
            &binding,
            &OperationOwner::fresh(OperationBudget { entries: 0 }).unwrap(),
            &registry(&[1], true),
            spawn::Budget {
                entries: 2,
                visits: 4,
            },
        )
        .unwrap()
    else {
        panic!("expected a fresh creation request");
    };
    request
}

#[test]
fn captured_empty_name_survives_but_missing_name_stays_unknown() {
    let mut missing = creating(10);
    missing
        .capture_local_user_name(Selection::PendingProfileName)
        .unwrap();
    let missing_request = dispatch(&mut missing, 3);
    assert_eq!(
        missing
            .local_user_name_for_player(&missing_request)
            .unwrap(),
        None
    );

    let mut empty = creating(11);
    empty
        .capture_local_user_name(Selection::ProfileOverride(&[]))
        .unwrap();
    assert!(
        empty
            .capture_local_user_name(Selection::ProfileOverride(&[0x46]))
            .is_err()
    );
    let empty_request = dispatch(&mut empty, 3);
    assert_eq!(
        empty.local_user_name_for_player(&empty_request).unwrap(),
        Some(&[][..])
    );
    assert!(
        empty
            .capture_local_user_name(Selection::ProfileOverride(&[]))
            .is_err()
    );
    assert!(empty.local_user_name_for_player(&missing_request).is_err());
}

#[test]
fn a_request_cannot_read_across_generation_or_teardown() {
    let mut first = creating(12);
    first
        .capture_local_user_name(Selection::ProfileOverride(&[0x41]))
        .unwrap();
    let old = dispatch(&mut first, 2);
    let mut second = creating(12);
    second
        .capture_local_user_name(Selection::ProfileOverride(&[0x42]))
        .unwrap();
    let current = dispatch(&mut second, 3);
    assert!(second.local_user_name_for_player(&old).is_err());
    assert_eq!(
        second.local_user_name_for_player(&current).unwrap(),
        Some(&[0x42][..])
    );
    second.teardown().unwrap();
    assert!(second.local_user_name_for_player(&current).is_err());
}

#[test]
fn failed_local_user_creation_drops_the_name() {
    let mut session = creating(13);
    session
        .capture_local_user_name(Selection::ProfileOverride(&[0x43]))
        .unwrap();
    session.create_result(OperationResult::Failed).unwrap();
    assert!(session.local_user_name.is_none());
}
