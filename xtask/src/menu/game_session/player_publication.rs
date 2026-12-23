//! The creation tail after the constructor returns: member slot, completion
//! object, user link and user player stores, then the post-publication virtual.
//! Once that virtual returns, the caller stores the created byte and loader
//! phase 21 binds the user's player and item, refreshes the user snapshot, runs
//! the StartPoint attach and its script, creates the camera item, runs the view
//! tail and the first camera update, and queues the late loader phases.
use super::{closed, count};
use anyhow::{Result, ensure};
use serde_json::{Value, json};

pub(super) const STAGE: &str = "player_creation_publication_pending";
pub(super) const CREATED_STAGE: &str = "player_phase21_pending";
/// What the supported Tutorial waits on once phase 21 has returned.
const PHASE21_STOP: &str = "loader_phase22_in_mission_update_800082a0";
/// Level loadout code and every dirty bit, including the primary mode change.
const TUTORIAL_CODE: u64 = 0x4540_0015;
const DIRTY_MASK: u64 = 0x21e1;

pub(super) const FIELDS: [&str; 6] = [
    "publication_member_slot",
    "publication_completion_kind",
    "publication_completion_registered",
    "publication_user_linked",
    "publication_user_player_stored",
    "publication_link_notice_delivered",
];

/// The cursor runs in the same operation as the returned constructor tail.
pub(super) fn active(c: &Value) -> bool {
    c["final_tail"]["stage"] == "returned"
}

/// Phase 21 is polled only after the creation operation returns.
pub(super) fn created(c: &Value) -> bool {
    !c["phase21"].is_null()
}

pub(super) fn stage(c: &Value) -> &'static str {
    if created(c) { CREATED_STAGE } else { STAGE }
}

pub(super) fn dependency(c: &Value) -> Option<&'static str> {
    [
        "completion_interface_unknown",
        "player_creation_interface_notification",
        "player_creation_embedded_interface",
        "player_creation_completion_backlink",
        PHASE21_STOP,
    ]
    .into_iter()
    .find(|d| c["pending_dependency"] == *d)
}

pub(super) fn validate(c: &Value) -> Result<()> {
    let slot = &c["publication_member_slot"];
    let kind = &c["publication_completion_kind"];
    let [registered, linked, stored, delivered] =
        [FIELDS[2], FIELDS[3], FIELDS[4], FIELDS[5]].map(|f| c[f].as_bool());
    ensure!(
        delivered == Some(false),
        "publication claims a replication notice without a transport"
    );
    if !active(c) {
        ensure!(
            slot.is_null()
                && kind.is_null()
                && registered == Some(false)
                && linked == Some(false)
                && stored == Some(false)
                && c["publication_reset"].is_null()
                && c["phase21"].is_null(),
            "publication effects precede the constructor return"
        );
        return Ok(());
    }
    ensure!(
        c["stage"] == stage(c) && dependency(c).is_some(),
        "publication stage or dependency differs"
    );
    ensure!(
        slot.is_null() || count(c, FIELDS[0])? < 8,
        "publication member slot outside the source table"
    );
    let published = c["pending_dependency"] == PHASE21_STOP;
    ensure!(
        published == created(c)
            && (kind.is_null() || *kind == 4)
            && registered == Some(published)
            && linked == Some(published)
            && stored == Some(published)
            && (!published || *kind == 4),
        "publication effects differ from its stopping point"
    );
    if published {
        ensure!(
            c["phase21"] == phase21(),
            "phase21 effects differ from its returned view tail"
        );
        validate_reset(&c["publication_reset"])
    } else {
        ensure!(
            c["publication_reset"].is_null(),
            "reset effects precede the post-publication virtual"
        );
        Ok(())
    }
}

/// The Tutorial's one user: six refresh calls with no change, the StartPoint
/// script's single ENABLE delivery, a camera item in mode 0, the view tail and
/// one camera update. The eye is at the item's height while the first-person
/// skeleton still holds its constructor pose.
pub(super) fn phase21() -> Value {
    json!({"stage":"returned","user_player_bound":true,"user_item_linked":true,
        "snapshot_refreshes":6,"snapshot_changes":0,"controller_classic":0,
        "snapshot_tail_cleared":true,"input_channel_linked":true,
        "startpoint_linked":true,"startpoint_attached":true,"script_deliveries":1,
        "camera_item_created":true,"camera_registered":true,"camera_physics_bound":true,
        "camera_mode_zero":true,"user_camera_linked":true,
        "view_tail":{"game_view_initialized":true,"game_rect":[0,0,1,1],
            "game_view_size_bits":[640f32.to_bits(),448f32.to_bits()],
            "render_view_rect":[0,0,640,448],"render_view_camera_linked":true,
            "game_view_scalar_bits":[0.001f32.to_bits(),1500f32.to_bits()],
            "view_point_radius_bits":23f32.to_bits(),"view_point_at_camera_item":true,
            "position_zone":529,"position_has_previous":false,
            "world_view_registered":true,"registration_finished":true,"host_adaptations":4},
        "camera_update":{"updates":1,"eye_producer_ran":true,"camera_bone":47,
            "fov_degrees_bits":49f32.to_bits(),"eye_height_above_item_bits":0},
        "pending_dependency":PHASE21_STOP})
}

/// Inventory rebuild, both animator flushes, the three action replays and the
/// script reselection.
fn validate_reset(reset: &Value) -> Result<()> {
    closed(
        reset,
        &[
            "stage",
            "level_code",
            "inventory_records",
            "current_slot",
            "metadata_slot",
            "first_person_scripts",
            "first_person_controls",
            "third_person_scripts",
            "third_person_controls",
            "completion_dirty_mask",
            "replayed_actions",
        ],
    )?;
    ensure!(
        reset["stage"] == "returned"
            && reset["replayed_actions"]
                == serde_json::json!([0x0900_0765, 0x0900_071f, 0x0900_0765])
            && reset["level_code"] == TUTORIAL_CODE
            && count(reset, "inventory_records")? == 2
            && reset["current_slot"] == 0
            && reset["metadata_slot"]
                .as_u64()
                .is_some_and(|slot| slot < 128)
            && reset["completion_dirty_mask"] == DIRTY_MASK,
        "publication reset inventory or interface effects differ"
    );
    for component in ["first_person", "third_person"] {
        ensure!(
            count(reset, &format!("{component}_scripts"))? > 0
                && count(reset, &format!("{component}_controls"))? > 0,
            "publication reset left a component unflushed"
        );
    }
    Ok(())
}

/// Measured Tutorial checkpoint: first member slot, linked type-4 completion
/// object, both user stores, the returned reset and phase 21 through the first
/// camera update.
pub(super) fn validate_native(c: &Value) -> Result<()> {
    ensure!(
        c["stage"] == CREATED_STAGE
            && c["pending_dependency"] == PHASE21_STOP
            && c["publication_member_slot"] == 0
            && c["publication_user_player_stored"] == true,
        "Tutorial creation does not wait for the first in-mission update"
    );
    Ok(())
}

#[cfg(test)]
pub(super) mod tests;
