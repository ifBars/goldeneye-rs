//! Trigger opcodes (0x34 and above), dispatched by the trigger VM's slot
//! +0x0c (`801757d0`). Opcodes 0x5e..=0xc1 first decode four operands
//! (`803b0db0`); 0xc2 and above are invalid.

use super::host::{
    Missing, Pending, ScriptDiagnostic, ScriptEffect, ScriptHost, ScriptQuery, pending,
};
use super::program::Instruction;
use super::vm::{Current, Vm, raw};
use crate::mission::objectives::Command;
use crate::mission::trigger_handlers::{Message, Target};

/// Message op 0x40 delivers to its link.
pub const LINK_ENABLE_MESSAGE: u32 = 0x4108_0022;

/// Trigger opcodes whose dispatcher entry is the "unhandled" print
/// (`801759f0`): the step continues with the opcode as its result.
pub fn prints_unhandled(op: u8) -> bool {
    matches!(op, 0x3a..=0x3d | 0x44..=0x46 | 0x4c..=0x4e | 0x51 | 0x55..=0x5d)
}

/// Opcodes this module reconstructs.
pub const IMPLEMENTED: [u8; 21] = [
    0x34, 0x35, 0x40, 0x43, 0x4f, 0x60, 0x64, 0x65, 0x6b, 0x6d, 0x6f, 0x71, 0x72, 0x79, 0x7f, 0xb7,
    0xb8, 0xba, 0xbb, 0xbc, 0xbd,
];

/// Op 0x6b's command that follows a path. The others are not reconstructed.
const FOLLOW_PATH: u32 = 1;

impl Vm {
    /// Operand decoder `803b0db0`. Each operand is a literal or a variable
    /// by one bit of `b3`; bit 0x10 leaves the fourth operand as raw `b2`,
    /// bits 0x20 and 0x40 negate literal `b1` and `b2`.
    pub(super) fn operands(&self, c: Current, ins: Instruction) -> Result<[u32; 4], Pending> {
        let flags = ins.b3;
        let a0 = if flags & 1 != 0 {
            ins.w4
        } else {
            self.var(c, ins.w4 as u8)?
        };
        let a1 = if flags & 2 != 0 {
            ins.w8
        } else {
            self.var(c, ins.w8 as u8)?
        };
        let a2 = if flags & 4 == 0 {
            self.var(c, ins.b1)?
        } else if flags & 0x20 != 0 {
            u32::from(ins.b1).wrapping_neg()
        } else {
            u32::from(ins.b1)
        };
        let a3 = if flags & 0x10 != 0 {
            u32::from(ins.b2)
        } else if flags & 8 == 0 {
            self.var(c, ins.b2)?
        } else if flags & 0x40 != 0 {
            u32::from(ins.b2).wrapping_neg()
        } else {
            u32::from(ins.b2)
        };
        Ok([a0, a1, a2, a3])
    }

    fn link_ready(&self, index: u32) -> bool {
        index < 7 && self.links[index as usize].bound && self.links[index as usize].ordinal != -1
    }

    pub(super) fn trigger_op<H: ScriptHost + ?Sized>(
        &mut self,
        c: Current,
        ins: Instruction,
        host: &mut H,
    ) -> Result<u8, Pending> {
        let op = ins.op;
        if op >= 0xc2 {
            return Ok(raw::INVALID);
        }
        if prints_unhandled(op) {
            host.diagnostic(ScriptDiagnostic::UnhandledTriggerOp(op));
            return Ok(op);
        }
        let a = if op >= 0x5e {
            self.operands(c, ins)?
        } else {
            [0; 4]
        };
        match op {
            0x34 => {
                let value = host.resource_query(ins.w4).ok_or(Pending {
                    missing: Missing::ResourceProvider(ins.w4),
                })?;
                self.set_var(c, ins.b2, value);
            }
            0x35 => {
                let [token, value, ..] = self.operands(c, ins)?;
                host.resource_notify(token, value);
            }
            0x40 => {
                let [number, ..] = self.operands(c, ins)?;
                let index = number.wrapping_sub(1);
                if self.link_ready(index) {
                    let target = Target::Link(index as usize);
                    self.send_to(c, target, Message(LINK_ENABLE_MESSAGE), host)?;
                }
            }
            0x43 => return self.send(c, ins, host),
            0x71 | 0x72 | 0x7f | 0xbb => {
                let query = match op {
                    0x71 => ScriptQuery::PlayerByteC54,
                    0x72 => ScriptQuery::PlayerByteD00,
                    0x7f => ScriptQuery::PlayerHoldsDefaultWeapon,
                    _ => ScriptQuery::ProfileWord,
                };
                let value = host.query(query).ok_or(Pending {
                    missing: Missing::Query(query),
                })?;
                self.set_var(c, ins.b2, value);
            }
            0x4f | 0x6b | 0x6d | 0x6f => {
                let [w4, w8, b1, _] = self.operands(c, ins)?;
                let (key, prefix, effect) = match op {
                    0x4f => (w4, 0x0900, ScriptEffect::CharacterMode(w4)),
                    0x6d => (w4, 0x5270, ScriptEffect::CharacterSmartObject(w4)),
                    0x6f => (w4, 0x5470, ScriptEffect::CharacterBank(w4)),
                    _ if w4 == FOLLOW_PATH => {
                        let (path, from) = (w8, b1);
                        (w8, 0x0b00, ScriptEffect::CharacterPath { path, from })
                    }
                    _ => return pending(Missing::UndecodedOp(op)),
                };
                if key >> 16 == prefix {
                    perform(host, effect)?;
                } else {
                    host.diagnostic(ScriptDiagnostic::WrongKey { op, key });
                }
            }
            0x60 => perform(host, ScriptEffect::PreloadClear)?,
            0x64 => {
                let [file, item, ..] = a;
                perform(host, ScriptEffect::PreloadAdd { file, item })?;
            }
            0x65 => perform(host, ScriptEffect::PreloadSend)?,
            0x79 => perform(host, ScriptEffect::StripToDefaultWeapon)?,
            0xb7 | 0xba => objective_command(host, a[0], a[1], op == 0xb7)?,
            0xbc => {
                let [key, count, total, _] = a;
                perform(host, ScriptEffect::ObjectiveCount { key, count, total })?;
            }
            0xbd => {
                let difficulty = host.active_difficulty().ok_or(Pending {
                    missing: Missing::ActiveDifficulty,
                })?;
                self.set_var(c, ins.b2, u32::from(difficulty));
            }
            0xb8 => {
                let registry = host.objectives().ok_or(Pending {
                    missing: Missing::Objectives,
                })?;
                let state = registry.state(a[0]);
                self.set_var(c, a[3] as u8, u32::from(state));
            }
            _ => return pending(Missing::UndecodedOp(op)),
        }
        Ok(op)
    }

    /// Delivers through the host. A nested delivery that frees the running
    /// thread would leave the native executing freed memory.
    fn send_to<H: ScriptHost + ?Sized>(
        &mut self,
        c: Current,
        target: Target,
        message: Message,
        host: &mut H,
    ) -> Result<(), Pending> {
        let state = self.ctx(c).state;
        host.deliver(self, target, message).ok_or(Pending {
            missing: Missing::Delivery,
        })?;
        if let Current::Thread(slot) = c
            && self.thread(slot).is_none_or(|thread| thread.state != state)
        {
            return pending(Missing::RunningThreadKilled);
        }
        Ok(())
    }

    /// Op 0x43 (`80171fc0`): send `a0`. A selector of 0x20 or more is a link
    /// mask shifted left by five; 1..=7 names one link; 0 is the trigger
    /// itself. Any other selector, or a named link that is not ready,
    /// returns the invalid result.
    fn send<H: ScriptHost + ?Sized>(
        &mut self,
        c: Current,
        ins: Instruction,
        host: &mut H,
    ) -> Result<u8, Pending> {
        let [message, selector, ..] = self.operands(c, ins)?;
        let message = Message(message);
        if selector as i32 >= 0x20 {
            let mask = (selector as i32) >> 5;
            for index in 0..8u32 {
                if mask & (1 << index) != 0 && self.link_ready(index) {
                    self.send_to(c, Target::Link(index as usize), message, host)?;
                }
            }
            return Ok(ins.op);
        }
        let index = selector.wrapping_sub(1);
        if self.link_ready(index) {
            self.send_to(c, Target::Link(index as usize), message, host)?;
            return Ok(ins.op);
        }
        if selector == 0 {
            self.send_to(c, Target::SelfTrigger, message, host)?;
            return Ok(ins.op);
        }
        Ok(raw::INVALID)
    }
}

/// Ops 0xb7 (`80175070`, with notices) and 0xba (`80175240`, silent).
/// Keys are used raw; neither handler applies the typed-token rule.
fn objective_command<H: ScriptHost + ?Sized>(
    host: &mut H,
    command: u32,
    key: u32,
    notify: bool,
) -> Result<(), Pending> {
    let command = Command::from_raw(command, key);
    let difficulty = match command {
        Command::SetState(..) => Some(host.active_difficulty().ok_or(Pending {
            missing: Missing::ActiveDifficulty,
        })?),
        _ => None,
    };
    let registry = host.objectives().ok_or(Pending {
        missing: Missing::Objectives,
    })?;
    let notice = match (command, difficulty) {
        (Command::SetState(key, state), Some(difficulty)) => {
            if notify {
                registry.apply(command, difficulty).notice
            } else {
                registry.set_state(key, state, difficulty);
                None
            }
        }
        (Command::ResetAll, _) => {
            registry.reset_all();
            None
        }
        _ => None,
    };
    if let Some(token) = notice {
        host.notice(token);
    }
    Ok(())
}

fn perform<H: ScriptHost + ?Sized>(host: &mut H, effect: ScriptEffect) -> Result<(), Pending> {
    host.effect(effect).ok_or(Pending {
        missing: Missing::Effect(effect),
    })
}
