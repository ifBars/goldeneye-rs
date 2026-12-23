//! The creation tail after the constructor returns: member slot, completion
//! object, user link and user player stores, then the post-publication virtual.
//! It waits inside that virtual or at an unbound provider and never claims the
//! created byte or phase 21.
use super::{closed, count};
use anyhow::{Result, ensure};
use serde_json::Value;

pub(super) const STAGE: &str = "player_creation_publication_pending";
/// The only reset stop the supported Tutorial reaches.
const RESET_STOP: &str = "player_reset_script_selection_801536c0";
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

pub(super) fn dependency(c: &Value) -> Option<&'static str> {
    [
        "completion_interface_unknown",
        "player_creation_interface_notification",
        "player_creation_embedded_interface",
        "player_creation_completion_backlink",
        RESET_STOP,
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
                && c["publication_reset"].is_null(),
            "publication effects precede the constructor return"
        );
        return Ok(());
    }
    ensure!(
        c["stage"] == STAGE && dependency(c).is_some(),
        "publication stage or dependency differs"
    );
    ensure!(
        slot.is_null() || count(c, FIELDS[0])? < 8,
        "publication member slot outside the source table"
    );
    let published = c["pending_dependency"] == RESET_STOP;
    ensure!(
        (kind.is_null() || *kind == 4)
            && registered == Some(published)
            && linked == Some(published)
            && stored == Some(published)
            && (!published || *kind == 4),
        "publication effects differ from its stopping point"
    );
    if published {
        validate_reset(&c["publication_reset"])
    } else {
        ensure!(
            c["publication_reset"].is_null(),
            "reset effects precede the post-publication virtual"
        );
        Ok(())
    }
}

/// Inventory rebuild, both animator flushes and the three action replays.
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
        reset["stage"] == "select_script"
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
/// object, both user stores and the reset through its mode virtual.
pub(super) fn validate_native(c: &Value) -> Result<()> {
    ensure!(
        c["stage"] == STAGE
            && c["pending_dependency"] == RESET_STOP
            && c["publication_member_slot"] == 0
            && c["publication_user_player_stored"] == true,
        "Tutorial creation does not stop at the reset script selection"
    );
    Ok(())
}

#[cfg(test)]
pub(super) mod tests;
