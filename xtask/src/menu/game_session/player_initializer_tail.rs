//! The initializer suffix after the actual preload return. Reached source
//! stores stay separate from manager, publication and player readiness.
use super::{closed, count};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};

/// Source order of the suffix cursor; later stages imply earlier effects.
pub(super) const STAGES: [&str; 12] = [
    "validity_clear",
    "predicate",
    "game_binding",
    "state_cache",
    "base_1bc",
    "physics",
    "vectors",
    "markers",
    "manager_requests",
    "selections",
    "final_item",
    "returned",
];

fn rank(v: &Value) -> Option<usize> {
    STAGES.iter().position(|s| v["stage"] == *s)
}

pub(super) fn dependency(v: &Value) -> Option<&'static str> {
    match v["stage"].as_str()? {
        "returned" => Some("player_constructor_tail"),
        "failed" => Some("player_initializer_tail_failed"),
        // Only a release that finds a registered node pauses at this stage.
        "manager_requests" => Some("geo_files_release_registered_file"),
        "predicate" => Some("initializer_predicate_field_unknown"),
        _ => Some("player_initializer_tail"),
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
            "predicate_reads",
            "predicate_low_byte",
            "d08_written",
            "game_binding",
            "state_cache_known_bytes",
            "physics_present",
            "physics_flags",
            "vectors_written",
            "markers_written",
            "manager_requests_returned",
            "geo_files",
            "selections",
            "item_final",
            "initializer_return",
            "failure",
            "state_sha256",
        ],
    )?;
    ensure!(
        c["preload"]["stage"] == "returned" && c["preload"]["helper_returned"] == true,
        "initializer suffix precedes the actual preload return"
    );
    let failed = v["stage"] == "failed";
    let at = rank(v);
    ensure!(
        (failed || at.is_some())
            && v["failure"] == failed
            && dependency(v).is_some_and(|d| v["pending_dependency"] == d)
            && if c["final_tail"].is_null() {
                c["pending_dependency"] == v["pending_dependency"]
                    && c["stage"] == "player_initializer_tail_pending"
            } else {
                v["stage"] == "returned" && c["stage"] == super::player_selector::tail_root(c)
            }
            && v["state_sha256"]
                .as_str()
                .is_some_and(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit())),
        "initializer suffix stage or dependency differs"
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
    // Lazy predicate: 5e4 first; nonzero reads 1024 then maybe bd9, else 710
    // then d24 only for the two mode words that return it.
    let reads: Vec<&str> = v["predicate_reads"]
        .as_array()
        .context("predicate reads absent")?
        .iter()
        .map(|r| r.as_str().unwrap_or(""))
        .collect();
    let lazy = matches!(
        reads.as_slice(),
        [] | ["byte_5e4"]
            | ["byte_5e4", "word_1024"]
            | ["byte_5e4", "word_1024", "byte_bd9"]
            | ["byte_5e4", "word_710"]
            | ["byte_5e4", "word_710", "byte_d24"]
    );
    ensure!(
        lazy && (reads.is_empty() == !past("validity_clear"))
            && (v["predicate_low_byte"].is_null() == !past("predicate"))
            && v["d08_written"]
                == (past("predicate") && v["predicate_low_byte"].as_u64().is_some_and(|b| b != 0)),
        "initializer predicate is not lazy, ordered or reflected in d08"
    );
    let binding = &v["game_binding"];
    ensure!(
        binding.is_null() == !past("game_binding")
            && (binding.is_null()
                || (count(binding, "owner")? > 0
                    && binding["epoch"].as_u64().is_some_and(|e| e > 0)
                    && binding["slot"] == 0
                    && ["source_boot_state_15", "host_reconstructed"]
                        .iter()
                        .any(|p| binding["provenance"] == *p))),
        "initializer +94 binding is untyped or out of order"
    );
    ensure!(
        v["state_cache_known_bytes"]
            == if past("state_cache") {
                json!(0xdb00)
            } else {
                json!(0)
            }
            && v["physics_present"].is_null() == !past("physics")
            && (v["physics_present"] != true
                || v["physics_flags"].as_u64().is_some_and(|f| f & 0x8000 != 0))
            && v["vectors_written"] == if past("vectors") { 3 } else { 0 }
            && v["markers_written"] == if past("markers") { 4 } else { 0 }
            && match count(v, "manager_requests_returned")? {
                14 => past("manager_requests"),
                n if v["stage"] == "manager_requests" => n < 14,
                n => n == 0 && !past("manager_requests"),
            },
        "initializer stores or manager request count precede their source order"
    );
    validate_geo_files(v, &past)?;
    let selections = v["selections"].as_array().context("selections absent")?;
    ensure!(selections.len() == 5, "initializer has five selections");
    for s in selections {
        closed(
            s,
            &[
                "count",
                "drawn",
                "index",
                "start",
                "key_known",
                "stored",
                "associated",
            ],
        )?;
        ensure!(
            (past("manager_requests") || s["count"].is_null())
                && (s["drawn"] == false || s["count"].as_u64().is_some_and(|n| n > 0))
                && (!s["index"].is_null() || s["start"].is_null())
                && (s["stored"] == false || s["key_known"] == true)
                && (s["associated"] == false || s["stored"] == true),
            "initializer selection skipped a source step"
        );
    }
    ensure!(
        v["item_final"].is_null() == !past("final_item")
            && (v["item_final"].is_null() || v["item_final"] == json!([2, 0]))
            && v["initializer_return"]
                == if v["stage"] == "returned" {
                    json!(1)
                } else {
                    Value::Null
                },
        "initializer final item bytes or return precede source order"
    );
    Ok(())
}

/// The static manager is level-bound at the first release. A registered player
/// file can only leave the suffix paused at that release.
fn validate_geo_files(v: &Value, past: &dyn Fn(&str) -> bool) -> Result<()> {
    let g = &v["geo_files"];
    let at_first = v["stage"] == "manager_requests" && v["manager_requests_returned"] == 0;
    ensure!(
        if past("markers") && !at_first {
            !g.is_null()
        } else {
            at_first || g.is_null()
        },
        "geo-file manager binding precedes or skips the first release"
    );
    if g.is_null() {
        return Ok(());
    }
    closed(
        g,
        &[
            "level_bound",
            "level_binds",
            "registered_files",
            "player_file_registered",
            "not_loaded_releases",
            "associations",
            "absent_associations",
        ],
    )?;
    let files = g["registered_files"]
        .as_array()
        .context("registered files absent")?;
    let registered = files.iter().any(|f| *f == 0x0102_0019_u64);
    let returned = count(v, "manager_requests_returned")?;
    let associated = v["selections"].as_array().map_or(0, |s| {
        s.iter().filter(|s| s["associated"] == true).count() as u64
    });
    ensure!(
        g["level_bound"] == true
            && count(g, "level_binds")? > 0
            && files
                .iter()
                .all(|f| f.as_u64().is_some_and(|f| f >> 24 == 1))
            && g["player_file_registered"] == registered
            && (!registered || (returned == 0 && v["stage"] == "manager_requests"))
            && count(g, "not_loaded_releases")? >= returned
            && count(g, "associations")? + count(g, "absent_associations")? >= associated,
        "geo-file manager view differs from the reached releases"
    );
    Ok(())
}

/// Measured Tutorial checkpoint: the initializer returns after fourteen
/// not-loaded releases and five associated selections.
pub(super) fn validate_native(v: &Value) -> Result<()> {
    let g = &v["geo_files"];
    ensure!(
        v["stage"] == "returned"
            && v["pending_dependency"] == "player_constructor_tail"
            && v["predicate_reads"] == json!(["byte_5e4", "word_710"])
            && v["predicate_low_byte"] == 1
            && v["d08_written"] == true
            && v["game_binding"]["slot"] == 0
            && v["game_binding"]["provenance"] == "host_reconstructed"
            && v["state_cache_known_bytes"] == 0xdb00
            && v["physics_present"] == true
            && v["physics_flags"] == 0xc000
            && v["vectors_written"] == 3
            && v["markers_written"] == 4
            && v["manager_requests_returned"] == 14
            && g["level_bound"] == true
            && g["player_file_registered"] == false
            && g["not_loaded_releases"] == 14
            && g["associations"] == 5
            && g["absent_associations"] == 0
            && v["item_final"] == json!([2, 0])
            && v["initializer_return"] == 1
            && v["failure"] == false,
        "Tutorial initializer suffix does not return after its manager operations"
    );
    for s in v["selections"].as_array().context("selections absent")? {
        let n = count(s, "count")?;
        ensure!(
            n > 0
                && s["drawn"] == true
                && count(s, "index")? < n
                && !s["start"].is_null()
                && s["key_known"] == true
                && s["stored"] == true
                && s["associated"] == true,
            "Tutorial initializer selection skipped its draw, store or association"
        );
    }
    Ok(())
}

#[cfg(test)]
pub(super) mod tests;
