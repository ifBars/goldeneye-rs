//! One instruction of the step function `803ada50`. Opcodes below 0x34 run
//! here; the rest go to the trigger dispatcher (`801757d0`, see `ops`).
//!
//! The step reads the instruction at `pc`, advances `pc` by one, then runs
//! the handler. Relative jumps land at `current + w8`. The raw result is the
//! opcode, except [`raw::INVALID`] for opcodes with no handler.

use super::host::{Missing, Pending, ScriptHost, pending};
use super::program::{Instruction, REACTION_RESULT_VARIABLE, events};
use super::vm::{CallFrame, Current, Vm, raw};

const IF: u8 = 0x02;
const AND: u8 = 0x03;
const OR: u8 = 0x04;

/// Opcodes whose handler is the invalid-opcode tail (`803b0b70`).
const INVALID_OPS: [u8; 9] = [0x00, 0x01, 0x0a, 0x0e, 0x16, 0x18, 0x1c, 0x2e, 0x2f];

/// Opcodes this module reconstructs. A test compares it with [`Vm::step`].
const IMPLEMENTED: [u8; 23] = [
    IF, AND, OR, 0x05, 0x06, 0x07, 0x0b, 0x0f, 0x10, 0x13, 0x14, 0x15, 0x17, 0x19, 0x1a, 0x1b,
    0x1d, 0x1e, 0x1f, 0x20, 0x22, 0x23, 0x29,
];

/// Whether the interpreter has a rule for `op`. That includes the opcodes the
/// original rejects or only prints; [`Missing::UndecodedOp`] covers the rest.
pub fn decoded(op: u8) -> bool {
    op >= 0xc2
        || INVALID_OPS.contains(&op)
        || IMPLEMENTED.contains(&op)
        || super::ops::prints_unhandled(op)
        || super::ops::IMPLEMENTED.contains(&op)
}

/// Native integer operator table `803ad8e0`. Index 0 and unknown indices
/// yield zero; division by zero divides by one.
pub fn arithmetic(operator: u8, a: u32, b: u32) -> u32 {
    let (a, b) = (a as i32, b as i32);
    let nonzero = |v: i32| if v == 0 { 1 } else { v };
    (match operator {
        1 => a.wrapping_mul(b),
        2 => a.wrapping_div(nonzero(b)),
        3 => a.wrapping_add(b),
        4 => a.wrapping_sub(b),
        // PPC slw/sraw use six shift bits; 32..63 shift everything out.
        5 => {
            let shift = b as u32 & 0x3f;
            if shift > 31 {
                0
            } else {
                ((a as u32) << shift) as i32
            }
        }
        6 => {
            let shift = b as u32 & 0x3f;
            if shift > 31 { a >> 31 } else { a >> shift }
        }
        7 => a & b,
        8 => a | b,
        9 => a ^ b,
        10 => a.wrapping_mul(b.wrapping_neg()),
        11 => a.wrapping_div(nonzero(b).wrapping_neg()),
        _ => 0,
    }) as u32
}

/// Native comparison `803ad980`. Bit 3 of `code` inverts the result; the
/// remaining value selects the test. Unknown tests yield the inversion bit.
pub fn compare(code: u8, a: u32, b: u32) -> bool {
    let invert = code & 8 != 0;
    let (a, b) = (a as i32, b as i32);
    let test = match code & !8 {
        1 => a == b,
        0x10 => a & b != 0,
        2 => a > b,
        4 => a < b,
        3 => a >= b,
        5 => a <= b,
        6 => a != b,
        _ => return invert,
    };
    test != invert
}

impl Vm {
    fn fetch(&self, pc: i32) -> Result<Instruction, Pending> {
        usize::try_from(pc)
            .ok()
            .and_then(|i| self.program.instructions.get(i).copied())
            .ok_or(Pending {
                missing: Missing::ProgramCounter(i64::from(pc)),
            })
    }

    fn op_at(&self, pc: i32) -> Result<u8, Pending> {
        Ok(self.fetch(pc)?.op)
    }

    fn condition(&self, c: Current, ins: Instruction) -> Result<bool, Pending> {
        let a = self.var(c, ins.b1)?;
        let b = if ins.b3 != 0 {
            ins.w4
        } else {
            self.var(c, ins.w4 as u8)?
        };
        Ok(compare(ins.b2, a, b))
    }

    fn top(&self, c: Current) -> Result<u8, Pending> {
        let depth = self.ctx(c).condition_depth;
        if depth == 0 || depth > 8 {
            return pending(Missing::ConditionStack(depth));
        }
        self.ctx(c).conditions[usize::from(depth - 1)].ok_or(Pending {
            missing: Missing::Uninitialized,
        })
    }

    fn set_top(&mut self, c: Current, value: u8) -> Result<(), Pending> {
        let ctx = self.ctx_mut(c);
        let depth = ctx.condition_depth;
        if depth == 0 || depth > 8 {
            return pending(Missing::ConditionStack(depth));
        }
        ctx.conditions[usize::from(depth - 1)] = Some(value);
        Ok(())
    }

    fn compound(&mut self, c: Current, value: u8) {
        self.ctx_mut(c).compound = Some(value);
    }

    /// Count of consecutive AND instructions starting at `pc`.
    fn and_run(&self, pc: i32) -> Result<i32, Pending> {
        let mut skip = 0;
        while self.op_at(pc + skip)? == AND {
            skip += 1;
        }
        Ok(skip)
    }

    /// Advances past an OR at `pc` and every following AND/OR.
    fn skip_or_chain(&self, pc: &mut i32) -> Result<(), Pending> {
        *pc += 1;
        loop {
            let op = self.op_at(*pc)?;
            if op != OR && op != AND {
                return Ok(());
            }
            *pc += 1;
        }
    }

    /// The shared tail of IF (0x02), ELSEIF (0x06) and WHILE (0x13). `jump`
    /// is the false-branch target when no OR follows; WHILE also clears the
    /// compound flag when it takes that jump.
    fn branch(
        &mut self,
        c: Current,
        result: bool,
        pc: &mut i32,
        jump: i32,
        clear_on_jump: bool,
    ) -> Result<(), Pending> {
        if !result {
            let skip = self.and_run(*pc)?;
            if self.op_at(*pc + skip)? == OR {
                self.compound(c, 1);
                *pc += skip;
            } else {
                *pc = jump;
                if clear_on_jump {
                    self.compound(c, 0);
                }
                return Ok(());
            }
        } else {
            let op = self.op_at(*pc)?;
            if op == OR {
                self.skip_or_chain(pc)?;
            } else if op == AND {
                self.compound(c, 1);
            }
        }
        Ok(())
    }

    /// AND (0x03) and OR (0x04) continuation, `803ae4f0`/`803ae7a4`.
    fn continuation(
        &mut self,
        c: Current,
        ins: Instruction,
        current: i32,
        pc: &mut i32,
    ) -> Result<(), Pending> {
        let result = self.condition(c, ins)?;
        let in_while = self.ctx(c).in_while.ok_or(Pending {
            missing: Missing::Uninitialized,
        })?;
        if in_while == 0 {
            self.set_top(c, u8::from(result))?;
        }
        let next = self.op_at(*pc)?;
        if next != AND && next != OR {
            self.compound(c, 0);
        }
        let jump = |w8: u32| {
            if in_while == 0 {
                current + w8 as i32
            } else {
                current + 1 + w8 as i32
            }
        };
        if ins.op == AND {
            if !result {
                let skip = self.and_run(*pc)?;
                if self.op_at(*pc + skip)? == OR {
                    *pc += skip;
                } else {
                    *pc = jump(ins.w8);
                    self.compound(c, 0);
                }
            } else if next == OR {
                self.skip_or_chain(pc)?;
                self.compound(c, 0);
            }
        } else if !result {
            if next != OR {
                *pc = jump(ins.w8);
                self.compound(c, 0);
            }
        } else if next == OR {
            self.skip_or_chain(pc)?;
            self.compound(c, 0);
        }
        Ok(())
    }

    /// Executes the instruction at `pc` in context `c` (the native current
    /// context). Returns the raw step result.
    pub(super) fn step<H: ScriptHost + ?Sized>(
        &mut self,
        c: Current,
        pc: &mut i32,
        host: &mut H,
    ) -> Result<u8, Pending> {
        let current = *pc;
        let ins = self.fetch(current)?;
        *pc = current + 1;
        let rel = current + ins.w8 as i32;
        let op = ins.op;
        if op > 0x33 {
            return self.trigger_op(c, ins, host);
        }
        if INVALID_OPS.contains(&op) {
            return Ok(raw::INVALID);
        }
        match op {
            IF => {
                let result = self.condition(c, ins)?;
                let ctx = self.ctx_mut(c);
                let depth = ctx.condition_depth;
                if depth >= 8 {
                    return pending(Missing::ConditionStack(depth));
                }
                ctx.conditions[usize::from(depth)] = Some(u8::from(result));
                ctx.condition_depth = depth + 1;
                self.branch(c, result, pc, rel, false)?;
                self.ctx_mut(c).in_while = Some(0);
            }
            AND | OR => self.continuation(c, ins, current, pc)?,
            0x05 => {
                if self.top(c)? == 1 {
                    *pc = rel;
                }
            }
            0x06 => {
                if self.top(c)? == 1 {
                    *pc = rel;
                    return Ok(op);
                }
                let result = self.condition(c, ins)?;
                if result {
                    self.set_top(c, 1)?;
                }
                self.branch(c, result, pc, rel, false)?;
                self.ctx_mut(c).in_while = Some(0);
            }
            0x07 => {
                let ctx = self.ctx_mut(c);
                ctx.condition_depth = ctx.condition_depth.wrapping_sub(1);
            }
            0x0b => {
                let value = if ins.b2 != 0 {
                    ins.w4
                } else if ins.w4 != 0 {
                    self.var(c, ins.b1)?.wrapping_neg()
                } else {
                    self.var(c, ins.b1)?
                };
                self.set_var(c, ins.w8 as u8, value);
            }
            0x0f => {
                let ctx = self.ctx_mut(c);
                let depth = ctx.call_depth;
                if depth != 0 {
                    let frame = ctx
                        .calls
                        .get(usize::from(depth - 1))
                        .copied()
                        .flatten()
                        .ok_or(Pending {
                            missing: Missing::CallStack(depth),
                        })?;
                    ctx.condition_depth = frame.packed_condition.ok_or(Pending {
                        missing: Missing::Uninitialized,
                    })? >> 4;
                    ctx.byte6a = frame.packed_switch & 0xf;
                    ctx.switch_depth = frame.packed_switch >> 4;
                } else {
                    ctx.condition_depth = 0;
                    ctx.byte6a = 0;
                    ctx.switch_depth = 0;
                    ctx.byte6e = 0;
                }
                *pc = ins.w4 as i32;
            }
            0x10 => {
                let value = if ins.b3 != 0 {
                    arithmetic(ins.b2, self.var(c, ins.b1)?, ins.w4)
                } else if ins.b2 & 0x40 != 0 {
                    arithmetic(ins.b2.wrapping_sub(0x40), ins.w4, self.var(c, ins.b1)?)
                } else {
                    arithmetic(ins.b2, self.var(c, ins.w4 as u8)?, self.var(c, ins.b1)?)
                };
                self.set_var(c, ins.w8 as u8, value);
            }
            0x13 => {
                let result = self.condition(c, ins)?;
                self.branch(c, result, pc, rel + 1, true)?;
                self.ctx_mut(c).in_while = Some(1);
                // The native re-reads the instruction after the WHILE itself.
                let next = self.op_at(current + 1)?;
                if next == AND || next == OR {
                    self.compound(c, 1);
                }
            }
            0x14 => *pc = ins.w4 as i32,
            0x15 | 0x1f => {}
            0x17 => return self.end(c, ins, pc),
            0x19 => return self.call(c, ins, pc, host),
            0x1a => return self.post_op(c, ins, host),
            0x1b => *pc = rel,
            0x1d => {
                let ctx = self.ctx(c);
                let depth = ctx.switch_depth;
                if depth == 0 || depth > 8 {
                    return pending(Missing::SwitchStack(depth));
                }
                let index = ctx.switches[usize::from(depth - 1)].ok_or(Pending {
                    missing: Missing::Uninitialized,
                })?;
                if ins.w4 != self.var(c, index)? {
                    *pc = rel;
                }
            }
            0x1e => {
                let ctx = self.ctx_mut(c);
                let depth = ctx.switch_depth;
                if depth >= 8 {
                    return pending(Missing::SwitchStack(depth));
                }
                ctx.switches[usize::from(depth)] = Some(ins.b1);
                ctx.switch_depth = depth + 1;
            }
            0x20 => {
                let ctx = self.ctx_mut(c);
                ctx.switch_depth = ctx.switch_depth.wrapping_sub(1);
            }
            0x22 | 0x23 => {
                let compound = self.ctx(c).compound;
                if compound.is_some_and(|v| v != 0) {
                    return Ok(op);
                }
                let value = if ins.b2 != 0 {
                    ins.w4
                } else {
                    self.var(c, ins.w8 as u8)?
                };
                let ctx = self.ctx_mut(c);
                if op == 0x23 {
                    ctx.wait = (value as i32).max(1);
                } else {
                    ctx.wait = -1;
                    ctx.timer_bits = ((value as f32) / 100.0).to_bits();
                }
            }
            0x29 => return self.unblock(c, ins, host),
            _ => return pending(Missing::UndecodedOp(op)),
        }
        Ok(op)
    }

    /// END (0x17), `803af388`.
    fn end(&mut self, c: Current, ins: Instruction, pc: &mut i32) -> Result<u8, Pending> {
        let value = |vm: &Self| -> Result<u32, Pending> {
            Ok(match ins.w8 {
                0 => 0,
                1 => ins.w4,
                _ => vm.var(c, ins.w4 as u8)?,
            })
        };
        let depth = self.ctx(c).call_depth;
        if depth == 0 {
            let result = value(self)?;
            if self.program.event_state(events::REACTION) == Some(self.ctx(c).state) {
                self.set_var(c, REACTION_RESULT_VARIABLE, result);
            }
            return Ok(raw::HALT);
        }
        let ctx = self.ctx_mut(c);
        let depth = depth - 1;
        ctx.call_depth = depth;
        let frame = ctx
            .calls
            .get(usize::from(depth))
            .copied()
            .flatten()
            .ok_or(Pending {
                missing: Missing::CallStack(depth),
            })?;
        *pc = i32::from(frame.return_pc);
        ctx.compound = frame.packed_condition.map(|packed| packed & 0xf);
        ctx.byte6a = frame.packed_switch & 0xf;
        ctx.switch_depth = frame.packed_switch >> 4;
        ctx.condition_depth = frame.condition_depth;
        let result = value(self)?;
        let target = self.fetch(*pc - 1)?.b2;
        if target != 0x0f {
            self.set_var(c, target, result);
        }
        Ok(ins.op)
    }

    /// CALL (0x19), `803aefac`. A full call stack falls into the POST body.
    fn call<H: ScriptHost + ?Sized>(
        &mut self,
        c: Current,
        ins: Instruction,
        pc: &mut i32,
        host: &mut H,
    ) -> Result<u8, Pending> {
        let depth = self.ctx(c).call_depth;
        if depth >= 8 {
            self.post_op(c, ins, host)?;
            return Ok(ins.op);
        }
        let state = *self
            .program
            .states
            .get(usize::from(ins.b1))
            .ok_or(Pending {
                missing: Missing::StateIndex(u32::from(ins.b1)),
            })?;
        let ctx = self.ctx_mut(c);
        let condition_depth = ctx.condition_depth;
        ctx.calls[usize::from(depth)] = Some(CallFrame {
            return_pc: *pc as u16,
            packed_condition: ctx
                .compound
                .map(|compound| (condition_depth << 4).wrapping_add(compound)),
            packed_switch: (ctx.switch_depth << 4).wrapping_add(ctx.byte6a),
            condition_depth: ctx.condition_depth,
        });
        *pc = i32::from(state.entry);
        ctx.call_depth = depth + 1;
        let [first, second] = state.argument_vars;
        if first != 0 && first < 0xff {
            let value = if ins.b3 & 1 != 0 {
                ins.w4
            } else {
                self.var(c, ins.w4 as u8)?
            };
            self.set_var(c, first, value);
        }
        if second != 0 && second < 0xff {
            let value = if ins.b3 & 2 != 0 {
                ins.w8
            } else {
                self.var(c, ins.w8 as u8)?
            };
            self.set_var(c, second, value);
        }
        Ok(ins.op)
    }

    /// POST (0x1a), `803af240`: the event whose slot maps to state `b1`, or
    /// `b1` itself when no slot does; the raw post result goes to `b2`.
    fn post_op<H: ScriptHost + ?Sized>(
        &mut self,
        c: Current,
        ins: Instruction,
        host: &mut H,
    ) -> Result<u8, Pending> {
        let event = self
            .program
            .event_states
            .iter()
            .position(|&state| state == ins.b1)
            .map_or(u32::from(ins.b1), |slot| slot as u32 + 0xff);
        let saved = self.current;
        let result = self.post(event, host);
        self.current = saved;
        let result = result?;
        self.set_var(c, ins.b2, u32::from(result));
        Ok(ins.op)
    }

    /// UNBLOCK (0x29), `803b0010`: kills threads running state `w8` (0xfe:
    /// every thread but the current one), then clears its blocked byte, or
    /// every blocked byte for 0xfe and above.
    fn unblock<H: ScriptHost + ?Sized>(
        &mut self,
        c: Current,
        ins: Instruction,
        host: &mut H,
    ) -> Result<u8, Pending> {
        for slot in 0..self.threads.len() {
            let Some(thread) = self.threads[slot].as_ref() else {
                continue;
            };
            let is_current = c == Current::Thread(slot);
            let matches = ins.w8 == u32::from(thread.state) || (ins.w8 == 0xfe && !is_current);
            if matches {
                if is_current {
                    return pending(Missing::RunningThreadKilled);
                }
                self.kill(slot, host);
            }
        }
        if (ins.w8 as i32) < 0xfe {
            let index = ins.w8 as usize;
            let entry = self.blocked.get_mut(index).ok_or(Pending {
                missing: Missing::BlockedIndex(ins.w8),
            })?;
            *entry = 0;
        } else {
            self.blocked.fill(0);
        }
        Ok(ins.op)
    }
}
