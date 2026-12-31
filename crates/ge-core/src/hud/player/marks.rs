//! Marks around the centre that point at whoever hurt the player.

const MARK_SECONDS: f32 = 2.;
const MARKS: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DamageMark {
    /// World heading toward the attacker, so the mark stays put as the player
    /// turns.
    pub heading: f32,
    pub opacity: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(super) struct Marks([Option<(f32, f32)>; MARKS]);

impl Marks {
    /// A hit that finds no free mark is not shown.
    pub fn step(&mut self, hurt_from: &[f32], seconds: f32) {
        for mark in &mut self.0 {
            *mark = mark
                .map(|(heading, left)| (heading, left - seconds))
                .filter(|(_, left)| *left > 0.);
        }
        for heading in hurt_from {
            if let Some(free) = self.0.iter_mut().find(|mark| mark.is_none()) {
                *free = Some((*heading, MARK_SECONDS));
            }
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = DamageMark> + '_ {
        self.0.iter().flatten().map(|(heading, left)| DamageMark {
            heading: *heading,
            opacity: left / MARK_SECONDS,
        })
    }
}
