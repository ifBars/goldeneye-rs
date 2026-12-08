//! The per-frame player command (`XNetUserCommand`, 0x40 bytes) built by the
//! controller generator `801ca8b0`.
//!
//! Field sources, by record offset:
//!
//! | Offset | Source |
//! |---|---|
//! | `+0x08` | move reader raw pair ([`read_move`](super::read_move)) |
//! | `+0x10` | move reader smoothed pair |
//! | `+0x18` | look reader cursor (pointer filter on the pointer path) |
//! | `+0x20` | look reader look vector |
//! | `+0x28` | `801ca110` scalar — not reconstructed |
//! | `+0x2c` | actor definition `+0xdc` — caller supplies |
//! | `+0x30..+0x32` | cursor-active, cursor-is-position, pointer auto-centred |
//! | `+0x34`/`+0x38` | pressed/held action words ([`command_actions`](super::command_actions)) |
//! | `+0x3c` | `801ca550` word — not reconstructed |
//!
//! Unreconstructed fields stay `None`; [`PlayerCommand::intake_command`]
//! refuses to fill them.
use super::{CommandActions, LookOutcome, MoveFrame};
use crate::movement::stick::Command;
use serde::{Deserialize, Serialize};

/// Values the builder takes from owners outside this module.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct CommandExtras {
    /// `+0x28`, from `801ca110`.
    pub word28: Option<f32>,
    /// `+0x2c`, the actor definition's `+0xdc`.
    pub step: Option<f32>,
    /// `+0x3c`, from `801ca550`.
    pub word3c: Option<u32>,
}

/// One frame's command.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PlayerCommand {
    pub raw_move: [f32; 2],
    pub movement: [f32; 2],
    /// `None` when the pointer filter result is pending.
    pub cursor: Option<[f32; 2]>,
    pub look: [f32; 2],
    pub word28: Option<f32>,
    pub step: Option<f32>,
    pub cursor_active: Option<bool>,
    pub cursor_is_position: bool,
    pub pointer_auto_centred: Option<bool>,
    pub actions: CommandActions,
    pub word3c: Option<u32>,
}

/// A command field whose value is not known.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CommandField {
    Cursor,
    Word28,
    Step,
    CursorActive,
    PointerAutoCentred,
    /// Some action bits are unresolved (`CommandActions::unresolved`).
    Actions,
    Word3c,
}

impl PlayerCommand {
    /// Assembles the record. With no actor the look reader writes a zero
    /// look and cursor and clears the three bytes.
    pub fn build(
        movement: MoveFrame,
        look: LookOutcome,
        actions: CommandActions,
        extras: CommandExtras,
    ) -> Self {
        let (look, cursor, cursor_active, cursor_is_position, pointer_auto_centred) = match look {
            LookOutcome::NoActor => ([0.0; 2], Some([0.0; 2]), Some(false), false, Some(false)),
            LookOutcome::Frame(frame) => (
                frame.look,
                frame.cursor,
                frame.cursor_active,
                frame.cursor_is_position,
                frame.pointer_byte,
            ),
        };
        Self {
            raw_move: movement.raw,
            movement: movement.smoothed,
            cursor,
            look,
            word28: extras.word28,
            step: extras.step,
            cursor_active,
            cursor_is_position,
            pointer_auto_centred,
            actions,
            word3c: extras.word3c,
        }
    }

    /// Fields that are not known, in record order.
    pub fn missing(&self) -> Vec<CommandField> {
        let mut missing = Vec::new();
        if self.cursor.is_none() {
            missing.push(CommandField::Cursor);
        }
        if self.word28.is_none() {
            missing.push(CommandField::Word28);
        }
        if self.step.is_none() {
            missing.push(CommandField::Step);
        }
        if self.cursor_active.is_none() {
            missing.push(CommandField::CursorActive);
        }
        if self.pointer_auto_centred.is_none() {
            missing.push(CommandField::PointerAutoCentred);
        }
        if self.actions.unresolved.0 != 0 {
            missing.push(CommandField::Actions);
        }
        if self.word3c.is_none() {
            missing.push(CommandField::Word3c);
        }
        missing
    }

    /// The four stick pairs in record order (`+0x08`, `+0x10`, `+0x18`,
    /// `+0x20`), which are all the actor's polar intake reads. Fails only
    /// when the cursor is pending.
    pub fn stick_pairs(&self) -> Result<[[f32; 2]; 4], CommandField> {
        let cursor = self.cursor.ok_or(CommandField::Cursor)?;
        Ok([self.raw_move, self.movement, cursor, self.look])
    }

    /// The complete record for the actor intake. Fails, listing every
    /// unknown field, unless all fields are known.
    pub fn intake_command(&self) -> Result<Command, Vec<CommandField>> {
        let missing = self.missing();
        let (
            Some(cursor),
            Some(word28),
            Some(step),
            Some(active),
            Some(auto_centred),
            Some(word3c),
            true,
        ) = (
            self.cursor,
            self.word28,
            self.step,
            self.cursor_active,
            self.pointer_auto_centred,
            self.word3c,
            missing.is_empty(),
        )
        else {
            return Err(missing);
        };
        Ok(Command {
            raw: self.raw_move,
            movement: self.movement,
            aim: cursor,
            look: self.look,
            word28,
            step,
            flags: [
                u8::from(active),
                u8::from(self.cursor_is_position),
                u8::from(auto_centred),
            ],
            buttons: [self.actions.pressed.0, self.actions.held.0],
            word3c,
        })
    }
}
