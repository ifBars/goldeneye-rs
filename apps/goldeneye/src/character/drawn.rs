//! The local players' characters and first-person arms on the GPU.
use super::{Animator, Arms, ArmsMotion, Grip, Model, Placement, Rig, Stance};
use anyhow::{Context, Result};
use ge_core::{camera::CameraView, effects::Frame};
use ge_render::{Clear, GpuScene, ViewTarget};

impl Rig {
    fn upload(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
    ) -> Result<GpuScene> {
        GpuScene::upload(device, queue, &self.scene, &self.materials, format)
    }
}

pub(super) struct Player {
    model: Model,
    /// The model with each of its guns.
    scenes: Vec<GpuScene>,
    animator: Animator,
    placement: Option<Placement>,
    /// Which scene the last update posed.
    pub(super) posed: Option<usize>,
}

/// Each local player's own character.
pub struct DrawnPlayers {
    pub(super) players: Vec<Player>,
}

impl DrawnPlayers {
    pub fn upload(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        models: Vec<Model>,
        format: wgpu::TextureFormat,
    ) -> Result<Self> {
        let players = models
            .into_iter()
            .map(|model| {
                Ok(Player {
                    scenes: model
                        .guns
                        .iter()
                        .map(|(_, set)| set.rig.upload(device, queue, format))
                        .collect::<Result<_>>()?,
                    model,
                    animator: Animator::default(),
                    placement: None,
                    posed: None,
                })
            })
            .collect::<Result<_>>()?;
        Ok(Self { players })
    }

    /// Pose one player `seconds` after the last update. Call it once a frame,
    /// before the frame's encoder is submitted. A dead player has no pose; the
    /// model falls where it last stood.
    pub fn update(
        &mut self,
        queue: &wgpu::Queue,
        player: usize,
        pose: Option<(Placement, Stance)>,
        grip: Grip,
        seconds: f32,
    ) -> Result<()> {
        let player = self
            .players
            .get_mut(player)
            .context("drawn player index is out of range")?;
        let (placement, stance) = match (pose, player.placement) {
            (Some(pose), _) => pose,
            (None, Some(last)) => (last, Stance::Dead),
            (None, None) => return Ok(()),
        };
        player.placement = Some(placement);
        let vertices = player
            .animator
            .step(&player.model, placement, stance, grip, seconds)?;
        let gun = player.model.held(player.animator.gun())?;
        player.posed = Some(gun);
        player.scenes[gun].update_vertices(queue, &vertices)
    }

    /// Where a player's shots leave the gun others see.
    pub fn muzzle(&self, player: usize) -> Result<Option<Frame>> {
        match self.players.get(player) {
            Some(Player {
                model,
                animator,
                placement: Some(placement),
                ..
            }) => animator.muzzle(model, *placement),
            _ => Ok(None),
        }
    }

    /// Draw a player into one view of targets that already hold the level.
    /// Returns whether there was a posed model to draw.
    pub fn encode(
        &self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        [color, depth]: [&wgpu::TextureView; 2],
        player: usize,
        matrix: [f32; 16],
        view: ViewTarget,
    ) -> Result<bool> {
        let Some(scene) = self
            .players
            .get(player)
            .and_then(|player| player.scenes.get(player.posed?))
        else {
            return Ok(false);
        };
        scene.update_view(queue, view.index, matrix)?;
        scene.encode_view(encoder, color, depth, Clear::Nothing, view);
        Ok(true)
    }
}

struct OwnArms {
    arms: Arms,
    /// The arms with each gun.
    scenes: Vec<GpuScene>,
    motion: ArmsMotion,
}

/// Each local player's own arms.
pub struct DrawnArms {
    players: Vec<OwnArms>,
}

/// What a player's own arms need to know each frame.
#[derive(Debug, Clone, Copy)]
pub struct Hands<'a> {
    pub camera: &'a CameraView,
    pub matrix: [f32; 16],
    pub position: [f32; 3],
    pub grip: Grip,
    /// Since the last frame.
    pub seconds: f32,
}

impl DrawnArms {
    pub fn upload(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        arms: Vec<Arms>,
        format: wgpu::TextureFormat,
    ) -> Result<Self> {
        let players = arms
            .into_iter()
            .map(|arms| {
                Ok(OwnArms {
                    scenes: arms
                        .guns
                        .iter()
                        .map(|(_, set)| set.rig.upload(device, queue, format))
                        .collect::<Result<_>>()?,
                    arms,
                    motion: ArmsMotion::default(),
                })
            })
            .collect::<Result<_>>()?;
        Ok(Self { players })
    }

    /// Move a player's arms on and return where their shots leave the gun. Call
    /// it once a frame, before [`Self::encode`].
    pub fn update(
        &mut self,
        queue: &wgpu::Queue,
        player: usize,
        hands: Hands<'_>,
    ) -> Result<Option<Frame>> {
        let OwnArms {
            arms,
            scenes,
            motion,
        } = self
            .players
            .get_mut(player)
            .context("drawn arms index is out of range")?;
        motion.step(arms, hands.grip, hands.position, hands.seconds)?;
        let scene = &scenes[arms.held(hands.grip.gun)?];
        scene.update_vertices(queue, &arms.corners(motion, hands.camera)?)?;
        arms.muzzle(motion, hands.camera)
    }

    /// Draw a player's own arms over their finished view. They ignore the
    /// level's depth, so that a wall cannot cut the gun off. Whether the
    /// original does so is not known. Call it at most once a frame for each
    /// player: the view is its player's.
    pub fn encode(
        &self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        [color, depth]: [&wgpu::TextureView; 2],
        hands: Hands<'_>,
        view: ViewTarget,
    ) -> Result<()> {
        let OwnArms { arms, scenes, .. } = self
            .players
            .get(view.index)
            .context("drawn arms index is out of range")?;
        let scene = &scenes[arms.held(hands.grip.gun)?];
        scene.update_view(queue, view.index, hands.matrix)?;
        scene.encode_view(encoder, color, depth, Clear::Depth, view);
        Ok(())
    }
}
