//! What the players choose before a split-screen match.
//!
//! The choices, their order and their defaults follow the original's menu for
//! two players, from static reading. Starting on Facility is a native choice;
//! the original's list starts on Archives.
use super::{Radar, Rules, VersusMap};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    #[default]
    Conflict,
    GoldenGun,
    YouOnlyLiveTwice,
}

impl Mode {
    /// The modes on offer. Golden Gun belongs between these two once its rules
    /// exist. The original skips Team Conflict for two players.
    pub const ALL: [Self; 2] = [Self::Conflict, Self::YouOnlyLiveTwice];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Conflict => "Conflict",
            Self::GoldenGun => "Golden Gun",
            Self::YouOnlyLiveTwice => "You Only Live Twice",
        }
    }
}

impl Radar {
    /// One row for the original's two switches, radar and dots always visible.
    pub const ALL: [Self; 3] = [Self::Always, Self::WhileFiring, Self::Off];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Always => "Always",
            Self::WhileFiring => "While Firing",
            Self::Off => "Off",
        }
    }
}

/// How two players share the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SplitLayout {
    #[default]
    TopBottom,
    LeftRight,
}

impl SplitLayout {
    pub const ALL: [Self; 2] = [Self::TopBottom, Self::LeftRight];

    pub const fn label(self) -> &'static str {
        match self {
            Self::TopBottom => "Top / Bottom",
            Self::LeftRight => "Left / Right",
        }
    }
}

/// A character or loadout on offer, as the host read it from the disc.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Listed {
    pub key: u32,
    pub name: String,
}

/// One adjustable row of the setup page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Choice {
    Map,
    Mode,
    ScoreLimit,
    Lives,
    TimeLimit,
    Split,
    Radar,
}

const LIVES: std::ops::RangeInclusive<u8> = 1..=10;
/// `None` hides the clock and never ends the match on time.
const TIME_LIMITS: [Option<u8>; 9] = [
    Some(5),
    Some(10),
    Some(15),
    Some(20),
    Some(25),
    Some(30),
    Some(45),
    Some(60),
    None,
];

fn score_limits() -> Vec<u8> {
    (2..=20).chain((25..=100).step_by(5)).collect()
}

/// Two agents who share one model file. The original starts every player on its
/// first group instead.
const DEFAULT_CHARACTERS: [u32; 2] = [0x4d00_01fe, 0x4d00_01fd];

/// The first in the original's list, on which everyone starts.
const DEFAULT_LOADOUT: u32 = 0x7d09_001f;

/// Missing fields load as their defaults, so that a file saved by an older
/// build still opens. Call [`Self::repaired`] on anything read from outside.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MatchSetup {
    pub map: VersusMap,
    pub mode: Mode,
    pub score_limit: u8,
    pub lives: u8,
    pub time_limit_minutes: Option<u8>,
    pub split: SplitLayout,
    pub radar: Radar,
    /// Each player's character, by its key in the disc's table.
    pub characters: [u32; 2],
    /// Each player's loadout, by its key on the disc.
    pub loadouts: [u32; 2],
}

impl Default for MatchSetup {
    fn default() -> Self {
        Self {
            map: VersusMap::Facility,
            mode: Mode::Conflict,
            score_limit: 10,
            lives: 2,
            time_limit_minutes: Some(10),
            split: SplitLayout::TopBottom,
            radar: Radar::Always,
            characters: DEFAULT_CHARACTERS,
            loadouts: [DEFAULT_LOADOUT; 2],
        }
    }
}

impl MatchSetup {
    /// Replaces a mode or number the menu does not offer with its default.
    pub fn repaired(mut self) -> Self {
        let default = Self::default();
        if !Mode::ALL.contains(&self.mode) {
            self.mode = default.mode;
        }
        if !score_limits().contains(&self.score_limit) {
            self.score_limit = default.score_limit;
        }
        if !LIVES.contains(&self.lives) {
            self.lives = default.lives;
        }
        if !TIME_LIMITS.contains(&self.time_limit_minutes) {
            self.time_limit_minutes = default.time_limit_minutes;
        }
        self
    }

    /// The level a two-player match loads. The original swaps in its own
    /// version of Archives for two players in Conflict, and in no other case.
    pub const fn level(&self) -> u32 {
        match (self.map, self.mode) {
            (VersusMap::Archives, Mode::Conflict) => 0x01a2_0023,
            (map, Mode::GoldenGun) => map.golden_gun_level(),
            (map, _) => map.level(),
        }
    }

    pub fn rules(&self) -> Rules {
        Rules {
            mode: self.mode,
            target_score: i32::from(self.score_limit),
            lives: (self.mode == Mode::YouOnlyLiveTwice).then(|| u32::from(self.lives)),
            time_limit_seconds: self
                .time_limit_minutes
                .map(|minutes| f32::from(minutes) * 60.),
            radar: self.radar,
            ..Rules::DEFAULT
        }
    }

    /// Moves a player's character one place in the list, which goes round. As in
    /// the original, two players cannot be the same character.
    pub fn adjust_character(&mut self, player: usize, list: &[Listed], forward: bool) -> bool {
        let others: Vec<_> = (0..self.characters.len())
            .filter(|&other| other != player)
            .map(|other| self.characters[other])
            .collect();
        let keys = list.iter().map(|character| character.key);
        let free: Vec<_> = keys.filter(|key| !others.contains(key)).collect();
        match self.characters.get_mut(player) {
            Some(key) if !free.is_empty() => step(&free, key, forward, true),
            _ => false,
        }
    }

    /// Moves a player's loadout one place in the list, which goes round.
    pub fn adjust_loadout(&mut self, player: usize, list: &[Listed], forward: bool) -> bool {
        let keys: Vec<_> = list.iter().map(|loadout| loadout.key).collect();
        match self.loadouts.get_mut(player) {
            Some(key) if !keys.is_empty() => step(&keys, key, forward, true),
            _ => false,
        }
    }

    /// Replaces a pick that is not in the list, by the default if that one is.
    /// An empty list could not be read and says nothing about the picks.
    pub fn keep_loadouts_from(&mut self, list: &[Listed]) {
        let listed = |key: u32| list.iter().any(|loadout| loadout.key == key);
        let Some(first) = list.first() else {
            return;
        };
        let other = if listed(DEFAULT_LOADOUT) {
            DEFAULT_LOADOUT
        } else {
            first.key
        };
        for key in &mut self.loadouts {
            if !listed(*key) {
                *key = other;
            }
        }
    }

    /// Goes back to the default characters unless both picks are in the list
    /// and differ. An empty list could not be read and changes nothing.
    pub fn keep_characters_from(&mut self, list: &[Listed]) {
        if list.is_empty() {
            return;
        }
        let listed = |key: &u32| list.iter().any(|character| character.key == *key);
        let [first, second] = &self.characters;
        if first == second || !listed(first) || !listed(second) {
            self.characters = DEFAULT_CHARACTERS;
        }
    }

    pub fn value(&self, choice: Choice) -> String {
        match choice {
            Choice::Map => self.map.label().to_owned(),
            Choice::Mode => self.mode.label().to_owned(),
            Choice::ScoreLimit => self.score_limit.to_string(),
            Choice::Lives => self.lives.to_string(),
            Choice::TimeLimit => self
                .time_limit_minutes
                .map_or_else(|| "Unlimited".to_owned(), |n| format!("{n} minutes")),
            Choice::Split => self.split.label().to_owned(),
            Choice::Radar => self.radar.label().to_owned(),
        }
    }

    /// Moves a choice one place. Names go round; numbers stop at their ends
    /// unless `wrap` is set. Returns whether the choice changed.
    pub fn adjust(&mut self, choice: Choice, forward: bool, wrap: bool) -> bool {
        match choice {
            Choice::Map => step(&VersusMap::ALL, &mut self.map, forward, true),
            Choice::Mode => step(&Mode::ALL, &mut self.mode, forward, true),
            Choice::ScoreLimit => step(&score_limits(), &mut self.score_limit, forward, wrap),
            Choice::Lives => step(&LIVES.collect::<Vec<_>>(), &mut self.lives, forward, wrap),
            Choice::TimeLimit => step(&TIME_LIMITS, &mut self.time_limit_minutes, forward, wrap),
            Choice::Split => step(&SplitLayout::ALL, &mut self.split, forward, true),
            Choice::Radar => step(&Radar::ALL, &mut self.radar, forward, true),
        }
    }
}

fn step<T: Copy + PartialEq>(values: &[T], value: &mut T, forward: bool, wrap: bool) -> bool {
    let last = values.len() - 1;
    let at = values.iter().position(|v| v == value).unwrap_or(0);
    let next = match (forward, at) {
        (true, at) if at == last => {
            if wrap {
                0
            } else {
                last
            }
        }
        (true, at) => at + 1,
        (false, 0) => {
            if wrap {
                last
            } else {
                0
            }
        }
        (false, at) => at - 1,
    };
    let changed = values[next] != *value;
    *value = values[next];
    changed
}

#[cfg(test)]
#[path = "setup_tests.rs"]
mod tests;
