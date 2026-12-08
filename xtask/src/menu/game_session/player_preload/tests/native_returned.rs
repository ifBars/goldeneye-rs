//! Authored returned-preload receipts; identifiers only, no original poses.
use super::*;

fn sampled(mut e: Value, t: &Value, scope: u64, selected: u64, clip: u32, hit: bool) -> Value {
    let identity = t["identity"].clone();
    for (k, v) in [
        ("stage", json!("returned")),
        ("pending_boundary", Value::Null),
        ("released", json!(true)),
        ("lease_live", json!(false)),
        ("aborted", json!(false)),
        ("ordinal", json!(scope)),
        ("allocation_ordinal", json!(scope)),
        ("cursor_after", json!(0)),
        ("live_after", json!(0)),
        ("node_visits", json!(1)),
        ("nonempty_layers", json!(1)),
        ("successful_samples", json!(1)),
        ("advanced_context", json!(true)),
        ("commit_register", json!(0x4000)),
        ("blended_layers", json!(0)),
        ("committed", json!(true)),
        ("commit_temporary_identity", json!(identity)),
        ("commit_bones", json!(48)),
    ] {
        e[k] = v;
    }
    e["slots"][0]["nodes"] = json!([{"node":1,"result":1}]);
    e["slots"][0]["successes"] = json!(1);
    e["slots"][0]["flags_after"] = json!(0x4000);
    e["guards"][0]["clip_reference"] = json!(clip);
    e["guards"][0]["animator_reference"] = t["reference"].clone();
    e["samples"] = json!([{"scope":scope,"node":1,"slot":0,"stage":"returned","pending_boundary":null,
        "result":1,"selected_index":selected,"fraction_bits":0,"key_reads":1,"record_cache_written":true,
        "generation":0,"animation":[0x0102_0016,clip],"frame":0,"format_flags":0,
        "bone_mask":[u32::MAX,u32::MAX,u32::MAX,u32::MAX],"cache_hit":hit,"decode_work":[48,1,3],
        "rotations":48,"unverified_rotations":47,"animation_translations":1,"fallback_translations":47,
        "root_y_scale_bits":1f32.to_bits(),"locals_digest":"0123456789abcdef","state_sha256":"a".repeat(64)}]);
    e
}

/// The measured shape after registry exhaustion, using authored identifiers.
pub(in crate::menu::game_session) fn fixture(c: &Value) -> Value {
    let mut p = super::native_sampling::fixture(c);
    let first = p["completion"]["first_completed_snapshot"].clone();
    let template = p["completion"]["history"][15].clone();
    let mut history: Vec<Value> = p["completion"]["history"].as_array().unwrap()[2..].to_vec();
    let mut calls = p["completed_calls"].as_array().unwrap().clone();
    let pending = p["current_call"].clone();
    let base = p["temporary"].clone();
    let resident = [
        (
            162usize,
            0x8400_00b7u32,
            0x8300_0019u32,
            183,
            4,
            33,
            0x0900_086d,
            false,
            [0, 1],
        ),
        (
            163,
            0x8400_0016,
            0x8300_0017,
            22,
            1,
            117,
            0x0900_0a89,
            true,
            [0, 0],
        ),
    ];
    for (ordinal, reference, clip, descriptor, clips, duration, mapped, alternate, selected) in
        resident
    {
        let entry = ordinal as u64 - 130;
        let identity = 3 + entry;
        let mut call = pending.clone();
        call["ordinal"] = json!(ordinal);
        call["stage"] = json!("returned");
        call["alternate"] = json!(alternate);
        call["generic"] = json!(if alternate { 0x0900_07a7 } else { 0x0900_0765 });
        call["entry_index"] = json!(entry);
        call["entry_keys_read"] = json!(entry + 2);
        call["raw_indices_written"] = json!(!alternate);
        call["raw_keys_read"] = json!(27 + u64::from(alternate));
        call["reference"] = json!(reference);
        call["mapping"]["output"] = json!(mapped);
        call["return_word"] = json!(1);
        call["return_reason"] = json!("temporary_completed");
        let mut t = base.clone();
        t["identity"] = json!(identity);
        t["reference"] = json!(reference);
        t["stage"] = json!("bind_returned");
        t["pending_dependency"] = Value::Null;
        t["bind_return"] = json!(1);
        t["script"]["reference"] = json!(reference);
        t["script"]["descriptor_index"] = json!(descriptor);
        t["script"]["phase_zero"]["clip_records"] = json!(clips);
        t["script"]["phase_zero"]["normal_requested"] = json!(clips);
        t["script"]["phase_zero"]["normal_bound"] = json!(clips);
        t["script"]["phase_zero"]["heap_allocated"] = json!(clips > 1);
        t["script"]["phase_zero"]["duration_raw"] = json!(duration);
        t["script"]["phase_zero"]["frame_range"] = json!(duration);
        t["script"]["clips"] = json!(
            (0..clips)
                .map(|_| json!({"file":0x0102_0016,"reference":clip,
            "cache_generation":0,"start_raw":0,"end_raw":duration,"blend_bits":0}))
                .collect::<Vec<_>>()
        );
        t["forward"]["duration_raw"] = json!(duration);
        let scope = 69 + 2 * (entry - 32);
        t["evaluation"] = sampled(t["evaluation"].clone(), &t, scope, selected[0], clip, false);
        let mut post = template["snapshot"]["post_bind"].clone();
        post["temporary_identity"] = json!(identity);
        post["first_scope"]["ordinal"] = json!(scope);
        post["first_scope"]["allocation_ordinal"] = json!(scope);
        post["process"]["reads"] = json!(entry + 1);
        post["capture"]["read_sequence"] = json!(entry + 1);
        post["evaluation"] = sampled(
            t["evaluation"].clone(),
            &t,
            scope + 1,
            selected[1],
            clip,
            true,
        );
        let mut row = template.clone();
        let s = &mut row["snapshot"];
        for (k, v) in [
            ("ordinal", json!(ordinal)),
            ("source_ordinal", json!(36)),
            ("weapon", call["weapon"].clone()),
            ("generic", call["generic"].clone()),
            ("alternate", json!(alternate)),
            ("variant", json!(0)),
            ("entry", json!(entry)),
            ("mapped", json!(mapped)),
            ("reference", json!(reference)),
            ("temporary_identity", json!(identity)),
            ("temporary", t),
            ("post_bind", post),
            ("script_publication", Value::Null),
        ] {
            s[k] = v;
        }
        row["destruction"]["temporary_identity"] = json!(identity);
        row["destruction"]["ordinal"] = json!(ordinal);
        history.push(row);
        calls.push(call);
    }
    for ordinal in 164..168usize {
        let mut call = pending.clone();
        for (k, v) in [
            ("ordinal", json!(ordinal)),
            ("stage", json!("returned")),
            ("alternate", json!(ordinal % 2 == 1)),
            ("variant", json!((ordinal - 162) / 2)),
            ("raw_flags_read", json!(0)),
            ("raw_keys_read", json!(0)),
            ("raw_index", Value::Null),
            ("raw_indices_written", json!(false)),
            ("entry_keys_read", json!(0)),
            ("entry_index", Value::Null),
            ("occupied_written", json!(false)),
            ("weapon_written", json!(false)),
            ("mapping_written", json!(false)),
            ("selected_key_empty", Value::Null),
            ("invalidated", json!(false)),
            ("extraction_returned", json!(false)),
            ("reference_outcome", Value::Null),
            ("reference", Value::Null),
            ("extraction", Value::Null),
            ("return_word", json!(0)),
            ("return_reason", json!("variant_unavailable")),
        ] {
            call[k] = v;
        }
        call["generic"] = json!(if ordinal % 2 == 1 {
            0x0900_07a7
        } else {
            0x0900_0765
        });
        call["mapping"] = json!({"output":call["generic"],"mapped":false,"steps":2,"map_rows_read":10,
            "state_sha256":"c".repeat(64)});
        calls.push(call);
    }
    for (k, v) in [
        ("stage", json!("returned")),
        (
            "pending_dependency",
            json!("player_initializer_post_preload"),
        ),
        ("cache_enabled", json!(0)),
        ("source_row", json!(38)),
        ("rows_visited", json!(38)),
        ("current_weapon", Value::Null),
        ("current_call", Value::Null),
        ("temporary", Value::Null),
        ("flag_cleared", json!(true)),
        ("helper_returned", json!(true)),
        ("completed_calls", json!(calls)),
    ] {
        p[k] = v;
    }
    p["allocations"][1]["known_payload_bytes"] = json!(7072);
    p["caches"]["headers"][0]["invalidation_count_reads"] = json!(34);
    p["caches"]["headers"][0]["invalidation_pointer_reads"] = json!(34);
    p["completion"] = json!({"history_limit":16,"completed_temporary_count":34,
        "discarded_temporary_count":18,"found_output_count":204,"missing_output_count":0,
        "destroyed_temporary_count":34,"entry_commit_count":34,"history":history,
        "pending_snapshot":null,"first_completed_snapshot":first,"destruction":null});
    p
}
