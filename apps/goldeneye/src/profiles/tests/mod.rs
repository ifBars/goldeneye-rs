use super::*;
use std::{
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

static NEXT: AtomicU64 = AtomicU64::new(0);

/// A folder of its own per test, removed afterwards. Not created up front.
pub struct Folder(PathBuf);

impl Folder {
    pub fn new() -> Self {
        Self(std::env::temp_dir().join(format!(
            "goldeneye-profiles-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        )))
    }
    pub fn path(&self) -> &Path {
        &self.0
    }
    fn open(&self, interactive: bool, first_time_questions: bool) -> Profiles {
        let options = ProfileOptions {
            profiles_dir: Some(self.0.clone()),
            first_time_questions,
        };
        Profiles::open(options, interactive)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn press(profiles: &mut Profiles, inputs: &[Input]) -> Option<Closed> {
    let mut closed = None;
    for &input in inputs {
        closed = profiles.input(input).1;
    }
    closed
}

fn create(profiles: &mut Profiles, name: &str) -> Option<Closed> {
    for character in name.chars() {
        profiles.page_mut().unwrap().type_char(character);
    }
    press(profiles, &[Input::Confirm, Input::Down, Input::Confirm])
}

fn names(profiles: &Profiles) -> [Option<String>; 2] {
    [0, 1].map(|player| profiles.name(player).map(ToString::to_string))
}

#[test]
fn the_first_launch_asks_once_and_remembers_the_answers() {
    let folder = Folder::new();
    let mut profiles = folder.open(true, false);
    assert!(profiles.page().is_some());
    press(&mut profiles, &[Input::Confirm]);
    assert_eq!(create(&mut profiles, "Ana"), Some(Closed::Answered));
    assert!(profiles.page().is_none());
    let mut again = folder.open(true, false);
    assert!(again.page().is_none());
    assert_eq!(names(&again), [Some("Ana".into()), None]);
    assert_eq!(again.aim_style(0), Some(AimStyle::Centred));
    // The second player is asked separately, when first needed.
    assert!(again.ask(1));
}

#[test]
fn scripted_runs_never_stop_at_the_questions() {
    let folder = Folder::new();
    let mut profiles = folder.open(false, false);
    assert!(profiles.page().is_none());
    assert!(!profiles.ask(1));
    let mut unsaved = Profiles::open(ProfileOptions::default(), false);
    assert!(unsaved.page().is_none() && unsaved.store.is_none());
    assert!(!unsaved.ask(1));
    assert!(!folder.path().exists());
    // Unless the run asks for them by name.
    assert!(folder.open(false, true).page().is_some());
}

#[test]
fn skipping_counts_for_the_first_player_but_not_the_second() {
    let folder = Folder::new();
    let mut profiles = folder.open(true, false);
    assert_eq!(press(&mut profiles, &[Input::Back]), Some(Closed::Backed));
    assert!(profiles.ask(1));
    assert_eq!(press(&mut profiles, &[Input::Back]), Some(Closed::Backed));
    assert!(profiles.ask(1));
    let again = folder.open(true, false);
    assert!(again.page().is_none());
    assert_eq!(names(&again), [None, None]);
}

#[test]
fn a_profile_moves_between_players_and_deleting_it_leaves_a_guest() {
    let folder = Folder::new();
    let mut profiles = folder.open(true, false);
    press(&mut profiles, &[Input::Confirm]);
    create(&mut profiles, "Ana");
    profiles.open_list();
    // Open Ana, play as player 2.
    press(
        &mut profiles,
        &[Input::Confirm, Input::Down, Input::Confirm],
    );
    assert_eq!(names(&profiles), [None, Some("Ana".into())]);
    assert_eq!(names(&folder.open(true, false)), names(&profiles));
    // The page stays on Ana: delete.
    press(
        &mut profiles,
        &[Input::Up, Input::Confirm, Input::Down, Input::Confirm],
    );
    assert_eq!(names(&profiles), [None, None]);
    let again = folder.open(true, false);
    assert!(again.profiles.is_empty());
}

#[test]
fn a_style_changed_in_play_is_saved_for_profiles_and_guests() {
    let folder = Folder::new();
    let mut profiles = folder.open(true, false);
    press(&mut profiles, &[Input::Confirm]);
    create(&mut profiles, "Ana");
    profiles.set_aim_style(0, AimStyle::Original);
    profiles.set_aim_style(1, AimStyle::Centred);
    let again = folder.open(true, false);
    assert_eq!(again.aim_style(0), Some(AimStyle::Original));
    assert_eq!(again.aim_style(1), Some(AimStyle::Centred));
}

#[test]
fn a_profile_that_cannot_be_saved_keeps_the_page_open_with_a_reason() {
    let folder = Folder::new();
    // A file where the folder should be makes every write fail.
    std::fs::write(folder.path(), b"").unwrap();
    let mut profiles = folder.open(true, true);
    press(&mut profiles, &[Input::Confirm]);
    assert_eq!(create(&mut profiles, "Ana"), None);
    let page = profiles.page().unwrap();
    assert!(page.description().starts_with("Could not save"));
    assert_eq!(names(&profiles), [None, None]);
    // Playing as a guest still works.
    press(&mut profiles, &[Input::Back, Input::Back, Input::Down]);
    assert_eq!(
        press(&mut profiles, &[Input::Confirm, Input::Confirm]),
        Some(Closed::Answered)
    );
    std::fs::remove_file(folder.path()).unwrap();
}
