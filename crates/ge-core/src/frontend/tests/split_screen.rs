use super::*;
use crate::versus::VersusMap;

#[test]
fn a_map_starts_once_and_back_allows_another() {
    let mut state = State::new(false);
    open(&mut state, 4, Screen::Multiplayer);
    assert_eq!(state.items()[0].label, "Split Screen");
    open(&mut state, 0, Screen::SplitScreenMap);
    let labels: Vec<_> = state.items().iter().map(|item| item.label).collect();
    assert_eq!(labels, ["Facility", "Railyard", "Statue Park", "Archives"]);
    assert_eq!(state.input(Input::Down), Effect::Navigate);
    assert_eq!(state.input(Input::Confirm), Effect::Accept);
    assert_eq!(state.screen(), Screen::SplitScreenMap);
    assert!(matches!(
        state.take_command(),
        Some(Command::SplitScreen(_, VersusMap::Railyard))
    ));
    assert_eq!(state.input(Input::Confirm), Effect::None);
    assert_eq!(state.take_command(), None);
    assert_eq!(state.input(Input::Back), Effect::Back);
    assert_eq!(state.screen(), Screen::Multiplayer);
    open(&mut state, 0, Screen::SplitScreenMap);
    assert_eq!(state.input(Input::Confirm), Effect::Accept);
    assert!(matches!(
        state.take_command(),
        Some(Command::SplitScreen(_, VersusMap::Facility))
    ));
}
