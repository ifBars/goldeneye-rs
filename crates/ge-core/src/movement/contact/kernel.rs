//! Physics shape/triangle kernel dispatch (802cc880).
use super::resolve::{KernelResult, ResolveTriangle, ShapeKernel};
use super::shape::PhysicsShape;
use crate::collision::distance::{point_triangle, segment_triangle};
use crate::movement::math::{self, Vec4};
use anyhow::{Result, bail, ensure};

const LENGTH_EPSILON: f32 = f32::EPSILON;

/// Reconstructed source dispatch for sphere (802dc330) and capsule
/// (802d90c0) shapes. Kind two (802db040) remains an explicit error.
#[derive(Debug, Default)]
pub struct SourceKernel;

fn triangle_parts(triangle: &ResolveTriangle) -> ([f32; 3], [[f32; 3]; 2]) {
    (
        triangle.origin[..3].try_into().unwrap(),
        triangle.edges.map(|edge| edge[..3].try_into().unwrap()),
    )
}

fn distance(squared: f32) -> Result<f32> {
    ensure!(
        squared.is_finite(),
        "shape/triangle squared distance is nonfinite"
    );
    Ok(if squared > LENGTH_EPSILON {
        math::newton_length(squared)
    } else {
        0.
    })
}

fn point(origin: [f32; 3], edges: [[f32; 3]; 2], parameters: [f32; 2]) -> Vec4 {
    [
        edges[1][0].mul_add(parameters[1], edges[0][0].mul_add(parameters[0], origin[0])),
        edges[1][1].mul_add(parameters[1], edges[0][1].mul_add(parameters[0], origin[1])),
        edges[1][2].mul_add(parameters[1], edges[0][2].mul_add(parameters[0], origin[2])),
        0.,
    ]
}

fn finish(depth: f32, witness_a: Vec4, witness_b: Vec4) -> Result<KernelResult> {
    ensure!(depth.is_finite(), "shape/triangle depth is nonfinite");
    if depth < 0. {
        Ok(KernelResult::Separated { depth })
    } else {
        ensure!(
            witness_a.into_iter().chain(witness_b).all(f32::is_finite),
            "shape/triangle witness is nonfinite"
        );
        Ok(KernelResult::Contact {
            depth,
            witness_a,
            witness_b,
        })
    }
}

impl ShapeKernel for SourceKernel {
    fn evaluate(
        &mut self,
        shape: &PhysicsShape,
        triangle: &ResolveTriangle,
    ) -> Result<KernelResult> {
        let (triangle_origin, triangle_edges) = triangle_parts(triangle);
        match *shape {
            PhysicsShape::Sphere { center, radius } => {
                let query = point_triangle(
                    center[..3].try_into().unwrap(),
                    triangle_origin,
                    triangle_edges,
                )?;
                let depth = radius - distance(query.squared_distance)?;
                finish(
                    depth,
                    [center[0], center[1], center[2], 0.],
                    point(triangle_origin, triangle_edges, query.parameters),
                )
            }
            PhysicsShape::Capsule {
                point: start,
                segment,
                radius,
            } => {
                let query = segment_triangle(
                    start[..3].try_into().unwrap(),
                    segment[..3].try_into().unwrap(),
                    triangle_origin,
                    triangle_edges,
                )?;
                let depth = radius - distance(query.squared_distance)?;
                let witness_a = [
                    segment[0].mul_add(query.segment_parameter, start[0]),
                    segment[1].mul_add(query.segment_parameter, start[1]),
                    segment[2].mul_add(query.segment_parameter, start[2]),
                    0.,
                ];
                finish(
                    depth,
                    witness_a,
                    point(triangle_origin, triangle_edges, query.triangle_parameters),
                )
            }
            PhysicsShape::KindTwo { .. } => {
                bail!(
                    "shape/triangle kernel 802db040 for physics shape kind 2 is not reconstructed"
                )
            }
            _ => bail!(
                "shape/triangle kernel dispatch does not evaluate physics shape kind {}",
                shape.kind()
            ),
        }
    }
}

#[cfg(test)]
#[path = "../tests/contact_kernel.rs"]
mod tests;
