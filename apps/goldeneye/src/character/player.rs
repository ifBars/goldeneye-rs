//! A player's character as other players see it.
//!
//! The clips, the bones each one moves and the speeds they suit were read from
//! the disc's animation tables. The rules that choose and mix them here are a
//! native stand-in: the original does it through its script and layer system,
//! which does not run for drawn characters yet.
use super::{
    Clip, Fade, Ground, Rig, SkinSource,
    guns::{self, BodyPlan, Grip, GunFiles, Shots},
    load_clip, select_all,
};
use anyhow::{Context, Result};
use ge_assets::{resource::GameAssets, scene::Vertex};
use ge_core::{animation::skeleton::LocalPose, combat::GunId};
use std::f32::consts::{FRAC_PI_4, PI, TAU};

/// Where a model stands: its position between the feet, and its yaw in
/// radians. Zero faces +Z.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    pub position: [f32; 3],
    pub yaw: f32,
}

/// What the game says about a drawn character, beyond where it is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Stance {
    #[default]
    Standing,
    /// Suspecting nothing, with the gun lowered.
    Calm,
    Crouched,
    /// In the air.
    Falling,
    Dead,
}

/// How the legs move, and the clip's place in each row of [`STEPS`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Gait {
    Run,
    Walk,
    CrouchFast,
    CrouchSlow,
}

impl Gait {
    fn of(crouched: bool, speed: f32) -> Self {
        match crouched {
            false if speed > 2.9 => Self::Run,
            false => Self::Walk,
            true if speed > 1.7 => Self::CrouchFast,
            true => Self::CrouchSlow,
        }
    }

    /// Speed at which the clip's planted foot stays still, in units a second.
    fn speed(self) -> f32 {
        [3.85, 2., 2.4, 1.1][self as usize]
    }
}

/// The body with one gun. Each clip comes standing and crouched.
pub struct BodySet {
    pub rig: Rig,
    pub(super) poses: [Clip; 2],
    pub(super) fire: [Clip; 2],
    pub(super) reload: [Clip; 2],
}

pub struct Model {
    pub(super) guns: Vec<(GunId, BodySet)>,
    pub(super) die: Clip,
    /// Legs leaving the ground, falling and landing.
    pub(super) air: [Clip; 3],
    /// By direction, clockwise from ahead, then by [`Gait`].
    pub(super) steps: Vec<[Clip; 4]>,
    /// Standing and walking at ease. Players never are.
    pub(super) calm: Option<[Clip; 2]>,
    /// The upper body's answer to a hit.
    pub(super) flinch: Option<Clip>,
}

const DIE: u32 = 0x8300_0118;
const AIR: [u32; 3] = [0x8300_00d6, 0x8300_00d5, 0x8300_00d4];
/// The original leaves the first of those after five frames.
const TAKE_OFF_SECONDS: f32 = 5. / 30.;
const STEPS: [[u32; 4]; 8] = [
    [0x8300_0013, 0x8300_0014, 0x8300_0020, 0x8300_002a],
    [0x8300_0007, 0x8300_0008, 0x8300_0023, 0x8300_002d],
    [0x8300_000b, 0x8300_000c, 0x8300_0025, 0x8300_002f],
    [0x8300_0015, 0x8300_0016, 0x8300_0021, 0x8300_002b],
    [0x8300_000d, 0x8300_000e, 0x8300_001c, 0x8300_0026],
    [0x8300_0011, 0x8300_0018, 0x8300_001e, 0x8300_0028],
    [0x8300_0009, 0x8300_000a, 0x8300_0024, 0x8300_002e],
    [0x8300_0005, 0x8300_0006, 0x8300_0022, 0x8300_002c],
];

/// Bones a movement clip drives: the root, the hips and the legs. The rest
/// keep the weapon pose. The disc stores the same mask.
fn moves(bone: usize) -> bool {
    !(3..=26).contains(&bone)
}

impl Model {
    pub fn load(
        assets: &mut GameAssets,
        files: &GunFiles,
        guns: &[GunId],
        body: &SkinSource,
    ) -> Result<Self> {
        let edb = assets.load_edb(&format!("0x{:08x}", body.resource))?;
        let skins = select_all(&edb, body)?;
        let (skin, _) = skins.first().context("character has no skins")?;
        let clip = |reference| load_clip(&edb, skin, &files.body, reference);
        let both = |[standing, crouched]: [u32; 2]| {
            Ok::<_, anyhow::Error>([clip(standing)?, clip(crouched)?])
        };
        let load = |gun, plan: BodyPlan| {
            Ok(BodySet {
                poses: both(plan.poses)?,
                fire: both(plan.fire)?,
                reload: both(plan.reload)?,
                rig: Rig::load(assets, &edb, &skins, &files.guns, files.look(gun))?,
            })
        };
        let guns = guns::each(
            guns,
            "on the other player",
            |gun| files.body_plan(gun),
            guns::fallback_body,
            load,
        )?;
        let [leave, fall, land] = AIR.map(clip);
        Ok(Self {
            guns,
            die: clip(DIE)?,
            calm: None,
            flinch: None,
            air: [leave?, fall?, land?],
            steps: STEPS
                .into_iter()
                .map(|row| {
                    let [run, walk, fast, slow] = row.map(clip);
                    Ok([run?, walk?, fast?, slow?])
                })
                .collect::<Result<_>>()?,
        })
    }

    pub(super) fn held(&self, gun: Option<GunId>) -> Result<usize> {
        guns::held(&self.guns, gun)
    }
}

/// The rig's corners in the world.
fn corners(
    rig: &Rig,
    locals: &[LocalPose],
    gun: &[Option<[f32; 16]>],
    placement: Placement,
) -> Result<Vec<Vertex>> {
    let (sin, cos) = placement.yaw.sin_cos();
    let [px, py, pz] = placement.position;
    rig.corners(&rig.palette(locals)?, gun, |[x, y, z]| {
        [px + x * cos + z * sin, py + y, pz - x * sin + z * cos]
    })
}

/// Speed above which a character's legs move, in units per second.
const MOVING_SPEED: f32 = 0.4;
/// Seconds a change of clip takes.
const FADE_SECONDS: f32 = 0.15;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Hands {
    Holding,
    Firing,
    Reloading,
    Flinching,
}

/// What a character does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Action {
    pub stance: Stance,
    pub hands: Hands,
    /// The direction, as a place in [`Model::steps`], and the gait.
    pub step: Option<(usize, Gait)>,
}

/// One drawn character's place in its clips.
#[derive(Debug, Clone)]
pub struct Animator {
    pub(super) action: Action,
    /// Since the stance began.
    seconds: f32,
    /// The stance began with a landing.
    landed: bool,
    /// How far through a step the legs are, from 0 to 1. A change of direction
    /// or gait keeps it.
    phase: f32,
    fade: Fade,
    ground: Ground,
    shots: Shots,
    grip: Grip,
}

impl Default for Animator {
    fn default() -> Self {
        Self {
            action: Action {
                stance: Stance::Standing,
                hands: Hands::Holding,
                step: None,
            },
            seconds: 0.,
            landed: false,
            phase: 0.,
            fade: Fade::default(),
            ground: Ground::default(),
            shots: Shots::default(),
            grip: Grip::default(),
        }
    }
}

impl Animator {
    /// Advance by `seconds` to `placement` and return the model's corners.
    pub fn step(
        &mut self,
        model: &Model,
        placement: Placement,
        stance: Stance,
        grip: Grip,
        seconds: f32,
    ) -> Result<Vec<Vertex>> {
        // The dead keep what they held.
        let grip = if stance == Stance::Dead {
            self.grip
        } else {
            grip
        };
        let gun = model.held(grip.gun)?;
        let set = &model.guns[gun].1;
        if seconds > 0. {
            let before = self.clone();
            self.grip = grip;
            self.shots.step(&grip, seconds);
            self.ground.follow(placement.position, seconds);
            let action = self.choose(model, set, placement.yaw, stance);
            if action != self.action {
                // A shot shows at once.
                if action.hands != Hands::Firing || self.action.hands == Hands::Firing {
                    self.fade.begin(before.locals(model, set));
                } else {
                    self.fade = Fade::default();
                }
                if action.stance != self.action.stance {
                    self.landed = self.action.stance == Stance::Falling;
                    self.seconds = 0.;
                }
                self.landed &= action.step.is_none();
                if self.action.step.is_none() {
                    self.phase = 0.;
                }
                self.action = action;
            }
            self.seconds += seconds;
            // Feet follow the ground: slower steps when slow.
            if let Some((direction, gait)) = action.step {
                let clip = &model.steps[direction][gait as usize];
                let pace = self.ground.speed() / gait.speed();
                self.phase =
                    (self.phase + seconds * pace / clip.seconds().max(0.01)).rem_euclid(1.);
            }
            self.fade.step(seconds, FADE_SECONDS);
        }
        // The corners are this gun's, even when no time has passed.
        self.grip.gun = grip.gun;
        let gun = set.rig.gun.places(&self.grip, &self.shots)?;
        corners(&set.rig, &self.locals(model, set), &gun, placement)
    }

    /// The gun the character holds.
    pub(super) fn gun(&self) -> Option<GunId> {
        self.grip.gun
    }

    fn choose(&self, model: &Model, set: &BodySet, yaw: f32, stance: Stance) -> Action {
        let [x, z] = self.ground.velocity;
        let speed = self.ground.speed();
        let step = (!matches!(stance, Stance::Dead | Stance::Falling) && speed > MOVING_SPEED)
            .then(|| {
                let (sin, cos) = yaw.sin_cos();
                // Right is +X for a character that faces +Z.
                let angle = (x * cos - z * sin).atan2(x * sin + z * cos);
                // Stay with a direction a little past its share, so that one near
                // the edge does not flicker.
                let kept = self.action.step.map(|(kept, _)| kept).filter(|&kept| {
                    let off = angle - kept as f32 * FRAC_PI_4;
                    ((off + PI).rem_euclid(TAU) - PI).abs() < FRAC_PI_4 * 0.65
                });
                let direction =
                    kept.unwrap_or_else(|| (angle / FRAC_PI_4).round().rem_euclid(8.) as usize);
                (direction, Gait::of(stance == Stance::Crouched, speed))
            });
        let fire = set.fire[usize::from(stance == Stance::Crouched)].seconds();
        let hands = match (self.grip.reload, self.shots.since) {
            _ if stance == Stance::Dead => Hands::Holding,
            _ if self.flinching(model).is_some() => Hands::Flinching,
            (Some(_), _) => Hands::Reloading,
            (_, Some(since)) if since < fire => Hands::Firing,
            _ => Hands::Holding,
        };
        Action {
            stance,
            hands,
            step,
        }
    }

    /// The clip a recent hit still plays, and how far it is.
    fn flinching<'a>(&self, model: &'a Model) -> Option<(&'a Clip, f32)> {
        let (clip, since) = model.flinch.as_ref().zip(self.grip.hit)?;
        (since < clip.seconds()).then_some((clip, since))
    }

    /// The movement clip the legs play now, if any.
    fn legs(&self, model: &Model) -> Option<Vec<LocalPose>> {
        let [leave, fall, land] = &model.air;
        if let Some((direction, gait)) = self.action.step {
            let clip = &model.steps[direction][gait as usize];
            return Some(clip.at(self.phase * clip.seconds(), true));
        }
        match self.action.stance {
            Stance::Falling if self.seconds < TAKE_OFF_SECONDS => {
                Some(leave.at(self.seconds, false))
            }
            Stance::Falling => Some(fall.at(self.seconds - TAKE_OFF_SECONDS, true)),
            Stance::Standing if self.landed && self.seconds < land.seconds() => {
                Some(land.at(self.seconds, false))
            }
            _ => None,
        }
    }

    fn locals(&self, model: &Model, set: &BodySet) -> Vec<LocalPose> {
        if let (Stance::Calm, Hands::Holding, Some([stand, walk])) =
            (self.action.stance, self.action.hands, &model.calm)
        {
            let locals = if self.action.step.is_some() {
                let mut walking = walk.at(self.phase * walk.seconds(), true);
                walking[0].translation_bits[0] = 0;
                walking[0].translation_bits[2] = 0;
                walking
            } else {
                stand.at(self.seconds, true)
            };
            return self.fade.mix(locals, FADE_SECONDS);
        }
        let posture = usize::from(self.action.stance == Stance::Crouched);
        let mut locals = match (self.action.stance, self.action.hands) {
            (Stance::Dead, _) => model.die.at(self.seconds, false),
            (_, Hands::Holding) => set.poses[posture].at(self.seconds, true),
            (_, Hands::Flinching) => match self.flinching(model) {
                Some((clip, since)) => clip.at(since, false),
                None => set.poses[posture].at(self.seconds, true),
            },
            (_, Hands::Firing) => set.fire[posture].at(self.shots.since.unwrap_or_default(), false),
            (_, Hands::Reloading) => {
                set.reload[posture].at(self.grip.reload.unwrap_or_default(), false)
            }
        };
        if let Some(mut legs) = self.legs(model) {
            // Most of these clips carry the character along; the game's own
            // movement already does.
            legs[0].translation_bits[0] = 0;
            legs[0].translation_bits[2] = 0;
            for (bone, (local, leg)) in locals.iter_mut().zip(legs).enumerate() {
                if moves(bone) {
                    *local = leg;
                }
            }
        }
        self.fade.mix(locals, FADE_SECONDS)
    }
}
