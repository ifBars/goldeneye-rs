//! One straight shot against the level and the players' bodies.
use super::Falloff;
use serde::Serialize;

/// A living player as an upright capsule standing on `feet`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Body {
    pub feet: [f32; 3],
    pub radius: f32,
    pub height: f32,
}

/// Authored size, a little taller than the observed 1.52 unit standing eye.
/// `feet` is a placeholder.
pub const STAND_IN_BODY: Body = Body {
    feet: [0.; 3],
    radius: 0.35,
    height: 1.75,
};

/// How much lower a fully crouched body is. The original's collision shape goes
/// from 1.65 to 1.0.
const CROUCH_DROP: f32 = 0.65;

impl Body {
    /// The stand-in body of a player at `feet`; `crouch` is 0 standing and 1
    /// fully down.
    pub fn player(feet: [f32; 3], crouch: f32) -> Self {
        Self {
            feet,
            height: STAND_IN_BODY.height - CROUCH_DROP * crouch.clamp(0., 1.),
            ..STAND_IN_BODY
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shot {
    pub shooter: usize,
    pub origin: [f32; 3],
    /// Unit length.
    pub direction: [f32; 3],
    pub range: f32,
    pub damage: Falloff,
}

/// The original's damage multipliers for a hit on a player's head, torso and
/// other parts.
pub const HEAD_DAMAGE: f32 = 2.1;
pub const LIMB_DAMAGE: f32 = 0.9;
/// Authored share of the body's height, from the top, that is the head, and
/// from the feet, that is the legs. The original tests separate hit regions.
const HEAD_SHARE: f32 = 0.15;
const LEG_SHARE: f32 = 0.45;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    Head,
    Torso,
    Limb,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Hit {
    pub shooter: usize,
    pub target: usize,
    /// Fraction of a player's full health, with distance and body part applied.
    pub damage: f32,
    pub part: Part,
    pub point: [f32; 3],
    pub distance: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ShotEnd {
    Player(Hit),
    World { point: [f32; 3], distance: f32 },
    Miss,
}

/// The nearest thing the shot meets. `world` is the distance to the level, if
/// it is in range. The level wins a tie, so nobody is hit through a wall.
/// `bodies` pairs each living player with their index; the shooter is skipped.
pub fn resolve_shot(shot: &Shot, world: Option<f32>, bodies: &[(usize, Body)]) -> ShotEnd {
    let limit = world.map_or(shot.range, |distance| distance.min(shot.range));
    let at = |distance: f32| -> [f32; 3] {
        std::array::from_fn(|i| shot.origin[i] + shot.direction[i] * distance)
    };
    let nearest = bodies
        .iter()
        .filter(|(index, _)| *index != shot.shooter)
        .filter_map(|(index, body)| {
            Some((
                *index,
                body,
                capsule_entry(shot.origin, shot.direction, body)?,
            ))
        })
        .filter(|(.., distance)| *distance < limit)
        .min_by(|a, b| a.2.total_cmp(&b.2));
    match (nearest, world) {
        (Some((target, body, distance)), _) => {
            let point = at(distance);
            let height = (point[1] - body.feet[1]) / body.height;
            let (part, factor) = if height >= 1. - HEAD_SHARE {
                (Part::Head, HEAD_DAMAGE)
            } else if height < LEG_SHARE {
                (Part::Limb, LIMB_DAMAGE)
            } else {
                (Part::Torso, 1.)
            };
            ShotEnd::Player(Hit {
                shooter: shot.shooter,
                target,
                damage: shot.damage.at(distance) * factor,
                part,
                point,
                distance,
            })
        }
        (None, Some(distance)) if distance <= shot.range => ShotEnd::World {
            point: at(distance),
            distance,
        },
        _ => ShotEnd::Miss,
    }
}

/// An upright target board, as a box along the world axes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Board {
    pub low: [f32; 3],
    pub high: [f32; 3],
}

/// The first board a shot meets before `limit` and its distance. Like a player,
/// a board loses a tie against the level.
pub fn nearest_board(
    shot: &Shot,
    limit: Option<f32>,
    boards: impl IntoIterator<Item = Board>,
) -> Option<(usize, f32)> {
    let limit = limit.map_or(shot.range, |distance| distance.min(shot.range));
    boards
        .into_iter()
        .enumerate()
        .filter_map(|(index, board)| Some((index, board.entry(shot.origin, shot.direction)?)))
        .filter(|(_, distance)| *distance < limit)
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

impl Board {
    /// Distance at which a line along the unit `direction` enters it; zero from inside.
    pub fn entry(&self, origin: [f32; 3], direction: [f32; 3]) -> Option<f32> {
        let (mut from, mut to) = (0f32, f32::INFINITY);
        for axis in 0..3 {
            let (origin, step) = (origin[axis], direction[axis]);
            let (low, high) = (self.low[axis], self.high[axis]);
            if step == 0. {
                if !(low..=high).contains(&origin) {
                    return None;
                }
                continue;
            }
            let near = (low - origin) / step;
            let far = (high - origin) / step;
            from = from.max(near.min(far));
            to = to.min(near.max(far));
        }
        (from <= to).then_some(from)
    }
}

/// Distance at which a unit ray enters an upright capsule; zero from inside.
fn capsule_entry(origin: [f32; 3], direction: [f32; 3], body: &Body) -> Option<f32> {
    let radius = body.radius;
    let low = body.feet[1] + radius;
    let high = (body.feet[1] + body.height - radius).max(low);
    let from = [origin[0] - body.feet[0], origin[2] - body.feet[2]];
    let inside = {
        let nearest = origin[1].clamp(low, high);
        let up = origin[1] - nearest;
        from[0] * from[0] + from[1] * from[1] + up * up <= radius * radius
    };
    if inside {
        return Some(0.);
    }
    // The side, between the two cap centres.
    let a = direction[0] * direction[0] + direction[2] * direction[2];
    let b = from[0] * direction[0] + from[1] * direction[2];
    let c = from[0] * from[0] + from[1] * from[1] - radius * radius;
    let side = first_root(a, b, c)
        .filter(|distance| (low..=high).contains(&(origin[1] + direction[1] * distance)));
    let cap = |y: f32| {
        let up = origin[1] - y;
        first_root(1., b + up * direction[1], c + up * up)
    };
    [side, cap(low), cap(high)]
        .into_iter()
        .flatten()
        .min_by(f32::total_cmp)
}

/// Smaller root of `a t^2 + 2 b t + c` that lies ahead.
fn first_root(a: f32, b: f32, c: f32) -> Option<f32> {
    let discriminant = b * b - a * c;
    if a <= f32::EPSILON || discriminant < 0. {
        return None;
    }
    let root = (-b - discriminant.sqrt()) / a;
    (root >= 0.).then_some(root)
}
