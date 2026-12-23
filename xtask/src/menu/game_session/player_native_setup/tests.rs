use super::*;
fn fixture() -> Value {
    let mut c = super::super::player_initializer_prefix::tests::completed_component();
    let pose = &mut c["pose_setup"];
    pose["dirty_before"] = json!(0x13);
    pose["dirty_after"] = json!(0x13);
    for (i, r, b, a) in [(0, 0x8400_0063u32, 3, 2), (1, 0x8400_0022, 3, 3)] {
        let e = &mut pose["enable_writes"][i];
        e["reference"] = json!(r);
        e["flags_before"] = json!(b);
        e["flags_after"] = json!(a);
    }
    c["component_tail"]["flags_before"] = json!(0x13);
    c["component_tail"]["flags_after"] = json!(0x13);
    let cache = &mut c["initializer_prefix"]["caches"];
    cache["counts"] = json!([48, 37]);
    cache["native_bytes"] = json!(6377);
    for (i, n, visits, desc) in [(0, 48u32, 333, 381u32), (1, 37, 232, 269)] {
        let h = &mut cache["headers"][i];
        h["count"] = json!(n);
        h["backings"][0]["native_bytes"] = json!(16 + 64 * n);
        h["backings"][1]["native_bytes"] = json!(n);
        h["backings"][1]["known_bytes"] = json!(n);
        h["backings"][2]["native_bytes"] = json!(2 * n);
        h["backings"][2]["known_bytes"] = json!(2 * n);
        h["backings"][3]["native_bytes"] = json!(desc);
        h["backings"][3]["known_bytes"] = json!(desc);
        let b = &mut cache["trace"]["builds"][i];
        b["bone_count"] = json!(n);
        b["roots_completed"] = json!(n);
        b["offsets_written"] = json!(n);
        b["descendant_visits"] = json!(visits);
        b["descendant_bytes"] = json!(desc);
    }
    // Earlier helper fixtures intentionally omit presentation-independent
    // arena receipts. Supply authored prior scopes for this native-order gate.
    for (path, ordinal) in [
        (vec!["bind_refresh"], 1),
        (vec!["first_person", "bind_refresh"], 2),
        (vec!["initial_action", "tp_capture", "refresh"], 3),
        (
            vec!["initial_action", "fp_dispatch", "mask_capture", "refresh"],
            4,
        ),
    ] {
        let mut field = &mut c;
        for key in path {
            field = &mut field[key];
        }
        *field = json!({"scope_released":true,"live_reservations_after":0,
            "refresh_ordinal":ordinal,"allocation_ordinal":ordinal});
    }
    c["preload"] = super::super::player_preload::tests::native_returned_preload(&c);
    c["stage"] = json!("player_phase21_pending");
    c["pending_dependency"] = json!("phase21_user_snapshot_801c82f0");
    c["publication_member_slot"] = json!(0);
    c["publication_completion_kind"] = json!(4);
    for k in [
        "publication_completion_registered",
        "publication_user_linked",
        "publication_user_player_stored",
    ] {
        c[k] = json!(true);
    }
    c["publication_link_notice_delivered"] = json!(false);
    c["publication_reset"] = super::super::player_publication::tests::reset();
    c["phase21"] = json!({"stage":"user","user_player_bound":true,"user_item_linked":true,
        "pending_dependency":"phase21_user_snapshot_801c82f0"});
    c["final_tail"] = super::super::player_final_tail::tests::fixture();
    c["initializer_tail"] = super::super::player_initializer_tail::tests::fixture();
    // The suffix's own validity clear and Array64 reset on preload-owned storage.
    c["preload"]["allocations"][2]["known_payload_bytes"] = json!(0xdb00);
    for k in ["invalidation_count_reads", "invalidation_pointer_reads"] {
        c["preload"]["caches"]["headers"][0][k] = json!(35);
    }
    c["attachment"] = super::super::player_attachment::tests::fixture();
    c["attachment"]["registry_identities"] = json!(36);
    json!({"pending_dependency":"phase21_user_snapshot_801c82f0","component_initialization":c})
}
#[test]
fn observed_tutorial_exhausts_registry_samples_resident_temporaries_and_clears_flag() {
    let p = fixture();
    validate(&p, 1).unwrap();
    let preload = &p["component_initialization"]["preload"];
    assert_eq!(
        preload["completion"]["first_completed_snapshot"]["temporary_identity"],
        3
    );
    assert_eq!(preload["completed_calls"].as_array().unwrap().len(), 168);
    assert_eq!(preload["completion"]["entry_commit_count"], 34);
    assert_eq!(preload["cache_enabled"], 0);
    assert_eq!(preload["flag_cleared"], true);
    assert!(preload["temporary"].is_null());
}
#[test]
fn native_gate_rejects_unfinished_exhaustion_flag_or_wrong_accounting() {
    let p = fixture();
    for (pointer, value) in [
        (
            "/pending_dependency",
            json!("player_initializer_post_preload"),
        ),
        (
            "/component_initialization/initializer_tail/manager_requests_returned",
            json!(1),
        ),
        (
            "/component_initialization/preload/completion/entry_commit_count",
            json!(33),
        ),
        (
            "/component_initialization/preload/completion/destroyed_temporary_count",
            json!(33),
        ),
        (
            "/component_initialization/preload/completion/found_output_count",
            json!(198),
        ),
        (
            "/component_initialization/preload/flag_cleared",
            json!(false),
        ),
        (
            "/component_initialization/preload/helper_returned",
            json!(false),
        ),
        ("/component_initialization/preload/cache_enabled", json!(1)),
        ("/component_initialization/preload/source_row", json!(37)),
        (
            "/component_initialization/preload/completed_calls/163/return_reason",
            json!("existing_entry"),
        ),
        (
            "/component_initialization/preload/completed_calls/165/return_reason",
            json!("temporary_completed"),
        ),
        (
            "/component_initialization/attachment/registry_identities",
            json!(35),
        ),
        (
            "/component_initialization/preload/allocations/1/known_payload_bytes",
            json!(6664),
        ),
    ] {
        let mut bad = p.clone();
        *bad.pointer_mut(pointer).unwrap() = value;
        assert!(validate(&bad, 1).is_err(), "accepted {pointer}");
    }
}
#[test]
fn first_completed_proof_remains_distinct_from_the_resident_samples() {
    let p = fixture();
    for (pointer, value) in [
        ("/ordinal", json!(1)),
        ("/temporary_identity", json!(4)),
        ("/script_publication", Value::Null),
        ("/script_publication/section_key", json!(0x0800000a)),
        ("/temporary/script/body_bound", json!(true)),
        ("/temporary/evaluation/released", json!(false)),
        ("/post_bind/process/current_bits", json!(0x3f800000)),
        ("/post_bind/phase/header_known_bits", json!(0)),
        ("/post_bind/phase/header_expression_bound", json!(false)),
        ("/post_bind/evaluation/ordinal", json!(5)),
        ("/outputs/stores", json!(6)),
    ] {
        let mut bad = p.clone();
        let first = &mut bad["component_initialization"]["preload"]["completion"]["first_completed_snapshot"];
        *first.pointer_mut(pointer).unwrap() = value;
        assert!(validate(&bad, 1).is_err(), "accepted first {pointer}");
    }
}
#[test]
fn resident_snapshots_require_real_samples_and_their_own_commits() {
    let p = fixture();
    for index in [14, 15] {
        for (pointer, value) in [
            ("/temporary/evaluation/committed", json!(false)),
            ("/temporary/evaluation/successful_samples", json!(0)),
            ("/temporary/evaluation/commit_temporary_identity", json!(3)),
            ("/temporary/evaluation/samples/0/cache_hit", json!(true)),
            (
                "/temporary/evaluation/samples/0/unverified_rotations",
                json!(0),
            ),
            ("/post_bind/evaluation/samples/0/cache_hit", json!(false)),
            ("/post_bind/evaluation/samples/0/frame", json!(1)),
            ("/post_bind/evaluation/commit_bones", json!(47)),
            ("/post_bind/parameter/bits", json!(0)),
            ("/post_bind/capture/current_bits", json!(0x3f80_0000)),
            ("/temporary/script/descriptor_index", json!(3)),
            ("/outputs/found", json!(5)),
        ] {
            let mut bad = p.clone();
            let s = &mut bad["component_initialization"]["preload"]["completion"]["history"][index]
                ["snapshot"];
            *s.pointer_mut(pointer).unwrap() = value;
            assert!(validate(&bad, 1).is_err(), "accepted {index} {pointer}");
        }
    }
    let mut bad = p.clone();
    bad["component_initialization"]["preload"]["completion"]["history"][15]["snapshot"]["post_bind"]
        ["evaluation"]["samples"][0]["selected_index"] = json!(1);
    assert!(
        validate(&bad, 1).is_err(),
        "accepted wrong single-clip selection"
    );
}
fn advance_snapshot_for_reentry(snapshot: &mut Value) {
    snapshot["player"] = json!(2);
    snapshot["temporary"]["player"] = json!(2);
    for key in ["temporary_identity", "receiver"] {
        snapshot[key] = json!(snapshot[key].as_u64().unwrap() + 500);
    }
    for key in ["identity", "source_receiver"] {
        snapshot["temporary"][key] = json!(snapshot["temporary"][key].as_u64().unwrap() + 500);
    }
    snapshot["post_bind"]["temporary_identity"] = snapshot["temporary_identity"].clone();
    let identity = snapshot["temporary_identity"].clone();
    if snapshot["temporary"]["evaluation"]["commit_temporary_identity"].is_u64() {
        snapshot["temporary"]["evaluation"]["commit_temporary_identity"] = identity.clone();
        snapshot["post_bind"]["evaluation"]["commit_temporary_identity"] = identity;
    }
    for k in ["ordinal", "allocation_ordinal"] {
        snapshot["temporary"]["evaluation"][k] =
            json!(snapshot["temporary"]["evaluation"][k].as_u64().unwrap() + 100);
        snapshot["post_bind"]["first_scope"][k] = snapshot["temporary"]["evaluation"][k].clone();
        snapshot["post_bind"]["evaluation"][k] =
            json!(snapshot["post_bind"]["evaluation"][k].as_u64().unwrap() + 100);
    }
    for path in ["temporary", "post_bind"] {
        let e = &mut snapshot[path]["evaluation"];
        let scope = e["ordinal"].clone();
        if let Some(samples) = e["samples"].as_array_mut() {
            for sample in samples {
                sample["scope"] = scope.clone();
            }
        }
    }
}
#[test]
fn native_gate_accepts_retained_identity_counters_and_matching_new_attempt_player() {
    let mut p = fixture();
    let preload = &mut p["component_initialization"]["preload"];
    let progress = &mut preload["completion"];
    for row in progress["history"].as_array_mut().unwrap() {
        advance_snapshot_for_reentry(&mut row["snapshot"]);
        row["destruction"]["temporary_identity"] = row["snapshot"]["temporary_identity"].clone();
    }
    advance_snapshot_for_reentry(&mut progress["first_completed_snapshot"]);
    p["component_initialization"]["attachment"]["registry_identities"] = json!(536);
    validate(&p, 2).unwrap();
    assert!(validate(&p, 1).is_err());
    assert_eq!(
        p["component_initialization"]["preload"]["completion"]["first_completed_snapshot"]["temporary_identity"],
        503
    );
    for (pointer, value) in [
        (
            "/component_initialization/attachment/registry_identities",
            json!(36),
        ),
        (
            "/component_initialization/preload/completion/first_completed_snapshot/receiver",
            json!(501),
        ),
        (
            "/component_initialization/preload/completion/history/15/snapshot/temporary_identity",
            json!(537),
        ),
    ] {
        let mut bad = p.clone();
        *bad.pointer_mut(pointer).unwrap() = value;
        assert!(
            validate(&bad, 2).is_err(),
            "accepted shifted identity mismatch {pointer}"
        );
    }
}
