//! Bind-pose positions moved by current skeleton locals.
//!
//! A skin stores its positions in the bind pose, where every bone sits at its
//! bind joint without rotation. Each bone's matrix therefore takes the joint
//! to the origin and then applies the bone's current model transform. The
//! weights blend up to two transformed positions.
//!
//! This is an independent host reconstruction checked against decoded meshes
//! and clips. The original skinning code and its precision are not matched.
use super::{
    skeleton::{ROOT_PARENT, Skeleton},
    transform::{local_matrix, multiply},
};
use anyhow::{Context, Result, ensure};

/// Bind pose to posed model space: three rows of four, translation last.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoneMatrix(pub [[f32; 4]; 3]);

impl BoneMatrix {
    pub fn point(&self, [x, y, z]: [f32; 3]) -> [f32; 3] {
        self.0
            .map(|row| row[0] * x + row[1] * y + row[2] * z + row[3])
    }
}

/// One matrix for each bone of the skeleton, from its committed locals.
/// `bind_joints` are the skin's bind-pose joints in the same bone order.
pub fn palette(skeleton: &Skeleton, bind_joints: &[[f32; 3]]) -> Result<Vec<BoneMatrix>> {
    ensure!(
        bind_joints.len() == skeleton.bones().len(),
        "bind joint count differs from the skeleton"
    );
    let mut worlds: Vec<[u32; 16]> = Vec::with_capacity(bind_joints.len());
    let mut result = Vec::with_capacity(bind_joints.len());
    for (bone, &joint) in skeleton.bones().iter().zip(bind_joints) {
        let local = local_matrix(bone);
        let world = if bone.parent_raw() == ROOT_PARENT {
            local
        } else {
            let parent = worlds
                .get(usize::from(bone.parent_raw()))
                .context("skinned bone precedes its parent")?;
            multiply(parent, &local)
        };
        worlds.push(world);
        let world = world.map(f32::from_bits);
        let mut rows = [[0.0; 4]; 3];
        for (row, lanes) in rows.iter_mut().enumerate() {
            for column in 0..4 {
                lanes[column] = world[column * 4 + row];
            }
            lanes[3] -= (0..3).map(|axis| lanes[axis] * joint[axis]).sum::<f32>();
        }
        ensure!(
            rows.iter().flatten().all(|value| value.is_finite()),
            "nonfinite skin matrix for bone {}",
            bone.index()
        );
        result.push(BoneMatrix(rows));
    }
    Ok(result)
}

/// Blend one bind-pose position. Lanes with zero weight are not read.
pub fn position(
    palette: &[BoneMatrix],
    bones: [u8; 2],
    weights: [f32; 2],
    bind: [f32; 3],
) -> Result<[f32; 3]> {
    let mut posed = [0.0; 3];
    for (bone, weight) in bones.into_iter().zip(weights) {
        if weight == 0.0 {
            continue;
        }
        let moved = palette
            .get(usize::from(bone))
            .context("skinned position names a bone outside the palette")?
            .point(bind);
        for (out, value) in posed.iter_mut().zip(moved) {
            *out += weight * value;
        }
    }
    Ok(posed)
}

#[cfg(test)]
#[path = "tests/skinning.rs"]
mod tests;
