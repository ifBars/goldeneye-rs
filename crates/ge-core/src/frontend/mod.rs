//! Pure frontend navigation and settings. Device input, persistence, assets and
//! rendering belong to the host app. The menu tree follows the supplied Wii
//! definitions; unavailable gameplay and controller actions remain explicit.
mod model;
mod screens;
pub mod settings;

use crate::versus::{Listed, MatchSetup};
pub use model::{Action, Command, Effect, Input, Item, Screen};
use serde::Serialize;
pub use settings::{Setting, Settings};
use std::borrow::Cow;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct State {
    screen: Screen,
    selected: usize,
    has_save: bool,
    settings: Settings,
    match_setup: MatchSetup,
    #[serde(skip)]
    characters: Vec<Listed>,
    #[serde(skip)]
    loadouts: Vec<Listed>,
    // Navigation records selections at every depth, including unavailable pages.
    parents: Vec<(Screen, usize)>,
    /// Ephemeral host work is neither persisted menu state nor audio metadata.
    #[serde(skip)]
    command: Option<Command>,
    /// Taking a command must not re-arm a held/repeated confirmation. Returning
    /// through Back explicitly cancels the page and permits a fresh selection.
    #[serde(skip)]
    command_submitted: bool,
}

impl State {
    /// Save availability is explicit supplied state, never an inferred save file.
    pub fn new(has_save: bool) -> Self {
        Self::with_settings(has_save, Settings::default())
    }

    pub fn with_settings(has_save: bool, settings: Settings) -> Self {
        Self {
            screen: Screen::MainMenu,
            selected: 0,
            has_save,
            settings,
            match_setup: MatchSetup::default(),
            characters: Vec::new(),
            loadouts: Vec::new(),
            parents: Vec::new(),
            command: None,
            command_submitted: false,
        }
    }

    pub fn screen(&self) -> Screen {
        self.screen
    }

    pub fn selected_index(&self) -> usize {
        self.selected
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// What a split-screen match would be played with.
    pub fn match_setup(&self) -> &MatchSetup {
        &self.match_setup
    }

    pub fn set_match_setup(&mut self, setup: MatchSetup) {
        self.match_setup = setup;
    }

    /// The characters on offer. Without any, there is no row for them.
    pub fn set_characters(&mut self, characters: Vec<Listed>) {
        self.match_setup.keep_characters_from(&characters);
        self.characters = characters;
    }

    /// The loadouts on offer. Fewer than two leave nothing to choose, so there
    /// is no row for them.
    pub fn set_loadouts(&mut self, loadouts: Vec<Listed>) {
        self.match_setup.keep_loadouts_from(&loadouts);
        self.loadouts = loadouts;
    }

    fn actions(&self) -> Cow<'static, [Action]> {
        let (characters, loadouts) = (!self.characters.is_empty(), self.loadouts.len() > 1);
        match self.screen {
            Screen::SplitScreenSetup => {
                let players = characters || loadouts;
                screens::split_screen_setup(self.match_setup.mode, players).into()
            }
            Screen::SplitScreenPlayers => {
                screens::split_screen_players(characters, loadouts).into()
            }
            screen => screens::actions(screen).into(),
        }
    }

    fn choice(&self, action: Action) -> Option<String> {
        let name = |list: &[Listed], keys: [u32; 2], player: usize| {
            let key = *keys.get(player)?;
            let listed = list.iter().find(|one| one.key == key);
            Some(listed.map_or_else(String::new, |one| one.name.clone()))
        };
        let setup = &self.match_setup;
        match action {
            Action::MatchChoice(choice) => Some(setup.value(choice)),
            Action::PlayerCharacter(player) => name(&self.characters, setup.characters, player),
            Action::PlayerLoadout(player) => name(&self.loadouts, setup.loadouts, player),
            _ => None,
        }
    }

    pub fn title(&self) -> &'static str {
        self.screen.title()
    }

    pub fn description(&self) -> &'static str {
        self.actions()
            .get(self.selected)
            .map_or("", |action| action.description())
    }

    /// Drain at most one accepted request. Repeated input stays latched until
    /// Back leaves the difficulty page, even after the host consumes this work.
    pub fn take_command(&mut self) -> Option<Command> {
        self.command.take()
    }

    /// Pages contain at most eight rows; values are current settings, not cached
    /// copies that can diverge from audio/display application in the host.
    pub fn items(&self) -> Vec<Item> {
        self.actions()
            .iter()
            .map(|&action| Item {
                action,
                label: action.label(),
                description: action.description(),
                enabled: !self.command_submitted
                    && (action != Action::ContinueGame || self.has_save),
                value: action.setting().map(|setting| self.settings.value(setting)),
                choice: self.choice(action),
            })
            .collect()
    }

    /// Host pointer adaptation. Re-selecting a valid row succeeds; callers can
    /// compare the previous index to avoid a repeated hover sound.
    pub fn select_index(&mut self, index: usize) -> bool {
        if self.command_submitted {
            return false;
        }
        let Some(&action) = self.actions().get(index) else {
            return false;
        };
        if action == Action::ContinueGame && !self.has_save {
            return false;
        }
        self.selected = index;
        true
    }

    pub fn input(&mut self, input: Input) -> Effect {
        if input == Input::Reset {
            let changed = match self.screen {
                Screen::SoundSettings => self.settings.reset_sound(),
                Screen::ScreenSettings => self.settings.reset_screen(),
                Screen::SplitScreenSetup if !self.command_submitted => {
                    let old = std::mem::take(&mut self.match_setup);
                    old != self.match_setup
                }
                _ => false,
            };
            return if changed {
                Effect::Adjust
            } else {
                Effect::None
            };
        }
        // Leaving a match returns to its setup, ready for the next one.
        if input == Input::Back && self.command_submitted && self.screen == Screen::SplitScreenSetup
        {
            self.command = None;
            self.command_submitted = false;
            return Effect::Back;
        }
        if input == Input::Back {
            return if let Some((screen, selected)) = self.parents.pop() {
                self.command = None;
                self.command_submitted = false;
                self.screen = screen;
                self.selected = selected;
                Effect::Back
            } else {
                Effect::None
            };
        }
        if self.command_submitted {
            return Effect::None;
        }
        let actions = self.actions();
        let Some(&action) = actions.get(self.selected) else {
            return Effect::None;
        };
        match input {
            Input::Up | Input::Down => {
                let previous = self.selected;
                for _ in 0..actions.len() {
                    self.selected = if input == Input::Up {
                        (self.selected + actions.len() - 1) % actions.len()
                    } else {
                        (self.selected + 1) % actions.len()
                    };
                    if actions[self.selected] != Action::ContinueGame || self.has_save {
                        break;
                    }
                }
                if self.selected == previous {
                    Effect::None
                } else {
                    Effect::Navigate
                }
            }
            Input::Left | Input::Right => {
                if let Some(effect) = self.adjust_match(action, input == Input::Right, false) {
                    return effect;
                }
                let Some(setting) = action.setting() else {
                    return Effect::None;
                };
                let direction = if input == Input::Left { -1 } else { 1 };
                if self.settings.adjust(setting, direction) {
                    Effect::Adjust
                } else {
                    Effect::None
                }
            }
            Input::Confirm => {
                if action.setting().is_some() || (action == Action::ContinueGame && !self.has_save)
                {
                    return Effect::None;
                }
                if self.screen == Screen::NewGameDifficulty {
                    let Some(difficulty) = action.difficulty() else {
                        return Effect::None;
                    };
                    self.command = Some(Command::NewGame(
                        crate::mission::session::NewGameRequest::new(difficulty),
                    ));
                    self.command_submitted = true;
                    return Effect::Accept;
                }
                if let Some(effect) = self.adjust_match(action, true, true) {
                    return effect;
                }
                if action == Action::StartMatch {
                    // Two players have no difficulty choice yet; the level
                    // still needs one to load.
                    self.command = Some(Command::SplitScreen(
                        crate::mission::session::NewGameRequest::new(
                            crate::mission::Difficulty::Agent,
                        ),
                        self.match_setup,
                    ));
                    self.command_submitted = true;
                    return Effect::Accept;
                }
                self.parents.push((self.screen, self.selected));
                self.screen = screens::destination(action);
                self.selected = 0;
                Effect::Accept
            }
            Input::Back | Input::Reset => Effect::None,
        }
    }

    /// `None` when the row is not a match choice.
    fn adjust_match(&mut self, action: Action, forward: bool, wrap: bool) -> Option<Effect> {
        let changed = match action {
            Action::MatchChoice(choice) => self.match_setup.adjust(choice, forward, wrap),
            Action::PlayerCharacter(player) => {
                self.match_setup
                    .adjust_character(player, &self.characters, forward)
            }
            Action::PlayerLoadout(player) => {
                self.match_setup
                    .adjust_loadout(player, &self.loadouts, forward)
            }
            _ => return None,
        };
        Some(if changed {
            Effect::Adjust
        } else {
            Effect::None
        })
    }
}

#[cfg(test)]
mod tests;
