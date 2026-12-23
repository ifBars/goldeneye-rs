//! Loader phases 22 through the terminal phase 25 (0x8000f4f4..0x8000f6fc).
//!
//! Wait-state promotion to phases 22 and 23 has caller-owned frame effects:
//! phase 22 runs one in-mission update, while phase 23 runs that update and the
//! restore hook. Promotion returns without dispatching the promoted phase body.
//! Phase 22 audits the last map's portals, phase 23 only queues phase 24, and
//! phase 24 selects ready phase 25 or the source input-gated phase 26.
//!
//! All external reads and calls are explicit [`Target`] providers. A pending
//! provider preserves the completed prefix and resumes without replaying it.
use anyhow::{Context, Result, bail, ensure};

use super::{
    phase::{AttemptId, PhaseState, ResourcePoll, WAIT_PHASE, WaitPoll},
    work::WorkOwner,
};

pub const PORTAL_PROBE_A: [f32; 4] = [100.0, 100.0, 100.0, 0.0];
pub const PORTAL_PROBE_B: [f32; 4] = [-123.0, -456.0, 789.0, 0.0];

#[derive(Debug, Clone, PartialEq)]
pub enum Provider<T> {
    Done(T),
    Pending(&'static str),
}

pub trait Target {
    /// Actual loader resource owner poll used by wait phase 28.
    fn poll_resource(&mut self) -> Result<ResourcePoll>;
    /// 0x8032aa10(world, -1), the last world map.
    fn last_map_present(&mut self) -> Result<Provider<bool>>;
    /// The last map's +0x1c wrapper through 0x802ed690, then its +0x0c owner.
    fn portal_owner_present(&mut self) -> Result<Provider<bool>>;
    /// Portal-owner +0x38.
    fn portal_count(&mut self) -> Result<Provider<usize>>;
    /// 0x802f2220 followed by 0x802f3c80 for one authored probe point.
    fn probe_portal(&mut self, index: usize, point: [f32; 4]) -> Result<Provider<f32>>;
    /// The source diagnostic reads the portal's +0x14..+0x1c position and logs
    /// it. The core retains only the ordinal; the host owns source-backed data.
    fn report_degenerate_portal(&mut self, index: usize) -> Result<Provider<()>>;
    /// 0x8027bf00.
    fn player_present(&mut self) -> Result<Provider<bool>>;
    /// 0x8027c020 followed by the reached no-op call.
    fn touch_player(&mut self) -> Result<Provider<()>>;
    /// Loader owner +0x66a. Exactly one selects phase 26.
    fn owner_byte_66a(&mut self) -> Result<Provider<u8>>;
    /// Small-data byte 0x806ec3ea.
    fn set_phase26_gate(&mut self, value: bool) -> Result<()>;
    /// Loader owner +0x669 = 0.
    fn clear_owner_byte_669(&mut self) -> Result<()>;
    /// 0x8023d200(0x805e0590, 0), interpreted as a signed nonzero byte.
    fn phase26_ready(&mut self) -> Result<Provider<bool>>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameAction {
    None,
    InMissionUpdate,
    InMissionUpdateThenRestore,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Advance {
    WorkBusy,
    ResourceBusy,
    Promoted { phase: u8, frame: FrameAction },
    Pending(&'static str),
    Queued { phase: u8 },
    EnteredPhase26,
    Phase26Waiting,
    MissionReady,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PortalAudit {
    pub last_map_present: Option<bool>,
    pub portal_owner_present: Option<bool>,
    pub portal_count: Option<usize>,
    pub visited: usize,
    pub degenerate: Vec<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PortalStage {
    Map,
    Owner,
    Count,
    ProbeA,
    ProbeB,
    Report,
    Complete,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase24Stage {
    Player,
    TouchPlayer,
    Branch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase26Stage {
    Stores,
    Gate,
}

#[derive(Debug)]
pub struct Cursor {
    portal_stage: PortalStage,
    portal_index: usize,
    portal_count: usize,
    phase24_stage: Phase24Stage,
    phase24_player_present: bool,
    phase26_stage: Phase26Stage,
    audit: PortalAudit,
    ready_reported: bool,
    failed: bool,
}

macro_rules! provider {
    ($expr:expr) => {
        match $expr? {
            Provider::Done(value) => value,
            Provider::Pending(reason) => return Ok(Advance::Pending(reason)),
        }
    };
}

impl Default for Cursor {
    fn default() -> Self {
        Self::new()
    }
}

impl Cursor {
    pub fn new() -> Self {
        Self {
            portal_stage: PortalStage::Map,
            portal_index: 0,
            portal_count: 0,
            phase24_stage: Phase24Stage::Player,
            phase24_player_present: false,
            phase26_stage: Phase26Stage::Stores,
            audit: PortalAudit::default(),
            ready_reported: false,
            failed: false,
        }
    }

    pub fn portal_audit(&self) -> &PortalAudit {
        &self.audit
    }

    pub fn advance(
        &mut self,
        attempt: AttemptId,
        phase: &mut PhaseState,
        work: &WorkOwner,
        target: &mut impl Target,
    ) -> Result<Advance> {
        ensure!(!self.failed, "late loader cursor failed");
        ensure!(
            !self.ready_reported,
            "late loader cursor already reported readiness"
        );
        let result = self.run(attempt, phase, work, target);
        if result.is_err() {
            self.failed = true;
        }
        result
    }

    fn run(
        &mut self,
        attempt: AttemptId,
        phase: &mut PhaseState,
        work: &WorkOwner,
        target: &mut impl Target,
    ) -> Result<Advance> {
        match phase.current() {
            WAIT_PHASE => match phase.poll(attempt, work, || target.poll_resource())? {
                WaitPoll::WorkBusy => Ok(Advance::WorkBusy),
                WaitPoll::ResourceBusy => Ok(Advance::ResourceBusy),
                WaitPoll::Promoted { phase } => Ok(Advance::Promoted {
                    phase,
                    frame: match phase {
                        22 => FrameAction::InMissionUpdate,
                        23 => FrameAction::InMissionUpdateThenRestore,
                        _ => FrameAction::None,
                    },
                }),
            },
            22 => self.run_phase22(attempt, phase, target),
            23 => {
                phase.apply_case23(attempt)?;
                Ok(Advance::Queued { phase: 24 })
            }
            24 => self.run_phase24(attempt, phase, target),
            25 => {
                self.ready_reported = true;
                Ok(Advance::MissionReady)
            }
            26 => self.run_phase26(attempt, phase, target),
            other => bail!("late loader cursor cannot dispatch phase {other}"),
        }
    }

    fn run_phase22(
        &mut self,
        attempt: AttemptId,
        phase: &mut PhaseState,
        target: &mut impl Target,
    ) -> Result<Advance> {
        loop {
            match self.portal_stage {
                PortalStage::Map => {
                    let present = provider!(target.last_map_present());
                    self.audit.last_map_present = Some(present);
                    self.portal_stage = if present {
                        PortalStage::Owner
                    } else {
                        PortalStage::Complete
                    };
                }
                PortalStage::Owner => {
                    let present = provider!(target.portal_owner_present());
                    self.audit.portal_owner_present = Some(present);
                    self.portal_stage = if present {
                        PortalStage::Count
                    } else {
                        PortalStage::Complete
                    };
                }
                PortalStage::Count => {
                    self.portal_count = provider!(target.portal_count());
                    self.audit.portal_count = Some(self.portal_count);
                    self.portal_stage = PortalStage::ProbeA;
                }
                PortalStage::ProbeA => {
                    if self.portal_index >= self.portal_count {
                        self.portal_stage = PortalStage::Complete;
                        continue;
                    }
                    let value = provider!(target.probe_portal(self.portal_index, PORTAL_PROBE_A));
                    self.portal_stage = if value == 0.0 {
                        PortalStage::ProbeB
                    } else {
                        self.finish_portal(false)?;
                        PortalStage::ProbeA
                    };
                }
                PortalStage::ProbeB => {
                    let value = provider!(target.probe_portal(self.portal_index, PORTAL_PROBE_B));
                    self.portal_stage = if value == 0.0 {
                        PortalStage::Report
                    } else {
                        self.finish_portal(false)?;
                        PortalStage::ProbeA
                    };
                }
                PortalStage::Report => {
                    provider!(target.report_degenerate_portal(self.portal_index));
                    self.finish_portal(true)?;
                    self.portal_stage = PortalStage::ProbeA;
                }
                PortalStage::Complete => {
                    phase.apply_case22(attempt)?;
                    return Ok(Advance::Queued { phase: 23 });
                }
            }
        }
    }

    fn finish_portal(&mut self, degenerate: bool) -> Result<()> {
        if degenerate {
            self.audit
                .degenerate
                .try_reserve(1)
                .context("retaining degenerate portal ordinal")?;
            self.audit.degenerate.push(self.portal_index);
        }
        self.audit.visited = self
            .audit
            .visited
            .checked_add(1)
            .context("portal visit count overflow")?;
        self.portal_index = self
            .portal_index
            .checked_add(1)
            .context("portal cursor overflow")?;
        Ok(())
    }

    fn run_phase24(
        &mut self,
        attempt: AttemptId,
        phase: &mut PhaseState,
        target: &mut impl Target,
    ) -> Result<Advance> {
        loop {
            match self.phase24_stage {
                Phase24Stage::Player => {
                    self.phase24_player_present = provider!(target.player_present());
                    self.phase24_stage = if self.phase24_player_present {
                        Phase24Stage::TouchPlayer
                    } else {
                        Phase24Stage::Branch
                    };
                }
                Phase24Stage::TouchPlayer => {
                    provider!(target.touch_player());
                    self.phase24_stage = Phase24Stage::Branch;
                }
                Phase24Stage::Branch => {
                    let next = if provider!(target.owner_byte_66a()) == 1 {
                        26
                    } else {
                        25
                    };
                    phase.apply_case24(attempt, next)?;
                    return if next == 26 {
                        Ok(Advance::EnteredPhase26)
                    } else {
                        self.ready_reported = true;
                        Ok(Advance::MissionReady)
                    };
                }
            }
        }
    }

    fn run_phase26(
        &mut self,
        attempt: AttemptId,
        phase: &mut PhaseState,
        target: &mut impl Target,
    ) -> Result<Advance> {
        loop {
            match self.phase26_stage {
                Phase26Stage::Stores => {
                    target.set_phase26_gate(true)?;
                    target.clear_owner_byte_669()?;
                    self.phase26_stage = Phase26Stage::Gate;
                }
                Phase26Stage::Gate => {
                    if provider!(target.phase26_ready()) {
                        target.set_phase26_gate(false)?;
                        phase.apply_case26(attempt)?;
                        self.ready_reported = true;
                        return Ok(Advance::MissionReady);
                    }
                    // A completed false call is a source-level wait. The next
                    // dispatch repeats both byte stores before polling again.
                    self.phase26_stage = Phase26Stage::Stores;
                    return Ok(Advance::Phase26Waiting);
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "tests/phase22.rs"]
mod tests;
