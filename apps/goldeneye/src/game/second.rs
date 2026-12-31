//! The second local player's place in the mission: created beside the first
//! player once that one can move, then stepped with the same movement rules.
use super::{
    live_movement::{Evidence, LiveMovement, item_pose},
    player::guest::Guest,
    presentation::CameraSnapshot,
    split::{PlayerPose, PlayerView},
    world::OwnedWorld,
};
use crate::{gameplay_input::local_players::LocalInput, mission::MissionContext};
use anyhow::{Context, Result};
use ge_core::versus::SplitLayout;
use std::time::Duration;

/// How far to the side of the first player the second one starts, in metres,
/// and the least that is accepted before the other side is tried.
const START_DISTANCE: f32 = 1.5;
const START_MINIMUM: f32 = 0.8;
const START_STEP: Duration = Duration::from_micros(16_667);
const START_STEPS: usize = 90;

pub(super) struct Second {
    pub movement: LiveMovement,
    guest: Option<Guest>,
    camera: Option<CameraSnapshot>,
    layout: SplitLayout,
}

impl Second {
    pub fn build(context: &MissionContext, layout: SplitLayout) -> Result<Self> {
        Ok(Self {
            movement: LiveMovement::build(context)?.yielding(),
            guest: None,
            camera: None,
            layout,
        })
    }

    /// One frame, after the first player's.
    pub fn step(
        &mut self,
        context: &MissionContext,
        world: &mut OwnedWorld,
        input: Option<LocalInput>,
        probe: Option<[f32; 2]>,
        elapsed: Duration,
    ) -> Result<()> {
        let guest = match &mut self.guest {
            Some(guest) => {
                let owners = guest.movement_owners()?;
                self.movement.step(context, owners, input, probe, elapsed)?;
                guest
            }
            none => {
                let Some(mut guest) = world.guest()? else {
                    return Ok(());
                };
                step_aside(context, &mut guest)?;
                none.insert(guest)
            }
        };
        self.camera = Some(CameraSnapshot::live(guest.view()?)?.for_split(self.layout));
        Ok(())
    }

    pub fn place(&mut self, context: &MissionContext, pose: PlayerPose) -> Result<()> {
        let guest = self
            .guest
            .as_mut()
            .context("the second player has not started yet")?;
        self.movement.place(context, guest.movement_owners()?, pose)
    }

    pub fn pose(&self) -> Option<PlayerPose> {
        self.guest.as_ref().map(|guest| item_pose(guest.item()))
    }

    pub fn view(&self) -> PlayerView {
        PlayerView {
            camera: self.camera,
            aim: self.movement.aim_point(),
            pose: self.pose(),
            crouch: self.movement.crouch().amount(),
            falling: self.movement.falling(),
            ..PlayerView::default()
        }
    }

    pub fn evidence(&self) -> &Evidence {
        self.movement.evidence()
    }
}

/// Walks the guest sideways from the first player's position. Walking keeps
/// it on the floor and out of walls, which a plain offset would not.
fn step_aside(context: &MissionContext, guest: &mut Guest) -> Result<()> {
    let start = item_pose(guest.item());
    let mut best = (0., start);
    for side in [1., -1.] {
        let mut walk = LiveMovement::build(context)?;
        walk.place(context, guest.movement_owners()?, start)?;
        let mut travelled = 0.;
        for _ in 0..START_STEPS {
            let owners = guest.movement_owners()?;
            walk.step(context, owners, None, Some([side, 0.]), START_STEP)?;
            travelled = distance(start, item_pose(guest.item()));
            if travelled >= START_DISTANCE {
                break;
            }
        }
        if travelled > best.0 {
            best = (travelled, item_pose(guest.item()));
        }
        if best.0 >= START_MINIMUM {
            break;
        }
    }
    let pose = PlayerPose {
        yaw: start.yaw,
        ..best.1
    };
    LiveMovement::build(context)?.place(context, guest.movement_owners()?, pose)
}

fn distance(a: PlayerPose, b: PlayerPose) -> f32 {
    (a.position[0] - b.position[0]).hypot(a.position[2] - b.position[2])
}
