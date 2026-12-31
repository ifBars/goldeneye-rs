/// How far right or left a sound may sit. The original's width is not known.
const WIDTH: f32 = 0.8;

/// One player's ears: the eye position and the view's right direction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Listener {
    pub player: u8,
    pub position: [f32; 3],
    /// Unit vector to the player's right.
    pub right: [f32; 3],
}

/// Full level up to `minimum`, silent from `maximum`. `shape` bends the fall
/// between them: zero is linear and negative drops faster at first.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Range {
    pub minimum: f32,
    pub maximum: f32,
    pub shape: f32,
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

/// How the speakers present a sound at `at`: once, at the level the nearest
/// listener hears. With several listeners it is centred, because one player's
/// left can be another's right.
///
/// Returns `None` when nobody can hear it.
pub fn hear(listeners: &[Listener], at: [f32; 3], range: Range) -> Option<Heard> {
    let offset = |ears: &Listener| std::array::from_fn(|axis| at[axis] - ears.position[axis]);
    let distance = |ears: &Listener| {
        let offset: [f32; 3] = offset(ears);
        dot(offset, offset).sqrt()
    };
    let nearest = listeners
        .iter()
        .min_by(|a, b| distance(a).total_cmp(&distance(b)))?;
    let away = distance(nearest);
    let level = falloff(away, range);
    // This also rejects a level made NaN by a damaged position.
    if level.is_nan() || level <= 0. {
        return None;
    }
    let pan = if listeners.len() == 1 && away > f32::EPSILON {
        dot(offset(nearest), nearest.right) / away * WIDTH
    } else {
        0.
    };
    Some(Heard { level, pan })
}

fn falloff(distance: f32, range: Range) -> f32 {
    if distance <= range.minimum {
        return 1.;
    }
    let near = (range.maximum - distance) / (range.maximum - range.minimum);
    // An exponential fit to the original's bend: it gives 2.4 and 0.37 where the
    // source curve is close to 2.3 (shape -0.43) and 0.36 (shape 0.5).
    near.clamp(0., 1.).powf((-2. * range.shape).exp())
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
