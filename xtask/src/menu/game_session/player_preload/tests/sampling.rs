use super::*;
fn sampled() -> (Value, Value) {
    let c = component();
    let p = native_sampling_preload(&c);
    let t = p["temporary"].clone();
    let mut e = t["evaluation"].clone();
    let s = json!({"scope":e["ordinal"],"node":1,"slot":0,"stage":"returned","pending_boundary":null,"result":1,"selected_index":0,"fraction_bits":0,"key_reads":1,"record_cache_written":true,"generation":0,"animation":[0x01020016,0x83000019u32],"frame":0,"format_flags":0,"bone_mask":[u32::MAX,0xffff,0,0],"cache_hit":false,"decode_work":[48,1,3],"rotations":48,"unverified_rotations":47,"animation_translations":1,"fallback_translations":47,"root_y_scale_bits":1f32.to_bits(),"locals_digest":"0123456789abcdef","state_sha256":"a".repeat(64)});
    for (k, v) in [
        ("stage", json!("returned")),
        ("pending_boundary", Value::Null),
        ("released", json!(true)),
        ("lease_live", json!(false)),
        ("cursor_after", json!(0)),
        ("live_after", json!(0)),
        ("node_visits", json!(1)),
        ("nonempty_layers", json!(1)),
        ("successful_samples", json!(1)),
        ("advanced_context", json!(true)),
        ("commit_register", json!(0x4000)),
        ("committed", json!(true)),
        ("commit_temporary_identity", t["identity"].clone()),
        ("commit_bones", t["bones"].clone()),
    ] {
        e[k] = v;
    }
    e["samples"] = json!([s]);
    e["slots"][0]["nodes"] = json!([{"node":1,"result":1}]);
    e["slots"][0]["successes"] = json!(1);
    e["slots"][0]["flags_after"] = json!(0x4000);
    (e, t)
}
#[test]
fn sampler_dispatch_guard_remains_historical_after_real_sample_and_own_commit() {
    let (e, t) = sampled();
    super::super::evaluation::validate(&e, &t).unwrap();
    assert_eq!(e["guards"][0]["pending_boundary"], "Sampling");
    assert_eq!(e["guards"][0]["result"], Value::Null);
    for (pointer, value) in [
        ("/samples/0/scope", json!(1)),
        ("/samples/0/node", json!(2)),
        ("/samples/0/animation/1", json!(1)),
        ("/samples/0/result", json!(0)),
        ("/samples/0/unverified_rotations", json!(49)),
        ("/samples/0/locals_digest", Value::Null),
        ("/samples/0/generation", Value::Null),
        ("/commit_temporary_identity", json!(2)),
        ("/commit_bones", json!(47)),
        ("/successful_samples", json!(0)),
        ("/committed", json!(false)),
        ("/released", json!(false)),
    ] {
        let mut bad = e.clone();
        *bad.pointer_mut(pointer).unwrap() = value;
        assert!(
            super::super::evaluation::validate(&bad, &t).is_err(),
            "accepted sample {pointer}"
        );
    }
}
#[test]
fn late_sampling_pause_failure_and_abort_keep_candidate_without_faking_node_return() {
    let (mut e, t) = sampled();
    for (k, v) in [
        ("stage", json!("pending")),
        ("pending_boundary", json!("Node")),
        ("released", json!(false)),
        ("lease_live", json!(true)),
        ("cursor_after", Value::Null),
        ("live_after", Value::Null),
        ("node_visits", json!(0)),
        ("nonempty_layers", json!(0)),
        ("successful_samples", json!(0)),
        ("advanced_context", json!(false)),
        ("commit_register", json!(0)),
        ("committed", json!(false)),
        ("commit_temporary_identity", Value::Null),
        ("commit_bones", Value::Null),
    ] {
        e[k] = v;
    }
    e["slots"][0]["nodes"] = json!([]);
    e["slots"][0]["successes"] = json!(0);
    e["slots"][0]["flags_after"] = Value::Null;
    e["samples"][0]["stage"] = json!("secondary");
    e["samples"][0]["result"] = Value::Null;
    e["samples"][0]["pending_boundary"] = json!("SecondaryClips");
    super::super::evaluation::validate(&e, &t).unwrap();
    e["stage"] = json!("failed");
    e["pending_boundary"] = Value::Null;
    e["samples"][0]["pending_boundary"] = Value::Null;
    super::super::evaluation::validate(&e, &t).unwrap();
    e["stage"] = json!("aborted");
    e["lease_live"] = json!(false);
    e["aborted"] = json!(true);
    e["cursor_after"] = json!(0);
    e["live_after"] = json!(0);
    super::super::evaluation::validate(&e, &t).unwrap();
    assert_eq!(e["samples"][0]["rotations"], 48);
    assert_eq!(e["successful_samples"], 0);
}
