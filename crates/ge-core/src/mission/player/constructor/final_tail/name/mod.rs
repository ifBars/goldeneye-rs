//! The user-string setter's semantic effects, not a source memory layout.
use anyhow::{Result, ensure};

use super::Step;

/// The destination name and notification receiver are owned by the player.
/// Pending methods must not have written anything.
pub trait NameTarget {
    fn current_name(&mut self) -> Result<Step<&[u16]>>;
    fn write_name(&mut self, name: &[u16]) -> Result<Step<()>>;
    fn has_receiver(&mut self) -> Result<Step<bool>>;
    fn notify(&mut self, event: u8) -> Result<Step<()>>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Compare,
    Write,
    Receiver,
    Notify,
    Done,
    Failed,
}

/// Drives the original distinction between a name update and event delivery.
/// Construct only after the matching user owner supplies a known name; a
/// known empty name is not an unavailable provider.
#[derive(Debug)]
pub struct Application {
    name: Box<[u16]>,
    suppress_notification: bool,
    stage: Stage,
}

impl Application {
    pub fn new(name: &[u16], suppress_notification: bool) -> Result<Self> {
        ensure!(
            name.len() <= usize::from(u16::MAX) && !name.contains(&0),
            "invalid incoming player name"
        );
        Ok(Self {
            name: name.into(),
            suppress_notification,
            stage: if name.is_empty() {
                Stage::Receiver
            } else {
                Stage::Compare
            },
        })
    }

    pub fn advance(&mut self, target: &mut impl NameTarget) -> Result<Step<()>> {
        ensure!(
            self.stage != Stage::Failed,
            "player name application failed"
        );
        let result = self.run(target);
        if result.is_err() {
            self.stage = Stage::Failed;
        }
        result
    }

    fn run(&mut self, target: &mut impl NameTarget) -> Result<Step<()>> {
        loop {
            self.stage = match self.stage {
                Stage::Compare => match target.current_name()? {
                    Step::Done(current) if current == self.name.as_ref() => Stage::Receiver,
                    Step::Done(_) => Stage::Write,
                    Step::Pending(reason) => return Ok(Step::Pending(reason)),
                },
                Stage::Write => match target.write_name(&self.name)? {
                    Step::Done(()) => Stage::Receiver,
                    Step::Pending(reason) => return Ok(Step::Pending(reason)),
                },
                Stage::Receiver if self.suppress_notification => Stage::Done,
                Stage::Receiver => match target.has_receiver()? {
                    Step::Done(true) => Stage::Notify,
                    Step::Done(false) => Stage::Done,
                    Step::Pending(reason) => return Ok(Step::Pending(reason)),
                },
                Stage::Notify => match target.notify(2)? {
                    Step::Done(()) => Stage::Done,
                    Step::Pending(reason) => return Ok(Step::Pending(reason)),
                },
                Stage::Done => return Ok(Step::Done(())),
                Stage::Failed => unreachable!("checked before running"),
            };
        }
    }
}

#[cfg(test)]
mod tests;
