//! Who eliminated whom.

/// Lines shown at once in half of a split screen.
pub const MESSAGE_LINES: usize = 4;
const MESSAGE_SECONDS: f32 = 5.;
const FADE_SECONDS: f32 = 1.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Kill {
    /// `None` for a suicide.
    pub killer: Option<usize>,
    pub victim: usize,
}

/// The newest message comes last.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(super) struct Messages([Option<(Kill, f32)>; MESSAGE_LINES]);

impl Messages {
    pub fn step(&mut self, kills: &[Kill], seconds: f32) {
        for message in &mut self.0 {
            *message = message
                .map(|(kill, left)| (kill, left - seconds))
                .filter(|(_, left)| *left > 0.);
        }
        for kill in kills {
            self.0.rotate_left(1);
            self.0[MESSAGE_LINES - 1] = Some((*kill, MESSAGE_SECONDS));
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = (Kill, f32)> + '_ {
        self.0
            .iter()
            .flatten()
            .map(|(kill, left)| (*kill, (left / FADE_SECONDS).min(1.)))
    }
}
