use super::*;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

fn path() -> PathBuf {
    std::env::temp_dir().join(format!(
        "goldeneye-gameplay-input-{}-{}.json",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ))
}

#[test]
fn missing_file_loads_defaults_without_writing() {
    let path = path();
    assert_eq!(load(&path).unwrap(), Bindings::default());
    assert!(!path.exists());
}

#[test]
fn saved_bindings_roundtrip() {
    let path = path();
    let mut bindings = Bindings::default();
    bindings
        .keyboard
        .buttons
        .push((Input::Key(KeyCode::KeyF), RemoteButton::One));
    bindings.gamepad.trigger_threshold = 64;
    save(&path, &bindings).unwrap();
    assert_eq!(load(&path).unwrap(), bindings);
    fs::remove_file(path).unwrap();
}

#[test]
fn malformed_and_foreign_documents_are_errors_not_defaults() {
    let path = path();
    let defaults = serde_json::to_value(Bindings::default()).unwrap();
    let wrong_schema = serde_json::json!({"schema_version": 2, "bindings": defaults});
    let extra = serde_json::json!({"schema_version": 1, "bindings": defaults, "extra": 1});
    for bytes in [
        b"broken".to_vec(),
        vec![b' '; MAX_BYTES as usize + 1],
        serde_json::to_vec(&wrong_schema).unwrap(),
        serde_json::to_vec(&extra).unwrap(),
    ] {
        fs::write(&path, &bytes).unwrap();
        assert!(load(&path).is_err());
        assert_eq!(fs::read(&path).unwrap(), bytes, "file preserved");
    }
    fs::remove_file(path).unwrap();
}

#[test]
fn input_names_roundtrip_and_reject_unknown() {
    for input in [
        Input::Key(KeyCode::KeyW),
        Input::Key(KeyCode::ShiftLeft),
        Input::Mouse(MouseButton::Left),
        Input::Mouse(MouseButton::Other(7)),
    ] {
        let name = String::from(input);
        assert_eq!(Input::try_from(name).unwrap(), input);
    }
    assert!(Input::try_from("NumpadEnter".to_owned()).is_err());
    assert!(Input::try_from("KeyW ".to_owned()).is_err());
}

#[test]
fn every_default_input_is_nameable() {
    let defaults = Bindings::default();
    let keys = &defaults.keyboard.nunchuk_stick;
    for input in defaults
        .keyboard
        .buttons
        .iter()
        .map(|(input, _)| *input)
        .chain(
            keys.up
                .iter()
                .chain(&keys.down)
                .chain(&keys.left)
                .chain(&keys.right)
                .copied(),
        )
    {
        assert_eq!(Input::try_from(String::from(input)).unwrap(), input);
    }
}

#[test]
fn default_path_sits_beside_frontend_settings() {
    match default_path() {
        Ok(path) => {
            assert!(path.ends_with("GoldenEyeRewrite/gameplay-input.json"));
        }
        Err(error) => assert!(std::env::var_os("LOCALAPPDATA").is_none(), "{error}"),
    }
}
