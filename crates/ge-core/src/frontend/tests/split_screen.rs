use super::*;

#[test]
fn split_screen_starts_once_and_back_allows_another() {
    let mut state = State::new(false);
    open(&mut state, 4, Screen::Multiplayer);
    assert_eq!(state.items().len(), 1);
    assert_eq!(state.items()[0].label, "Split Screen");
    assert_eq!(state.input(Input::Confirm), Effect::Accept);
    assert_eq!(state.screen(), Screen::Multiplayer);
    assert!(matches!(
        state.take_command(),
        Some(Command::SplitScreen(_))
    ));
    assert_eq!(state.input(Input::Confirm), Effect::None);
    assert_eq!(state.take_command(), None);
    assert_eq!(state.input(Input::Back), Effect::Back);
    assert_eq!(state.screen(), Screen::MainMenu);
    open(&mut state, 4, Screen::Multiplayer);
    assert_eq!(state.input(Input::Confirm), Effect::Accept);
    assert!(state.take_command().is_some());
}
