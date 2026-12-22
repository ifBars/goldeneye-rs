//! The creation tail after the constructor returns: member slot, completion
//! object, user link and user player stores. It waits at a player virtual or
//! an unbound provider and never claims the created byte or phase 21.
use super::count;
use anyhow::{Result, ensure};
use serde_json::Value;

pub(super) const STAGE: &str = "player_creation_publication_pending";
const VIRTUAL: &str = "player_creation_post_publication_virtual";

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
        VIRTUAL,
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
                && stored == Some(false),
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
    let published = c["pending_dependency"] == VIRTUAL;
    ensure!(
        (kind.is_null() || *kind == 4)
            && registered == Some(published)
            && linked == Some(published)
            && stored == Some(published)
            && (!published || *kind == 4),
        "publication effects differ from its stopping point"
    );
    Ok(())
}

/// Measured Tutorial checkpoint: first member slot, linked type-4 completion
/// object and both user stores, waiting at the post-publication virtual.
pub(super) fn validate_native(c: &Value) -> Result<()> {
    ensure!(
        c["stage"] == STAGE
            && c["pending_dependency"] == VIRTUAL
            && c["publication_member_slot"] == 0
            && c["publication_user_player_stored"] == true,
        "Tutorial creation does not stop at the post-publication virtual"
    );
    Ok(())
}

#[cfg(test)]
pub(super) mod tests;
