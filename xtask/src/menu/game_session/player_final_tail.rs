//! The constructor suffix after the initializer returns. Item pose and zone
//! stores stay separate from the user string, constructor return and
//! creation publication.
use super::{closed, count};
use anyhow::{Result, ensure};
use serde_json::Value;

/// Source order of the suffix cursor; later stages imply earlier effects.
pub(super) const STAGES: [&str; 7] = [
    "position",
    "position_dirty",
    "rotation",
    "rotation_dirty",
    "zone",
    "user_string",
    "returned",
];

pub(super) fn dependency(v: &Value) -> Option<&'static str> {
    match v["stage"].as_str()? {
        "returned" => Some("player_creation_publication"),
        "failed" => Some("player_constructor_tail_failed"),
        "user_string" => Some("player_local_user_name_string"),
        s if STAGES.contains(&s) => Some("player_constructor_tail"),
        _ => None,
    }
}

pub(super) fn validate(v: &Value, c: &Value) -> Result<()> {
    if v.is_null() {
        return Ok(());
    }
    closed(
        v,
        &[
            "stage",
            "pending_dependency",
            "position_stored",
            "rotation_stored",
            "dirty_clears",
            "zone_word",
            "item_zone",
            "constructor_returned",
            "state_sha256",
        ],
    )?;
    ensure!(
        c["initializer_tail"]["stage"] == "returned"
            && c["initializer_tail"]["initializer_return"] == 1,
        "constructor final tail precedes the actual initializer return"
    );
    let failed = v["stage"] == "failed";
    let at = STAGES.iter().position(|s| v["stage"] == *s);
    // A returned tail hands the component stage to creation publication.
    let handed_over = super::player_publication::active(c);
    ensure!(
        (failed || at.is_some())
            && dependency(v).is_some_and(|d| v["pending_dependency"] == d)
            && (handed_over
                || c["pending_dependency"] == v["pending_dependency"]
                    && c["stage"] == "player_final_tail_pending")
            && v["state_sha256"]
                .as_str()
                .is_some_and(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit())),
        "constructor final tail stage or dependency differs"
    );
    if failed {
        return Ok(());
    }
    let at = at.expect("ranked stage");
    let past = |stage: &str| {
        STAGES
            .iter()
            .position(|s| *s == stage)
            .is_some_and(|i| at > i)
    };
    let clears = u64::from(past("position_dirty")) + u64::from(past("rotation_dirty"));
    let zone = &v["zone_word"];
    ensure!(
        v["position_stored"] == past("position")
            && v["rotation_stored"] == past("rotation")
            && count(v, "dirty_clears")? == clears
            && zone.is_null() == !past("zone")
            && v["item_zone"].is_null() == !past("zone")
            && (zone.is_null()
                || zone
                    .as_u64()
                    .zip(v["item_zone"].as_u64())
                    .is_some_and(|(w, z)| w <= u64::from(u32::MAX) && w >> 16 == z))
            && v["constructor_returned"] == (v["stage"] == "returned"),
        "constructor final tail stores precede their source order"
    );
    Ok(())
}

/// Measured Tutorial checkpoint: StartPoint pose and zone stored, the local
/// user's name applied and the constructor returned.
pub(super) fn validate_native(v: &Value) -> Result<()> {
    ensure!(
        v["stage"] == "returned"
            && v["pending_dependency"] == "player_creation_publication"
            && v["position_stored"] == true
            && v["rotation_stored"] == true
            && v["dirty_clears"] == 2
            && v["item_zone"].as_u64().is_some_and(|z| z != 0xffff)
            && v["constructor_returned"] == true,
        "Tutorial constructor final tail did not return"
    );
    Ok(())
}

#[cfg(test)]
pub(super) mod tests;
