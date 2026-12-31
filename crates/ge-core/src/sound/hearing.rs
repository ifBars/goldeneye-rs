/// How far right or left a sound may sit when one player owns both speakers.
const FULL_WIDTH: f32 = 0.8;
/// With several players on one pair of speakers, one player's left is another's
/// right, so direction is only hinted at.
const SHARED_WIDTH: f32 = 0.3;

/// One player's ears: the eye position and the view's right direction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Listener {
    pub player: u8,
    pub position: [f32; 3],
    /// Unit vector to the player's right.
    pub right: [f32; 3],
}

/// Full level up to `minimum`, silent from `maximum`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Range {
    pub minimum: f32,
    pub maximum: f32,
}

/// Level 0 to 1 and position from -1 (left) to 1 (right).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Heard {
    pub level: f32,
    pub pan: f32,
}

impl Heard {
    pub const CENTRE: Self = Self { level: 1., pan: 0. };

    /// Constant-power left and right gains. The centre is 1 in both.
    pub fn gains(self) -> [f32; 2] {
        let angle = (self.pan.clamp(-1., 1.) + 1.) * std::f32::consts::FRAC_PI_4;
        let level = self.level * std::f32::consts::SQRT_2;
        [level * angle.cos(), level * angle.sin()]
    }
}

/// How the shared speakers present one sound: once, as the player who hears it
/// loudest hears it. Adding every player's copy would make a sound louder just
/// because two players stand together.
///
/// Returns `None` when nobody can hear it. A sound without a place, or made by
/// one of the listeners, is at full level in the centre.
pub fn hear(
    listeners: &[Listener],
    player: Option<u8>,
    at: Option<[f32; 3]>,
    range: Range,
) -> Option<Heard> {
    let Some(at) = at else {
        return Some(Heard::CENTRE);
    };
    if player.is_some_and(|owner| listeners.iter().any(|ears| ears.player == owner)) {
        return Some(Heard::CENTRE);
    }
    let width = if listeners.len() > 1 {
        SHARED_WIDTH
    } else {
        FULL_WIDTH
    };
    listeners
        .iter()
        .filter_map(|ears| heard_by(ears, at, range, width))
        .max_by(|a, b| a.level.total_cmp(&b.level))
}

fn heard_by(ears: &Listener, at: [f32; 3], range: Range, width: f32) -> Option<Heard> {
    let offset: [f32; 3] = std::array::from_fn(|axis| at[axis] - ears.position[axis]);
    let distance = dot(offset, offset).sqrt();
    let level = falloff(distance, range);
    // This also rejects a level made NaN by a damaged position.
    if level.is_nan() || level <= 0. {
        return None;
    }
    let side = if distance > f32::EPSILON {
        dot(offset, ears.right) / distance
    } else {
        0.
    };
    let pan = if side.is_finite() { side * width } else { 0. };
    Some(Heard { level, pan })
}

/// Linear between the two ranges: a stand-in for the original's curve.
fn falloff(distance: f32, range: Range) -> f32 {
    if distance <= range.minimum {
        1.
    } else {
        ((range.maximum - distance) / (range.maximum - range.minimum)).clamp(0., 1.)
    }
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
