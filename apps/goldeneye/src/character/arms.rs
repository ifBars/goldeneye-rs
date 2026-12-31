//! The first-person arms and the gun they hold.
//!
//! The clips are the ones the game's own scripts name, fixed to the view the
//! game already commits. How they are mixed is a native stand-in: the original
//! moves the live player's own first-person skeleton through its script and
//! layer system.
use super::{
    Clip, Fade, Ground, Rig, SkinSource, blend,
    guns::{self, ArmsPlan, Grip, GunFiles, Shots},
    load_clip, select_all,
};
use anyhow::{Context, Result};
use ge_assets::{resource::GameAssets, scene::Vertex};
use ge_core::{
    animation::{skeleton::LocalPose, skinning::BoneMatrix},
    camera::CameraView,
    combat::{GunId, SwitchProgress},
    effects::Frame,
};

/// The bone the original reads the view from.
const CAMERA_TAG: u32 = 0x28;
/// Seconds a change between clips takes.
const FADE_SECONDS: f32 = 0.1;
/// Speeds that play the walking and the running clip as they are, and those
/// clips' keys. The keys' meaning is inferred.
const PACES: [[f32; 2]; 3] = [[0., 0.5], [2., 0.7], [4.2, 1.]];

/// Arms with one gun.
pub struct ArmsSet {
    pub rig: Rig,
    /// Standing to running, by key.
    pub(super) idle: Vec<(f32, Clip)>,
    pub(super) aimed: Clip,
    /// From the hip and aimed.
    pub(super) fire: [Clip; 2],
    pub(super) reload: Clip,
    pub(super) lower: Clip,
    pub(super) raise: Clip,
}

pub struct Arms {
    pub(super) guns: Vec<(GunId, ArmsSet)>,
    pub(super) camera: usize,
}

impl Arms {
    pub fn load(
        assets: &mut GameAssets,
        files: &GunFiles,
        guns: &[GunId],
        source: &SkinSource,
    ) -> Result<Self> {
        let edb = assets.load_edb(&format!("0x{:08x}", source.resource))?;
        let skins = select_all(&edb, source)?;
        let (skin, _) = skins.first().context("arms have no skin")?;
        let clip = |reference| load_clip(&edb, skin, &files.arms, reference);
        let load = |gun, plan: ArmsPlan| {
            let [hip, aimed] = plan.fire.map(clip);
            Ok(ArmsSet {
                idle: plan
                    .idle
                    .iter()
                    .map(|idle| Ok((idle.key, clip(idle.animation)?)))
                    .collect::<Result<_>>()?,
                aimed: clip(plan.aimed)?,
                fire: [hip?, aimed?],
                reload: clip(plan.reload)?,
                lower: clip(plan.lower)?,
                raise: clip(plan.raise)?,
                rig: Rig::load(assets, &edb, &skins, &files.guns, files.look(gun))?,
            })
        };
        Ok(Self {
            guns: guns::each(
                guns,
                "in first person",
                |gun| files.arms_plan(gun),
                guns::fallback_arms,
                load,
            )?,
            camera: skin
                .find_tag(&edb, CAMERA_TAG, 4096)?
                .context("arms have no camera bone")?
                .bone_index
                .into(),
        })
    }

    pub(super) fn held(&self, gun: Option<GunId>) -> Result<usize> {
        guns::held(&self.guns, gun)
    }

    /// The corners in the world, with the camera bone on `view`'s eye. The
    /// bone looks along its own -Z with +Y up, as the eye producer reads it.
    pub(super) fn corners(&self, motion: &ArmsMotion, view: &CameraView) -> Result<Vec<Vertex>> {
        self.placed(motion, view, |rig, palette, gun, place| {
            rig.corners(palette, gun, place)
        })
    }

    /// Where shots leave the gun, in the world.
    pub(super) fn muzzle(&self, motion: &ArmsMotion, view: &CameraView) -> Result<Option<Frame>> {
        self.placed(motion, view, |rig, palette, gun, place| {
            Ok(rig.muzzle(palette, gun, place))
        })
    }

    fn placed<T>(
        &self,
        motion: &ArmsMotion,
        view: &CameraView,
        finish: impl FnOnce(
            &Rig,
            &[BoneMatrix],
            &[Option<[f32; 16]>],
            &dyn Fn([f32; 3]) -> [f32; 3],
        ) -> Result<T>,
    ) -> Result<T> {
        let back = unit(subtract(view.eye, view.target))?;
        let right = unit(cross(view.up, back))?;
        let axes = [right, cross(back, right), back];
        let set = &self.guns[self.held(motion.grip.gun)?].1;
        let palette = set.rig.palette(&motion.locals(set))?;
        let (bone, joint) = palette
            .get(self.camera)
            .zip(set.rig.joints.get(self.camera))
            .context("camera bone is outside the skeleton")?;
        let from = bone.point(*joint);
        let gun = set.rig.gun.places(&motion.grip, &motion.shots)?;
        finish(&set.rig, &palette, &gun, &|point| {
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

/// What the arms are busy with.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Busy {
    Holding,
    Lowering,
    Raising,
    Reloading,
    Firing,
}

/// One pair of arms' place in time.
#[derive(Debug, Clone, Default)]
pub struct ArmsMotion {
    seconds: f32,
    /// How far through a step the arms are, from 0 to 1.
    phase: f32,
    ground: Ground,
    shots: Shots,
    grip: Grip,
    fade: Fade,
}

impl ArmsMotion {
    /// Advance by `seconds` for a player at `position`.
    pub fn step(
        &mut self,
        arms: &Arms,
        grip: Grip,
        position: [f32; 3],
        seconds: f32,
    ) -> Result<()> {
        if seconds <= 0. {
            return Ok(());
        }
        let set = &arms.guns[arms.held(grip.gun)?].1;
        let before = self.clone();
        self.grip = grip;
        self.seconds += seconds;
        self.ground.follow(position, seconds);
        self.shots.step(&grip, seconds);
        let busy = self.busy(set);
        if grip.gun != before.grip.gun {
            // Another gun comes up on its own; there is nothing to fade from.
            self.fade = Fade::default();
        } else if busy != before.busy(set) && busy != Busy::Firing {
            self.fade.begin(before.locals(set));
        }
        self.fade.step(seconds, FADE_SECONDS);
        let (slow, fast, amount) = self.pace(set);
        let length = slow.seconds() + (fast.seconds() - slow.seconds()) * amount;
        self.phase = (self.phase + seconds / length.max(0.01)).rem_euclid(1.);
        Ok(())
    }

    #[cfg(test)]
    pub(super) fn gun(&self) -> Option<GunId> {
        self.grip.gun
    }

    fn busy(&self, set: &ArmsSet) -> Busy {
        match (self.grip.switch, self.grip.reload, self.shots.since) {
            (Some(SwitchProgress::Lowering(_)), ..) => Busy::Lowering,
            (Some(SwitchProgress::Raising(_)), ..) => Busy::Raising,
            (_, Some(_), _) => Busy::Reloading,
            (_, _, Some(since)) if since < set.fire[0].seconds() => Busy::Firing,
            _ => Busy::Holding,
        }
    }

    /// The two idle clips around the player's speed, and how far it is from
    /// the first to the second.
    fn pace<'a>(&self, set: &'a ArmsSet) -> (&'a Clip, &'a Clip, f32) {
        let speed = self.ground.speed();
        let mut key = PACES[0][1];
        for pair in PACES.windows(2) {
            let [[from, low], [to, high]] = [pair[0], pair[1]];
            key += (high - low) * ((speed - from) / (to - from)).clamp(0., 1.);
        }
        let above = set.idle.partition_point(|(at, _)| *at <= key);
        let fast = &set.idle[above.min(set.idle.len() - 1)];
        let slow = &set.idle[above.saturating_sub(1)];
        let span = fast.0 - slow.0;
        let amount = if span > 0. {
            ((key - slow.0) / span).clamp(0., 1.)
        } else {
            0.
        };
        (&slow.1, &fast.1, amount)
    }

    pub(super) fn locals(&self, set: &ArmsSet) -> Vec<LocalPose> {
        let locals = match (self.busy(set), self.grip.switch) {
            (Busy::Lowering, Some(SwitchProgress::Lowering(at))) => set.lower.at(at, false),
            (Busy::Raising, Some(SwitchProgress::Raising(at))) => set.raise.at(at, false),
            (Busy::Reloading, _) => set.reload.at(self.grip.reload.unwrap_or_default(), false),
            (Busy::Firing, _) => {
                let at = self.shots.since.unwrap_or_default();
                let [hip, aimed] = &set.fire;
                blend(&hip.at(at, false), &aimed.at(at, false), self.grip.raised)
            }
            _ => {
                let (slow, fast, amount) = self.pace(set);
                let step = |clip: &Clip| clip.at(self.phase * clip.seconds(), true);
                let hip = blend(&step(slow), &step(fast), amount);
                blend(&hip, &set.aimed.at(self.seconds, true), self.grip.raised)
            }
        };
        self.fade.mix(locals, FADE_SECONDS)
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
