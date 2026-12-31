//! The first-person arms and the pistol they hold.
//!
//! The arms play one idle clip, fixed to the view the game already commits.
//! The original moves the live player's own first-person skeleton through its
//! script and layer system. Until its clips are bound, firing pushes these back,
//! aiming slides them under the eye, and reloading or switching dips them out
//! of sight. Those three movements are authored.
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

/// How far a shot pushes the gun back, and the seconds it takes to return.
const KICK: f32 = 0.03;
const KICK_SECONDS: f32 = 0.15;
/// How far a reload lowers the arms, and the seconds spent going each way.
const DIP: f32 = 0.35;
const DIP_SECONDS: f32 = 0.25;

pub struct Arms {
    pub rig: Rig,
    pub(super) idle: Clip,
    pub(super) camera: usize,
}

/// What a player does with the gun this frame.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Grip {
    /// From 0 at the hip to 1 at the eye.
    pub raised: f32,
    /// Shots so far; a change means the gun fired.
    pub shots: u64,
    /// How far out of sight a switch has the gun, from 0 to 1.
    pub lowered: f32,
    /// Seconds into a running reload, and its whole length.
    pub reload: Option<[f32; 2]>,
}

/// One pair of arms' place in time.
#[derive(Debug, Clone, Default)]
pub struct ArmsMotion {
    seconds: f32,
    shots: u64,
    since_shot: Option<f32>,
}

impl ArmsMotion {
    pub fn step(&mut self, grip: Grip, seconds: f32) {
        self.seconds += seconds;
        self.since_shot = if grip.shots > self.shots {
            Some(0.)
        } else {
            self.since_shot.map(|since| since + seconds)
        };
        self.shots = grip.shots;
    }

    /// The arms' shift in the view's own axes: right, up and back.
    fn shift(&self, grip: Grip, aimed: [f32; 2]) -> [f32; 3] {
        let kick = self
            .since_shot
            .map_or(0., |since| (1. - since / KICK_SECONDS).max(0.));
        let reload = grip.reload.map_or(0., |[done, whole]| {
            (done.min(whole - done) / DIP_SECONDS).clamp(0., 1.)
        });
        let dip = reload.max(grip.lowered);
        [
            aimed[0] * grip.raised,
            aimed[1] * grip.raised - DIP * dip,
            KICK * kick,
        ]
    }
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
    pub(super) fn corners(
        &self,
        motion: &ArmsMotion,
        grip: Grip,
        view: &CameraView,
    ) -> Result<Vec<Vertex>> {
        let back = unit(subtract(view.eye, view.target))?;
        let right = unit(cross(view.up, back))?;
        let axes = [right, cross(back, right), back];
        let mut corners = self.seen(motion.seconds)?;
        let shift = motion.shift(grip, sights(&corners[self.rig.carried..]));
        for corner in &mut corners {
            let own: [f32; 3] = std::array::from_fn(|axis| corner.position[axis] + shift[axis]);
            corner.position = std::array::from_fn(|lane| {
                view.eye[lane] + (0..3).map(|axis| own[axis] * axes[axis][lane]).sum::<f32>()
            });
        }
        Ok(corners)
    }

    /// The idle clip's corners in the camera bone's axes: right, up and back.
    fn seen(&self, seconds: f32) -> Result<Vec<Vertex>> {
        let palette = self.rig.palette(&self.idle.at(seconds, true))?;
        let (bone, joint) = palette
            .get(self.camera)
            .zip(self.rig.joints.get(self.camera))
            .context("camera bone is outside the skeleton")?;
        let from = bone.point(*joint);
        self.rig.corners(&palette, |point| {
            let offset = subtract(point, from);
            std::array::from_fn(|axis| (0..3).map(|row| bone.0[row][axis] * offset[row]).sum())
        })
    }
}

/// The shift right and up that puts the middle of the gun's top on the line
/// of sight. The original's own aimed position is not known.
fn sights(gun: &[Vertex]) -> [f32; 2] {
    let mut sides = [f32::INFINITY, f32::NEG_INFINITY];
    let mut top = f32::NEG_INFINITY;
    for corner in gun {
        let [x, y, _] = corner.position;
        sides = [sides[0].min(x), sides[1].max(x)];
        top = top.max(y);
    }
    if gun.is_empty() {
        return [0.; 2];
    }
    [-(sides[0] + sides[1]) / 2., -top]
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
