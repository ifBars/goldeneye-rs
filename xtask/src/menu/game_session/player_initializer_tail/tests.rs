use super::*;

/// Authored shape of the measured stop at the first manager request.
pub(in crate::menu::game_session) fn fixture() -> Value {
    let selection = json!({"count":null,"drawn":false,"index":null,"start":null,
        "key_known":false,"stored":false,"associated":false});
    json!({"stage":"manager_requests","pending_dependency":"player_initializer_manager_request",
        "predicate_reads":["byte_5e4","word_710"],"predicate_low_byte":1,"d08_written":true,
        "game_binding":{"owner":1,"epoch":1,"slot":0,"provenance":"host_reconstructed"},
        "state_cache_known_bytes":0xdb00,"physics_present":true,"physics_flags":0xc000,
        "vectors_written":3,"markers_written":4,"manager_requests_returned":0,
        "selections":[selection,selection,selection,selection,selection],
        "item_final":null,"initializer_return":null,"failure":false,"state_sha256":"a".repeat(64)})
}
fn component(tail: &Value) -> Value {
    json!({"preload":{"stage":"returned","helper_returned":true},
        "stage":"player_initializer_tail_pending","pending_dependency":tail["pending_dependency"]})
}

#[test]
fn measured_stop_precedes_manager_requests_with_every_earlier_store() {
    let v = fixture();
    validate(&v, &component(&v)).unwrap();
    validate_native(&v).unwrap();
}

#[test]
fn fabricated_manager_success_selection_or_return_is_rejected() {
    let v = fixture();
    for (pointer, value) in [
        ("/manager_requests_returned", json!(14)),
        ("/selections/0/stored", json!(true)),
        ("/selections/0/count", json!(2)),
        ("/item_final", json!([2, 0])),
        ("/initializer_return", json!(1)),
        ("/predicate_reads", json!(["word_710"])),
        (
            "/predicate_reads",
            json!(["byte_5e4", "word_1024", "word_710"]),
        ),
        ("/d08_written", json!(false)),
        ("/game_binding", Value::Null),
        ("/game_binding/slot", json!(1)),
        ("/state_cache_known_bytes", json!(0)),
        ("/vectors_written", json!(2)),
        ("/physics_flags", json!(0x4000)),
    ] {
        let mut bad = v.clone();
        *bad.pointer_mut(pointer).unwrap() = value;
        let generic = validate(&bad, &component(&bad));
        assert!(
            generic.is_err() || validate_native(&bad).is_err(),
            "accepted {pointer}"
        );
    }
}

#[test]
fn earlier_pause_cannot_claim_later_stores_and_preload_must_have_returned() {
    let mut v = fixture();
    v["stage"] = json!("game_binding");
    v["pending_dependency"] = json!("player_initializer_tail");
    assert!(validate(&v, &component(&v)).is_err());
    v["game_binding"] = Value::Null;
    v["state_cache_known_bytes"] = json!(0);
    v["physics_present"] = Value::Null;
    v["vectors_written"] = json!(0);
    v["markers_written"] = json!(0);
    validate(&v, &component(&v)).unwrap();
    let mut c = component(&v);
    c["preload"]["helper_returned"] = json!(false);
    assert!(validate(&v, &c).is_err());
    assert!(validate_native(&v).is_err());
}
