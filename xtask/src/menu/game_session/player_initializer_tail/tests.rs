use super::*;

/// Authored shape of the measured return after every manager operation.
/// Counts, starts and file keys are authored, not supplied table values.
pub(in crate::menu::game_session) fn fixture() -> Value {
    let selection = |count: u32, index: u32, start: u32| {
        json!({"count":count,"drawn":true,"index":index,"start":start,
            "key_known":true,"stored":true,"associated":true})
    };
    json!({"stage":"returned","pending_dependency":"player_constructor_tail",
        "predicate_reads":["byte_5e4","word_710"],"predicate_low_byte":1,"d08_written":true,
        "game_binding":{"owner":1,"epoch":1,"slot":0,"provenance":"host_reconstructed"},
        "state_cache_known_bytes":0xdb00,"physics_present":true,"physics_flags":0xc000,
        "vectors_written":3,"markers_written":4,"manager_requests_returned":14,
        "geo_files":{"level_bound":true,"level_binds":1,"registered_files":[0x010a_0001,0x010a_0002],
            "player_file_registered":false,"not_loaded_releases":14,"associations":5,
            "absent_associations":0},
        "selections":[selection(3,1,0),selection(2,0,3),selection(1,0,5),selection(3,2,6),
            selection(2,1,9)],
        "item_final":[2,0],"initializer_return":1,"failure":false,"state_sha256":"a".repeat(64)})
}
fn component(tail: &Value) -> Value {
    json!({"preload":{"stage":"returned","helper_returned":true},
        "stage":"player_initializer_tail_pending","pending_dependency":tail["pending_dependency"]})
}

#[test]
fn measured_return_follows_not_loaded_releases_and_associated_selections() {
    let v = fixture();
    validate(&v, &component(&v)).unwrap();
    validate_native(&v).unwrap();
}

#[test]
fn registered_player_file_pauses_before_any_release_returns() {
    let mut v = fixture();
    for (k, value) in [
        ("stage", json!("manager_requests")),
        (
            "pending_dependency",
            json!("geo_files_release_registered_file"),
        ),
        ("manager_requests_returned", json!(0)),
        ("item_final", Value::Null),
        ("initializer_return", Value::Null),
    ] {
        v[k] = value;
    }
    for s in v["selections"].as_array_mut().unwrap() {
        *s = json!({"count":null,"drawn":false,"index":null,"start":null,
            "key_known":false,"stored":false,"associated":false});
    }
    v["geo_files"]["registered_files"] = json!([0x0102_0019]);
    v["geo_files"]["player_file_registered"] = json!(true);
    v["geo_files"]["not_loaded_releases"] = json!(0);
    v["geo_files"]["associations"] = json!(0);
    validate(&v, &component(&v)).unwrap();
    assert!(validate_native(&v).is_err());
    v["manager_requests_returned"] = json!(1);
    assert!(validate(&v, &component(&v)).is_err());
}

#[test]
fn fabricated_manager_selection_or_return_state_is_rejected() {
    let v = fixture();
    for (pointer, value) in [
        ("/manager_requests_returned", json!(13)),
        ("/geo_files", Value::Null),
        ("/geo_files/player_file_registered", json!(true)),
        ("/geo_files/not_loaded_releases", json!(13)),
        ("/geo_files/associations", json!(4)),
        ("/geo_files/registered_files", json!([0x8100_0000_u32])),
        ("/selections/0/count", json!(0)),
        ("/selections/1/stored", json!(false)),
        ("/selections/2/index", json!(1)),
        ("/item_final", json!([2, 1])),
        ("/initializer_return", Value::Null),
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
    v["manager_requests_returned"] = json!(0);
    v["geo_files"] = Value::Null;
    v["item_final"] = Value::Null;
    v["initializer_return"] = Value::Null;
    for s in v["selections"].as_array_mut().unwrap() {
        *s = json!({"count":null,"drawn":false,"index":null,"start":null,
            "key_known":false,"stored":false,"associated":false});
    }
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
