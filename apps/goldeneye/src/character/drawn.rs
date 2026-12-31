//! The local players' characters and first-person arms on the GPU.
use super::{Animator, Arms, ArmsMotion, Grip, Model, Placement, Rig, Stance};
use anyhow::{Context, Result};
use ge_core::camera::CameraView;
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
    scene: GpuScene,
    animator: Animator,
    placement: Option<Placement>,
    /// The last update posed the model.
    pub(super) present: bool,
}

/// One posed copy of the model for each local player.
pub struct DrawnPlayers {
    model: Box<Model>,
    pub(super) players: Vec<Player>,
}

impl DrawnPlayers {
    pub fn upload(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        model: Box<Model>,
        format: wgpu::TextureFormat,
        players: usize,
    ) -> Result<Self> {
        let players = (0..players)
            .map(|_| {
                Ok(Player {
                    scene: model.rig.upload(device, queue, format)?,
                    animator: Animator::default(),
                    placement: None,
                    present: false,
                })
            })
            .collect::<Result<_>>()?;
        Ok(Self { model, players })
    }

    /// Pose one player `seconds` after the last update. Call it once a frame,
    /// before the frame's encoder is submitted. A dead player has no pose; the
    /// model falls where it last stood.
    pub fn update(
        &mut self,
        queue: &wgpu::Queue,
        player: usize,
        pose: Option<(Placement, Stance)>,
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
        player.present = true;
        let vertices = player
            .animator
            .step(&self.model, placement, stance, seconds)?;
        player.scene.update_vertices(queue, &vertices)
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
        let Some(player) = self.players.get(player).filter(|player| player.present) else {
            return Ok(false);
        };
        player.scene.update_view(queue, view.index, matrix)?;
        player
            .scene
            .encode_view(encoder, color, depth, Clear::Nothing, view);
        Ok(true)
    }
}

/// One posed copy of the arms for each local player's view.
pub struct DrawnArms {
    arms: Box<Arms>,
    players: Vec<(GpuScene, ArmsMotion)>,
}

impl DrawnArms {
    pub fn upload(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        arms: Box<Arms>,
        format: wgpu::TextureFormat,
        players: usize,
    ) -> Result<Self> {
        let players = (0..players)
            .map(|_| {
                Ok((
                    arms.rig.upload(device, queue, format)?,
                    ArmsMotion::default(),
                ))
            })
            .collect::<Result<_>>()?;
        Ok(Self { arms, players })
    }

    /// Draw a player's own arms over their finished view, `seconds` after the
    /// last frame. They ignore the level's depth, so that a wall cannot cut
    /// the pistol off. Whether the original does so is not known. Call it at
    /// most once a frame for each player: the view is its player's.
    pub fn encode(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        [color, depth]: [&wgpu::TextureView; 2],
        (camera, matrix): (&CameraView, [f32; 16]),
        view: ViewTarget,
        (grip, seconds): (Grip, f32),
    ) -> Result<()> {
        let (scene, motion) = self
            .players
            .get_mut(view.index)
            .context("drawn arms index is out of range")?;
        motion.step(grip, seconds);
        scene.update_vertices(queue, &self.arms.corners(motion, grip, camera)?)?;
        scene.update_view(queue, view.index, matrix)?;
        scene.encode_view(encoder, color, depth, Clear::Depth, view);
        Ok(())
    }
}
