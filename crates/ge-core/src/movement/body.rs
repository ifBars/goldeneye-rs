//! Source `XItemPhysics_Path` per-frame step (vtable+8, 800eece0) and the
//! contact-pass epilogue (tail of vtable+0x60, 800f12d0). The gather that
//! fills the contact word and push-out lives in [`super::contact`].
use super::math::{self, Vec4, ZERO};
use crate::mission::player::physics::Owner as PhysicsOwner;
use anyhow::{Context, Result, ensure};

/// Physics flag word +0x8 bits used by the step.
pub const FLAG_SKIP_GRAVITY: u16 = 0x1;
pub const FLAG_IGNORE_GROUND: u16 = 0x2;
pub const FLAG_NO_HORIZONTAL_CLAMP: u16 = 0x4000;
/// Contact word +0xa bits.
pub const CONTACT_GROUND: u16 = 0x1;
pub const CONTACT_TOUCH: u16 = 0x2;
/// Item flag word +0xc bit that preserves physics +0x9c across the step.
pub const ITEM_KEEP_9C: u16 = 0x1000;

const GROUND_STICK_SPEED: f32 = -6.0;
const HORIZONTAL_CLAMP_FACTOR: f32 = 0.8;
const NORMALIZE_EPSILON: f32 = f32::from_bits(0x33d6_bf95); // 1e-7
const HORIZONTAL_EPSILON: f32 = f32::from_bits(0x3400_0000); // 2^-23
const MOVED_EPSILON: f32 = f32::from_bits(0x3a83_126f); // 0.001
const ZONE_PROBE_LIFT: f32 = f32::from_bits(0x3dcc_cccd); // 0.1
const REST_EPSILON: f32 = MOVED_EPSILON;
const REST_FRAMES: u32 = 100;

/// Typed view of the physics fields this step reads or writes. Offsets name the
/// source layout; fields outside this list are left to the sparse owner.
#[derive(Debug, Clone, PartialEq)]
pub struct PathBody {
    /// +0x8
    pub flags: u16,
    /// +0xa
    pub contact: u16,
    /// +0x4c / +0x5c / +0x6c / +0x7c pre-step snapshots.
    pub snapshot_position: Vec4,
    pub snapshot_rotation: Vec4,
    pub snapshot_displacement: Vec4,
    pub snapshot_rotation_delta: Vec4,
    /// +0x9c
    pub field_9c: Vec4,
    /// +0xac: last applied displacement with W forced to zero.
    pub applied_displacement: Vec4,
    /// +0xbc: this frame's displacement (overwritten by the player commit).
    pub displacement: Vec4,
    /// +0xcc
    pub rotation_delta: Vec4,
    /// +0xdc: pending displacement added at step start.
    pub pending_displacement: Vec4,
    /// +0xec: contact push-out.
    pub push_out: Vec4,
    /// +0xfc
    pub field_fc: Vec4,
    /// +0x10c / +0x11c: collision corrections applied with the displacement.
    pub correction: Vec4,
    pub rotation_correction: Vec4,
    /// +0x12c receives the old +0x13c; +0x13c is cleared.
    pub field_12c: Vec4,
    pub field_13c: Vec4,
    /// +0x15c vertical speed and +0x160 gravity acceleration.
    pub vertical_speed: f32,
    pub gravity: f32,
    /// +0x16c / +0x170 resting detector.
    pub rest_reference_y: f32,
    pub rest_frames: u32,
    /// +0x17c contact depth metric (only maintained when +0x1ff is set).
    pub contact_depth: f32,
    /// +0x184 signed countdown.
    pub countdown: i32,
    /// +0x1f8 previous contact word.
    pub previous_contact: u16,
    /// +0x1fa / +0x1fb / +0x1fc / +0x1fd / +0x1ff
    pub moved: u8,
    pub ground_latch: u8,
    pub touch_latch: u8,
    pub byte_1fd: u8,
    pub tracks_contact_depth: u8,
}

/// Item fields the step touches (item = player+4).
#[derive(Debug, Clone, PartialEq)]
pub struct ItemPose {
    /// +0xf8
    pub position: Vec4,
    /// +0xd8
    pub rotation: Vec4,
    /// +0xc
    pub flags: u16,
}

/// Engine frame globals 806e9e50 (seconds per frame) and 806e9e64 (scale).
/// The step uses their product. Runtime writers are not audited, so callers
/// supply them; `initial_image` is the executable's initialized data only.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameTiming {
    pub frame_seconds: f32,
    pub scale: f32,
}
impl FrameTiming {
    pub const fn initial_image() -> Self {
        Self {
            frame_seconds: f32::from_bits(0x3c88_8889),
            scale: 1.0,
        }
    }
    pub fn product(self) -> f32 {
        self.frame_seconds * self.scale
    }
}

/// Requests the step leaves for its caller; the source performs them inline.
#[derive(Debug, Clone, PartialEq)]
pub struct StepOutcome {
    /// item+0x8e is written zero (twice in source order: position, rotation).
    pub item_dirty_cleared: bool,
    /// Point handed to zone lookup 8032ac70; item+0x164 = result >> 16.
    pub zone_probe: Vec4,
    /// Whether the horizontal clamp path ran (never for the player).
    pub clamp_evaluated: bool,
}

fn read_vec(owner: &PhysicsOwner, offset: usize) -> Result<Vec4> {
    let mut out = ZERO;
    for (i, lane) in out.iter_mut().enumerate() {
        *lane = f32::from_bits(read_word(owner, offset + 4 * i)?);
    }
    Ok(out)
}
fn read_word(owner: &PhysicsOwner, offset: usize) -> Result<u32> {
    owner
        .word(offset)
        .with_context(|| format!("physics +{offset:#x} is unwritten"))
}
fn read_half(owner: &PhysicsOwner, offset: usize) -> Result<u16> {
    owner
        .half(offset)
        .with_context(|| format!("physics +{offset:#x} is unwritten"))
}
fn read_byte(owner: &PhysicsOwner, offset: usize) -> Result<u8> {
    owner
        .byte(offset)
        .with_context(|| format!("physics +{offset:#x} is unwritten"))
}

impl PathBody {
    /// Reads the movement view from the existing sparse physics owner. Any
    /// unwritten byte is an explicit error rather than an implied zero.
    pub fn from_physics_owner(owner: &PhysicsOwner) -> Result<Self> {
        Ok(Self {
            flags: read_half(owner, 0x8)?,
            contact: read_half(owner, 0xa)?,
            snapshot_position: read_vec(owner, 0x4c)?,
            snapshot_rotation: read_vec(owner, 0x5c)?,
            snapshot_displacement: read_vec(owner, 0x6c)?,
            snapshot_rotation_delta: read_vec(owner, 0x7c)?,
            field_9c: read_vec(owner, 0x9c)?,
            applied_displacement: read_vec(owner, 0xac)?,
            displacement: read_vec(owner, 0xbc)?,
            rotation_delta: read_vec(owner, 0xcc)?,
            pending_displacement: read_vec(owner, 0xdc)?,
            push_out: read_vec(owner, 0xec)?,
            field_fc: read_vec(owner, 0xfc)?,
            correction: read_vec(owner, 0x10c)?,
            rotation_correction: read_vec(owner, 0x11c)?,
            field_12c: read_vec(owner, 0x12c)?,
            field_13c: read_vec(owner, 0x13c)?,
            vertical_speed: f32::from_bits(read_word(owner, 0x15c)?),
            gravity: f32::from_bits(read_word(owner, 0x160)?),
            rest_reference_y: f32::from_bits(read_word(owner, 0x16c)?),
            rest_frames: read_word(owner, 0x170)?,
            contact_depth: f32::from_bits(read_word(owner, 0x17c)?),
            countdown: read_word(owner, 0x184)? as i32,
            previous_contact: read_half(owner, 0x1f8)?,
            moved: read_byte(owner, 0x1fa)?,
            ground_latch: read_byte(owner, 0x1fb)?,
            touch_latch: read_byte(owner, 0x1fc)?,
            byte_1fd: read_byte(owner, 0x1fd)?,
            tracks_contact_depth: read_byte(owner, 0x1ff)?,
        })
    }

    /// Source 800eece0. `shape_extent` stands for 802cd5d0(+0x18c) and is
    /// invoked only when flag 0x4000 is clear. On error nothing is written.
    pub fn step(
        &mut self,
        item: &mut ItemPose,
        timing: FrameTiming,
        shape_extent: impl FnOnce() -> Result<f32>,
    ) -> Result<StepOutcome> {
        let mut body = self.clone();
        let mut pose = item.clone();
        body.displacement = math::add(body.displacement, body.pending_displacement);
        body.snapshot_position = pose.position;
        body.snapshot_rotation = pose.rotation;
        body.snapshot_displacement = body.displacement;
        body.snapshot_rotation_delta = body.rotation_delta;

        if body.flags & FLAG_SKIP_GRAVITY == 0 {
            let ignore_ground = body.flags & FLAG_IGNORE_GROUND != 0;
            if !ignore_ground && body.contact & CONTACT_GROUND != 0 {
                if body.vertical_speed < 0. {
                    body.vertical_speed = GROUND_STICK_SPEED;
                }
            } else {
                if !ignore_ground
                    && body.previous_contact & CONTACT_GROUND != 0
                    && body.vertical_speed < 0.
                {
                    body.vertical_speed = 0.;
                }
                body.vertical_speed -= body.gravity * timing.product();
            }
        }
        body.displacement[1] += body.vertical_speed * timing.product();

        let mut clamp_evaluated = false;
        if body.flags & FLAG_NO_HORIZONTAL_CLAMP == 0 {
            clamp_evaluated = true;
            let extent = shape_extent()?;
            ensure!(extent.is_finite(), "shape extent must be finite");
            if extent != 0. {
                body.displacement =
                    clamp_displacement(body.displacement, HORIZONTAL_CLAMP_FACTOR * extent);
            }
        }

        let applied = math::add(body.displacement, body.correction);
        body.applied_displacement = [applied[0], applied[1], applied[2], 0.];
        pose.position = math::add(pose.position, applied);
        let rotation = math::add(body.rotation_delta, body.rotation_correction);
        pose.rotation = math::add(pose.rotation, rotation);

        body.displacement = ZERO;
        body.rotation_delta = ZERO;
        body.pending_displacement = ZERO;
        body.field_fc = ZERO;
        if pose.flags & ITEM_KEEP_9C == 0 {
            body.field_9c = ZERO;
        }
        body.correction = ZERO;
        body.rotation_correction = ZERO;
        body.field_12c = body.field_13c;
        body.field_13c = ZERO;
        body.previous_contact = body.contact;
        let differs =
            |a: Vec4, b: Vec4| (0..4).any(|i| math::not_less((a[i] - b[i]).abs(), MOVED_EPSILON));
        body.moved = u8::from(
            differs(pose.position, body.snapshot_position)
                || differs(pose.rotation, body.snapshot_rotation),
        );
        body.byte_1fd = 0;
        if body.countdown > 0 {
            body.countdown -= 1;
        }
        let mut zone_probe = pose.position;
        let lift = ZONE_PROBE_LIFT - body.vertical_speed * timing.product();
        zone_probe[1] += lift;

        *self = body;
        *item = pose;
        Ok(StepOutcome {
            item_dirty_cleared: true,
            zone_probe,
            clamp_evaluated,
        })
    }

    /// Entry of 800f12d0: the contact word is cleared before the gather.
    pub fn begin_contact_pass(&mut self) {
        self.contact = 0;
    }

    /// Tail of 800f12d0 after the gather ([`super::contact::pass`]).
    /// `contact_depths` lists every gathered record's +0x40 value with its
    /// +0x4e bit 0x8 state, in source order. The depth block runs only when
    /// +0x1ff is set and at least one contact was gathered: an empty request
    /// branches past it (800f15dc), leaving +0x17c unchanged.
    pub fn finish_contact_pass(&mut self, item: &mut ItemPose, contact_depths: &[(f32, bool)]) {
        if self.tracks_contact_depth != 0 && !contact_depths.is_empty() {
            let mut depth = 0f32;
            for &(value, excluded) in contact_depths {
                if !excluded && value > depth {
                    depth = value;
                }
            }
            let p = self.push_out;
            let xy = [p[0] * p[0], p[1] * p[1]];
            let lanes = [p[2].mul_add(p[2], xy[0]), p[3].mul_add(p[3], xy[1])];
            let squared = lanes[0] + lanes[1];
            let length = if squared == 0. {
                0.
            } else {
                math::newton_length(squared)
            };
            depth -= length;
            self.contact_depth = if depth < 0. { 0. } else { depth };
        }
        self.push_out[3] = 0.;
        item.position = math::add(item.position, self.push_out);
        if self.ground_latch != 0 {
            self.ground_latch = 0;
            self.contact |= CONTACT_GROUND;
        }
        if self.touch_latch != 0 {
            self.touch_latch = 0;
            self.contact |= CONTACT_TOUCH;
        }
        if self.contact & CONTACT_TOUCH == 0 {
            self.rest_frames = 0;
            return;
        }
        let dy = self.rest_reference_y - item.position[1];
        if self.contact & CONTACT_GROUND == 0 && dy < REST_EPSILON && dy > -REST_EPSILON {
            if self.rest_frames > REST_FRAMES {
                self.contact |= CONTACT_GROUND;
            } else {
                self.rest_frames += 1;
            }
        } else {
            self.rest_frames = 0;
        }
        self.rest_reference_y = item.position[1];
    }
}

/// Non-player clamp branch of 800eece0. Rising motion limits horizontal
/// length with Y held aside; otherwise the XYZ length is compared and all four
/// lanes are normalized.
fn clamp_displacement(d: Vec4, limit: f32) -> Vec4 {
    if d[1] > 0. {
        let horizontal = d[0] * d[0] + d[2] * d[2];
        let length = if horizontal > HORIZONTAL_EPSILON {
            math::newton_length(horizontal)
        } else {
            0.
        };
        if math::not_at_least(length, limit) {
            return d;
        }
        let flat = normalize4([d[0], 0., d[2], d[3]]);
        [flat[0] * limit, d[1], flat[2] * limit, flat[3] * limit]
    } else {
        let squared = d[2].mul_add(d[2], d[0] * d[0] + d[1] * d[1]);
        if math::not_at_least(squared, limit * limit) {
            return d;
        }
        math::scale(normalize4(d), limit)
    }
}

fn normalize4(v: Vec4) -> Vec4 {
    let xy = [v[0] * v[0], v[1] * v[1]];
    let squared = v[2].mul_add(v[2], xy[0]) + v[3].mul_add(v[3], xy[1]);
    if squared > NORMALIZE_EPSILON {
        math::scale(v, math::newton_rsqrt(squared))
    } else {
        v
    }
}
