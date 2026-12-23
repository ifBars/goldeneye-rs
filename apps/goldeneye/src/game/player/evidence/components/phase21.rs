//! Reached effects of loader case 21.
use super::Owned;
use ge_core::mission::session::player_load::phase21::Stage;
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PhaseTwentyOne {
    pub stage: &'static str,
    pub user_player_bound: bool,
    pub user_item_linked: bool,
    /// Snapshot refresh calls answered, and those that stored a change.
    pub snapshot_refreshes: u32,
    pub snapshot_changes: u32,
    pub controller_classic: Option<u8>,
    pub snapshot_tail_cleared: bool,
    pub input_channel_linked: bool,
    pub startpoint_linked: bool,
    pub startpoint_attached: bool,
    /// Messages the StartPoint's creation script delivered to its links.
    pub script_deliveries: u32,
    pub camera_item_created: bool,
    pub camera_registered: bool,
    pub camera_physics_bound: bool,
    pub camera_mode_zero: bool,
    pub user_camera_linked: bool,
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
        snapshot_refreshes: retained.refreshes,
        snapshot_changes: retained.refresh_changes,
        controller_classic: retained.controller_classic(),
        snapshot_tail_cleared: retained.tail_cleared,
        input_channel_linked: retained.input_channel_linked,
        startpoint_linked: retained.startpoint.is_some(),
        startpoint_attached: retained.startpoint_attached,
        script_deliveries: retained.script_deliveries,
        camera_item_created: retained.camera.is_some(),
        camera_registered: retained.camera.as_ref().is_some_and(|c| c.registered),
        camera_physics_bound: retained
            .camera
            .as_ref()
            .is_some_and(|c| c.physics.is_some()),
        camera_mode_zero: retained.camera.as_ref().is_some_and(|c| c.mode.is_some()),
        user_camera_linked: retained.user_camera,
        pending_dependency: retained.pending?,
    })
}
