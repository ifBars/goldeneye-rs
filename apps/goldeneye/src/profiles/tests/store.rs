use super::*;
use crate::profiles::tests::Folder;

fn name(text: &str) -> Name {
    Name::new(text).unwrap()
}

#[test]
fn opening_a_missing_folder_writes_nothing() {
    let folder = Folder::new();
    let loaded = Store::open(folder.path().into());
    assert!(loaded.profiles.is_empty() && loaded.problems.is_empty());
    assert_eq!(loaded.slots, Slots::default());
    assert!(!folder.path().exists());
}

#[test]
fn profiles_and_players_roundtrip_in_name_order() {
    let folder = Folder::new();
    let store = Store::open(folder.path().into()).store;
    let zoe = store
        .create(
            0,
            name("zoë"),
            Settings {
                aim_style: Some(AimStyle::Centred),
                mouse_speed: Some(0.1),
                stick: Some(StickSettings {
                    hip: [0.1, 2.],
                    ..StickSettings::default()
                }),
                bindings: Some(Bindings::default()),
            },
        )
        .unwrap();
    let ana = store.create(1, name("Ana"), Settings::default()).unwrap();
    assert_ne!(zoe.id, ana.id);
    let mut slots = Slots::default();
    slots[1] = Slot {
        asked: true,
        profile: Some(zoe.id.clone()),
        guest_aim: Some(AimStyle::Original),
    };
    store.save_slots(&slots).unwrap();
    let loaded = Store::open(folder.path().into());
    assert_eq!(loaded.profiles, [ana.clone(), zoe.clone()]);
    assert_eq!(loaded.slots, slots);
    store.delete(&ana.id).unwrap();
    assert_eq!(Store::open(folder.path().into()).profiles, [zoe]);
    assert!(
        store
            .create(MAX_PROFILES, name("Ben"), Settings::default())
            .is_err()
    );
}

#[test]
fn a_profile_saved_before_controls_existed_still_loads() {
    let folder = Folder::new();
    let directory = folder.path().join("profiles");
    fs::create_dir_all(&directory).unwrap();
    let old = br#"{"schema_version":1,"name":"Ana","aim_style":"centred"}"#;
    fs::write(directory.join("a.json"), old).unwrap();
    let loaded = Store::open(folder.path().into());
    assert!(loaded.problems.is_empty());
    let expected = Settings {
        aim_style: Some(AimStyle::Centred),
        ..Settings::default()
    };
    assert_eq!(loaded.profiles[0].settings, expected);
}

#[test]
fn damaged_profiles_are_reported_and_left_unchanged() {
    let folder = Folder::new();
    let store = Store::open(folder.path().into()).store;
    let good = store.create(0, name("Ana"), Settings::default()).unwrap();
    let directory = folder.path().join("profiles");
    let damaged: [(&str, Vec<u8>); 7] = [
        ("broken.json", b"broken".to_vec()),
        ("large.json", vec![b' '; MAX_BYTES as usize + 1]),
        (
            "schema.json",
            br#"{"schema_version":2,"name":"Ben","aim_style":null}"#.to_vec(),
        ),
        (
            "long.json",
            br#"{"schema_version":1,"name":"abcdefghijklmnop","aim_style":null}"#.to_vec(),
        ),
        (
            "empty.json",
            br#"{"schema_version":1,"name":"","aim_style":null}"#.to_vec(),
        ),
        (
            "mouse.json",
            br#"{"schema_version":1,"name":"Ben","aim_style":null,"mouse_speed":0}"#.to_vec(),
        ),
        (
            "stick.json",
            br#"{"schema_version":1,"name":"Ben","aim_style":null,
                "stick":{"hip":[0.75,0.3],"aimed":[0.5,2.1],"invert":false,"assist":true}}"#
                .to_vec(),
        ),
    ];
    for (file, bytes) in &damaged {
        fs::write(directory.join(file), bytes).unwrap();
    }
    let loaded = Store::open(folder.path().into());
    assert_eq!(loaded.profiles, [good]);
    assert_eq!(loaded.problems.len(), damaged.len());
    for (file, bytes) in &damaged {
        assert_eq!(&fs::read(directory.join(file)).unwrap(), bytes);
    }
}

#[test]
fn a_damaged_players_file_is_never_replaced_or_asked_about() {
    let folder = Folder::new();
    fs::create_dir_all(folder.path()).unwrap();
    let path = folder.path().join("players.json");
    fs::write(&path, b"broken").unwrap();
    let loaded = Store::open(folder.path().into());
    assert_eq!(loaded.problems.len(), 1);
    assert!(loaded.slots.iter().all(|slot| slot.asked));
    assert!(loaded.store.save_slots(&loaded.slots).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"broken");
}
