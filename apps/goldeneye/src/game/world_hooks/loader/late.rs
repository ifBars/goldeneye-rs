//! Loader phases 22 to 26, entered once phase 21 queues phase 22. Phases 22
//! and 23 each owe one in-mission update (0x800082a0); the frame scheduler runs
//! it and then the cursor continues. The restart-point record that follows the
//! phase-23 update (0x800cb010) is not reconstructed and is counted as skipped.
use anyhow::{Context, Result, bail, ensure};
use ge_core::mission::{
    loader::{
        phase::ResourcePoll,
        phase22::{Advance, Cursor, FrameAction, Provider, Target},
        portal::portal_distance,
    },
    triggers::Registry,
};
use serde::Serialize;

use super::{Attempt, Run, resources_complete};
use crate::game::world::post_trigger_resources;

/// Levels for which 0x8000b330 picks the loading screen 0x80188df0 never waits
/// on, so loader byte +0x66a stays zero.
const UNGATED_LEVELS: [u32; 3] = [0x0108_0004, 0x0181_016b, 0x0181_0169];

/// Each portal's vertices, in directory order.
pub(in crate::game) type PortalPolygons = Vec<Vec<[f32; 3]>>;

/// Owners the late phase bodies read. Portal polygons come from the last map
/// the world activated; `None` means they could not be retained.
pub(in crate::game) struct LateSources {
    pub level: u32,
    pub last_map_portals: Option<Option<PortalPolygons>>,
    /// The first user owns an item.
    pub player_present: bool,
}

/// Where the late loader is, for frame evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct LateStatus {
    pub phase: u8,
    /// In-mission updates the loader has consumed.
    pub in_mission_updates: u32,
    pub restart_point_skips: u32,
    pub portals_probed: usize,
    pub degenerate_portals: usize,
    pub mission_ready: bool,
    pub pending_dependency: Option<&'static str>,
}

pub(super) struct Late {
    cursor: Cursor,
    sources: LateSources,
    owed: Option<FrameAction>,
    status: LateStatus,
}

struct Providers<'a> {
    hook: &'a Attempt,
    registry: &'a Registry,
    resources: &'a post_trigger_resources::Owned,
    sources: &'a LateSources,
    polls: &'a mut usize,
}

impl Providers<'_> {
    fn portals(&self) -> Option<&PortalPolygons> {
        self.sources.last_map_portals.as_ref()?.as_ref()
    }
}

const PORTALS: &str = "loader_phase22_last_map_portals";

impl Target for Providers<'_> {
    fn poll_resource(&mut self) -> Result<ResourcePoll> {
        *self.polls += 1;
        resources_complete(self.hook, self.registry, self.resources)
    }
    fn last_map_present(&mut self) -> Result<Provider<bool>> {
        Ok(Provider::Done(self.sources.last_map_portals.is_some()))
    }
    fn portal_owner_present(&mut self) -> Result<Provider<bool>> {
        Ok(match self.portals() {
            Some(_) => Provider::Done(true),
            None => Provider::Pending(PORTALS),
        })
    }
    fn portal_count(&mut self) -> Result<Provider<usize>> {
        Ok(match self.portals() {
            Some(portals) => Provider::Done(portals.len()),
            None => Provider::Pending(PORTALS),
        })
    }
    fn probe_portal(&mut self, index: usize, point: [f32; 4]) -> Result<Provider<f32>> {
        let vertices = self
            .portals()
            .and_then(|portals| portals.get(index))
            .context("probed portal is absent")?;
        let distance = portal_distance(vertices, [point[0], point[1], point[2]])
            .context("portal polygon cannot be probed")?;
        Ok(Provider::Done(distance))
    }
    fn report_degenerate_portal(&mut self, index: usize) -> Result<Provider<()>> {
        eprintln!("possible degenerate portal {index}");
        Ok(Provider::Done(()))
    }
    fn player_present(&mut self) -> Result<Provider<bool>> {
        Ok(Provider::Done(self.sources.player_present))
    }
    fn touch_player(&mut self) -> Result<Provider<()>> {
        // 0x8027c020 only reads the user's item; the call after it is empty.
        Ok(Provider::Done(()))
    }
    fn owner_byte_66a(&mut self) -> Result<Provider<u8>> {
        Ok(if UNGATED_LEVELS.contains(&self.sources.level) {
            Provider::Done(0)
        } else {
            Provider::Pending("loader_owner_byte_66a")
        })
    }
    fn set_phase26_gate(&mut self, _: bool) -> Result<()> {
        bail!("loader phase 26 input wait is not reconstructed")
    }
    fn clear_owner_byte_669(&mut self) -> Result<()> {
        bail!("loader phase 26 input wait is not reconstructed")
    }
    fn phase26_ready(&mut self) -> Result<Provider<bool>> {
        Ok(Provider::Pending("loader_phase26_input_8023d200"))
    }
}

fn update_dependency(frame: FrameAction) -> &'static str {
    match frame {
        FrameAction::InMissionUpdateThenRestore => "loader_phase23_in_mission_update_800082a0",
        _ => "loader_phase22_in_mission_update_800082a0",
    }
}

impl Run {
    /// Stores phase 21's wait/pending words and advances the late cursor to the
    /// first effect it waits on, whose name it returns.
    pub fn enter_late_phases(
        &mut self,
        hook: &Attempt,
        registry: &Registry,
        resources: &post_trigger_resources::Owned,
        sources: LateSources,
    ) -> Result<&'static str> {
        hook.ensure_current()?;
        ensure!(
            self.late.is_none(),
            "late loader phases were already entered"
        );
        self.phase.apply_case21(self.attempt)?;
        self.late = Some(Late {
            cursor: Cursor::new(),
            sources,
            owed: None,
            status: LateStatus {
                phase: self.phase.current(),
                in_mission_updates: 0,
                restart_point_skips: 0,
                portals_probed: 0,
                degenerate_portals: 0,
                mission_ready: false,
                pending_dependency: None,
            },
        });
        let status = self.advance_late(hook, registry, resources)?;
        status
            .pending_dependency
            .context("late loader entry reached no dependency")
    }

    /// One in-mission update completed. Consumes it if a phase owed one and
    /// advances to the next dependency.
    pub fn late_update_completed(
        &mut self,
        hook: &Attempt,
        registry: &Registry,
        resources: &post_trigger_resources::Owned,
    ) -> Result<Option<LateStatus>> {
        hook.ensure_current()?;
        let Some(late) = self.late.as_mut() else {
            return Ok(None);
        };
        let Some(owed) = late.owed.take() else {
            return Ok(Some(late.status));
        };
        late.status.in_mission_updates += 1;
        if owed == FrameAction::InMissionUpdateThenRestore {
            late.status.restart_point_skips += 1;
        }
        self.advance_late(hook, registry, resources).map(Some)
    }

    fn advance_late(
        &mut self,
        hook: &Attempt,
        registry: &Registry,
        resources: &post_trigger_resources::Owned,
    ) -> Result<LateStatus> {
        let late = self.late.as_mut().context("late loader was not entered")?;
        let mut pending = None;
        // Each pass makes one cursor step; the bound covers every phase.
        for _ in 0..128 {
            if late.status.mission_ready {
                break;
            }
            let step = late.cursor.advance(
                self.attempt,
                &mut self.phase,
                &self.work,
                &mut Providers {
                    hook,
                    registry,
                    resources,
                    sources: &late.sources,
                    polls: &mut self.resource_polls,
                },
            )?;
            match step {
                Advance::WorkBusy => self.busy_polls += 1,
                Advance::Promoted { frame, .. } => {
                    self.promotions += 1;
                    if frame != FrameAction::None {
                        late.owed = Some(frame);
                        pending = Some(update_dependency(frame));
                        break;
                    }
                }
                Advance::Queued { .. } => {}
                Advance::MissionReady => late.status.mission_ready = true,
                Advance::Pending(reason) => {
                    pending = Some(reason);
                    break;
                }
                Advance::ResourceBusy => {
                    pending = Some("loader_resource_provider");
                    break;
                }
                Advance::EnteredPhase26 | Advance::Phase26Waiting => {
                    pending = Some("loader_phase26_input_8023d200");
                    break;
                }
            }
        }
        let audit = late.cursor.portal_audit();
        late.status.phase = self.phase.current();
        late.status.portals_probed = audit.visited;
        late.status.degenerate_portals = audit.degenerate.len();
        late.status.pending_dependency = pending;
        hook.ensure_current()?;
        Ok(late.status)
    }
}
