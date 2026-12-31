//! Particles of combat effects, stepped sixty times a second.
//!
//! The rules follow the notes on the original's particle records in
//! docs/asset-formats.md. The random numbers are the host's own.
use std::sync::Arc;

pub const TICKS_PER_SECOND: f32 = 60.;

type Vector = [f32; 3];

/// A place, its directions and its scale.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    /// Where each axis of the frame points, as long as its scale.
    pub axes: [Vector; 3],
    pub origin: Vector,
}

impl Default for Frame {
    fn default() -> Self {
        Self {
            axes: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
            origin: [0.; 3],
        }
    }
}

impl Frame {
    /// From a column-major matrix.
    pub fn from_matrix(m: &[f32; 16]) -> Self {
        Self {
            axes: std::array::from_fn(|axis| std::array::from_fn(|lane| m[axis * 4 + lane])),
            origin: [m[12], m[13], m[14]],
        }
    }

    pub fn direction(&self, v: Vector) -> Vector {
        std::array::from_fn(|lane| (0..3).map(|axis| self.axes[axis][lane] * v[axis]).sum())
    }

    pub fn point(&self, p: Vector) -> Vector {
        add(self.direction(p), self.origin)
    }

    /// A frame given inside this one.
    pub fn then(&self, inner: &Self) -> Self {
        Self {
            axes: inner.axes.map(|axis| self.direction(axis)),
            origin: self.point(inner.origin),
        }
    }
}

fn add(a: Vector, b: Vector) -> Vector {
    std::array::from_fn(|i| a[i] + b[i])
}

/// A small random sequence (SplitMix64).
#[derive(Debug, Clone)]
pub struct Random(u64);

impl Random {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut x = self.0;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        x ^ (x >> 31)
    }

    /// One of `count`, which must not be zero.
    pub fn pick(&mut self, count: usize) -> usize {
        (self.next() % count as u64) as usize
    }

    /// Evenly from minus one to one.
    fn spread(&mut self) -> f32 {
        (self.next() >> 40) as f32 / 0x80_0000 as f32 - 1.
    }

    fn vary(&mut self, [middle, spread]: [f32; 2]) -> f32 {
        middle + spread * self.spread()
    }

    fn vary_all(&mut self, [middle, spread]: [Vector; 2]) -> Vector {
        std::array::from_fn(|i| self.vary([middle[i], spread[i]]))
    }
}

/// A value at a percentage of a life, and its change per percent after it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Key {
    pub percent: f32,
    pub value: f32,
    pub slope: f32,
}

/// Turn about X, Y, Z; size; red, green, blue; alpha.
pub const CHANNELS: usize = 10;

/// A pair is a value and its random spread to either side.
#[derive(Debug, Clone, PartialEq)]
pub struct ParticleSpec {
    /// How many textures or meshes a particle picks from.
    pub looks: usize,
    /// Stop for good after the most have been made, not while that many live.
    pub stops_for_good: bool,
    /// Axes that start at a random angle.
    pub random_turn: [bool; 3],
    /// One random number changes the size on every axis.
    pub shared_size: bool,
    pub delay_seconds: f32,
    /// Effect seconds that pass in a tick.
    pub seconds_per_tick: f32,
    pub producing_seconds: [f32; 2],
    pub start: [Vector; 2],
    pub size: [Vector; 2],
    pub velocity_add: Vector,
    pub velocity_multiply: Vector,
    pub angle_a: [f32; 2],
    pub angle_b: [f32; 2],
    pub speed: [f32; 2],
    pub life_seconds: [f32; 2],
    pub per_tick: f32,
    pub most: u32,
    /// Otherwise particles move with what made them.
    pub stays_in_world: bool,
    pub keys: [Vec<Key>; CHANNELS],
}

/// More than any of the original's effects makes at once.
const MAXIMUM_ALIVE: usize = 512;
const SHORTEST_LIFE: f32 = 0.01;

impl ParticleSpec {
    fn key(&self, channel: usize, percent: f32, otherwise: f32) -> f32 {
        let keys = &self.keys[channel];
        let after = keys.partition_point(|key| key.percent <= percent);
        match keys.get(after.saturating_sub(1)) {
            Some(key) => key.value + key.slope * (percent - key.percent),
            None => otherwise,
        }
    }
}

#[derive(Debug, Clone)]
struct Particle {
    position: Vector,
    /// Units a tick.
    velocity: Vector,
    percent: f32,
    percent_per_tick: f32,
    life_seconds: f32,
    size_change: Vector,
    turn: Vector,
    look: usize,
}

/// How to draw one particle now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Appearance {
    pub position: Vector,
    pub velocity: Vector,
    pub size: Vector,
    /// Radians about X, Y and Z. A sprite uses only the last.
    pub turn: Vector,
    /// 128 is full, as in the original's vertices.
    pub color: [f32; 4],
    pub look: usize,
    /// Since the particle was made.
    pub seconds: f32,
}

/// One source of particles. Those it made live on after it stops.
#[derive(Debug, Clone)]
pub struct Emitter {
    spec: Arc<ParticleSpec>,
    alive: Vec<Particle>,
    made: u32,
    /// The part of a particle left over from the last ticks.
    due: f32,
    seconds: f32,
}

impl Emitter {
    pub fn new(spec: Arc<ParticleSpec>) -> Self {
        Self {
            spec,
            alive: Vec::new(),
            made: 0,
            due: 0.,
            seconds: 0.,
        }
    }

    /// Move what is alive one tick on, then make more at `frame` while `open`.
    pub fn tick(&mut self, frame: &Frame, open: bool, random: &mut Random) {
        let spec = &self.spec;
        for particle in &mut self.alive {
            particle.position = add(particle.position, particle.velocity);
            particle.velocity = std::array::from_fn(|i| {
                particle.velocity[i] * spec.velocity_multiply[i] + spec.velocity_add[i]
            });
            particle.percent += particle.percent_per_tick;
        }
        self.alive.retain(|particle| particle.percent < 100.);
        let since = self.seconds - spec.delay_seconds;
        self.seconds += spec.seconds_per_tick;
        let [first, last] = spec.producing_seconds;
        if !open || since < first || since > last || spec.looks == 0 {
            return;
        }
        self.due += spec.per_tick.max(0.);
        while self.due >= 1. {
            self.due -= 1.;
            let made = if spec.stops_for_good {
                self.made as usize
            } else {
                self.alive.len()
            };
            if made >= spec.most as usize || self.alive.len() >= MAXIMUM_ALIVE {
                self.due = self.due.fract();
                break;
            }
            let particle = self.make(frame, random);
            self.alive.push(particle);
            self.made += 1;
        }
    }

    fn make(&self, frame: &Frame, random: &mut Random) -> Particle {
        let spec = &*self.spec;
        let (sin_a, cos_a) = random.vary(spec.angle_a).sin_cos();
        let (sin_b, cos_b) = random.vary(spec.angle_b).sin_cos();
        let speed = random.vary(spec.speed) * spec.seconds_per_tick;
        let direction = [sin_a * cos_b, cos_a, sin_a * sin_b];
        let start = random.vary_all(spec.start);
        let velocity = direction.map(|v| v * speed);
        let (position, velocity) = if spec.stays_in_world {
            (frame.point(start), frame.direction(velocity))
        } else {
            (start, velocity)
        };
        let life_seconds = random.vary(spec.life_seconds).max(SHORTEST_LIFE);
        let spread = spec.size[1];
        let size_change = if spec.shared_size {
            // The first axis holds the spread for all.
            [spread[0] * random.spread(); 3]
        } else {
            random.vary_all([[0.; 3], spread])
        };
        Particle {
            position,
            velocity,
            percent: 0.,
            percent_per_tick: 100. / life_seconds * spec.seconds_per_tick,
            life_seconds,
            size_change,
            turn: spec.random_turn.map(|random_turn| {
                if random_turn {
                    random.spread() * std::f32::consts::PI
                } else {
                    0.
                }
            }),
            look: random.pick(spec.looks),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.alive.is_empty()
    }

    /// The living particles in the world. `frame` is where the source is now.
    pub fn visible<'a>(&'a self, frame: &'a Frame) -> impl Iterator<Item = Appearance> + 'a {
        let spec = &*self.spec;
        self.alive.iter().map(move |particle| {
            let at = particle.percent;
            let key = |channel, otherwise| spec.key(channel, at, otherwise);
            let (position, velocity) = if spec.stays_in_world {
                (particle.position, particle.velocity)
            } else {
                (
                    frame.point(particle.position),
                    frame.direction(particle.velocity),
                )
            };
            Appearance {
                position,
                velocity,
                size: std::array::from_fn(|i| {
                    (key(3 + i, spec.size[0][i]) + particle.size_change[i]).max(0.)
                }),
                turn: std::array::from_fn(|i| particle.turn[i] + key(i, 0.)),
                color: std::array::from_fn(|i| {
                    key(6 + i, if i == 3 { 127.5 } else { 128. }).max(0.)
                }),
                look: particle.look,
                seconds: at / 100. * particle.life_seconds,
            }
        })
    }
}

#[cfg(test)]
#[path = "tests/effects.rs"]
mod tests;
