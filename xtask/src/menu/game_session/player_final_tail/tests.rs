use super::*;
use serde_json::json;

/// Authored shape of the measured constructor return.
pub(in crate::menu::game_session) fn fixture() -> Value {
    json!({"stage":"returned","pending_dependency":"player_creation_publication",
        "position_stored":true,"rotation_stored":true,"dirty_clears":2,
        "zone_word":0x0305_0000_u32,"item_zone":0x0305,"constructor_returned":true,
        "state_sha256":"b".repeat(64)})
}
fn component(v: &Value) -> Value {
    json!({"initializer_tail":{"stage":"returned","initializer_return":1},
        "stage":"player_final_tail_pending","pending_dependency":v["pending_dependency"]})
}

#[test]
fn measured_return_follows_pose_dirty_and_zone_stores() {
    let v = fixture();
    validate(&v, &component(&v)).unwrap();
    validate_native(&v).unwrap();
}

#[test]
fn unreturned_or_unordered_stores_are_rejected() {
    let v = fixture();
    for (pointer, value) in [
        ("/constructor_returned", json!(false)),
        ("/stage", json!("user_string")),
        ("/dirty_clears", json!(1)),
        ("/item_zone", json!(0x0306)),
        ("/zone_word", Value::Null),
        ("/rotation_stored", json!(false)),
        (
            "/pending_dependency",
            json!("player_local_user_name_string"),
        ),
    ] {
        let mut bad = v.clone();
        *bad.pointer_mut(pointer).unwrap() = value;
        assert!(
            validate(&bad, &component(&bad)).is_err() || validate_native(&bad).is_err(),
            "accepted {pointer}"
        );
    }
    let mut c = component(&v);
    c["initializer_tail"]["initializer_return"] = Value::Null;
    assert!(validate(&v, &c).is_err());
}

#[test]
fn earlier_pause_reports_only_reached_stores() {
    let mut v = fixture();
    v["stage"] = json!("rotation");
    v["pending_dependency"] = json!("player_constructor_tail");
    v["constructor_returned"] = json!(false);
    v["rotation_stored"] = json!(false);
    v["dirty_clears"] = json!(1);
    v["zone_word"] = Value::Null;
    v["item_zone"] = Value::Null;
    validate(&v, &component(&v)).unwrap();
    assert!(validate_native(&v).is_err());
}
