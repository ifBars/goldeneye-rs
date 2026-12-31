//! Running effects, and their triangles for each view.
use super::{
    Grip,
    effects::{Effect, EffectLibrary, Facing, Look, MeshBatch, ParticleLook, Shown},
};
use anyhow::{Context, Result};
use ge_assets::{effect::EffectItem, scene::Vertex};
use ge_core::{
    effects::{Appearance, Emitter, Frame, Random, TICKS_PER_SECOND},
    frontend_animation::{Key, Pose, sample_quaternion, sample_scalar, sample_vector},
};
use ge_render::{
    ViewTarget,
    effects::{Blend, EffectBatch, Effects},
};
use std::sync::Arc;

type Vector = [f32; 3];

/// Each shot shows twice: on the gun in its player's own view, and on the gun
/// others see.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Own,
    Others,
}

/// Which of a player's own effects to draw. Those near the eye go over the
/// arms, which hide the world's depth, and the rest before them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sight {
    All,
    Near,
    Far,
}

/// Authored. A gun and the cases that leave it are well inside.
const NEAR: f32 = 1.5;
/// Longer than any particle of these effects lives.
const LONGEST_SECONDS: f32 = 20.;

/// One started effect.
struct Run {
    effect: Arc<Effect>,
    /// One for each particle item.
    emitters: Vec<(usize, Emitter)>,
    ticks: u32,
}

impl Run {
    fn new(effect: Arc<Effect>) -> Self {
        let emitters = effect
            .shown
            .iter()
            .enumerate()
            .filter_map(|(item, shown)| match shown {
                Some(Shown::Particles(look)) => Some((item, Emitter::new(look.spec.clone()))),
                _ => None,
            })
            .collect();
        Self {
            effect,
            emitters,
            ticks: 0,
        }
    }

    fn seconds(&self) -> f32 {
        self.ticks as f32 / TICKS_PER_SECOND
    }

    /// Frames since the item began, while it runs.
    fn since(&self, item: &EffectItem) -> Option<f32> {
        let frame = self.seconds() * self.effect.script.frames_per_second;
        let since = frame - f32::from(item.start);
        (since >= 0. && since < f32::from(item.duration)).then_some(since)
    }

    fn tick(&mut self, at: &Frame, random: &mut Random) -> Result<()> {
        for index in 0..self.emitters.len() {
            let item = &self.effect.script.items[self.emitters[index].0];
            let since = self.since(item);
            let frame = at.then(&placed(item, since.unwrap_or_default())?);
            self.emitters[index].1.tick(&frame, since.is_some(), random);
        }
        self.ticks += 1;
        Ok(())
    }

    fn over(&self) -> bool {
        let script = &self.effect.script;
        let length = script
            .items
            .iter()
            .map(|item| f32::from(item.start) + f32::from(item.duration))
            .fold(0., f32::max);
        self.seconds() > LONGEST_SECONDS
            || (self.seconds() * script.frames_per_second >= length
                && self.emitters.iter().all(|(_, emitter)| emitter.is_empty()))
    }

    fn draw(&self, at: &Frame, eye: &Eye, pieces: &mut Vec<Piece>) -> Result<()> {
        for (item, shown) in self.effect.script.items.iter().zip(&self.effect.shown) {
            if let (Some(Shown::Mesh(mesh)), Some(since)) = (shown, self.since(item)) {
                let frame = at.then(&placed(item, since)?);
                let tint = tint(item, since)?;
                eye.mesh(mesh, &frame, tint, self.seconds(), 0., pieces);
            }
        }
        for (item, emitter) in &self.emitters {
            let Some(Shown::Particles(look)) = &self.effect.shown[*item] else {
                continue;
            };
            let item = &self.effect.script.items[*item];
            let since = self.since(item).unwrap_or_default();
            let frame = at.then(&placed(item, since)?);
            for particle in emitter.visible(&frame) {
                eye.particle(look, &particle, &frame, pieces);
            }
        }
        Ok(())
    }
}

/// An item's place in its effect.
fn placed(item: &EffectItem, since: f32) -> Result<Frame> {
    let mut pose = Pose::default();
    if !item.position.is_empty() {
        pose.translation = sample_vector(&keys(&item.position), since, &mut 0)?.0;
    }
    if !item.turn.is_empty() {
        pose.rotation = sample_quaternion(&keys(&item.turn), since, &mut 0)?.0;
    }
    if !item.scale.is_empty() {
        let scale = sample_vector(&keys(&item.scale), since, &mut 0)?.0;
        pose.scale[..3].copy_from_slice(&scale);
    }
    Ok(Frame::from_matrix(&pose.matrix()?))
}

fn tint(item: &EffectItem, since: f32) -> Result<[f32; 4]> {
    let [r, g, b] = if item.color.is_empty() {
        [1.; 3]
    } else {
        sample_vector(&keys(&item.color), since, &mut 0)?.0
    };
    let alpha = if item.alpha.is_empty() {
        1.
    } else {
        sample_scalar(&keys(&item.alpha), since, &mut 0)?.0
    };
    Ok([r, g, b, alpha])
}

fn keys<const N: usize>(keys: &[ge_assets::frontend_script::Key<N>]) -> Vec<Key<N>> {
    keys.iter()
        .map(|key| Key {
            frame: key.time,
            value: key.value,
        })
        .collect()
}

/// Triangles that sort as one.
struct Piece {
    middle: Vector,
    /// The distance it sorts at.
    order: f32,
    batch: EffectBatch,
}

/// Where a view looks from, and its screen's directions in the world.
struct Eye {
    position: Vector,
    right: Vector,
    up: Vector,
    ahead: Vector,
}

fn dot(a: Vector, b: Vector) -> f32 {
    (0..3).map(|i| a[i] * b[i]).sum()
}

fn scaled(a: Vector, by: f32) -> Vector {
    a.map(|v| v * by)
}

fn plus(a: Vector, b: Vector) -> Vector {
    std::array::from_fn(|i| a[i] + b[i])
}

fn minus(a: Vector, b: Vector) -> Vector {
    std::array::from_fn(|i| a[i] - b[i])
}

fn cross(a: Vector, b: Vector) -> Vector {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn length(a: Vector) -> f32 {
    dot(a, a).sqrt()
}

fn unit(a: Vector) -> Option<Vector> {
    let length = length(a);
    (length > 1e-9).then(|| scaled(a, 1. / length))
}

fn byte(value: f32) -> u8 {
    value.clamp(0., 255.) as u8
}

impl Eye {
    /// `matrix` is the view's column-major `projection * view`.
    fn new(position: Vector, matrix: &[f32; 16]) -> Result<Self> {
        let row = |lane: usize| {
            unit([matrix[lane], matrix[lane + 4], matrix[lane + 8]])
                .context("the view has no direction")
        };
        Ok(Self {
            position,
            right: row(0)?,
            up: row(1)?,
            ahead: row(3)?,
        })
    }

    fn piece(&self, middle: Vector, bias: f32, batch: EffectBatch) -> Piece {
        Piece {
            middle,
            // A negative bias draws earlier, as if further away.
            order: length(minus(middle, self.position)) - bias,
            batch,
        }
    }

    fn sprite(&self, particle: &Appearance, image: usize, blend: Blend) -> Option<EffectBatch> {
        let [width, height, _] = particle.size;
        if width <= 0. || height <= 0. {
            return None;
        }
        let (sin, cos) = particle.turn[2].sin_cos();
        let color = particle.color.map(byte);
        let corner = |x: f32, y: f32| {
            let (across, along) = (x * width * 0.5, y * height * 0.5);
            let across_screen = scaled(self.right, across * cos - along * sin);
            let up_screen = scaled(self.up, across * sin + along * cos);
            Vertex {
                position: plus(particle.position, plus(across_screen, up_screen)),
                uv: [(x + 1.) * 0.5, (1. - y) * 0.5],
                color,
                color_index: 0,
                position_index: 0,
                normal_index: 0,
                packed_normal_raw: 0,
            }
        };
        let [a, b, c, d] = [
            corner(-1., 1.),
            corner(1., 1.),
            corner(1., -1.),
            corner(-1., -1.),
        ];
        Some(EffectBatch {
            image,
            blend,
            corners: vec![a, b, c, a, c, d],
        })
    }

    /// The frame a mesh is drawn in, turned to the viewer if it asks.
    fn facing(&self, facing: Facing, frame: &Frame) -> Frame {
        let sizes = frame.axes.map(length);
        let turned = match facing {
            Facing::Fixed => return *frame,
            Facing::Viewer => Some([self.right, self.up, self.ahead]),
            Facing::AboutLength => unit(frame.axes[2]).and_then(|along| {
                let across = unit(cross(along, minus(self.position, frame.origin)))?;
                Some([across, cross(along, across), along])
            }),
        };
        let Some(axes) = turned else {
            return *frame;
        };
        Frame {
            axes: std::array::from_fn(|i| scaled(axes[i], sizes[i])),
            origin: frame.origin,
        }
    }

    fn mesh(
        &self,
        mesh: &[MeshBatch],
        frame: &Frame,
        tint: [f32; 4],
        seconds: f32,
        bias: f32,
        pieces: &mut Vec<Piece>,
    ) {
        for batch in mesh {
            let frame = self.facing(batch.facing, frame);
            let corners = batch
                .corners
                .iter()
                .map(|corner| Vertex {
                    position: frame.point(corner.position),
                    color: std::array::from_fn(|i| byte(f32::from(corner.color[i]) * tint[i])),
                    ..*corner
                })
                .collect();
            let batch = EffectBatch {
                image: batch.book.at(seconds),
                blend: batch.blend,
                corners,
            };
            pieces.push(self.piece(frame.origin, bias, batch));
        }
    }

    fn particle(
        &self,
        look: &ParticleLook,
        particle: &Appearance,
        source: &Frame,
        pieces: &mut Vec<Piece>,
    ) {
        match look.looks.get(particle.look) {
            Some(Look::Sprite(book)) => {
                let image = book.at(particle.seconds);
                if let Some(batch) = self.sprite(particle, image, look.blend) {
                    pieces.push(self.piece(particle.position, look.sort_bias, batch));
                }
            }
            Some(Look::Mesh(mesh)) => {
                let axes = unit(particle.velocity)
                    .filter(|_| look.along)
                    .map(|along| {
                        let across = unit(cross([0., 1., 0.], along)).unwrap_or([1., 0., 0.]);
                        [across, cross(along, across), along]
                    })
                    .unwrap_or_else(|| {
                        // Only a roll is read; no effect here turns otherwise.
                        let (sin, cos) = particle.turn[2].sin_cos();
                        [[cos, sin, 0.], [-sin, cos, 0.], [0., 0., 1.]]
                            .map(|axis| source.direction(axis))
                    });
                let frame = Frame {
                    axes: std::array::from_fn(|i| scaled(axes[i], particle.size[i])),
                    origin: particle.position,
                };
                let tint = particle.color.map(|value| value / 128.);
                let seconds = particle.seconds;
                self.mesh(mesh, &frame, tint, seconds, look.sort_bias, pieces);
            }
            None => {}
        }
    }
}

/// One player's effects on one side.
#[derive(Default)]
struct Source {
    /// Shots counted at the last update; none before the first.
    seen: Option<u64>,
    /// Where the last known muzzle was.
    at: Frame,
    runs: Vec<Run>,
    /// Part of a tick left over.
    due: f32,
}

/// Every running effect, on the GPU.
pub struct DrawnEffects {
    library: EffectLibrary,
    gpu: Effects,
    /// Each player's own and others' side.
    sources: Vec<[Source; 2]>,
    random: Random,
}

impl DrawnEffects {
    pub fn upload(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        library: EffectLibrary,
        players: usize,
        format: wgpu::TextureFormat,
    ) -> Result<Self> {
        Ok(Self {
            gpu: Effects::new(device, queue, &library.images, format)?,
            library,
            sources: (0..players).map(|_| Default::default()).collect(),
            random: Random::new(1),
        })
    }

    /// Move a player's effects on by `seconds` and start one if they shot.
    /// `muzzle` is where the gun of that side is, if it is drawn. Call it once
    /// a frame for each side.
    pub fn update(
        &mut self,
        player: usize,
        side: Side,
        grip: &Grip,
        muzzle: Option<Frame>,
        seconds: f32,
    ) -> Result<()> {
        let split = self.sources.len() > 1;
        let source = self
            .sources
            .get_mut(player)
            .context("effects player index is out of range")?
            .get_mut(side as usize)
            .context("effects side is out of range")?;
        source.at = muzzle.unwrap_or(source.at);
        source.due += seconds * TICKS_PER_SECOND;
        while source.due >= 1. {
            source.due -= 1.;
            for run in &mut source.runs {
                run.tick(&source.at, &mut self.random)?;
            }
        }
        source.runs.retain(|run| !run.over());
        let shot = source.seen.is_some_and(|seen| grip.shots > seen);
        source.seen = Some(grip.shots);
        if let (true, Some(_), Some(gun)) = (shot, muzzle, grip.gun) {
            let pick = self.random.pick(3);
            if let Some(effect) = self.library.flash(gun, split, grip.raised > 0.5, pick) {
                let mut run = Run::new(effect);
                run.tick(&source.at, &mut self.random)?;
                source.runs.push(run);
            }
        }
        Ok(())
    }

    /// Draw one side of a player's effects into a view that holds the world.
    #[allow(clippy::too_many_arguments)]
    pub fn encode(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        targets: [&wgpu::TextureView; 2],
        (player, side, sight): (usize, Side, Sight),
        (eye, matrix): (Vector, [f32; 16]),
        view: ViewTarget,
    ) -> Result<()> {
        let source = &self
            .sources
            .get(player)
            .context("effects player index is out of range")?[side as usize];
        let batches = batches(&source.runs, &source.at, sight, eye, &matrix)?;
        self.gpu
            .encode(device, queue, encoder, targets, matrix, view, &batches)
    }
}

/// The triangles of all runs from far to near.
fn batches(
    runs: &[Run],
    at: &Frame,
    sight: Sight,
    eye: Vector,
    matrix: &[f32; 16],
) -> Result<Vec<EffectBatch>> {
    if runs.is_empty() {
        return Ok(Vec::new());
    }
    let eye = Eye::new(eye, matrix)?;
    let mut pieces = Vec::new();
    for run in runs {
        run.draw(at, &eye, &mut pieces)?;
    }
    pieces.retain(|piece| {
        let near = length(minus(piece.middle, eye.position)) < NEAR;
        match sight {
            Sight::All => true,
            Sight::Near => near,
            Sight::Far => !near,
        }
    });
    pieces.sort_by(|a, b| b.order.total_cmp(&a.order));
    let mut batches: Vec<EffectBatch> = Vec::new();
    for Piece { batch, .. } in pieces {
        match batches.last_mut() {
            Some(last) if last.image == batch.image && last.blend == batch.blend => {
                last.corners.extend(batch.corners);
            }
            _ => batches.push(batch),
        }
    }
    Ok(batches)
}

#[cfg(test)]
#[path = "../tests/drawn_effects.rs"]
mod tests;
