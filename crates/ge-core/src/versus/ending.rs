//! Leaving a match that is over, with the original's times.
use super::MAX_PLAYERS;

/// Continue shows, and counts, from here.
const CONTINUE_SECONDS: f32 = 5.;
/// The match leaves this long after the last player pressed Continue, or by
/// itself at the limit.
const LEAVE_SECONDS: f32 = 1.;
const LIMIT_SECONDS: f32 = 60.;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Choice {
    #[default]
    None,
    Open,
    /// The player pressed Continue and waits for the others.
    Made,
}

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Ending {
    /// Up since Continue showed, so that a held button does not count.
    released: [bool; MAX_PLAYERS],
    made: [bool; MAX_PLAYERS],
    all_made_seconds: Option<f32>,
}

impl Ending {
    pub fn step(
        &mut self,
        players: usize,
        held: &[Option<bool>],
        ended_seconds: f32,
        seconds: f32,
    ) -> bool {
        if ended_seconds >= LIMIT_SECONDS {
            return true;
        }
        if ended_seconds < CONTINUE_SECONDS {
            return false;
        }
        let held = |slot: usize| held.get(slot).copied().flatten();
        for slot in 0..players {
            match held(slot) {
                Some(true) => self.made[slot] |= self.released[slot],
                Some(false) => self.released[slot] = true,
                None => {}
            }
        }
        // Somebody has to press it: two lost controllers do not end the page.
        let all = (0..players).all(|slot| self.made[slot] || held(slot).is_none());
        self.all_made_seconds = if all && self.made.contains(&true) {
            Some(self.all_made_seconds.map_or(0., |waited| waited + seconds))
        } else {
            None
        };
        self.all_made_seconds
            .is_some_and(|waited| waited >= LEAVE_SECONDS)
    }

    pub fn choice(&self, slot: usize, over: bool, ended_seconds: f32) -> Choice {
        if !over || ended_seconds < CONTINUE_SECONDS {
            Choice::None
        } else if self.made[slot] {
            Choice::Made
        } else {
            Choice::Open
        }
    }
}

#[cfg(test)]
#[path = "ending_tests.rs"]
mod tests;
