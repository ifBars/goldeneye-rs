//! Loader phases 22 to 26, entered once phase 21 queues phase 22. The host
//! polls the wait barrier with the real providers and stops at the promotion:
//! the caller owes an in-mission update (0x800082a0) before the phase-22 body,
//! and the frame scheduler is not bound to the loader.
use anyhow::{Context, Result, bail, ensure};
use ge_core::mission::{
    loader::{
        phase::ResourcePoll,
        phase22::{Advance, Cursor, FrameAction, Provider, Target},
    },
    triggers::Registry,
};

use super::{Attempt, Run, resources_complete};
use crate::game::world::post_trigger_resources;

pub(super) struct Late {
    #[expect(
        dead_code,
        reason = "The cursor resumes once a frame scheduler runs the promotion's update."
    )]
    cursor: Cursor,
}

struct Providers<'a> {
    hook: &'a Attempt,
    registry: &'a Registry,
    resources: &'a post_trigger_resources::Owned,
    polls: &'a mut usize,
}

/// The phase bodies run only after their promotion's frame update.
const BODY: &str = "loader_phase22_body";

impl Target for Providers<'_> {
    fn poll_resource(&mut self) -> Result<ResourcePoll> {
        *self.polls += 1;
        resources_complete(self.hook, self.registry, self.resources)
    }
    fn last_map_present(&mut self) -> Result<Provider<bool>> {
        Ok(Provider::Pending(BODY))
    }
    fn portal_owner_present(&mut self) -> Result<Provider<bool>> {
        Ok(Provider::Pending(BODY))
    }
    fn portal_count(&mut self) -> Result<Provider<usize>> {
        Ok(Provider::Pending(BODY))
    }
    fn probe_portal(&mut self, _: usize, _: [f32; 4]) -> Result<Provider<f32>> {
        Ok(Provider::Pending(BODY))
    }
    fn report_degenerate_portal(&mut self, _: usize) -> Result<Provider<()>> {
        Ok(Provider::Pending(BODY))
    }
    fn player_present(&mut self) -> Result<Provider<bool>> {
        Ok(Provider::Pending(BODY))
    }
    fn touch_player(&mut self) -> Result<Provider<()>> {
        Ok(Provider::Pending(BODY))
    }
    fn owner_byte_66a(&mut self) -> Result<Provider<u8>> {
        Ok(Provider::Pending(BODY))
    }
    fn set_phase26_gate(&mut self, _: bool) -> Result<()> {
        bail!("loader phase 26 is not reachable yet")
    }
    fn clear_owner_byte_669(&mut self) -> Result<()> {
        bail!("loader phase 26 is not reachable yet")
    }
    fn phase26_ready(&mut self) -> Result<Provider<bool>> {
        Ok(Provider::Pending(BODY))
    }
}

impl Run {
    /// Stores phase 21's wait/pending words and advances the late cursor to the
    /// first effect without an owner, whose name it returns.
    pub fn enter_late_phases(
        &mut self,
        hook: &Attempt,
        registry: &Registry,
        resources: &post_trigger_resources::Owned,
    ) -> Result<&'static str> {
        hook.ensure_current()?;
        ensure!(
            self.late.is_none(),
            "late loader phases were already entered"
        );
        self.phase.apply_case21(self.attempt)?;
        let mut cursor = Cursor::new();
        let mut advance = None;
        for _ in 0..128 {
            let step = cursor.advance(
                self.attempt,
                &mut self.phase,
                &self.work,
                &mut Providers {
                    hook,
                    registry,
                    resources,
                    polls: &mut self.resource_polls,
                },
            )?;
            if step != Advance::WorkBusy {
                advance = Some(step);
                break;
            }
            self.busy_polls += 1;
        }
        let pending = match advance.context("late loader work stayed busy")? {
            Advance::Promoted {
                frame: FrameAction::InMissionUpdate,
                ..
            } => {
                self.promotions += 1;
                "loader_phase22_in_mission_update_800082a0"
            }
            other => bail!("late loader entry advanced unexpectedly: {other:?}"),
        };
        self.late = Some(Late { cursor });
        hook.ensure_current()?;
        Ok(pending)
    }
}
