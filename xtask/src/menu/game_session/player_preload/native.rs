//! Exact observed Tutorial preload checkpoint, separate from generic schemas.
//!
//! Native New Game visits all 38 registry rows. Two resident temporaries on the
//! last enabled row sample real clip frames and commit to their own skeletons
//! before the actual final flag clear and helper return.
use super::super::count;
use super::{evaluation, post_bind, validate as validate_generic};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};

const RESIDENT_CLIP: u64 = 0x8300_0019;
const SINGLE_CLIP: u64 = 0x8300_0017;

pub(in crate::menu::game_session) fn validate(
    p: &Value,
    c: &Value,
    expected_player: u64,
) -> Result<()> {
    validate_generic(p, c)?;
    ensure!(
        p["stage"] == "returned"
            && p["pending_dependency"] == "player_initializer_post_preload"
            && p["entry_flag"] == 1
            && p["cache_enabled"] == 0
            && p["raw_flags_written"] == 32
            && p["entry_keys_written"] == 34
            && p["registry_count"] == 38
            && p["source_row"] == 38
            && p["rows_visited"] == 38
            && p["enabled_rows"] == 28
            && p["current_weapon"].is_null()
            && p["call_in_row"] == 0
            && p["completed_calls"]
                .as_array()
                .is_some_and(|a| a.len() == 168)
            && p["current_call"].is_null()
            && p["temporary"].is_null()
            && p["flag_cleared"] == true
            && p["helper_returned"] == true
            && p["allocations"][0]["known_payload_bytes"] == 368
            && p["allocations"][1]["known_payload_bytes"] == 7072
            // The initializer suffix's state-cache reset is the only later writer.
            && p["allocations"][2]["known_payload_bytes"]
                == c["initializer_tail"]["state_cache_known_bytes"]
                    .as_u64()
                    .unwrap_or(0),
        "Tutorial preload exhaustion, flag clear or helper return differs"
    );
    let progress = &p["completion"];
    ensure!(
        progress["completed_temporary_count"] == 34
            && progress["discarded_temporary_count"] == 18
            && progress["found_output_count"] == 204
            && progress["missing_output_count"] == 0
            && progress["destroyed_temporary_count"] == 34
            && progress["entry_commit_count"] == 34
            && progress["history"]
                .as_array()
                .is_some_and(|a| a.len() == 16)
            && progress["pending_snapshot"].is_null()
            && progress["destruction"].is_null()
            && p["outputs"].is_null()
            && p["post_bind"].is_null()
            && p["script_publication"].is_null(),
        "Tutorial completed temporary/output/destructor/commit accounting differs"
    );
    let first = &progress["first_completed_snapshot"];
    ensure!(
        first["ordinal"] == 0
            && count(first, "temporary_identity")? >= 3
            && count(first, "receiver")?.checked_add(1)
                == Some(count(first, "temporary_identity")?)
            && first["outputs"]["found"] == 6
            && first["outputs"]["missing"] == 0
            && first["outputs"]["stores"] == 30,
        "Tutorial original temporary proof is missing"
    );
    validate_first(first, &p["completed_calls"][0], c, expected_player)?;
    validate_last_row(p)?;
    validate_resident(p, c, expected_player)
}

/// The last enabled row returns two temporaries, then four unavailable variants.
fn validate_last_row(p: &Value) -> Result<()> {
    let calls = p["completed_calls"].as_array().context("calls missing")?;
    for (offset, call) in calls[162..].iter().enumerate() {
        let ordinal = 162 + offset;
        ensure!(
            call["stage"] == "returned"
                && call["ordinal"] == ordinal
                && call["source_ordinal"] == 36
                && call["weapon"] == 0x0200_0551
                && call["alternate"] == (ordinal % 2 == 1)
                && call["variant"] == (offset / 2),
            "Tutorial last enabled row call order differs"
        );
        let (reason, reference) = match ordinal {
            162 => ("temporary_completed", json!(0x8400_00b7u32)),
            163 => ("temporary_completed", json!(0x8400_0016u32)),
            _ => ("variant_unavailable", Value::Null),
        };
        ensure!(
            call["return_reason"] == reason && call["reference"] == reference,
            "Tutorial last enabled row outcome differs"
        );
    }
    Ok(())
}

/// Calls 162 and 163 own real resident samples and their own skeletal commits.
fn validate_resident(p: &Value, c: &Value, expected_player: u64) -> Result<()> {
    let progress = &p["completion"];
    let first = &progress["first_completed_snapshot"];
    let history = progress["history"].as_array().context("history missing")?;
    let base = count(first, "temporary_identity")?;
    let mut previous_scope = 0;
    for entry in history {
        let s = &entry["snapshot"];
        for e in [&s["temporary"]["evaluation"], &s["post_bind"]["evaluation"]] {
            let scope = count(e, "ordinal")?;
            ensure!(
                s["player"] == expected_player
                    && s["receiver"] == first["receiver"]
                    && e["stage"] == "returned"
                    && e["released"] == true
                    && e["lease_live"] == false
                    && scope > previous_scope
                    && e["allocation_ordinal"] == e["ordinal"],
                "completed temporary reused or retained an evaluation scope"
            );
            previous_scope = scope;
        }
        ensure!(
            entry["destruction"]["stage"] == "destroyed"
                && entry["destruction"]["temporary_identity"] == s["temporary_identity"],
            "retained temporary lacks its source destructor"
        );
    }
    let resident = [
        (162, 32, 183, 4, 33, RESIDENT_CLIP, [0, 1]),
        (163, 33, 22, 1, 117, SINGLE_CLIP, [0, 0]),
    ];
    for (ordinal, entry_index, descriptor, clips, duration, clip, selected) in resident {
        let entry = history
            .iter()
            .find(|h| h["snapshot"]["ordinal"] == ordinal)
            .context("resident temporary snapshot missing")?;
        let s = &entry["snapshot"];
        let t = &s["temporary"];
        let identity = base + entry_index;
        ensure!(
            s["entry"] == entry_index
                && s["temporary_identity"] == identity
                && t["stage"] == "bind_returned"
                && t["bind_return"] == 1
                && t["bones"] == 48
                && t["auxiliary_words"] == 0
                && t["skin_file"] == 0x010a_0050
                && t["skin_reference"] == 0x0d00_016f
                && t["script"]["stage"] == "ReturnedInitialized"
                && t["script"]["descriptor_index"] == descriptor
                && t["script"]["body_bound"] == true
                && t["script"]["clips"]
                    .as_array()
                    .is_some_and(|a| a.len() == clips)
                && t["forward"]
                    == json!({"stage":"Returned","phase_cleared":true,"body_bound":true,
                    "duration_raw":duration,"fps_bits":0x41f0_0000,"result_bits":0}),
            "Tutorial resident temporary owner or initializer differs"
        );
        ensure!(
            s["post_bind"]["parameter"]["bits"] == 0x3f00_0000
                && s["post_bind"]["capture"]["current_bits"].is_null()
                && s["post_bind"]["phase"]["assignment"] == "deferred"
                && s["outputs"]["found"] == 6
                && s["outputs"]["missing"] == 0
                && entry["destruction"]["skeleton"]["bones"] == 48,
            "Tutorial resident caller suffix or outputs differ"
        );
        let scopes = [&t["evaluation"], &s["post_bind"]["evaluation"]];
        for (index, e) in scopes.into_iter().enumerate() {
            let sample = &e["samples"][0];
            ensure!(
                e["successful_samples"] == 1
                    && e["node_visits"] == 1
                    && e["committed"] == true
                    && e["commit_register"] == 0x4000
                    && e["commit_temporary_identity"] == identity
                    && e["commit_bones"] == 48
                    && e["blended_layers"] == 0
                    && e["samples"].as_array().is_some_and(|a| a.len() == 1)
                    && sample["stage"] == "returned"
                    && sample["result"] == 1
                    && sample["scope"] == e["ordinal"]
                    && sample["selected_index"] == selected[index]
                    && sample["fraction_bits"] == 0
                    && sample["frame"] == 0
                    && sample["animation"] == json!([0x0102_0016, clip])
                    && sample["cache_hit"] == (index == 1)
                    && sample["rotations"] == 48
                    && sample["unverified_rotations"] == 47
                    && sample["root_y_scale_bits"] == 0x3f80_0000,
                "Tutorial resident sample is not the measured real frame or own commit"
            );
        }
    }
    ensure!(
        c["attachment"]["item_components"] == 2
            && c["attachment"]["registry_identities"] == base + 33,
        "preload temporaries were attached or skipped registry identities"
    );
    Ok(())
}

fn validate_first(p: &Value, call: &Value, c: &Value, expected_player: u64) -> Result<()> {
    ensure!(
        call["stage"] == "returned"
            && call["ordinal"] == 0
            && call["source_ordinal"] == 2
            && call["weapon"] == 0x0200_016e
            && call["generic"] == 0x0900_0765
            && call["alternate"] == false
            && call["variant"] == 0
            && call["mapping"]["output"] == 0x0900_09a1
            && call["mapping"]["mapped"] == true
            && call["mapping"]["steps"] == 1
            && call["mapping"]["map_rows_read"] == 1
            && call["raw_flags_read"] == 1
            && call["raw_keys_read"] == 0
            && call["raw_index"] == 0
            && call["raw_indices_written"] == true
            && call["entry_keys_read"] == 2
            && call["entry_index"] == 0
            && call["occupied_written"] == true
            && call["weapon_written"] == true
            && call["mapping_written"] == true
            && call["selected_key_empty"] == true
            && call["invalidated"] == true
            && call["extraction_returned"] == true
            && call["reference_outcome"] == "class_four"
            && call["reference"] == 0x8400_00efu32
            && call["return_word"] == 1
            && call["return_reason"] == "temporary_completed",
        "Tutorial actual first mapping/extractor/cache-call prefix differs"
    );
    let e = &call["extraction"];
    ensure!(
        e["requested_index"] == 86
            && e["baseline_index"] == 0
            && e["transition_ordinal"] == 8
            && e["command_ordinal"] == 0
            && e["set_index"] == 220
            && e["group_ordinal"] == 0
            && e["child_ordinal"] == 0
            && e["transitions_read"] == 9
            && e["commands_read"] == 1
            && e["groups_read"] == 1
            && e["children_read"] == 1,
        "Tutorial class-four extraction does not match actual reached source order"
    );
    let t = &p["temporary"];
    ensure!(
        t["stage"] == "bind_returned"
            && t["pending_dependency"].is_null()
            && t["identity"] == p["temporary_identity"]
            && t["source_receiver"] == p["receiver"]
            && t["player"] == expected_player
            && t["component_file"] == 0x0102_0016
            && t["reference"] == call["reference"]
            && t["skin_file"] == 0x010a_0050
            && t["skin_reference"] == 0x0d00_016f
            && t["skeleton_bound"] == true
            && t["bones"] == 48
            && t["auxiliary_words"] == 0
            && t["skeleton_backlink_bound"] == true
            && t["attached"] == false
            && t["callbacks_bound"] == false
            && t["pose_callback_assigned"] == false
            && t["frame_stamp_known"] == false
            && t["semantic_flags"] == json!([0, 11])
            && t["component_flags"] == 0
            && t["active_slots"] == 1
            && t["factory_returned"] == true
            && t["head_inserted"] == true
            && t["forward"]
                == json!({"stage":"Returned","phase_cleared":true,
                "body_bound":false,"duration_raw":null,"fps_bits":null,"result_bits":null})
            && t["maintenance_skipped"] == true
            && t["reverse_skipped"] == true
            && t["bind_return"] == 1
            && t["refresh_returned"] == false
            && count(&c["attachment"], "registry_identities")? >= 3
            && c["attachment"]["item_components"] == 2,
        "Tutorial temporary owner or completed inner bind differs"
    );
    let s = &t["script"];
    ensure!(
        s["stage"] == "ReturnedWithoutBody"
            && s["slot"] == 0
            && s["factory_flags"] == 3
            && s["reference"] == call["reference"]
            && s["descriptor_index"] == 239
            && s["body_bound"] == false
            && s["initializer_returned"] == true
            && s["phase_zero"].is_null()
            && s["clips"] == json!([]),
        "Tutorial fresh NULL script skipped or invented initializer work"
    );
    ensure!(
        p["script_publication"]
            == json!({"file":0x0102_0016,"generation":0,
            "descriptor_index":239,"section_index":9,"section_key":0x0800_0009,
            "callback_mask":0x819c,"fresh_base":true,"request_count":0,
            "active_requests":0,"retained_sections":0,"history_unknown":false,
            "raw_job":0,"body_state":"known_null","native_history_verified":false}),
        "Tutorial current same-owner publication proof differs"
    );
    evaluation::validate_native(&t["evaluation"], t, c)?;
    post_bind::validate_native(&p["post_bind"], t, c)?;
    Ok(())
}
