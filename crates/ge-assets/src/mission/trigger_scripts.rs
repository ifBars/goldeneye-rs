//! Per-map trigger script programs.
//!
//! A trigger whose mask has bit 26 carries a script index. On activation the
//! native lookup (`8032b0d0`) finds the trigger block of the owning map body
//! (map +0x58), follows its relative field at +8 to an 8-byte directory and
//! selects entry `index`. The entry's first word is a self-relative offset to
//! the program; zero means "no program". The second word is preserved raw;
//! no consumer of it has been established.
//!
//! The directory carries no count and the native lookup applies no bound, so
//! callers ask for one index at a time.
//!
//! This reader checks bounds and preserves raw fields. It does not decide
//! whether a program may run: the native constructor rejects programs whose
//! version byte is not [`PROGRAM_VERSION`], and that rule belongs to
//! `ge-core::mission::trigger_scripts`.
use super::triggers;
use crate::{binary::Bytes, edb::Table};
use anyhow::{Context, Result, ensure};

/// Version byte (program +0x30) the native constructor requires.
pub const PROGRAM_VERSION: u8 = 0x38;
/// Number of event slots in the event-to-state map (program +0x04).
pub const EVENT_SLOTS: usize = 32;
/// Fixed native instruction width.
pub const INSTRUCTION_BYTES: usize = 12;
/// Fixed native state record width.
pub const STATE_BYTES: usize = 0x14;
const HEADER_BYTES: usize = 0x34;

#[derive(Debug, Clone, Copy)]
pub struct Budget {
    pub maps: usize,
    pub rows: usize,
    pub types: usize,
    /// Largest script index the caller may request.
    pub scripts: usize,
}

/// One raw 12-byte instruction: opcode, three operand bytes, two words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Instruction {
    pub op: u8,
    pub b1: u8,
    pub b2: u8,
    pub b3: u8,
    pub w4: u32,
    pub w8: u32,
}

/// One 20-byte state record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct State {
    /// `+0x00`: entry instruction index (the native reads a halfword).
    pub entry: u16,
    /// `+0x02`: unread halfword.
    pub word2_raw: u16,
    /// `+0x04..+0x0f`: name bytes, kept raw.
    pub name_raw: [u8; 11],
    /// `+0x0f`: nonzero runs the state synchronously when its event posts.
    pub immediate_raw: u8,
    /// `+0x10`: byte copied into spawned threads (native thread +0x70).
    pub thread_flag_raw: u8,
    /// `+0x11`: unread byte.
    pub byte11_raw: u8,
    /// `+0x12`/`+0x13`: variables that receive the two call arguments
    /// (`0xff` or out of range means none).
    pub argument_vars: [u8; 2],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    /// Absolute byte offset of the program in the supplied data.
    pub address: usize,
    /// Directory entry second word, preserved raw.
    pub directory_word_raw: u32,
    /// `+0x00`, unread by the interpreter.
    pub word0_raw: u32,
    /// `+0x04`: state index per event `0xff + slot`; `0xff` is unmapped.
    pub event_states: [u8; EVENT_SLOTS],
    /// `+0x26..+0x2c`, copied by the native constructor but not interpreted.
    pub tag_raw: [u8; 6],
    /// `+0x2c`, unread.
    pub byte2c_raw: u8,
    /// `+0x2d`: total variable count.
    pub variable_count: u8,
    /// `+0x2e`: variables below this index are program-global.
    pub global_count: u8,
    /// `+0x30`: version byte; see [`PROGRAM_VERSION`].
    pub version: u8,
    /// `+0x31..+0x34`, unread.
    pub tail_raw: [u8; 3],
    pub states: Vec<State>,
    pub instructions: Vec<Instruction>,
}

/// The located directory for one map.
pub struct Directory<'a> {
    bytes: Bytes<'a>,
    directory: usize,
    budget: Budget,
}

/// Locates the script directory of map `reference`. `None` when the map is
/// not in the table, matching the trigger traversal.
pub fn directory<'a>(
    data: &'a [u8],
    maps: &Table,
    reference: u32,
    budget: Budget,
) -> Result<Option<Directory<'a>>> {
    let Some(records) = triggers::records(
        data,
        maps,
        reference,
        triggers::Budget {
            maps: budget.maps,
            rows: budget.rows,
            types: budget.types,
        },
    )?
    else {
        return Ok(None);
    };
    let bytes = Bytes(data);
    let field = records
        .map_locator()
        .trigger_block
        .checked_add(8)
        .context("script directory field overflow")?;
    // The native lookup adds a zero field to its own address; that result is
    // not a directory, so an absent field is rejected here.
    ensure!(bytes.u32(field)? != 0, "map script directory absent");
    Ok(Some(Directory {
        bytes,
        directory: bytes.relative(field)?,
        budget,
    }))
}

impl Directory<'_> {
    pub fn address(&self) -> usize {
        self.directory
    }

    /// Reads program `index`. `Ok(None)` when the entry's offset is zero.
    pub fn program(&self, index: usize) -> Result<Option<Program>> {
        ensure!(
            index <= self.budget.scripts,
            "script index budget exhausted"
        );
        let entry = self
            .directory
            .checked_add(index.checked_mul(8).context("script entry overflow")?)
            .context("script entry offset overflow")?;
        let b = self.bytes;
        if b.u32(entry)? == 0 {
            return Ok(None);
        }
        let address = b.relative(entry)?;
        let mut program = parse(b, address)?;
        program.directory_word_raw = b.u32(entry + 4)?;
        Ok(Some(program))
    }
}

fn at(base: usize, offset: usize) -> Result<usize> {
    base.checked_add(offset).context("script field overflow")
}

fn parse(b: Bytes<'_>, address: usize) -> Result<Program> {
    let header = b.range(address, HEADER_BYTES)?;
    let state_count = usize::from(header[0x2f]);
    let instruction_count = usize::from(b.u16(at(address, 0x24)?)?);
    let states_at = at(address, HEADER_BYTES)?;
    let code_at = at(states_at, state_count * STATE_BYTES)?;
    // Check the whole extent before allocating.
    b.range(
        code_at,
        instruction_count
            .checked_mul(INSTRUCTION_BYTES)
            .context("script code size overflow")?,
    )?;
    let mut states = Vec::new();
    states
        .try_reserve_exact(state_count)
        .context("retaining script states")?;
    for index in 0..state_count {
        let r = b.range(at(states_at, index * STATE_BYTES)?, STATE_BYTES)?;
        states.push(State {
            entry: u16::from_be_bytes([r[0], r[1]]),
            word2_raw: u16::from_be_bytes([r[2], r[3]]),
            name_raw: r[4..0xf].try_into()?,
            immediate_raw: r[0xf],
            thread_flag_raw: r[0x10],
            byte11_raw: r[0x11],
            argument_vars: [r[0x12], r[0x13]],
        });
    }
    let mut instructions = Vec::new();
    instructions
        .try_reserve_exact(instruction_count)
        .context("retaining script instructions")?;
    for index in 0..instruction_count {
        let r = b.range(at(code_at, index * INSTRUCTION_BYTES)?, INSTRUCTION_BYTES)?;
        instructions.push(Instruction {
            op: r[0],
            b1: r[1],
            b2: r[2],
            b3: r[3],
            w4: u32::from_be_bytes(r[4..8].try_into()?),
            w8: u32::from_be_bytes(r[8..12].try_into()?),
        });
    }
    Ok(Program {
        address,
        directory_word_raw: 0,
        word0_raw: u32::from_be_bytes(header[0..4].try_into()?),
        event_states: header[4..4 + EVENT_SLOTS].try_into()?,
        tag_raw: header[0x26..0x2c].try_into()?,
        byte2c_raw: header[0x2c],
        variable_count: header[0x2d],
        global_count: header[0x2e],
        version: header[0x30],
        tail_raw: header[0x31..0x34].try_into()?,
        states,
        instructions,
    })
}

#[cfg(test)]
#[path = "tests/trigger_scripts.rs"]
mod tests;
