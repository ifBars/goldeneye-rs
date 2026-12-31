use super::*;
use crate::profiles::tests::Folder;
use ge_core::versus::{Mode, VersusMap};

#[test]
fn a_setup_is_saved_and_read_back() {
    let folder = Folder::new();
    let file = folder.path().join("match.json");
    let mut saved = SavedSetup::open(Some(file.clone()));
    assert_eq!(saved.setup(), MatchSetup::default());
    saved.save(MatchSetup::default());
    assert!(!file.exists(), "nothing changed");
    let setup = MatchSetup {
        map: VersusMap::Jungle,
        mode: Mode::YouOnlyLiveTwice,
        time_limit_minutes: None,
        ..MatchSetup::default()
    };
    saved.save(setup);
    assert_eq!(SavedSetup::open(Some(file)).setup(), setup);
}

#[test]
fn an_older_file_fills_in_and_a_broken_one_is_left_alone() {
    let folder = Folder::new();
    std::fs::create_dir_all(folder.path()).unwrap();
    let file = folder.path().join("match.json");
    std::fs::write(&file, r#"{"map":"sewer","lives":0,"later":1}"#).unwrap();
    let setup = SavedSetup::open(Some(file.clone())).setup();
    let expected = MatchSetup {
        map: VersusMap::Sewer,
        ..MatchSetup::default()
    };
    assert_eq!(setup, expected);
    std::fs::write(&file, r#"{"map":"nowhere"}"#).unwrap();
    let mut broken = SavedSetup::open(Some(file.clone()));
    assert_eq!(broken.setup(), MatchSetup::default());
    broken.save(expected);
    assert_eq!(std::fs::read(&file).unwrap(), br#"{"map":"nowhere"}"#);
}

#[test]
fn only_a_real_run_or_a_named_file_keeps_the_setup() {
    assert_eq!(path(None, false), None);
    let named = path(Some(Path::new("a/settings.json")), false).unwrap();
    assert_eq!(named, Path::new("a/settings.split-screen.json"));
}

#[test]
fn a_failed_write_is_tried_again() {
    let folder = Folder::new();
    // A file where the folder should be makes the write fail.
    std::fs::write(folder.path(), "").unwrap();
    let file = folder.path().join("match.json");
    let setup = MatchSetup {
        map: VersusMap::Jungle,
        ..MatchSetup::default()
    };
    let mut saved = SavedSetup {
        path: Some(file.clone()),
        saved: MatchSetup::default(),
        failed: false,
    };
    saved.save(setup);
    assert!(saved.failed());
    std::fs::remove_file(folder.path()).unwrap();
    saved.save(setup);
    assert!(!saved.failed());
    assert_eq!(SavedSetup::open(Some(file)).setup(), setup);
}
