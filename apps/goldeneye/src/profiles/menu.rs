//! The host's profile pages: the first-time questions and Select Profile.
//!
//! The original pages and their text are not reconstructed, so the rows and
//! wording are the port's own. The pages are pure: they ask for storage work
//! through [`Command`], and the owner answers by closing them, by opening
//! another page or with [`Menu::set_notice`].
use super::store::Profile;
use crate::gameplay_input::aim::AimStyle;
use ge_core::{
    frontend::{Effect, Input},
    profile::Name,
};

/// Characters Up and Down step through when a name is entered without a
/// keyboard.
const WHEEL: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789 ";

/// The aiming styles offered, with their row label and description.
const STYLES: [(AimStyle, &str, &str); 2] = [
    (
        AimStyle::Original,
        "Wii Pointer",
        "The view turns while you point away from the middle, as on the Wii. A controller plays the same with either choice.",
    ),
    (
        AimStyle::Centred,
        "Centred",
        "The view follows your mouse, like most shooters. A controller plays the same with either choice.",
    ),
];

/// Rows that fit on a page.
pub const VISIBLE_ROWS: usize = 7;

fn style_label(style: AimStyle) -> &'static str {
    STYLES
        .iter()
        .find(|(choice, ..)| *choice == style)
        .map_or(style.label(), |(_, label, _)| label)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// `player` plays as the new profile straight away.
    Create {
        name: Name,
        aim: AimStyle,
        player: Option<usize>,
    },
    /// `profile` `None` plays as a guest. `aim` is saved when present.
    Assign {
        player: usize,
        profile: Option<usize>,
        aim: Option<AimStyle>,
    },
    SetAim(usize, AimStyle),
    Rename(usize, Name),
    Delete(usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Effect(Effect),
    Command(Command),
    /// Back from the first page.
    Leave,
}

/// Whose aiming style the page asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
enum AimFor {
    New(Name),
    Profile(usize),
    Guest,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Page {
    /// First-time question: who is this player?
    Who,
    List,
    Profile(usize),
    /// Renames `target`, or names a new profile.
    Name {
        target: Option<usize>,
        text: String,
    },
    Aim(AimFor),
    Delete(usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub label: String,
    /// A small mark: who uses this, or which choice is saved.
    pub mark: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Menu {
    profiles: Vec<Profile>,
    /// Profile index for each local player; `None` is a guest.
    players: [Option<usize>; 2],
    /// The player being asked, or `None` on Select Profile.
    asking: Option<usize>,
    page: Page,
    cursor: usize,
    /// First row on screen.
    first: usize,
    notice: Option<String>,
}

impl Menu {
    /// The first-time questions for one player.
    pub fn ask(profiles: Vec<Profile>, players: [Option<usize>; 2], player: usize) -> Self {
        Self::new(profiles, players, Some(player), Page::Who)
    }

    /// Select Profile, on `open` when a profile was just changed.
    pub fn list(profiles: Vec<Profile>, players: [Option<usize>; 2], open: Option<usize>) -> Self {
        let page = open.map_or(Page::List, Page::Profile);
        Self::new(profiles, players, None, page)
    }

    fn new(
        profiles: Vec<Profile>,
        players: [Option<usize>; 2],
        asking: Option<usize>,
        page: Page,
    ) -> Self {
        Self {
            profiles,
            players,
            asking,
            page,
            cursor: 0,
            first: 0,
            notice: None,
        }
    }

    /// Shown in place of the description until the next input.
    pub fn set_notice(&mut self, notice: String) {
        self.notice = Some(notice);
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    /// The first row on screen. It moves only when the cursor would leave the
    /// page, so pointing at a row never scrolls it away.
    pub fn first(&self) -> usize {
        self.first
    }

    fn scroll(&mut self) {
        let lowest = (self.cursor + 1).saturating_sub(VISIBLE_ROWS);
        self.first = self.first.clamp(lowest, self.cursor);
    }

    /// The name being entered.
    pub fn entry(&self) -> Option<&str> {
        match &self.page {
            Page::Name { text, .. } => Some(text),
            _ => None,
        }
    }

    pub fn title(&self) -> String {
        let page = match self.page {
            Page::Who => "Who Is Playing?",
            Page::List | Page::Profile(_) => "Select Profile",
            Page::Name { target: None, .. } => "Your Name",
            Page::Name { .. } => "Rename Profile",
            Page::Aim(_) => "Aiming Style",
            Page::Delete(_) => "Delete Profile",
        };
        match self.asking {
            Some(player) => format!("Player {}: {page}", player + 1),
            None => page.into(),
        }
    }

    /// Profiles the player being asked can pick: not the other player's.
    fn free(&self) -> Vec<usize> {
        let other = self.asking.and_then(|player| self.players[1 - player]);
        (0..self.profiles.len())
            .filter(|&index| Some(index) != other)
            .collect()
    }

    fn name(&self, index: usize) -> String {
        self.profiles[index].name.to_string()
    }

    pub fn rows(&self) -> Vec<Row> {
        let row = |label: &str| Row {
            label: label.into(),
            mark: None,
        };
        match &self.page {
            Page::Who => self
                .free()
                .into_iter()
                .map(|index| row(&self.name(index)))
                .chain([row("New Profile"), row("Play as Guest")])
                .collect(),
            Page::List => (0..self.profiles.len())
                .map(|index| Row {
                    label: self.name(index),
                    mark: self
                        .players
                        .iter()
                        .position(|&player| player == Some(index))
                        .map(|player| format!("Player {}", player + 1)),
                })
                .chain([row("New Profile")])
                .collect(),
            &Page::Profile(index) => {
                let play = |player: usize| {
                    row(&if self.players[player] == Some(index) {
                        format!("Stop Playing as Player {}", player + 1)
                    } else {
                        format!("Play as Player {}", player + 1)
                    })
                };
                let aim = Row {
                    label: "Aiming Style".into(),
                    mark: self.profiles[index]
                        .aim
                        .map(|style| style_label(style).into()),
                };
                vec![play(0), play(1), aim, row("Rename"), row("Delete")]
            }
            Page::Name { .. } => Vec::new(),
            Page::Aim(_) => STYLES.iter().map(|(_, label, _)| row(label)).collect(),
            Page::Delete(_) => vec![row("Keep"), row("Delete")],
        }
    }

    pub fn description(&self) -> String {
        if let Some(notice) = &self.notice {
            return notice.clone();
        }
        let text = match &self.page {
            Page::Who => match self.cursor.checked_sub(self.free().len()) {
                None => "Play with this profile.",
                Some(0) => "Save your name and settings on this PC.",
                Some(_) => "Play without a name. You can make a profile later in Select Profile.",
            },
            Page::List if self.cursor < self.profiles.len() => "Use or change this profile.",
            Page::List => "Save a name and settings on this PC.",
            Page::Profile(index) => return format!("Profile: {}", self.name(*index)),
            Page::Name { .. } => {
                "Type a name, or use a controller: Up and Down change the letter, Right adds one, Left removes one."
            }
            Page::Aim(_) => STYLES[self.cursor].2,
            Page::Delete(index) => return format!("Delete {} for good?", self.name(*index)),
        };
        text.into()
    }

    /// Host pointer adaptation, like `frontend::State::select_index`.
    pub fn select_index(&mut self, index: usize) -> bool {
        let valid = index < self.rows().len();
        if valid && index != self.cursor {
            self.cursor = index;
            self.scroll();
            self.notice = None;
        }
        valid
    }

    /// Adds a typed character. The host filters characters its font lacks.
    /// Returns whether the name changed.
    pub fn type_char(&mut self, character: char) -> bool {
        self.notice = None;
        let Page::Name { text, .. } = &mut self.page else {
            return false;
        };
        if character.is_control()
            || text.encode_utf16().count() + character.len_utf16() >= Name::CAPACITY
        {
            return false;
        }
        text.push(character);
        true
    }

    /// Removes the last character of the name being entered.
    pub fn erase(&mut self) -> bool {
        self.notice = None;
        match &mut self.page {
            Page::Name { text, .. } => text.pop().is_some(),
            _ => false,
        }
    }

    pub fn input(&mut self, input: Input) -> Outcome {
        self.notice = None;
        if input == Input::Back {
            return self.back();
        }
        if matches!(self.page, Page::Name { .. }) {
            return self.name_input(input);
        }
        let rows = self.rows().len();
        match input {
            Input::Up | Input::Down => {
                let previous = self.cursor;
                let step = if input == Input::Up { rows - 1 } else { 1 };
                self.cursor = (previous + step) % rows;
                self.scroll();
                Outcome::Effect(if self.cursor == previous {
                    Effect::None
                } else {
                    Effect::Navigate
                })
            }
            Input::Confirm => self.confirm(),
            _ => Outcome::Effect(Effect::None),
        }
    }

    fn open(&mut self, page: Page, cursor: usize) {
        self.page = page;
        self.cursor = cursor;
        self.scroll();
        self.notice = None;
    }

    /// The page a flow for a new player or profile started from.
    fn start(&self) -> Page {
        match self.asking {
            Some(_) => Page::Who,
            None => Page::List,
        }
    }

    fn back(&mut self) -> Outcome {
        let new_row = match self.asking {
            Some(_) => self.free().len(),
            None => self.profiles.len(),
        };
        match self.page.clone() {
            Page::Who | Page::List => return Outcome::Leave,
            Page::Profile(index) => self.open(Page::List, index),
            Page::Name { target: None, .. } => self.open(self.start(), new_row),
            Page::Name {
                target: Some(index),
                ..
            } => self.open(Page::Profile(index), 3),
            Page::Aim(AimFor::New(name)) => {
                let text = name.to_string();
                self.open(Page::Name { target: None, text }, 0);
            }
            Page::Aim(AimFor::Guest) => self.open(Page::Who, new_row + 1),
            Page::Aim(AimFor::Profile(index)) => match self.asking {
                Some(_) => {
                    let row = self.free().iter().position(|&free| free == index);
                    self.open(Page::Who, row.unwrap_or(0));
                }
                None => self.open(Page::Profile(index), 2),
            },
            Page::Delete(index) => self.open(Page::Profile(index), 4),
        }
        Outcome::Effect(Effect::Back)
    }

    fn confirm(&mut self) -> Outcome {
        let cursor = self.cursor;
        let new_name = Page::Name {
            target: None,
            text: String::new(),
        };
        match self.page.clone() {
            Page::Who => {
                let free = self.free();
                match free.get(cursor) {
                    Some(&index) if self.profiles[index].aim.is_none() => {
                        self.open(Page::Aim(AimFor::Profile(index)), 0);
                    }
                    Some(&index) => return self.assign(Some(index), None),
                    None if cursor == free.len() => self.open(new_name, 0),
                    None => self.open(Page::Aim(AimFor::Guest), 0),
                }
            }
            Page::List if cursor < self.profiles.len() => self.open(Page::Profile(cursor), 0),
            Page::List => self.open(new_name, 0),
            Page::Profile(index) => match cursor {
                0 | 1 => {
                    let stop = self.players[cursor] == Some(index);
                    return Outcome::Command(Command::Assign {
                        player: cursor,
                        profile: (!stop).then_some(index),
                        aim: None,
                    });
                }
                2 => {
                    let saved = STYLES
                        .iter()
                        .position(|(style, ..)| Some(*style) == self.profiles[index].aim);
                    self.open(Page::Aim(AimFor::Profile(index)), saved.unwrap_or(0));
                }
                3 => {
                    let page = Page::Name {
                        target: Some(index),
                        text: self.name(index),
                    };
                    self.open(page, 0);
                }
                _ => self.open(Page::Delete(index), 0),
            },
            Page::Aim(target) => {
                let aim = STYLES[cursor].0;
                return match (target, self.asking) {
                    (AimFor::New(name), player) => {
                        Outcome::Command(Command::Create { name, aim, player })
                    }
                    (AimFor::Guest, _) => self.assign(None, Some(aim)),
                    (AimFor::Profile(index), Some(_)) => self.assign(Some(index), Some(aim)),
                    (AimFor::Profile(index), None) => Outcome::Command(Command::SetAim(index, aim)),
                };
            }
            Page::Delete(_) if cursor == 0 => return self.back(),
            Page::Delete(index) => return Outcome::Command(Command::Delete(index)),
            Page::Name { .. } => return Outcome::Effect(Effect::None),
        }
        Outcome::Effect(Effect::Accept)
    }

    fn assign(&self, profile: Option<usize>, aim: Option<AimStyle>) -> Outcome {
        Outcome::Command(Command::Assign {
            player: self.asking.unwrap_or(0),
            profile,
            aim,
        })
    }

    fn name_input(&mut self, input: Input) -> Outcome {
        let changed = match input {
            Input::Up => self.turn_wheel(1),
            Input::Down => self.turn_wheel(-1),
            Input::Right => {
                let next = match self.entry().and_then(|text| text.chars().last()) {
                    Some(last) if last.is_alphabetic() => 'a',
                    _ => 'A',
                };
                self.type_char(next)
            }
            Input::Left => self.erase(),
            Input::Confirm => return self.submit(),
            Input::Back | Input::Reset => false,
        };
        Outcome::Effect(if changed {
            Effect::Adjust
        } else {
            Effect::None
        })
    }

    /// Steps the last character; an empty name starts at the first letter.
    fn turn_wheel(&mut self, step: isize) -> bool {
        let Page::Name { text, .. } = &mut self.page else {
            return false;
        };
        let wheel: Vec<char> = WHEEL.chars().collect();
        let next = text
            .pop()
            .and_then(|last| wheel.iter().position(|&character| character == last))
            .map_or(0, |at| {
                (at as isize + step).rem_euclid(wheel.len() as isize) as usize
            });
        text.push(wheel[next]);
        true
    }

    fn submit(&mut self) -> Outcome {
        let Page::Name { target, text } = &self.page else {
            return Outcome::Effect(Effect::None);
        };
        let target = *target;
        let text = text.trim();
        let taken = |(index, profile): (usize, &Profile)| {
            Some(index) != target && profile.name.to_string().to_lowercase() == text.to_lowercase()
        };
        let refusal = if text.is_empty() {
            "Enter a name first.".to_owned()
        } else if self.profiles.iter().enumerate().any(taken) {
            format!("There is already a profile named {text}.")
        } else {
            match (Name::new(text), target) {
                (Ok(name), Some(index)) => {
                    return Outcome::Command(Command::Rename(index, name));
                }
                (Ok(name), None) => {
                    self.open(Page::Aim(AimFor::New(name)), 0);
                    return Outcome::Effect(Effect::Accept);
                }
                (Err(error), _) => error.to_string(),
            }
        };
        self.notice = Some(refusal);
        Outcome::Effect(Effect::None)
    }
}

#[cfg(test)]
#[path = "tests/menu.rs"]
mod tests;
