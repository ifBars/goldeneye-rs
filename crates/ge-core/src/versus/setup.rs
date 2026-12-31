//! What the players choose before a split-screen match.
//!
//! The choices, their order and their defaults follow the original's menu for
//! two players, from static reading. Starting on Facility is a native choice;
//! the original's list starts on Archives.
use super::{Radar, Rules, VersusMap};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Conflict,
    YouOnlyLiveTwice,
}

impl Mode {
    /// Golden Gun belongs between these two; its rules are not built yet. The
    /// original skips Team Conflict for two players.
    pub const ALL: [Self; 2] = [Self::Conflict, Self::YouOnlyLiveTwice];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Conflict => "Conflict",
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
        }
    }
}

impl MatchSetup {
    /// Replaces any number the menu does not offer with its default.
    pub fn repaired(mut self) -> Self {
        let default = Self::default();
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
            (map, _) => map.level(),
        }
    }

    pub fn rules(&self) -> Rules {
        Rules {
            target_score: i32::from(self.score_limit),
            lives: (self.mode == Mode::YouOnlyLiveTwice).then(|| u32::from(self.lives)),
            time_limit_seconds: self
                .time_limit_minutes
                .map(|minutes| f32::from(minutes) * 60.),
            radar: self.radar,
            ..Rules::DEFAULT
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
