//! Reached effects of loader case 21.
use super::Owned;
use ge_core::mission::session::player_load::phase21::Stage;
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PhaseTwentyOne {
    pub stage: &'static str,
    pub user_player_bound: bool,
    pub user_item_linked: bool,
    pub pending_dependency: &'static str,
}

fn name(stage: Stage) -> &'static str {
    match stage {
        Stage::Gate => "gate",
        Stage::Poll => "poll",
        Stage::BindingGate => "binding_gate",
        Stage::User(_) => "user",
        Stage::AfterUsers => "after_users",
        Stage::Tail => "tail",
        Stage::Complete => "complete",
        Stage::OwnerFlag => "owner_flag",
        Stage::Returned => "returned",
        Stage::Failed => "failed",
    }
}

/// Absent until the creation operation returns.
pub(super) fn build(player: &Owned) -> Option<PhaseTwentyOne> {
    let retained = player.phase21.as_ref()?;
    Some(PhaseTwentyOne {
        stage: name(retained.cursor.stage()),
        user_player_bound: retained
            .cursor
            .users()
            .first()
            .is_some_and(|user| user.player_bound),
        user_item_linked: retained.user_item.is_some(),
        pending_dependency: retained.pending?,
    })
}
