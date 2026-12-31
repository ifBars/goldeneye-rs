//! The first-person arms and the pistol they hold.
//!
//! The arms play one idle clip, fixed to the view the game already commits.
//! The original moves the live player's own first-person skeleton through its
//! script and layer system; firing, reloading and aiming do not move these.
use super::{Clip, PISTOL, Rig, load_clip, select};
use anyhow::{Context, Result};
use ge_assets::{resource::GameAssets, scene::Vertex};
use ge_core::camera::CameraView;

const RESOURCE: u32 = 0x010a_0034;
const SKIN: u32 = 0x0d00_016f;
const ANIMATIONS: u32 = 0x0102_0016;
const IDLE: u32 = 0x8300_000b;
/// The bone the original reads the view from.
const CAMERA_TAG: u32 = 0x28;

pub struct Arms {
    pub rig: Rig,
    pub(super) idle: Clip,
    pub(super) camera: usize,
}

impl Arms {
    pub fn load(assets: &mut GameAssets) -> Result<Self> {
        let edb = assets.load_edb(&format!("0x{RESOURCE:08x}"))?;
        let owner = assets.load_edb(&format!("0x{ANIMATIONS:08x}"))?;
        let skin = select(&edb, SKIN)?;
        Ok(Self {
            idle: load_clip(&edb, &skin, &owner, IDLE)?,
            camera: skin
                .find_tag(&edb, CAMERA_TAG, 4096)?
                .context("arms have no camera bone")?
                .bone_index
                .into(),
            rig: Rig::load(assets, &edb, &skin, PISTOL)?,
        })
    }

    /// The corners in the world, with the camera bone on `view`'s eye. The
    /// bone looks along its own -Z with +Y up, as the eye producer reads it.
    pub(super) fn corners(&self, seconds: f32, view: &CameraView) -> Result<Vec<Vertex>> {
        let palette = self.rig.palette(&self.idle.at(seconds, true))?;
        let (bone, joint) = palette
            .get(self.camera)
            .zip(self.rig.joints.get(self.camera))
            .context("camera bone is outside the skeleton")?;
        let from = bone.point(*joint);
        let back = unit(subtract(view.eye, view.target))?;
        let right = unit(cross(view.up, back))?;
        let axes = [right, cross(back, right), back];
        self.rig.corners(&palette, |point| {
            let offset = subtract(point, from);
            // Into the bone's own axes, then out along the view's.
            let own: [f32; 3] =
                std::array::from_fn(|axis| (0..3).map(|row| bone.0[row][axis] * offset[row]).sum());
            std::array::from_fn(|lane| {
                view.eye[lane] + (0..3).map(|axis| own[axis] * axes[axis][lane]).sum::<f32>()
            })
        })
    }
}

fn subtract(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| a[i] - b[i])
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn unit(v: [f32; 3]) -> Result<[f32; 3]> {
    let length = v.iter().map(|n| n * n).sum::<f32>().sqrt();
    anyhow::ensure!(length > 1e-6, "the view has no direction");
    Ok(v.map(|n| n / length))
}
