//! A part's drawable corners paired with the bones that move them.
use super::parts::{Influence, Part};
use crate::scene::Geometry;
use anyhow::{Context, Result, ensure};

#[derive(Debug)]
pub struct SkinnedMesh {
    /// Corners and batches as the scene reader returns them, in the bind pose.
    pub geometry: Geometry,
    /// One entry for each of `geometry.vertices`.
    pub influences: Vec<Influence>,
}

pub(crate) fn assemble(geometry: Geometry, part: &Part) -> Result<SkinnedMesh> {
    let mut influences = vec![None; geometry.vertices.len()];
    for batch in &geometry.batches {
        let binding = part
            .bindings
            .iter()
            .find(|binding| binding.mesh_address == batch.entity_address)
            .context("skin part mesh has no binding")?;
        let first = batch.first_index as usize;
        let indices = geometry
            .indices
            .get(first..first + batch.index_count as usize)
            .context("skin batch indices are out of range")?;
        for &corner in indices {
            let corner = corner as usize;
            let position = geometry
                .vertices
                .get(corner)
                .context("skin corner is out of range")?
                .position_index;
            influences[corner] = Some(
                *binding
                    .influences
                    .get(usize::from(position))
                    .context("skin corner position has no influence")?,
            );
        }
    }
    ensure!(
        influences.iter().all(Option::is_some),
        "skin corner belongs to no batch"
    );
    Ok(SkinnedMesh {
        influences: influences.into_iter().flatten().collect(),
        geometry,
    })
}

#[cfg(test)]
#[path = "tests/mesh.rs"]
mod tests;
