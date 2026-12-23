use super::*;
use serde_json::json;

pub(in super::super) fn reset() -> Value {
    json!({"stage":"returned","replayed_actions":[0x0900_0765,0x0900_071f,0x0900_0765],"level_code":0x4540_0015,"inventory_records":2,
        "current_slot":0,"metadata_slot":23,"first_person_scripts":1,
        "first_person_controls":1,"third_person_scripts":1,"third_person_controls":1,
        "completion_dirty_mask":0x21e1})
}

fn published() -> Value {
    json!({"final_tail":{"stage":"returned"},"stage":CREATED_STAGE,
        "pending_dependency":PHASE21_STOP,
        "phase21":{"stage":"user","user_player_bound":true,"user_item_linked":true,
            "pending_dependency":PHASE21_STOP},
        "publication_reset":reset(),
        "publication_member_slot":0,"publication_completion_kind":4,
        "publication_completion_registered":true,"publication_user_linked":true,
        "publication_user_player_stored":true,"publication_link_notice_delivered":false})
}

#[test]
fn published_and_unreached_states_pass() {
    validate(&published()).unwrap();
    validate_native(&published()).unwrap();
    validate(&json!({"final_tail":null,"publication_member_slot":null,
        "publication_completion_kind":null,"publication_completion_registered":false,
        "publication_user_linked":false,"publication_user_player_stored":false,
        "publication_link_notice_delivered":false,"publication_reset":null,"phase21":null}))
    .unwrap();
}

#[test]
fn skipped_or_early_effects_fail() {
    for (field, value) in [
        ("publication_user_linked", json!(false)),
        ("phase21", json!(null)),
        ("publication_user_player_stored", json!(false)),
        ("publication_link_notice_delivered", json!(true)),
        ("publication_member_slot", json!(8)),
        ("publication_completion_kind", json!(3)),
        (
            "pending_dependency",
            json!("player_creation_embedded_interface"),
        ),
        ("final_tail", json!({"stage":"user_string"})),
    ] {
        let mut c = published();
        c[field] = value;
        assert!(validate(&c).is_err(), "{field}");
    }
}

#[test]
fn partial_reset_effects_fail() {
    for (field, value) in [
        ("stage", json!("select_script")),
        ("replayed_actions", json!([0x0900_0765])),
        ("level_code", json!(0x4540_0007)),
        ("inventory_records", json!(1)),
        ("current_slot", json!(1)),
        ("completion_dirty_mask", json!(0x1c1)),
        ("first_person_controls", json!(0)),
        ("third_person_scripts", json!(0)),
        ("payload", json!(1)),
    ] {
        let mut c = published();
        c["publication_reset"][field] = value;
        assert!(validate(&c).is_err(), "{field}");
    }
    let mut missing = published();
    missing["publication_reset"] = Value::Null;
    assert!(validate(&missing).is_err());
}
