use super::*;
use serde_json::json;

fn published() -> Value {
    json!({"final_tail":{"stage":"returned"},"stage":STAGE,"pending_dependency":VIRTUAL,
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
        "publication_link_notice_delivered":false}))
    .unwrap();
}

#[test]
fn skipped_or_early_effects_fail() {
    for (field, value) in [
        ("publication_user_linked", json!(false)),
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
