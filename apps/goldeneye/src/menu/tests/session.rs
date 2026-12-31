use super::*;
use crate::profiles::{ProfileOptions, tests::Folder};

fn session(folder: &Folder, interactive: bool) -> Session {
    let options = ProfileOptions {
        profiles_dir: Some(folder.path().into()),
        first_time_questions: false,
    };
    let settings = folder.path().join("frontend-settings.json");
    let profiles = Profiles::open(options, interactive);
    Session::open(Some(settings), saved_setup(folder), Vec::new(), profiles).unwrap()
}

fn saved_setup(folder: &Folder) -> SavedSetup {
    SavedSetup::open(Some(folder.path().join("match.json")))
}

fn steps(session: &mut Session, inputs: &[Input]) {
    for &input in inputs {
        session.step(input);
    }
}

/// Opens Multiplayer, Split Screen and starts with the default setup.
fn choose_split_screen(session: &mut Session) {
    assert_eq!(session.state.screen(), Screen::MainMenu);
    assert!(session.state.select_index(4));
    steps(session, &[Input::Confirm, Input::Confirm, Input::Confirm]);
}

#[test]
fn the_first_split_screen_starts_after_the_second_player_answers() {
    let folder = Folder::new();
    let mut session = session(&folder, true);
    assert!(session.profiles.page().is_some(), "player 1 is asked first");
    steps(&mut session, &[Input::Down, Input::Confirm, Input::Confirm]);
    assert!(session.profiles.page().is_none());
    choose_split_screen(&mut session);
    assert_eq!(session.take_command(), None);
    assert!(session.profiles.page().is_some());
    steps(&mut session, &[Input::Down, Input::Confirm, Input::Confirm]);
    assert!(matches!(
        session.take_command(),
        Some(Command::SplitScreen(..))
    ));
    assert_eq!(session.take_command(), None);
}

#[test]
fn backing_out_of_the_second_players_questions_cancels_the_split_screen() {
    let folder = Folder::new();
    let mut session = session(&folder, true);
    steps(&mut session, &[Input::Back]);
    for _ in 0..2 {
        choose_split_screen(&mut session);
        assert_eq!(session.take_command(), None);
        assert!(session.profiles.page().is_some(), "asked again");
        steps(&mut session, &[Input::Back]);
        assert_eq!(session.take_command(), None);
        assert_eq!(session.state.screen(), Screen::SplitScreenSetup);
        steps(&mut session, &[Input::Back, Input::Back]);
    }
}

#[test]
fn a_scripted_run_starts_a_split_screen_straight_away() {
    let folder = Folder::new();
    let mut session = session(&folder, false);
    choose_split_screen(&mut session);
    assert!(matches!(
        session.take_command(),
        Some(Command::SplitScreen(..))
    ));
}

#[test]
fn select_profile_opens_the_pages_and_back_returns_to_the_menu() {
    let folder = Folder::new();
    let mut session = session(&folder, false);
    steps(&mut session, &[Input::Down, Input::Confirm]);
    assert_eq!(session.state.screen(), Screen::SelectProfile);
    assert!(session.profiles.page().is_some());
    steps(&mut session, &[Input::Back]);
    assert!(session.profiles.page().is_none());
    assert_eq!(session.state.screen(), Screen::MainMenu);
}

#[test]
fn a_changed_match_setup_is_there_the_next_time() {
    let folder = Folder::new();
    let mut first = session(&folder, false);
    assert!(first.state.select_index(4));
    let map = [Input::Confirm, Input::Confirm, Input::Down, Input::Right];
    steps(&mut first, &map);
    first.flush().unwrap();
    let second = session(&folder, false);
    let setup = second.state.match_setup();
    assert_eq!(setup.map, ge_core::versus::VersusMap::Industrial);
}
