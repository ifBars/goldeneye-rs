//! Rules for the host's Select Profile page. The native app does not open it yet.
//!
//! The original page tree and its text are not reconstructed, so the rows and
//! wording here are the port's own. The page is pure: it asks for storage work
//! through [`Command`], and the host answers with [`Menu::set_profiles`] or
//! [`Menu::set_notice`].
use super::Name;
use crate::frontend::{Effect, Input};

/// Characters Up and Down step through when a name is entered without a
/// keyboard.
const WHEEL: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789 ";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// `None` plays without a profile.
    Select(Option<usize>),
    /// Create a profile and select it.
    Create(Name),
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

#[derive(Debug, Clone, PartialEq, Eq)]
enum Page {
    List,
    Profile(usize),
    /// Renames `target`, or creates a profile.
    Name {
        target: Option<usize>,
        text: String,
    },
    Delete(usize),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Row {
    pub label: String,
    /// This row's profile is the one in use.
    pub active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Menu {
    profiles: Vec<Name>,
    selected: Option<usize>,
    page: Page,
    cursor: usize,
    notice: Option<String>,
}

impl Default for Menu {
    fn default() -> Self {
        Self {
            profiles: Vec::new(),
            selected: None,
            page: Page::List,
            cursor: 0,
            notice: None,
        }
    }
}

impl Menu {
    /// Replaces the stored profiles and returns to the list, on the selected
    /// profile.
    pub fn set_profiles(&mut self, profiles: Vec<Name>, selected: Option<usize>) {
        self.selected = selected.filter(|&index| index < profiles.len());
        self.profiles = profiles;
        self.open(Page::List, self.selected.unwrap_or(0));
    }

    /// Shown in place of the description until the next input.
    pub fn set_notice(&mut self, notice: String) {
        self.notice = Some(notice);
    }

    pub fn selected_name(&self) -> Option<&Name> {
        self.selected.map(|index| &self.profiles[index])
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    /// The name being entered.
    pub fn entry(&self) -> Option<&str> {
        match &self.page {
            Page::Name { text, .. } => Some(text),
            _ => None,
        }
    }

    pub fn title(&self) -> &'static str {
        match self.page {
            Page::List | Page::Profile(_) => "Select Profile",
            Page::Name { target: None, .. } => "New Profile",
            Page::Name { .. } => "Rename Profile",
            Page::Delete(_) => "Delete Profile",
        }
    }

    pub fn rows(&self) -> Vec<Row> {
        let row = |label: &str| Row {
            label: label.into(),
            active: false,
        };
        match &self.page {
            Page::List => {
                let mut rows: Vec<Row> = self
                    .profiles
                    .iter()
                    .enumerate()
                    .map(|(index, name)| Row {
                        label: name.to_string(),
                        active: self.selected == Some(index),
                    })
                    .collect();
                rows.push(row("New Profile"));
                if self.selected.is_some() {
                    rows.push(row("Play Without a Profile"));
                }
                rows
            }
            Page::Profile(_) => vec![row("Use This Profile"), row("Rename"), row("Delete")],
            Page::Name { .. } => Vec::new(),
            Page::Delete(_) => vec![row("Keep"), row("Delete")],
        }
    }

    pub fn description(&self) -> String {
        if let Some(notice) = &self.notice {
            return notice.clone();
        }
        match &self.page {
            Page::List if self.cursor < self.profiles.len() => {
                "Use, rename or delete this profile.".into()
            }
            Page::List if self.cursor == self.profiles.len() => {
                "Create a profile with its own name and controls.".into()
            }
            Page::List => "Play as a guest with the shared controls.".into(),
            Page::Profile(index) => format!("Profile: {}", self.profiles[*index]),
            Page::Name { .. } => {
                "Type a name. On a gamepad, Up and Down change the letter, Right adds one and Left removes one."
                    .into()
            }
            Page::Delete(index) => {
                format!("Delete {} for good?", self.profiles[*index])
            }
        }
    }

    /// Host pointer adaptation, like `frontend::State::select_index`.
    pub fn select_index(&mut self, index: usize) -> bool {
        let valid = index < self.rows().len();
        if valid && index != self.cursor {
            self.cursor = index;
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
        self.notice = None;
    }

    fn back(&mut self) -> Outcome {
        match self.page {
            Page::List => return Outcome::Leave,
            Page::Profile(index) => self.open(Page::List, index),
            Page::Name { target: None, .. } => self.open(Page::List, self.profiles.len()),
            Page::Name {
                target: Some(index),
                ..
            } => self.open(Page::Profile(index), 1),
            Page::Delete(index) => self.open(Page::Profile(index), 2),
        }
        Outcome::Effect(Effect::Back)
    }

    fn confirm(&mut self) -> Outcome {
        match (&self.page, self.cursor) {
            (Page::List, cursor) if cursor < self.profiles.len() => {
                self.open(Page::Profile(cursor), 0);
            }
            (Page::List, cursor) if cursor == self.profiles.len() => {
                let text = String::new();
                self.open(Page::Name { target: None, text }, 0);
            }
            (Page::List, _) => return Outcome::Command(Command::Select(None)),
            (&Page::Profile(index), 0) => return Outcome::Command(Command::Select(Some(index))),
            (&Page::Profile(index), 1) => {
                let page = Page::Name {
                    target: Some(index),
                    text: self.profiles[index].to_string(),
                };
                self.open(page, 0);
            }
            (&Page::Profile(index), _) => self.open(Page::Delete(index), 0),
            (&Page::Delete(index), 0) => {
                self.open(Page::Profile(index), 2);
                return Outcome::Effect(Effect::Back);
            }
            (&Page::Delete(index), _) => return Outcome::Command(Command::Delete(index)),
            (Page::Name { .. }, _) => return Outcome::Effect(Effect::None),
        }
        Outcome::Effect(Effect::Accept)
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
        let taken = |(index, name): (usize, &Name)| {
            Some(index) != target && name.to_string().to_lowercase() == text.to_lowercase()
        };
        let refusal = if text.is_empty() {
            "Enter a name first.".to_owned()
        } else if self.profiles.iter().enumerate().any(taken) {
            format!("There is already a profile named {text}.")
        } else {
            match Name::new(text) {
                Ok(name) => {
                    return Outcome::Command(match target {
                        Some(index) => Command::Rename(index, name),
                        None => Command::Create(name),
                    });
                }
                Err(error) => error.to_string(),
            }
        };
        self.notice = Some(refusal);
        Outcome::Effect(Effect::None)
    }
}
