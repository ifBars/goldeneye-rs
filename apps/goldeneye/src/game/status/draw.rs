//! Shapes for one player's view. Positions are in heights of the view, x right
//! and y down from its top left, so shapes keep their form in any view.
use ge_render::frontend::{Blend, Layer, Mesh, RgbScale, Vertex};

pub fn vertex(position: [f32; 2], uv: [f32; 2], color: [f32; 4]) -> Vertex {
    Vertex {
        position,
        uv,
        color,
        clip_w: 1.,
    }
}

pub fn mesh(texture: u32, vertices: Vec<Vertex>) -> Layer {
    Mesh {
        texture,
        vertices,
        blend: Blend::Alpha,
        rgb_scale: RgbScale::One,
    }
    .into()
}

/// Turns `offset` clockwise on the screen by `angle` radians.
pub fn turned([x, y]: [f32; 2], angle: f32) -> [f32; 2] {
    let (sin, cos) = angle.sin_cos();
    [x * cos - y * sin, x * sin + y * cos]
}

/// A whole picture as a quad, moved by `offset` from `centre` and then turned
/// around `centre`.
pub fn stamp(
    texture: u32,
    centre: [f32; 2],
    offset: [f32; 2],
    half: [f32; 2],
    angle: f32,
    color: [f32; 4],
) -> Layer {
    let corner = |x: f32, y: f32| {
        let at = turned([offset[0] + x * half[0], offset[1] + y * half[1]], angle);
        vertex(
            [centre[0] + at[0], centre[1] + at[1]],
            [0.5 + 0.5 * x, 0.5 + 0.5 * y],
            color,
        )
    };
    let [a, b, c, d] = [
        corner(-1., -1.),
        corner(1., -1.),
        corner(1., 1.),
        corner(-1., 1.),
    ];
    mesh(texture, vec![a, b, c, a, c, d])
}

pub fn disc(centre: [f32; 2], radius: f32, color: [f32; 4]) -> Layer {
    const SIDES: usize = 40;
    let rim = |side: usize| {
        let angle = side as f32 / SIDES as f32 * std::f32::consts::TAU;
        let at = turned([0., -radius], angle);
        vertex([centre[0] + at[0], centre[1] + at[1]], [0.5; 2], color)
    };
    let vertices = (0..SIDES)
        .flat_map(|side| [vertex(centre, [0.5; 2], color), rim(side), rim(side + 1)])
        .collect();
    mesh(crate::hud::SOLID, vertices)
}

/// Clear inside the inner ellipse, growing to `color` at the outer one, and
/// solid from there to past the edges of any view. Sizes are half extents.
pub fn frame(centre: [f32; 2], inner: [f32; 2], outer: [f32; 2], color: [f32; 4]) -> Layer {
    const SIDES: usize = 64;
    const BEYOND: f32 = 20.;
    let clear = [color[0], color[1], color[2], 0.];
    let at = |side: usize, size: [f32; 2], color| {
        let (sin, cos) = (side as f32 / SIDES as f32 * std::f32::consts::TAU).sin_cos();
        vertex(
            [centre[0] + size[0] * cos, centre[1] + size[1] * sin],
            [0.5; 2],
            color,
        )
    };
    let mut vertices = Vec::with_capacity(SIDES * 12);
    let past = outer.map(|half| half * BEYOND);
    for side in 0..SIDES {
        for (from, to, near) in [(inner, outer, clear), (outer, past, color)] {
            let [a, b] = [side, side + 1].map(|side| at(side, from, near));
            let [d, c] = [side, side + 1].map(|side| at(side, to, color));
            vertices.extend([a, b, c, a, c, d]);
        }
    }
    mesh(crate::hud::SOLID, vertices)
}

/// Moves layers from units of which the view is `extent` large onto the
/// 640 by 480 canvas, to be stretched over the view.
pub fn to_canvas(layers: &mut [Layer], extent: [f32; 2]) {
    let scale = [640. / extent[0], 480. / extent[1]];
    for layer in layers {
        match layer {
            Layer::Quad(quad) => {
                for (index, value) in quad.rect.iter_mut().enumerate() {
                    *value *= scale[index % 2];
                }
            }
            Layer::Mesh(mesh) => {
                for vertex in &mut mesh.vertices {
                    for (value, scale) in vertex.position.iter_mut().zip(scale) {
                        *value *= scale;
                    }
                }
            }
        }
    }
}
