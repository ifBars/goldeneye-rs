//! Source 80364b20: the physics manager step run from the PhysicsScaled and
//! PhysicsSecondary frame slots. Body virtuals and manager services are hooks;
//! gate bytes are re-read at every check because earlier virtuals may write
//! them.
use anyhow::{Result, ensure};

/// Manager flag word +0x58 bit enabling the solver services.
pub const MANAGER_SOLVER: u32 = 0x2;
/// Physics flag word +0x8 bits gating manager passes.
pub const BODY_SUSPENDED: u16 = 0x20;
pub const BODY_NO_CONTACT_PASS: u16 = 0x8;

/// Host bound on the substep count (the source loop is unbounded).
pub const SUBSTEP_BUDGET: u32 = 1 << 16;

/// Body bytes and flags read by the manager.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BodyGate {
    /// +0x5d
    pub registered: u8,
    /// +0x8
    pub flags: u16,
    /// +0x5e
    pub post_pass: u8,
    /// +0x5f
    pub event_pending: u8,
}
impl BodyGate {
    fn active(self) -> bool {
        self.registered != 0 && self.flags & BODY_SUSPENDED == 0
    }
}

/// Calls in source order. Body indices follow the manager array (+0xc).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ManagerCall {
    /// Physics virtual +0x5c with the substep (800ef380 for path bodies).
    PreStep {
        body: usize,
        step: f32,
    },
    /// Virtual +0x68 (800ef8d0).
    Prepare {
        body: usize,
    },
    /// Virtual +0x60 with the substep: the contact pass 800f12d0.
    ContactPass {
        body: usize,
        step: f32,
    },
    /// 8032de50 on the engine global at r13-0x4c18.
    Service8032de50,
    /// Solver block: virtual +0x78 on every body, then 80363950 and 80364150.
    SolverHook {
        body: usize,
    },
    Solver80363950,
    Solver80364150,
    /// 803646a0 with the substep.
    Integrate {
        step: f32,
    },
    /// Virtual +0x6c (800efaf0) for bodies with +0x5e set.
    PostPass {
        body: usize,
    },
    /// 803645a0 with the substep (solver flag only).
    Solver803645a0 {
        step: f32,
    },
    /// Virtual +0x70(0) for bodies whose +0x5f equals one; +0x5f is cleared.
    Event {
        body: usize,
    },
    /// After all substeps: virtual +0x64 (800f1810).
    Final {
        body: usize,
    },
}

pub trait ManagerHooks {
    /// Manager +0x8, re-read before every body pass.
    fn body_count(&mut self) -> Result<usize>;
    fn gate(&mut self, body: usize) -> Result<BodyGate>;
    /// Clears +0x5f (pass one and the event pass both store zero).
    fn clear_event(&mut self, body: usize) -> Result<()>;
    fn call(&mut self, call: ManagerCall) -> Result<()>;
}

/// Substep count and length: halve while the step exceeds the manager's
/// maximum (+0x54); `fcmpo gt` stops on an unordered pair. The source count
/// would wrap after 32 doublings; the host budget rejects long before that.
pub fn substeps(seconds: f32, max_step: f32) -> Result<(u32, f32)> {
    let mut step = seconds;
    let mut count = 1u32;
    while step > max_step {
        step *= 0.5;
        count <<= 1;
        ensure!(
            count <= SUBSTEP_BUDGET,
            "physics substep host budget exceeded"
        );
    }
    Ok((count, step))
}

/// Runs one manager step. `manager_flags` is +0x58 as read at each check.
pub fn step(
    seconds: f32,
    max_step: f32,
    manager_flags: u32,
    hooks: &mut impl ManagerHooks,
) -> Result<(u32, f32)> {
    let (count, step) = substeps(seconds, max_step)?;
    for _ in 0..count {
        for body in 0..hooks.body_count()? {
            hooks.clear_event(body)?;
            if hooks.gate(body)?.active() {
                hooks.call(ManagerCall::PreStep { body, step })?;
            }
        }
        for body in 0..hooks.body_count()? {
            if hooks.gate(body)?.active() {
                hooks.call(ManagerCall::Prepare { body })?;
            }
        }
        for body in 0..hooks.body_count()? {
            let gate = hooks.gate(body)?;
            if gate.active() && gate.flags & BODY_NO_CONTACT_PASS == 0 {
                hooks.call(ManagerCall::ContactPass { body, step })?;
            }
        }
        hooks.call(ManagerCall::Service8032de50)?;
        if manager_flags & MANAGER_SOLVER != 0 {
            for body in 0..hooks.body_count()? {
                hooks.call(ManagerCall::SolverHook { body })?;
            }
            hooks.call(ManagerCall::Solver80363950)?;
            hooks.call(ManagerCall::Solver80364150)?;
        }
        hooks.call(ManagerCall::Integrate { step })?;
        for body in 0..hooks.body_count()? {
            let gate = hooks.gate(body)?;
            if gate.active() && gate.post_pass != 0 {
                hooks.call(ManagerCall::PostPass { body })?;
            }
        }
        if manager_flags & MANAGER_SOLVER != 0 {
            hooks.call(ManagerCall::Solver803645a0 { step })?;
        }
        for body in 0..hooks.body_count()? {
            if hooks.gate(body)?.event_pending == 1 {
                hooks.call(ManagerCall::Event { body })?;
                hooks.clear_event(body)?;
            }
        }
    }
    for body in 0..hooks.body_count()? {
        if hooks.gate(body)?.active() {
            hooks.call(ManagerCall::Final { body })?;
        }
    }
    Ok((count, step))
}
