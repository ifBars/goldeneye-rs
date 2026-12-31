//! Source row order from SJBE52 r0 menu definitions. Visual coordinates,
//! controller bindings and save-conditioned availability remain separate work.
use super::{Action, Screen};
use crate::versus::{Choice, Mode};

/// `mode` is the split-screen mode, which decides one row of its page.
pub(super) fn actions(screen: Screen, mode: Mode) -> &'static [Action] {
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
        Screen::SplitScreenSetup => match mode {
            Mode::Conflict => &[
                Action::StartMatch,
                Action::MatchChoice(Choice::Map),
                Action::MatchChoice(Choice::Mode),
                Action::MatchChoice(Choice::ScoreLimit),
                Action::MatchChoice(Choice::TimeLimit),
                Action::MatchChoice(Choice::Split),
                Action::MatchChoice(Choice::Radar),
            ],
            Mode::YouOnlyLiveTwice => &[
                Action::StartMatch,
                Action::MatchChoice(Choice::Map),
                Action::MatchChoice(Choice::Mode),
                Action::MatchChoice(Choice::Lives),
                Action::MatchChoice(Choice::TimeLimit),
                Action::MatchChoice(Choice::Split),
                Action::MatchChoice(Choice::Radar),
            ],
        },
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

pub(super) const fn destination(action: Action) -> Screen {
    match action {
        Action::NewGame => Screen::NewGameDifficulty,
        Action::Multiplayer => Screen::Multiplayer,
        Action::SplitScreen => Screen::SplitScreenSetup,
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
