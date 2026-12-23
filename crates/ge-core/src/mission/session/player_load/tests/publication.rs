use super::super::*;
use super::fixtures::{ready, registry};
use crate::mission::{
    player::{base_handler::Owner, constructor::final_tail, identity::PlayerId},
    spawn,
};
use anyhow::Result;
use publication::{OwnedCompletion, PlayerVirtual, Stage, Step, advance_fresh_prefix};

#[derive(Default)]
struct Virtual {
    returns: bool,
    calls: usize,
}
impl PlayerVirtual for Virtual {
    fn run(&mut self, _: &mut Owner, completion: Option<&mut OwnedCompletion>) -> Result<Step<()>> {
        self.calls += 1;
        let completion = completion.expect("linked completion");
        completion.mark_dirty(0x20);
        Ok(if self.returns {
            Step::Done(())
        } else {
            Step::Pending("authored_virtual_provider")
        })
    }
}

struct ConstructorTarget;
impl final_tail::Target for ConstructorTarget {
    fn store_item_pair(&mut self, _: final_tail::PairRegion, _: [u32; 2]) -> Result<()> {
        Ok(())
    }
    fn clear_item_dirty(&mut self) -> Result<()> {
        Ok(())
    }
    fn query_world_zone(&mut self, _: [u32; 4]) -> Result<Step<u32>> {
        Ok(Step::Done(0))
    }
    fn store_item_zone(&mut self, _: u16) -> Result<()> {
        Ok(())
    }
    fn apply_user_string(&mut self) -> Result<Step<()>> {
        Ok(Step::Done(()))
    }
}

fn fixture() -> (Session, LoadBinding, PlayerRequest) {
    let (mut session, binding) = ready();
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
        panic!("fixture did not dispatch the player")
    };
    (session, binding, request)
}

#[test]
fn live_prefix_requires_return_and_retains_an_owner_bound_pause() {
    let (mut session, binding, request) = fixture();
    session.managers.as_mut().unwrap().member_slots[0] = -1;
    let mut base =
        Owner::publication_fixture(PlayerId::new(binding.attempt().get()).unwrap(), Some(0));
    let mut returned = final_tail::Pending::begin(Some(1), request.pose()).unwrap();
    let mut cursor = None;

    advance_fresh_prefix(
        &mut cursor,
        &returned,
        &mut base,
        &mut session,
        &binding,
        &request,
        &mut Virtual::default(),
    )
    .unwrap();
    assert!(cursor.is_none());
    assert_eq!(base.word(0x998), Some(u32::MAX));

    returned.advance(&mut ConstructorTarget).unwrap();
    for _ in 0..2 {
        advance_fresh_prefix(
            &mut cursor,
            &returned,
            &mut base,
            &mut session,
            &binding,
            &request,
            &mut Virtual::default(),
        )
        .unwrap();
        let prefix = cursor.as_ref().unwrap();
        let state = prefix.cursor();
        assert_eq!(state.stage(), Stage::Virtual13c);
        let completion = prefix.completion().unwrap();
        assert_eq!(completion.player(), base.player());
        assert_eq!(completion.kind(), 4);
        assert_eq!(completion.dirty_mask(), 0x21);
        assert_eq!(completion.status_bytes(), [1; 8]);
        assert_eq!(base.completion(), Some(completion.id()));
        assert_eq!(base.word(0x4f8), None);
        assert_eq!(
            session.managers().unwrap().completion,
            Some(completion.id())
        );
        assert!(prefix.completion_registered());
        assert_eq!(state.slot(), Some(Some(1)));
        assert_eq!(state.pending(), Some("authored_virtual_provider"));
        assert_eq!(state.canonical_user_found(), Some(true));
        assert_eq!(
            session.managers().unwrap().user_completion,
            Some(completion.id())
        );
        let notice = prefix.link_notice().unwrap();
        assert_eq!(notice.completion, completion.id());
        assert_eq!(notice.user, request.user());
        assert_eq!(base.word(0x998), Some(1));
        assert_eq!(
            session.managers().unwrap().member_slots,
            [-1, 1, 0, 0, 0, 0, 0, 0]
        );
        assert_eq!(session.managers().unwrap().user.created_byte_raw, 0);
        let lookup = session.lookup_local_user_for_player(base.player()).unwrap();
        assert_eq!(lookup.matched, Some(request.user()));
        assert_eq!(
            lookup.association.origin(),
            crate::mission::session::local_users::Origin::PlayerPublication
        );
        let record = &session.member_records().unwrap().records()[0];
        assert_eq!(record.member().player_slot_raw(), Some(1));
        assert!(record.player_slot_dirty());
    }
    session.teardown().unwrap();
    assert!(
        advance_fresh_prefix(
            &mut cursor,
            &returned,
            &mut base,
            &mut session,
            &binding,
            &request,
            &mut Virtual::default()
        )
        .is_err()
    );
}

#[test]
fn unknown_and_bound_interfaces_hold_before_member_metadata() {
    for (interface, dependency) in [
        (None, "completion_interface_unknown"),
        (Some(9), "player_creation_interface_notification"),
    ] {
        let (mut session, binding, request) = fixture();
        let mut base =
            Owner::publication_fixture(PlayerId::new(binding.attempt().get()).unwrap(), interface);
        let mut returned = final_tail::Pending::begin(Some(1), request.pose()).unwrap();
        returned.advance(&mut ConstructorTarget).unwrap();
        let mut cursor = None;
        advance_fresh_prefix(
            &mut cursor,
            &returned,
            &mut base,
            &mut session,
            &binding,
            &request,
            &mut Virtual::default(),
        )
        .unwrap();
        assert_eq!(cursor.unwrap().cursor().pending(), Some(dependency));
        assert_eq!(base.word(0x998), Some(0));
        assert!(session.managers().unwrap().completion.is_none());
        let record = &session.member_records().unwrap().records()[0];
        assert_eq!(record.member().player_slot_raw(), Some(u32::MAX));
        assert!(!record.player_slot_dirty());
    }
}

#[test]
fn foreign_player_and_full_table_do_not_claim_a_slot() {
    let (mut session, binding, request) = fixture();
    let mut returned = final_tail::Pending::begin(Some(1), request.pose()).unwrap();
    returned.advance(&mut ConstructorTarget).unwrap();
    let mut cursor = None;
    let mut foreign = Owner::publication_fixture(PlayerId::new(91).unwrap(), Some(0));
    assert!(
        advance_fresh_prefix(
            &mut cursor,
            &returned,
            &mut foreign,
            &mut session,
            &binding,
            &request,
            &mut Virtual::default()
        )
        .is_err()
    );
    assert!(cursor.is_none());
    session.managers.as_mut().unwrap().member_slots = [1; publication::MEMBER_SLOTS];
    let mut base =
        Owner::publication_fixture(PlayerId::new(binding.attempt().get()).unwrap(), Some(0));
    advance_fresh_prefix(
        &mut cursor,
        &returned,
        &mut base,
        &mut session,
        &binding,
        &request,
        &mut Virtual::default(),
    )
    .unwrap();
    assert_eq!(cursor.unwrap().cursor().slot(), Some(None));
    assert_eq!(base.word(0x998), Some(u32::MAX));
    let record = &session.member_records().unwrap().records()[0];
    assert_eq!(record.member().player_slot_raw(), Some(u32::MAX));
    assert!(record.player_slot_dirty());
}

#[test]
fn completion_without_known_embedded_interface_stays_pending() {
    let (mut session, binding, request) = fixture();
    let mut base = Owner::publication_fixture_without_embedded_interface(
        PlayerId::new(binding.attempt().get()).unwrap(),
    );
    let mut returned = final_tail::Pending::begin(Some(1), request.pose()).unwrap();
    returned.advance(&mut ConstructorTarget).unwrap();
    let mut cursor = None;
    advance_fresh_prefix(
        &mut cursor,
        &returned,
        &mut base,
        &mut session,
        &binding,
        &request,
        &mut Virtual::default(),
    )
    .unwrap();
    assert_eq!(
        cursor.unwrap().cursor().pending(),
        Some("player_creation_embedded_interface")
    );
    assert_eq!(base.word(0x4f8), Some(0));
    assert!(session.managers().unwrap().completion.is_none());
}

#[test]
fn created_byte_follows_the_returned_virtual_once() {
    let (mut session, binding, request) = fixture();
    let mut base =
        Owner::publication_fixture(PlayerId::new(binding.attempt().get()).unwrap(), Some(0));
    let mut returned = final_tail::Pending::begin(Some(1), request.pose()).unwrap();
    returned.advance(&mut ConstructorTarget).unwrap();
    let mut cursor = None;
    let mut virtual_13c = Virtual::default();
    let mut advance = |cursor: &mut _, session: &mut Session, virtual_13c: &mut Virtual| {
        advance_fresh_prefix(
            cursor,
            &returned,
            &mut base,
            session,
            &binding,
            &request,
            virtual_13c,
        )
        .unwrap();
    };
    advance(&mut cursor, &mut session, &mut virtual_13c);
    assert_eq!(session.managers().unwrap().user.created_byte_raw, 0);
    virtual_13c.returns = true;
    for _ in 0..2 {
        advance(&mut cursor, &mut session, &mut virtual_13c);
        let state = cursor.as_ref().unwrap().cursor();
        assert!(state.returned());
        assert_eq!(state.dependency(), "phase21_completion_poll");
        assert_eq!(session.managers().unwrap().user.created_byte_raw, 1);
    }
    assert_eq!(virtual_13c.calls, 2);
}
