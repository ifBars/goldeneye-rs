//! The host's profile pages: the first-time questions and Select Profile.
//!
//! The original pages and their text are not reconstructed, so the rows and
//! wording are the port's own. The pages are pure: they ask for storage work
//! through [`Command`], and the owner answers by closing them, by opening
//! another page or with [`Menu::set_notice`].
use super::store::{Profile, Settings};
use crate::gameplay_input::{
    aim::{AimStyle, StickSettings},
    bindings::Bindings,
    controls::{Control, Device, Pressed},
};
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

/// Mouse speeds the page offers, in percent.
const MOUSE_PERCENT: [i32; 2] = [10, 500];
const PERCENT_STEP: i32 = 10;

/// Rows that fit on a page.
pub const VISIBLE_ROWS: usize = 7;

fn style_label(style: AimStyle) -> &'static str {
    STYLES
        .iter()
        .find(|(choice, ..)| *choice == style)
        .map_or(style.label(), |(_, label, _)| label)
}

#[derive(Debug, Clone, PartialEq)]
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
    SaveSettings(usize, Settings),
    Rename(usize, Name),
    Delete(usize),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Effect(Effect),
    Command(Command),
    /// Back from the first page.
    Leave,
}

/// Whose aiming style the page asks for. On Select Profile a profile's style is
/// part of the settings being edited.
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
    /// Edits the draft settings of a profile, like the pages below it.
    Controls(usize),
    Bindings(usize, Device),
    /// How the right stick looks around.
    Look(usize),
    /// Waiting for the key or button to bind.
    Listen(usize, Device, Control),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub label: String,
    /// A small mark: who uses this, or which choice is saved.
    pub mark: Option<String>,
    /// Left and Right change the mark.
    pub slider: bool,
}

/// Rows of the Controls page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Setting {
    AimStyle,
    MouseSpeed,
    Bindings(Device),
    Look,
    Reset,
}

/// Rows of the Controller Look page. Speeds name the pair, then the axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Look {
    Hip(usize),
    Aimed(usize),
    Invert,
    Assist,
}

const LOOKS: [(Look, &str); 6] = [
    (Look::Hip(0), "Turn Sideways"),
    (Look::Hip(1), "Turn Up and Down"),
    (Look::Aimed(0), "Aimed Sideways"),
    (Look::Aimed(1), "Aimed Up and Down"),
    (Look::Invert, "Invert Up and Down"),
    (Look::Assist, "Aim Assist"),
];

/// The original menu's stick speeds run from 0.1 to 2, in fortieths.
const LOOK_STEPS: f32 = 40.;
const LOOK_RANGE: [i32; 2] = [4, 80];

const SETTINGS: [Setting; 6] = [
    Setting::AimStyle,
    Setting::MouseSpeed,
    Setting::Bindings(Device::KeyboardMouse),
    Setting::Bindings(Device::Gamepad),
    Setting::Look,
    Setting::Reset,
];

#[derive(Debug, Clone, PartialEq)]
pub struct Menu {
    profiles: Vec<Profile>,
    /// Profile index for each local player; `None` is a guest.
    players: [Option<usize>; 2],
    /// The player being asked, or `None` on Select Profile.
    asking: Option<usize>,
    page: Page,
    /// Controls being edited, saved when their page closes.
    draft: Settings,
    /// What a profile without its own bindings uses.
    shared: Bindings,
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
            draft: Settings::default(),
            shared: Bindings::default(),
            cursor: 0,
            first: 0,
            notice: None,
        }
    }

    pub fn with_shared(mut self, shared: Bindings) -> Self {
        self.shared = shared;
        self
    }

    /// Takes saved changes that did not add, remove or move a profile.
    pub fn refresh(&mut self, profiles: Vec<Profile>) {
        self.profiles = profiles;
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
            Page::Controls(_) => "Controls",
            Page::Bindings(_, Device::KeyboardMouse) => "Keyboard and Mouse",
            Page::Bindings(_, Device::Gamepad) => "Controller Buttons",
            Page::Look(_) => "Controller Look",
            Page::Listen(_, Device::KeyboardMouse, _) => "Press a Key",
            Page::Listen(_, Device::Gamepad, _) => "Press a Button",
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
            slider: false,
        };
        let marked = |label: &str, mark: Option<String>| Row { mark, ..row(label) };
        match &self.page {
            Page::Who => self
                .free()
                .into_iter()
                .map(|index| row(&self.name(index)))
                .chain([row("New Profile"), row("Play as Guest")])
                .collect(),
            Page::List => (0..self.profiles.len())
                .map(|index| {
                    let player = self.players.iter().position(|&held| held == Some(index));
                    marked(
                        &self.name(index),
                        player.map(|player| format!("Player {}", player + 1)),
                    )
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
                vec![
                    play(0),
                    play(1),
                    row("Controls"),
                    row("Rename"),
                    row("Delete"),
                ]
            }
            Page::Name { .. } => Vec::new(),
            Page::Aim(_) => STYLES.iter().map(|(_, label, _)| row(label)).collect(),
            Page::Delete(_) => vec![row("Keep"), row("Delete")],
            Page::Controls(_) => SETTINGS
                .iter()
                .map(|setting| match setting {
                    Setting::AimStyle => marked(
                        "Aiming Style",
                        self.draft.aim_style.map(|style| style_label(style).into()),
                    ),
                    Setting::MouseSpeed => Row {
                        slider: true,
                        ..marked("Mouse Speed", Some(self.mouse_percent().to_string()))
                    },
                    Setting::Bindings(Device::KeyboardMouse) => row("Keyboard and Mouse"),
                    Setting::Bindings(Device::Gamepad) => row("Controller Buttons"),
                    Setting::Look => row("Controller Look"),
                    Setting::Reset => row("Reset Controls"),
                })
                .collect(),
            Page::Bindings(_, device) => device
                .controls()
                .iter()
                .map(|control| marked(control.label(), Some(self.bound(*control, *device))))
                .collect(),
            Page::Look(_) => LOOKS
                .iter()
                .map(|&(look, label)| {
                    let mut stick = self.stick();
                    match speed(&mut stick, look) {
                        Some(speed) => Row {
                            slider: true,
                            ..marked(label, Some(format!("{speed:.3}")))
                        },
                        None => {
                            let on = if look == Look::Invert {
                                stick.invert
                            } else {
                                stick.assist
                            };
                            marked(label, Some(if on { "On" } else { "Off" }.into()))
                        }
                    }
                })
                .collect(),
            Page::Listen(_, device, control) => {
                vec![marked(control.label(), Some(self.bound(*control, *device)))]
            }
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
            Page::Controls(_) => match SETTINGS[self.cursor] {
                Setting::AimStyle => "How the mouse aims.",
                Setting::MouseSpeed => {
                    "How fast the mouse aims with the Centred style. 100 is normal. Left and Right change it."
                }
                Setting::Bindings(_) => "Choose what each control uses.",
                Setting::Look => "How a controller's right stick looks around.",
                Setting::Reset => {
                    "Put the speeds, keys and buttons back to normal. Keeps the aiming style."
                }
            },
            Page::Look(_) => match LOOKS[self.cursor].0 {
                Look::Hip(_) => "How fast the right stick turns. Left and Right change it.",
                Look::Aimed(_) => {
                    "How fast the right stick turns while you aim. Left and Right change it."
                }
                Look::Invert => "When on, pushing the right stick up looks down.",
                Look::Assist => "Helps a controller stay on a target.",
            },
            Page::Bindings(..) => {
                "Select a control to change it. If another control uses the same one, they swap."
            }
            Page::Listen(_, Device::KeyboardMouse, _) => {
                "Press a key or mouse button for this control. Esc cancels."
            }
            Page::Listen(_, Device::Gamepad, _) => {
                "Press a controller button for this control. Start or Esc cancels."
            }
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
            Input::Left | Input::Right => self.adjust(input == Input::Right),
            _ => Outcome::Effect(Effect::None),
        }
    }

    fn mouse_percent(&self) -> i32 {
        (self.draft.mouse_speed.unwrap_or(1.) * 100.).round() as i32
    }

    /// Moves a speed to the next step. Normal speed is stored as no choice.
    fn adjust(&mut self, up: bool) -> Outcome {
        if matches!(self.page, Page::Look(_)) {
            return self.adjust_look(up);
        }
        let on_speed =
            matches!(self.page, Page::Controls(_)) && SETTINGS[self.cursor] == Setting::MouseSpeed;
        let percent = self.mouse_percent();
        let [lowest, highest] = MOUSE_PERCENT;
        let next = if up {
            (percent / PERCENT_STEP + 1) * PERCENT_STEP
        } else {
            (percent - 1) / PERCENT_STEP * PERCENT_STEP
        };
        if !on_speed || (up && next > highest) || (!up && next < lowest) {
            return Outcome::Effect(Effect::None);
        }
        self.draft.mouse_speed = (next != 100).then(|| f64::from(next) / 100.);
        Outcome::Effect(Effect::Adjust)
    }

    fn stick(&self) -> StickSettings {
        self.draft.stick.unwrap_or_default()
    }

    /// Moves a speed one step, or flips a switch.
    fn adjust_look(&mut self, up: bool) -> Outcome {
        let mut stick = self.stick();
        let look = LOOKS[self.cursor].0;
        if let Some(speed) = speed(&mut stick, look) {
            // A hand-edited speed between two steps moves to the nearer one that way.
            let at = *speed * LOOK_STEPS;
            let next = if up {
                (at + 0.001).floor() as i32 + 1
            } else {
                (at - 0.001).ceil() as i32 - 1
            };
            if !(LOOK_RANGE[0]..=LOOK_RANGE[1]).contains(&next) {
                return Outcome::Effect(Effect::None);
            }
            *speed = next as f32 / LOOK_STEPS;
        } else if look == Look::Invert {
            stick.invert = !stick.invert;
        } else {
            stick.assist = !stick.assist;
        }
        self.draft.stick = (stick != StickSettings::default()).then_some(stick);
        Outcome::Effect(Effect::Adjust)
    }

    fn bound(&self, control: Control, device: Device) -> String {
        control.bound(self.draft.bindings.as_ref().unwrap_or(&self.shared), device)
    }

    /// The device whose next press should go to [`Menu::bind`]. Until then the
    /// page takes no menu input but Back.
    pub fn listening(&self) -> Option<Device> {
        match self.page {
            Page::Listen(_, device, _) => Some(device),
            _ => None,
        }
    }

    /// Binds the pressed key or button to the control that is waiting.
    pub fn bind(&mut self, pressed: Pressed) -> bool {
        let Page::Listen(index, device, control) = self.page else {
            return false;
        };
        if matches!(pressed, Pressed::Key(_)) != (device == Device::KeyboardMouse) {
            return false;
        }
        let mut bindings = self
            .draft
            .bindings
            .take()
            .unwrap_or_else(|| self.shared.clone());
        control.bind(&mut bindings, pressed);
        self.draft.bindings = (bindings != self.shared).then_some(bindings);
        self.open_control(index, device, control);
        true
    }

    fn open_control(&mut self, index: usize, device: Device, control: Control) {
        let row = device.controls().iter().position(|&row| row == control);
        self.open(Page::Bindings(index, device), row.unwrap_or(0));
    }

    fn open_setting(&mut self, index: usize, setting: Setting) {
        let row = SETTINGS.iter().position(|&row| row == setting);
        self.open(Page::Controls(index), row.unwrap_or(0));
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
                None => self.open_setting(index, Setting::AimStyle),
            },
            Page::Delete(index) => self.open(Page::Profile(index), 4),
            Page::Controls(index) => {
                self.open(Page::Profile(index), 2);
                if self.draft != self.profiles[index].settings {
                    return Outcome::Command(Command::SaveSettings(index, self.draft.clone()));
                }
            }
            Page::Bindings(index, device) => self.open_setting(index, Setting::Bindings(device)),
            Page::Look(index) => self.open_setting(index, Setting::Look),
            Page::Listen(index, device, control) => self.open_control(index, device, control),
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
                    Some(&index) if self.profiles[index].settings.aim_style.is_none() => {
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
                    self.draft = self.profiles[index].settings.clone();
                    self.open(Page::Controls(index), 0);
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
                    (AimFor::Profile(index), None) => {
                        self.draft.aim_style = Some(aim);
                        self.open_setting(index, Setting::AimStyle);
                        Outcome::Effect(Effect::Accept)
                    }
                };
            }
            Page::Delete(_) if cursor == 0 => return self.back(),
            Page::Delete(index) => return Outcome::Command(Command::Delete(index)),
            Page::Controls(index) => match SETTINGS[cursor] {
                Setting::AimStyle => {
                    let saved = STYLES
                        .iter()
                        .position(|(style, ..)| Some(*style) == self.draft.aim_style);
                    self.open(Page::Aim(AimFor::Profile(index)), saved.unwrap_or(0));
                }
                Setting::Bindings(device) => self.open(Page::Bindings(index, device), 0),
                Setting::Look => self.open(Page::Look(index), 0),
                Setting::Reset => {
                    self.draft = Settings {
                        aim_style: self.draft.aim_style,
                        ..Settings::default()
                    };
                    self.notice = Some("Speeds, keys and buttons are back to normal.".into());
                }
                Setting::MouseSpeed => {
                    return Outcome::Effect(Effect::None);
                }
            },
            Page::Bindings(index, device) => {
                self.open(Page::Listen(index, device, device.controls()[cursor]), 0);
            }
            Page::Look(_) if matches!(LOOKS[cursor].0, Look::Invert | Look::Assist) => {
                return self.adjust_look(true);
            }
            Page::Look(_) => return Outcome::Effect(Effect::None),
            Page::Name { .. } | Page::Listen(..) => return Outcome::Effect(Effect::None),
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

/// The speed a row changes; `None` for a switch.
fn speed(stick: &mut StickSettings, look: Look) -> Option<&mut f32> {
    match look {
        Look::Hip(axis) => Some(&mut stick.hip[axis]),
        Look::Aimed(axis) => Some(&mut stick.aimed[axis]),
        Look::Invert | Look::Assist => None,
    }
}

#[cfg(test)]
#[path = "tests/menu.rs"]
mod tests;
