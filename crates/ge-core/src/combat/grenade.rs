//! Frag grenades: the throw, the flight and the blast.
//!
//! Times, speeds and sizes come from a static read of the original. Flight is a
//! point with a radius, without the original's spin.
use anyhow::Result;

/// From the press until the pin is out and the fuse burns.
const PIN_SECONDS: f32 = 0.3;
/// From the press until the arm can throw.
const READY_SECONDS: f32 = 0.6;
/// From letting go until the gun starts coming back.
const RECOVER_SECONDS: f32 = 0.3;
const FUSE_SECONDS: f32 = 3.;

const THROW_SPEED: f32 = 19.;
/// A throw at something nearer than this is softer.
const NEAR_TARGET: f32 = 4.5;
const NEAR_SPEED: f32 = 10.;
const GRAVITY: f32 = 9.81;
const RADIUS: f32 = 0.1;
/// Share of the speed into a surface that comes back.
const RESTITUTION: f32 = 0.35;
/// Share of the speed along a surface that is left after touching it.
const GRIP: f32 = 0.5;

/// Damage as a fraction of full health, whole up to one distance and falling
/// evenly to nothing at the other.
const BLAST_DAMAGE: f32 = 1.5;
pub const FRAG_FULL: f32 = 3.;
/// Rockets and launched grenades.
pub const ROCKET_FULL: f32 = 2.;
/// Nothing past this distance is hurt.
pub const BLAST_REACH: f32 = 6.;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
enum Hand {
    #[default]
    Empty,
    /// Seconds since the press.
    Holding(f32),
    /// Seconds since the throw.
    Thrown(f32),
}

/// What a player's throwing hand did in a frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Toss {
    /// The gun goes away.
    Started,
    /// The grenade leaves the hand with this much fuse.
    Thrown { fuse: f32 },
    /// The fuse ran out in the hand.
    Burst,
    /// The gun may come back.
    Finished,
}

/// The grenades one player carries, and the arm that throws them.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Grenades {
    count: u32,
    hand: Hand,
}

impl Grenades {
    pub fn new(count: u32) -> Self {
        Self {
            count,
            hand: Hand::Empty,
        }
    }

    pub fn count(&self) -> u32 {
        self.count
    }

    /// A grenade is in hand or has just left it, so the gun is away.
    pub fn busy(&self) -> bool {
        self.hand != Hand::Empty
    }

    /// Advances one frame. `held` is the grenade button; `pressed` starts a
    /// throw and letting go ends it.
    pub fn step(&mut self, pressed: bool, held: bool, dt: f32) -> Option<Toss> {
        let dt = if dt.is_finite() { dt.max(0.) } else { 0. };
        match self.hand {
            Hand::Empty => {
                if !pressed || self.count == 0 {
                    return None;
                }
                self.hand = Hand::Holding(0.);
                Some(Toss::Started)
            }
            Hand::Holding(since) => {
                let now = since + dt;
                if since < PIN_SECONDS && now >= PIN_SECONDS {
                    self.count = self.count.saturating_sub(1);
                }
                let fuse = PIN_SECONDS + FUSE_SECONDS - now;
                if fuse <= 0. {
                    self.hand = Hand::Thrown(0.);
                    Some(Toss::Burst)
                } else if now >= READY_SECONDS && !held {
                    self.hand = Hand::Thrown(0.);
                    Some(Toss::Thrown { fuse })
                } else {
                    self.hand = Hand::Holding(now);
                    None
                }
            }
            Hand::Thrown(since) => {
                let now = since + dt;
                if now < RECOVER_SECONDS {
                    self.hand = Hand::Thrown(now);
                    return None;
                }
                self.hand = Hand::Empty;
                Some(Toss::Finished)
            }
        }
    }

    /// Empties the hand for a death. A grenade without its pin falls out with
    /// the returned fuse.
    pub fn drop_live(&mut self) -> Option<f32> {
        let Hand::Holding(since) = std::mem::take(&mut self.hand) else {
            return None;
        };
        (since >= PIN_SECONDS).then_some(PIN_SECONDS + FUSE_SECONDS - since)
    }
}

/// Where a line first meets the level.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Contact {
    pub distance: f32,
    /// Unit normal of the surface.
    pub normal: [f32; 3],
}

/// A grenade in the world.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frag {
    pub owner: usize,
    pub position: [f32; 3],
    velocity: [f32; 3],
    fuse: f32,
}

impl Frag {
    /// A throw from `position` along a unit direction. `target` is the distance
    /// to what the player aims at.
    pub fn thrown(
        owner: usize,
        position: [f32; 3],
        direction: [f32; 3],
        target: Option<f32>,
        fuse: f32,
    ) -> Self {
        let near = target.is_some_and(|distance| distance < NEAR_TARGET);
        let speed = if near { NEAR_SPEED } else { THROW_SPEED };
        Self {
            owner,
            position,
            velocity: direction.map(|v| v * speed),
            fuse,
        }
    }

    pub fn dropped(owner: usize, position: [f32; 3], fuse: f32) -> Self {
        Self {
            owner,
            position,
            velocity: [0.; 3],
            fuse,
        }
    }

    /// Advances one frame and returns whether the grenade went off. `trace`
    /// finds the level along a line of the given unit direction and length.
    pub fn step(
        &mut self,
        dt: f32,
        mut trace: impl FnMut([f32; 3], [f32; 3], f32) -> Result<Option<Contact>>,
    ) -> Result<bool> {
        let dt = if dt.is_finite() { dt.max(0.) } else { 0. };
        self.fuse -= dt;
        if self.fuse <= 0. {
            return Ok(true);
        }
        self.velocity[1] -= GRAVITY * dt;
        let speed = dot(self.velocity, self.velocity).sqrt();
        if speed * dt <= 0. {
            return Ok(false);
        }
        let direction = self.velocity.map(|v| v / speed);
        let length = speed * dt;
        // Look a radius ahead, so the grenade stops before it is in the wall.
        let contact = trace(self.position, direction, length + RADIUS)?;
        let Some(Contact {
            distance,
            mut normal,
        }) = contact
        else {
            self.advance(direction, length);
            return Ok(false);
        };
        let mut into = dot(self.velocity, normal);
        if into > 0. {
            // The level answers with either side of a surface.
            normal = normal.map(|v| -v);
            into = -into;
        }
        let surface: [f32; 3] = std::array::from_fn(|i| self.position[i] + direction[i] * distance);
        self.advance(direction, distance.clamp(0., length));
        let gap = dot(self.position, normal) - dot(surface, normal);
        self.advance(normal, (RADIUS - gap).max(0.));
        self.velocity = std::array::from_fn(|i| {
            let along = self.velocity[i] - normal[i] * into;
            along * GRIP - normal[i] * into * RESTITUTION
        });
        Ok(false)
    }

    fn advance(&mut self, direction: [f32; 3], length: f32) {
        self.position = std::array::from_fn(|i| self.position[i] + direction[i] * length);
    }
}

/// Damage of a blast at `distance`, as a fraction of full health. It is whole
/// up to `full`: [`FRAG_FULL`] or [`ROCKET_FULL`].
pub fn blast_damage(distance: f32, full: f32) -> f32 {
    let outside = (distance - full) / (BLAST_REACH - full);
    BLAST_DAMAGE * (1. - outside.clamp(0., 1.))
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
