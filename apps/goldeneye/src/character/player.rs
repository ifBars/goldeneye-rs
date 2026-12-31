//! A player's character as other players see it.
//!
//! The clips, the bones each one moves and the speeds they suit were read from
//! the disc's animation tables. The rules that choose and mix them here are a
//! native stand-in: the original does it through its script and layer system,
//! which does not run for drawn characters yet.
use super::{Clip, PISTOL, Rig, blend, load_clip, select};
use anyhow::Result;
use ge_assets::{resource::GameAssets, scene::Vertex};
use ge_core::animation::skeleton::LocalPose;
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

pub struct Model {
    pub rig: Rig,
    /// Standing and crouched with a pistol.
    pub(super) poses: [Clip; 2],
    pub(super) die: Clip,
    /// Legs leaving the ground, falling and landing.
    pub(super) air: [Clip; 3],
    /// By direction, clockwise from ahead, then by [`Gait`].
    pub(super) steps: Vec<[Clip; 4]>,
}

/// Davis, one of the multiplayer characters.
const RESOURCE: u32 = 0x010a_003e;
const SKIN: u32 = 0x0d00_025d;
const ANIMATIONS: u32 = 0x0102_0017;
const POSES: [u32; 2] = [0x8300_004b, 0x8300_0068];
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
    pub fn load(assets: &mut GameAssets) -> Result<Self> {
        let edb = assets.load_edb(&format!("0x{RESOURCE:08x}"))?;
        let owner = assets.load_edb(&format!("0x{ANIMATIONS:08x}"))?;
        let skin = select(&edb, SKIN)?;
        let clip = |reference| load_clip(&edb, &skin, &owner, reference);
        let [stand, crouch] = POSES.map(clip);
        let [leave, fall, land] = AIR.map(clip);
        Ok(Self {
            poses: [stand?, crouch?],
            die: clip(DIE)?,
            air: [leave?, fall?, land?],
            steps: STEPS
                .into_iter()
                .map(|row| {
                    let [run, walk, fast, slow] = row.map(clip);
                    Ok([run?, walk?, fast?, slow?])
                })
                .collect::<Result<_>>()?,
            rig: Rig::load(assets, &edb, &skin, PISTOL)?,
        })
    }

    /// The model's corners in the world.
    fn corners(&self, locals: &[LocalPose], placement: Placement) -> Result<Vec<Vertex>> {
        let (sin, cos) = placement.yaw.sin_cos();
        let [px, py, pz] = placement.position;
        self.rig.corners(&self.rig.palette(locals)?, |[x, y, z]| {
            [px + x * cos + z * sin, py + y, pz - x * sin + z * cos]
        })
    }
}

/// Speed above which a character's legs move, in units per second.
const MOVING_SPEED: f32 = 0.4;
/// How fast the smoothed velocity follows the real one, per second.
const SMOOTHING: f32 = 12.;
/// Seconds a change of clip takes.
const FADE_SECONDS: f32 = 0.15;
/// A longer gap between two positions than this is a spawn, not a step.
const STEP_LIMIT: f32 = 2.;

/// What a character does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Action {
    pub stance: Stance,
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
    /// The pose a change of clip fades from, and the seconds since it began.
    fade: Option<(Vec<LocalPose>, f32)>,
    last: Option<[f32; 3]>,
    /// Ground velocity in the world, smoothed because a view can be drawn more
    /// often than players move.
    velocity: [f32; 2],
}

impl Default for Animator {
    fn default() -> Self {
        Self {
            action: Action {
                stance: Stance::Standing,
                step: None,
            },
            seconds: 0.,
            landed: false,
            phase: 0.,
            fade: None,
            last: None,
            velocity: [0.; 2],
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
        seconds: f32,
    ) -> Result<Vec<Vertex>> {
        if seconds > 0. {
            self.follow(placement.position, seconds);
            let action = self.choose(placement.yaw, stance);
            if action != self.action {
                self.fade = Some((self.locals(model), 0.));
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
                let pace = self.velocity[0].hypot(self.velocity[1]) / gait.speed();
                self.phase =
                    (self.phase + seconds * pace / clip.seconds().max(0.01)).rem_euclid(1.);
            }
            self.fade = self
                .fade
                .take()
                .map(|(from, time)| (from, time + seconds))
                .filter(|(_, time)| *time < FADE_SECONDS);
        }
        model.corners(&self.locals(model), placement)
    }

    fn follow(&mut self, position: [f32; 3], seconds: f32) {
        let last = self.last.replace(position).unwrap_or(position);
        let moved = [position[0] - last[0], position[2] - last[2]];
        if moved[0].hypot(moved[1]) > STEP_LIMIT {
            self.velocity = [0.; 2];
            return;
        }
        let follow = (seconds * SMOOTHING).min(1.);
        for (velocity, moved) in self.velocity.iter_mut().zip(moved) {
            *velocity += (moved / seconds - *velocity) * follow;
        }
    }

    fn choose(&self, yaw: f32, stance: Stance) -> Action {
        let [x, z] = self.velocity;
        let speed = x.hypot(z);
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
        Action { stance, step }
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

    fn locals(&self, model: &Model) -> Vec<LocalPose> {
        let mut locals = match self.action.stance {
            Stance::Standing | Stance::Falling => model.poses[0].at(self.seconds, true),
            Stance::Crouched => model.poses[1].at(self.seconds, true),
            Stance::Dead => model.die.at(self.seconds, false),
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
        match &self.fade {
            Some((from, time)) => blend(from, &locals, time / FADE_SECONDS),
            None => locals,
        }
    }
}
