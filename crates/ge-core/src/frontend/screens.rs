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
        // Their rows depend on more; see the functions below.
        Screen::SplitScreenSetup | Screen::SplitScreenPlayers => &[],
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

/// Without `players`, the page for each player has nothing to choose.
pub(super) fn split_screen_setup(mode: Mode, players: bool) -> Vec<Action> {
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
        .chain(players.then_some(Action::MatchPlayers))
        .collect()
}

pub(super) fn split_screen_players(characters: bool, loadouts: bool) -> Vec<Action> {
    (0..2)
        .flat_map(|player| {
            [
                characters.then_some(Action::PlayerCharacter(player)),
                loadouts.then_some(Action::PlayerLoadout(player)),
            ]
        })
        .flatten()
        .collect()
}

pub(super) const fn destination(action: Action) -> Screen {
    match action {
        Action::NewGame => Screen::NewGameDifficulty,
        Action::Multiplayer => Screen::Multiplayer,
        Action::SplitScreen => Screen::SplitScreenSetup,
        Action::MatchPlayers => Screen::SplitScreenPlayers,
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
