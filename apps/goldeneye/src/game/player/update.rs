//! The player's two animation entry points around the movement commit.
//!
//! `animation_stage` is the seconds stage's component tick (`0x80129ed0` ->
//! `0x80302a90` -> animator virtual +18). It runs before the commit and marks
//! the item (flag 0x400), so the world item pass does not tick it again.
//! `item_update` is the handler update `0x801312c0` -> `0x801314b0`, which
//! poses the skeleton and reruns the eye after movement and physics.
//!
//! Only the first-person animator and the eye producer are reconstructed.
use super::{Owned, phase21::update::read_eye};
use anyhow::{Context, Result};
use ge_core::{
    animation::{
        live::Unreconstructed,
        script_child::{rate, tick},
    },
    camera::EyeProduction,
    frame::step::StepGlobals,
    mission::player::{components::Identity, world::World},
};
use serde::Serialize;

/// Script command scan budget; a host bound, not a source limit.
const MAXIMUM_ENTRIES: usize = 4096;
const FIRST_SLOT: u8 = 0;
const SECOND_SLOT: u8 = 1;
/// +0x994 standing actions that drive the first slot's coordinate.
const SCALED_MODES: [u32; 2] = [0x0900_0765, 0x0900_07a7];

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
pub(crate) struct Progress {
    /// Item passes that ran the handler update.
    pub updates: u64,
    /// Handler and component evaluations that committed a first-person pose.
    pub commits: u64,
    /// Component ticks of the first-person animator.
    pub ticks: u64,
    /// Eye producer runs that wrote the view caches.
    pub eyes: u64,
    /// The first reached branch without a producer. Animation stops there and
    /// the skeleton keeps its last committed pose.
    pub pending: Option<&'static str>,
    /// Committed eye height over the player item, from the latest producer run.
    pub eye_height: Option<f32>,
}

/// An unreconstructed branch latches; anything else is a failure.
fn reached(result: Result<()>) -> Result<Option<&'static str>> {
    match result {
        Ok(()) => Ok(None),
        Err(error) => match error.downcast_ref::<Unreconstructed>() {
            Some(branch) => Ok(Some(branch.0)),
            None => Err(error),
        },
    }
}

impl Owned {
    fn animated_receiver(&self) -> Option<Identity> {
        if !self.phase21.as_ref().is_some_and(|p| p.scheduled()) {
            return None;
        }
        self.components
            .preparation
            .first_person()
            .map(|fp| fp.animator().identity())
    }

    /// The handler update of one ordinary item pass, after phase 21 scheduled
    /// the camera.
    pub fn item_update(&mut self, world: &mut World) -> Result<()> {
        let Some(receiver) = self.animated_receiver() else {
            return Ok(());
        };
        self.handler_update(receiver, world)?;
        self.progress.updates = self
            .progress
            .updates
            .checked_add(1)
            .context("player update count overflow")?;
        Ok(())
    }

    /// The first-person animator's clocks and trailing evaluation.
    pub fn animation_stage(&mut self, step: &StepGlobals) -> Result<()> {
        match self.animated_receiver() {
            Some(receiver) => self.component_update(receiver, step),
            None => Ok(()),
        }
    }

    fn word(&self, at: u16) -> Result<u32> {
        self.reset.word(at).context("player update word is unknown")
    }

    /// The reached part of `0x801314b0`. The source gates this block on an
    /// unreconstructed view manager; the host assumes ordinary gameplay.
    fn handler_update(&mut self, receiver: Identity, world: &mut World) -> Result<()> {
        if self.progress.pending.is_none() {
            let result = self.pose(receiver);
            self.progress.pending = reached(result)?;
        }
        // 0x800f9610: the producer runs even over computed caches.
        let (read, _) = read_eye(self, world, true)?;
        if matches!(read.produced, Some(EyeProduction::Written(_))) {
            let item = self.base.item().context("player item is absent")?;
            let height = f32::from_bits(world.item(item)?.position_bits()[1]);
            self.progress.eyes += 1;
            self.progress.eye_height = Some(read.cache.eye[1] - height);
        }
        Ok(())
    }

    /// The words the hint panel consults: player +0x704 and user +0x136 and
    /// +0x137. `None` before phase 21 or while a word is unknown.
    pub fn hud_player(&self) -> Option<crate::game::live_hud::Player> {
        Some(crate::game::live_hud::Player {
            owner: ge_core::hud::hints::HintOwner::Present {
                mode_raw: self.reset.word(0x704)?,
            },
            user_bytes: self.phase21.as_ref()?.hint_bytes()?,
        })
    }

    pub fn update_progress(&self) -> Progress {
        self.progress
    }

    fn pose(&mut self, receiver: Identity) -> Result<()> {
        self.components
            .preparation
            .set_mode_speed(receiver, 1.0f32.to_bits())?;
        // Mode word +0x70c selects the second slot's coordinate and weight.
        let mode = self.word(0x70c)?;
        if matches!(mode, 0x0900_071e..=0x0900_0721 | 0x0900_0cf7..=0x0900_0cf8) {
            let coordinate = self.word(0x99c)?;
            let preparation = &mut self.components.preparation;
            preparation.set_head_coordinate(receiver, SECOND_SLOT, coordinate)?;
            preparation.set_mode_weight(receiver, SECOND_SLOT, 1.0f32.to_bits())?;
        }
        if SCALED_MODES.contains(&self.word(0x710)?) {
            let value = f32::from_bits(self.word(0x9a0)?);
            let bound = f32::from_bits(self.word(0xec4)?).mul_add(0.5 - 1.0, 1.0);
            let coordinate = if value >= bound {
                bound
            } else if value > 0.0 {
                value
            } else {
                0.0
            };
            self.components.preparation.set_head_coordinate(
                receiver,
                FIRST_SLOT,
                coordinate.to_bits(),
            )?;
        }
        // 0x80132340 writes third-person parameters only; that animator's pose
        // is not reconstructed, so only the first-person one commits.
        self.commit(receiver)
    }

    /// `0x80306d70` on the first-person animator.
    fn commit(&mut self, receiver: Identity) -> Result<()> {
        let components = &mut self.components;
        let component = components
            .first_person
            .component_source
            .as_ref()
            .context("first-person component file owner is absent")?;
        let skin = components
            .first_person
            .skin_source
            .as_ref()
            .context("first-person skin file owner is absent")?;
        if components
            .preparation
            .evaluate_animator(receiver, &mut component.temporary_sampling_source(skin))?
        {
            self.progress.commits += 1;
        }
        Ok(())
    }

    /// The first-person animator's virtual +18: clocks, then the evaluation.
    fn component_update(&mut self, receiver: Identity, step: &StepGlobals) -> Result<()> {
        if self.progress.pending.is_some() {
            return Ok(());
        }
        let result = self.tick(receiver, step);
        self.progress.pending = reached(result)?;
        Ok(())
    }

    fn tick(&mut self, receiver: Identity, step: &StepGlobals) -> Result<()> {
        let inputs = tick::Inputs {
            rate: rate::Inputs {
                current_file_data_available: true,
                baseline: step.baselines.animation,
                epsilon_bits: 0x3400_0000,
                lower_bits: 0,
                upper_bits: 1.0f32.to_bits(),
                snap_bits: 0x3f7f_be77,
                index_floor: 0,
            },
            // Replaced by the animator's own word.
            component_speed_bits: 0,
            step_bits: step.animation_scaled_step.to_bits(),
            maximum_entries: MAXIMUM_ENTRIES,
        };
        let components = &mut self.components;
        let component = components
            .first_person
            .component_source
            .as_ref()
            .context("first-person component file owner is absent")?;
        components
            .preparation
            .tick_animator(receiver, inputs, |binding| {
                component.script_position_source(binding)
            })?;
        self.progress.ticks += 1;
        self.commit(receiver)
    }
}
