//! Vaulting over barriers and climbing onto ledges.
//!
//! A level stores lines along the edges a player can use. The conditions, the
//! kinds and the times come from a static read of the original. There the
//! animation carries the body; the path, the landing spot and the test for a
//! blocked landing here are authored.

/// Sideways from the feet to the line.
const REACH: f32 = 1.5;
/// Heights of a usable line above the feet.
const RISE: std::ops::RangeInclusive<f32> = 0.5..=1.5;
/// Cosine of the widest angle between the player and the way across.
const FACING: f32 = 0.5;
/// Seconds until the player faces straight across.
const TURN_SECONDS: f32 = 0.1;
/// Distance from the far edge, or into a ledge, to the landing.
const LANDING: f32 = 0.6;
/// Lines of sight run this far above an edge.
const ABOVE: f32 = 0.3;
/// Floor further below the starting height than this is left to a fall.
const DROP: f32 = 1.5;

/// One line along an edge.
#[derive(Debug, Clone, PartialEq)]
pub struct Edge {
    pub kind: Kind,
    pub points: Vec<[f32; 3]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Over something thin.
    Vault,
    /// Over something deeper.
    LongVault,
    /// Up onto it.
    Climb,
}

impl Kind {
    /// The move of a stored kind word. `None` for hops down, which are missing.
    pub fn from_raw(raw: u16) -> Option<Self> {
        if raw & 0x01 != 0 {
            Some(Self::Vault)
        } else if raw & 0x02 != 0 {
            Some(Self::LongVault)
        } else if raw & 0x90 != 0 {
            Some(Self::Climb)
        } else {
            None
        }
    }

    const fn seconds(self) -> f32 {
        match self {
            Self::Vault => 1.10,
            Self::LongVault => 1.37,
            Self::Climb => 1.20,
        }
    }

    /// How far across to look for the other edge, and the depth without one.
    const fn depth(self) -> (f32, f32) {
        match self {
            Self::Vault => (1., 0.1),
            Self::LongVault => (3., 1.5),
            Self::Climb => (0., 0.),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vault {
    kind: Kind,
    elapsed: f32,
    from: [f32; 3],
    near: [f32; 3],
    far: [f32; 3],
    to: [f32; 3],
    from_yaw: f32,
    turn: f32,
}

impl Vault {
    /// The move a press of Use starts for a player at `feet` facing `yaw`, if
    /// any. `trace` gives the distance at which a line from a point along a
    /// unit direction meets the level within a length.
    pub fn start(
        edges: &[Edge],
        feet: [f32; 3],
        yaw: f32,
        mut trace: impl FnMut([f32; 3], [f32; 3], f32) -> Option<f32>,
    ) -> Option<Self> {
        let (index, near, across) = closest(edges, feet, yaw)?;
        let kind = edges[index].kind;
        let depth = if kind == Kind::Climb {
            0.
        } else {
            depth(edges, index, near, across)
        };
        let along = |point: [f32; 3], distance: f32| {
            [
                point[0] + across[0] * distance,
                point[1],
                point[2] + across[1] * distance,
            ]
        };
        let far = along(near, depth);
        let mut to = along(far, LANDING);
        let raised = |point: [f32; 3]| [point[0], point[1] + ABOVE, point[2]];
        let forward = [across[0], 0., across[1]];
        if trace(raised(near), forward, depth + LANDING).is_some() {
            return None;
        }
        let lowest = match kind {
            Kind::Climb => near[1] - 0.5,
            _ => feet[1] - DROP,
        };
        let floor = trace(raised(to), [0., -1., 0.], near[1] + ABOVE - lowest);
        to[1] = match (floor, kind) {
            (Some(distance), _) => near[1] + ABOVE - distance,
            (None, Kind::Climb) => near[1],
            (None, _) => feet[1],
        };
        let target = across[0].atan2(across[1]);
        let turn = target - yaw;
        Some(Self {
            kind,
            elapsed: 0.,
            from: feet,
            near,
            far,
            to,
            from_yaw: yaw,
            turn: turn.sin().atan2(turn.cos()),
        })
    }

    /// Advances one frame and returns the feet and the yaw.
    pub fn step(&mut self, dt: f32) -> ([f32; 3], f32) {
        if dt.is_finite() {
            self.elapsed += dt.max(0.);
        }
        let turned = (self.elapsed / TURN_SECONDS).min(1.);
        (self.position(), self.from_yaw + self.turn * turned)
    }

    pub fn finished(&self) -> bool {
        self.elapsed >= self.kind.seconds()
    }

    fn position(&self) -> [f32; 3] {
        let t = (self.elapsed / self.kind.seconds()).min(1.);
        // Up to the edge, across it, and down.
        let (up, down) = match self.kind {
            Kind::Climb => (0.6, 0.6),
            _ => (0.35, 0.65),
        };
        let mix = |a: [f32; 3], b: [f32; 3], level: f32, height: f32| {
            [
                a[0] + (b[0] - a[0]) * level,
                a[1] + (b[1] - a[1]) * height,
                a[2] + (b[2] - a[2]) * level,
            ]
        };
        if t < up {
            let u = t / up;
            mix(self.from, self.near, u, u * (2. - u))
        } else if t < down {
            let u = (t - up) / (down - up);
            mix(self.near, self.far, u, u)
        } else {
            let u = (t - down) / (1. - down);
            mix(self.far, self.to, u, u * u)
        }
    }
}

/// The closest edge the player can use: its index, its nearest point and the
/// horizontal way across it.
fn closest(edges: &[Edge], feet: [f32; 3], yaw: f32) -> Option<(usize, [f32; 3], [f32; 2])> {
    let mut best: Option<(f32, usize, [f32; 3], [f32; 2])> = None;
    for (index, edge) in edges.iter().enumerate() {
        for ends in edge.points.windows(2) {
            let (a, b) = (ends[0], ends[1]);
            let [dx, dz] = [b[0] - a[0], b[2] - a[2]];
            let length = dx.hypot(dz);
            if length < 1e-3 {
                continue;
            }
            let t = ((feet[0] - a[0]) * dx + (feet[2] - a[2]) * dz) / (length * length);
            let t = t.clamp(0., 1.);
            let point: [f32; 3] = std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t);
            let distance = (point[0] - feet[0]).hypot(point[2] - feet[2]);
            if distance > REACH || !RISE.contains(&(point[1] - feet[1])) {
                continue;
            }
            // Across points away from the player's side of the line.
            let mut across = [-dz / length, dx / length];
            if (a[0] - feet[0]) * across[0] + (a[2] - feet[2]) * across[1] < 0. {
                across = across.map(|v| -v);
            }
            if yaw.sin() * across[0] + yaw.cos() * across[1] < FACING {
                continue;
            }
            if best.is_none_or(|(least, ..)| distance < least) {
                best = Some((distance, index, point, across));
            }
        }
    }
    best.map(|(_, index, point, across)| (index, point, across))
}

/// How far it is to the obstacle's other edge, which has its own line.
fn depth(edges: &[Edge], from: usize, near: [f32; 3], across: [f32; 2]) -> f32 {
    let (reach, default) = edges[from].kind.depth();
    edges
        .iter()
        .enumerate()
        .filter(|(index, edge)| *index != from && edge.kind == edges[from].kind)
        .flat_map(|(_, edge)| edge.points.windows(2))
        .filter_map(|ends| {
            let (a, b) = (ends[0], ends[1]);
            let [dx, dz] = [b[0] - a[0], b[2] - a[2]];
            let [ax, az] = [a[0] - near[0], a[2] - near[2]];
            let cross = across[0] * dz - across[1] * dx;
            if cross.abs() < 1e-4 || (a[1] - near[1]).abs() > 0.5 {
                return None;
            }
            let distance = (ax * dz - az * dx) / cross;
            let along = (ax * across[1] - az * across[0]) / cross;
            ((0. ..=1.).contains(&along) && (0.01..=reach).contains(&distance)).then_some(distance)
        })
        .reduce(f32::min)
        .unwrap_or(default)
}
