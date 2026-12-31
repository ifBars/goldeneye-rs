use super::*;
use crate::versus::{Listed, MatchSetup, Mode, VersusMap};

fn setup_page() -> State {
    let mut state = State::new(false);
    open(&mut state, 4, Screen::Multiplayer);
    assert_eq!(state.items()[0].label, "Split Screen");
    open(&mut state, 0, Screen::SplitScreenSetup);
    state
}

fn started(state: &mut State) -> MatchSetup {
    match state.take_command() {
        Some(Command::SplitScreen(_, setup)) => setup,
        other => panic!("no split screen: {other:?}"),
    }
}

#[test]
fn a_match_starts_once_and_leaving_it_returns_to_its_setup() {
    let mut state = setup_page();
    assert_eq!(state.input(Input::Confirm), Effect::Accept);
    assert_eq!(started(&mut state), MatchSetup::default());
    assert_eq!(state.input(Input::Confirm), Effect::None);
    assert_eq!(state.input(Input::Reset), Effect::None);
    assert_eq!(state.take_command(), None);
    assert_eq!(state.input(Input::Back), Effect::Back);
    assert_eq!(state.screen(), Screen::SplitScreenSetup);
    assert_eq!(state.input(Input::Down), Effect::Navigate);
    assert_eq!(state.input(Input::Left), Effect::Adjust);
    assert_eq!(state.input(Input::Up), Effect::Navigate);
    assert_eq!(state.input(Input::Confirm), Effect::Accept);
    assert_eq!(started(&mut state).map, VersusMap::Station);
    state.input(Input::Back);
    assert_eq!(state.input(Input::Back), Effect::Back);
    assert_eq!(state.screen(), Screen::Multiplayer);
}

#[test]
fn rows_show_the_choices_and_the_mode_swaps_score_for_lives() {
    let mut state = setup_page();
    let rows = |state: &State| -> Vec<_> {
        let items = state.items().into_iter();
        items
            .map(|item| (item.label, item.choice.unwrap_or_default()))
            .collect()
    };
    let row = |label, choice: &str| (label, choice.to_owned());
    let mut expected = vec![
        row("Start Match", ""),
        row("Map", "Facility"),
        row("Game Mode", "Conflict"),
        row("Score Limit", "10"),
        row("Time Limit", "10 minutes"),
        row("Screen Split", "Top / Bottom"),
        row("Radar", "Always"),
    ];
    assert_eq!(rows(&state), expected);
    assert!(state.select_index(2));
    // Confirming a choice moves it on, as a mouse click does.
    assert_eq!(state.input(Input::Confirm), Effect::Adjust);
    assert_eq!(state.match_setup().mode, Mode::YouOnlyLiveTwice);
    expected[2] = row("Game Mode", "You Only Live Twice");
    expected[3] = row("Lives", "2");
    assert_eq!(rows(&state), expected);
    assert_eq!(state.input(Input::Reset), Effect::Adjust);
    assert_eq!(state.match_setup(), &MatchSetup::default());
}

#[test]
fn each_player_picks_from_the_characters_the_host_offers() {
    let mut state = setup_page();
    assert_eq!(state.items().len(), 7);
    let character = |key, name: &str| Listed {
        key,
        name: name.to_owned(),
    };
    let [first, second] = MatchSetup::default().characters;
    let list = vec![
        character(5, "Five"),
        character(second, "Second"),
        character(first, "First"),
    ];
    state.set_characters(list);
    assert_eq!(state.items().len(), 8);
    open(&mut state, 7, Screen::SplitScreenPlayers);
    let shown = |state: &State| -> Vec<_> {
        let items = state.items().into_iter();
        items.filter_map(|item| item.choice).collect()
    };
    assert_eq!(shown(&state), ["First", "Second"]);
    assert_eq!(state.input(Input::Right), Effect::Adjust);
    assert_eq!(state.input(Input::Down), Effect::Navigate);
    assert_eq!(state.input(Input::Left), Effect::Adjust);
    // The second player passes over the first one's pick.
    assert_eq!(shown(&state), ["Five", "First"]);
    assert_eq!(state.input(Input::Back), Effect::Back);
    assert_eq!(state.selected_index(), 7);
    // A pick the list lost falls back to the default.
    state.set_characters(vec![character(first, "First")]);
    assert_eq!(state.match_setup().characters, [first, second]);
}

#[test]
fn a_choice_of_loadouts_needs_two_and_players_can_share_one() {
    let mut state = setup_page();
    let default = MatchSetup::default().loadouts[0];
    let loadout = |key, name: &str| Listed {
        key,
        name: name.to_owned(),
    };
    state.set_loadouts(vec![loadout(default, "First")]);
    assert_eq!(state.items().len(), 7);
    state.set_loadouts(vec![loadout(default, "First"), loadout(7, "Second")]);
    open(&mut state, 7, Screen::SplitScreenPlayers);
    let labels: Vec<_> = state.items().iter().map(|item| item.label).collect();
    assert_eq!(labels, ["Player 1 Loadout", "Player 2 Loadout"]);
    assert_eq!(state.input(Input::Right), Effect::Adjust);
    assert_eq!(state.items()[0].choice.as_deref(), Some("Second"));
    assert_eq!(state.input(Input::Down), Effect::Navigate);
    assert_eq!(state.input(Input::Left), Effect::Adjust);
    assert_eq!(state.match_setup().loadouts, [7, 7]);
    // A list that could not be read keeps the picks; one without them does not.
    state.set_loadouts(Vec::new());
    assert_eq!(state.match_setup().loadouts, [7, 7]);
    state.set_loadouts(vec![loadout(3, "Third"), loadout(default, "First")]);
    assert_eq!(state.match_setup().loadouts, [default; 2]);
    state.set_loadouts(vec![loadout(3, "Third")]);
    assert_eq!(state.match_setup().loadouts, [3, 3]);
}
