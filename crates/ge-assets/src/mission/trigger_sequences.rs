//! The part of an animation script a trigger-owned world sequence needs: its
//! length, the trigger messages it posts and the places where it waits.
//!
//! Every opcode-0x0b record carries a marker word that says what it does, then
//! a header word, then its operands from byte 0x14 (static reading of the
//! original). A record whose operands do not fit is counted as unread rather
//! than guessed.
use crate::{edb::Edb, frontend_script::Script};
use anyhow::{Result, ensure};

const EXTERNAL_COMMAND: u8 = 0x0b;
const MARKER_OFFSET: usize = 12;
const RESOURCE_PREFIX: u32 = 0x4200;
const MESSAGE_PREFIX: u32 = 0x4108;
const SELECTOR_PREFIX: u32 = 0x4901;
/// Longest wait accepted as a number of seconds.
const LONGEST_WAIT: f32 = 3600.;

/// What a waiting sequence waits for. Its clock stands still until then.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Wait {
    /// This resource being above zero.
    Resource(u32),
    /// This message reaching the trigger during the wait.
    Message(u32),
    /// Any nonzero message to the trigger, an earlier one included.
    AnyMessage,
    /// A message with this low half.
    Code(u16),
    /// Its object being shot in one of these ways. Bit 2 is a player's bullet.
    Shot(u32),
    Seconds(f32),
    /// A random number of seconds between these two.
    RandomSeconds([f32; 2]),
    Forever,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SequenceAction {
    Message {
        message: u32,
        selector: u32,
    },
    Wait(Wait),
    /// Starts the script again.
    Restart,
    /// The next segment starts here. The first one starts at frame 0.
    Segment,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SequenceCommand {
    pub frame: i16,
    pub action: SequenceAction,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TriggerSequence {
    pub duration_frames: u32,
    pub frames_per_second: f32,
    /// In storage order.
    pub commands: Vec<SequenceCommand>,
    /// Known commands whose operands were not recognised.
    pub unread_commands: usize,
}

impl TriggerSequence {
    pub fn read(edb: &Edb, reference: u32, maximum_commands: usize) -> Result<Option<Self>> {
        edb.frontend_script(reference)?
            .map(|script| Self::from_script(script, maximum_commands))
            .transpose()
    }

    pub fn from_script(script: Script<'_>, maximum_commands: usize) -> Result<Self> {
        let header = script.header()?;
        ensure!(
            header.frames_per_second.is_finite() && header.frames_per_second > 0.0,
            "trigger sequence rate is not positive"
        );
        let mut commands = Vec::new();
        let mut unread_commands = 0;
        for command in script.commands(maximum_commands)? {
            if command.opcode != EXTERNAL_COMMAND {
                continue;
            }
            let mut words = command
                .bytes_raw
                .get(MARKER_OFFSET..)
                .unwrap_or_default()
                .chunks_exact(4)
                .map(|word| u32::from_be_bytes(word.try_into().expect("four-byte chunk")));
            let marker = words.next();
            let operands: Vec<u32> = words.collect();
            match marker.map_or(Record::Other, |marker| record(marker, &operands)) {
                Record::Other => {}
                Record::Unread => unread_commands += 1,
                Record::Known(action) => commands.push(SequenceCommand {
                    frame: command.start,
                    action,
                }),
            }
        }
        Ok(Self {
            duration_frames: header.duration_raw,
            frames_per_second: header.frames_per_second,
            commands,
            unread_commands,
        })
    }
}

enum Record {
    /// Nothing a trigger can notice, such as a sound.
    Other,
    Unread,
    Known(SequenceAction),
}

fn record(marker: u32, operands: &[u32]) -> Record {
    let wait = match marker {
        0x1600_0060 => {
            let message = only(operands, MESSAGE_PREFIX);
            let selector = only(operands, SELECTOR_PREFIX);
            return match message.zip(selector) {
                Some((message, selector)) => {
                    Record::Known(SequenceAction::Message { message, selector })
                }
                None => Record::Unread,
            };
        }
        0x1600_0017 => return Record::Known(SequenceAction::Restart),
        0x1600_0054 => only(operands, RESOURCE_PREFIX).map(Wait::Resource),
        0x1600_000a => return Record::Known(SequenceAction::Segment),
        0x1600_0004 => match operands.get(1) {
            Some(&u32::MAX) => Some(Wait::AnyMessage),
            Some(&message) if message >> 16 == MESSAGE_PREFIX => Some(Wait::Message(message)),
            _ => None,
        },
        0x1600_0005 => Some(Wait::Forever),
        0x1600_0007 => Some(Wait::Code(0x10)),
        0x1600_0008 => Some(Wait::Code(0x11)),
        0x1600_003a => operands.get(1).copied().map(Wait::Shot),
        0x1600_003b => seconds(operands, 1).map(Wait::Seconds),
        0x1600_0070 => seconds(operands, 1)
            .zip(seconds(operands, 2))
            .map(|(from, to)| Wait::RandomSeconds([from, to])),
        _ => return Record::Other,
    };
    wait.map_or(Record::Unread, |wait| {
        Record::Known(SequenceAction::Wait(wait))
    })
}

fn seconds(operands: &[u32], at: usize) -> Option<f32> {
    let value = f32::from_bits(*operands.get(at)?);
    // The bits of a small integer are a denormal, so they are refused.
    (value == 0. || (value.is_normal() && (0.0..=LONGEST_WAIT).contains(&value))).then_some(value)
}

/// The single word with this high half, if there is exactly one.
fn only(words: &[u32], prefix: u32) -> Option<u32> {
    let mut found = words.iter().filter(|word| **word >> 16 == prefix);
    let first = found.next().copied();
    first.filter(|_| found.next().is_none())
}

#[cfg(test)]
#[path = "tests/trigger_sequences.rs"]
mod tests;
