//! Source row order from SJBE52 r0 menu definitions. Visual coordinates,
//! controller bindings and save-conditioned availability remain separate work.
use super::{Action, Screen};
use crate::versus::{Choice, Mode};

pub(super) fn actions(screen: Screen) -> &'static [Action] {
    match screen {
        Screen::MainMenu => &[
            Action::NewGame,
            Action::ContinueGame,
            Action::SelectProfile,
            Action::MissionSelect,
            Action::Multiplayer,
            Action::Options,
            Action::Extras,
        ],
        // Tutorial-specific page 7d000110 omits menu1c's Time Trial branch.
        Screen::NewGameDifficulty => &[
            Action::Operative,
            Action::Agent,
            Action::DoubleOSeven,
            Action::Classic,
        ],
        // Host pages, not source menus.
        Screen::Multiplayer => &[Action::SplitScreen],
        // Its rows depend on the choices; see `split_screen_setup`.
        Screen::SplitScreenSetup => &[],
        Screen::SplitScreenCharacters => &[Action::PlayerCharacter(0), Action::PlayerCharacter(1)],
        Screen::Options => &[
            Action::ControlSettings,
            Action::ScreenSettings,
            Action::SoundSettings,
        ],
        Screen::ControlSettings => &[
            Action::ButtonLayout,
            Action::WiiRemotePresets,
            Action::ControllerSettings,
            Action::AdsSnap,
        ],
        Screen::ScreenSettings => &[Action::Brightness],
        Screen::SoundSettings => &[
            Action::MusicVolume,
            Action::SoundVolume,
            Action::DialogVolume,
        ],
        Screen::Extras => &[Action::Credits, Action::CheatCodes],
        Screen::Credits | Screen::SelectProfile | Screen::Unavailable(_) => &[],
    }
}

/// The characters row needs a list to choose from.
pub(super) fn split_screen_setup(mode: Mode, characters: bool) -> Vec<Action> {
    let limit = match mode {
        Mode::Conflict | Mode::GoldenGun => Choice::ScoreLimit,
        Mode::YouOnlyLiveTwice => Choice::Lives,
    };
    let choices = [
        Choice::Map,
        Choice::Mode,
        limit,
        Choice::TimeLimit,
        Choice::Split,
        Choice::Radar,
    ];
    std::iter::once(Action::StartMatch)
        .chain(choices.map(Action::MatchChoice))
        .chain(characters.then_some(Action::MatchCharacters))
        .collect()
}

pub(super) const fn destination(action: Action) -> Screen {
    match action {
        Action::NewGame => Screen::NewGameDifficulty,
        Action::Multiplayer => Screen::Multiplayer,
        Action::SplitScreen => Screen::SplitScreenSetup,
        Action::MatchCharacters => Screen::SplitScreenCharacters,
        Action::Options => Screen::Options,
        Action::ControlSettings => Screen::ControlSettings,
        Action::ScreenSettings => Screen::ScreenSettings,
        Action::SoundSettings => Screen::SoundSettings,
        Action::Extras => Screen::Extras,
        Action::Credits => Screen::Credits,
        Action::SelectProfile => Screen::SelectProfile,
        _ => Screen::Unavailable(action),
    }
}
