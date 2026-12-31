//! Skin mesh parts and the bones each stored position follows.
//!
//! Body +0x6c addresses 0x14-byte part records, counted by the words at +0x68,
//! +0x70 and +0x78. A record holds a relative pointer (+0) and count (+4) of
//! binding pointers, an opaque word (+8), the entity reference the texture
//! traversal follows (+0xc) and an opaque word (+0x10).
//!
//! There is one binding for each mesh leaf of the part's entity, in split
//! order. A binding starts with the byte offset of its weights. Between that
//! word and the weights lie six-byte runs: a u16 count of positions and four
//! bone slots, with 0xff for an unused slot. The weights are two u16 values
//! for every position, where 0x2000 is one. Runs and weights both follow the
//! mesh's position pool, not its strip corners.
//!
//! Positions are stored in the skin's bind pose; see [`super::bind_joints`].
use super::Skin;
use crate::{binary::Bytes, edb::Table};
use anyhow::{Context, Result, ensure};
use serde::Serialize;

const PART_STRIDE: usize = 0x14;
const RUN_BYTES: usize = 6;
const WEIGHT_BYTES: usize = 4;
const ENTITY_STRIDE: usize = 0x14;
const UNUSED: u8 = 0xff;
const MESH: u32 = 0x601;
const SPLIT: u32 = 0x603;
/// Raw weight that stands for one.
pub const WEIGHT_ONE: u16 = 0x2000;
/// Quantized pairs on the supported image fall up to two short of one.
const WEIGHT_SLACK: u32 = 2;

#[derive(Debug, Clone, Copy)]
pub struct PartBudget {
    pub parts: usize,
    /// Mesh leaves across every part.
    pub meshes: usize,
    /// Bound positions across every part.
    pub positions: usize,
}

impl Default for PartBudget {
    fn default() -> Self {
        Self {
            parts: 4096,
            meshes: 4096,
            positions: 1_000_000,
        }
    }
}

/// Which body count a part belongs to. Parts are stored in this order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    At68,
    At70,
    At78,
}

/// The bones one position follows. A position with a single bone repeats it in
/// the second lane, whose stored weight is zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Influence {
    pub bones: [u8; 2],
    pub weights_raw: [u16; 2],
}

impl Influence {
    pub fn weights(self) -> [f32; 2] {
        self.weights_raw
            .map(|raw| f32::from(raw) / f32::from(WEIGHT_ONE))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding {
    pub address: usize,
    /// The 0x601 entity whose position pool this binding covers.
    pub mesh_address: usize,
    pub runs: usize,
    /// One entry for each position index of the mesh.
    pub influences: Vec<Influence>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub group: Group,
    pub word_8_raw: u32,
    pub entity_reference_raw: u32,
    pub word_10_raw: u32,
    /// Low 24 bits of the reference: a root entity directory index.
    pub entity_index: usize,
    pub entity_type: u32,
    pub bindings: Vec<Binding>,
}

fn offset(base: usize, index: usize, stride: usize) -> Result<usize> {
    index
        .checked_mul(stride)
        .and_then(|at| base.checked_add(at))
        .context("skin part address overflow")
}

pub(crate) fn read(
    data: &[u8],
    entities: &Table,
    skin: &Skin,
    budget: PartBudget,
) -> Result<Vec<Part>> {
    super::validate_skin(data, skin)?;
    let b = Bytes(data);
    let field = |at: usize| offset(skin.descriptor().address, at, 1);
    let mut groups = Vec::new();
    for (at, group) in [
        (0x68, Group::At68),
        (0x70, Group::At70),
        (0x78, Group::At78),
    ] {
        let count = usize::try_from(b.u32(field(at)?)?)?;
        ensure!(
            count <= budget.parts - groups.len(),
            "skin part budget exhausted"
        );
        groups.extend(std::iter::repeat_n(group, count));
    }
    if groups.is_empty() {
        return Ok(Vec::new());
    }
    ensure!(b.u32(field(0x6c)?)? != 0, "skin part list is absent");
    let records = b.relative(field(0x6c)?)?;
    b.range(records, groups.len() * PART_STRIDE)?;

    let mut remaining = budget;
    let mut visits = MAXIMUM_VISITS;
    let mut parts = Vec::new();
    for (index, group) in groups.into_iter().enumerate() {
        let record = offset(records, index, PART_STRIDE)?;
        let entity_reference_raw = b.u32(record + 0xc)?;
        let entity_index = (entity_reference_raw & 0x00ff_ffff) as usize;
        ensure!(
            entity_index < usize::from(entities.count),
            "skin part entity index {entity_index} outside directory"
        );
        let descriptor = offset(entities.offset, entity_index, ENTITY_STRIDE)?;
        let entity = b.u32(offset(descriptor, 8, 1)?)? as usize;
        let count = usize::try_from(b.u32(record + 4)?)?;
        let mut bindings = Vec::new();
        if count != 0 {
            ensure!(b.u32(record)? != 0, "skin binding list is absent");
            let list = b.relative(record)?;
            let mut meshes = Vec::new();
            leaves(b, entity, 0, remaining.meshes, &mut visits, &mut meshes)?;
            remaining.meshes -= meshes.len();
            ensure!(
                meshes.len() == count,
                "skin part {index} has {count} bindings for {} meshes",
                meshes.len()
            );
            for (slot, mesh_address) in meshes.into_iter().enumerate() {
                let slot = offset(list, slot, 4)?;
                ensure!(b.u32(slot)? != 0, "skin binding is absent");
                let binding = binding(
                    b,
                    b.relative(slot)?,
                    mesh_address,
                    skin.bone_count(),
                    remaining.positions,
                )
                .with_context(|| format!("skin part {index}"))?;
                remaining.positions -= binding.influences.len();
                bindings.push(binding);
            }
        }
        parts.push(Part {
            group,
            word_8_raw: b.u32(record + 8)?,
            entity_reference_raw,
            word_10_raw: b.u32(record + 0x10)?,
            entity_index,
            entity_type: b.u32(entity)?,
            bindings,
        });
    }
    Ok(parts)
}

/// Entities one skin may visit. Splits can share children, so neither the depth
/// nor the mesh budget bounds a damaged tree.
const MAXIMUM_VISITS: usize = 65_536;

/// Mesh leaves in the order the scene reader visits them.
fn leaves(
    b: Bytes<'_>,
    address: usize,
    depth: usize,
    budget: usize,
    visits: &mut usize,
    found: &mut Vec<usize>,
) -> Result<()> {
    *visits = visits
        .checked_sub(1)
        .context("skin part entity visits exhausted")?;
    ensure!(depth < 16, "skin part entity is nested too deeply");
    match b.u32(address)? {
        MESH => {
            ensure!(found.len() < budget, "skin part mesh budget exhausted");
            ensure!(
                !found.contains(&address),
                "skin part repeats a mesh; its binding would be ambiguous"
            );
            found.push(address);
        }
        SPLIT => {
            let count = b.u32(offset(address, 0x54, 1)?)? as usize;
            ensure!(count <= budget, "skin part mesh budget exhausted");
            for child in 0..count {
                let child = offset(offset(address, 0x5c, 1)?, child, 4)?;
                ensure!(b.u32(child)? != 0, "skin part split child is absent");
                leaves(b, b.relative(child)?, depth + 1, budget, visits, found)?;
            }
        }
        kind => anyhow::bail!("unsupported skin part entity type {kind:#x}"),
    }
    Ok(())
}

fn binding(
    b: Bytes<'_>,
    address: usize,
    mesh_address: usize,
    bones: usize,
    budget: usize,
) -> Result<Binding> {
    let positions = b.u32(offset(mesh_address, 0xa8, 1)?)? as usize;
    ensure!(positions <= budget, "skin position budget exhausted");
    let weights_offset = b.u32(address)? as usize;
    ensure!(
        weights_offset >= 4 && weights_offset.is_multiple_of(4),
        "invalid skin weight offset {weights_offset:#x}"
    );
    let table = b.range(offset(address, 4, 1)?, weights_offset - 4)?;
    let weights = Bytes(b.range(
        offset(address, weights_offset, 1)?,
        offset(0, positions, WEIGHT_BYTES)?,
    )?);
    let runs = table.chunks_exact(RUN_BYTES);
    ensure!(
        runs.remainder().iter().all(|&byte| byte == 0),
        "nonzero padding after skin runs"
    );
    let run_count = runs.len();
    let mut influences = Vec::new();
    influences
        .try_reserve_exact(positions)
        .context("allocating bounded skin influences")?;
    for run in runs {
        let count = usize::from(u16::from_be_bytes([run[0], run[1]]));
        ensure!(
            count <= positions - influences.len(),
            "skin runs exceed the mesh's {positions} positions"
        );
        ensure!(
            run[4..] == [UNUSED; 2],
            "skin runs with more than two bones are unsupported"
        );
        let single = run[3] == UNUSED;
        let pair = [run[2], if single { run[2] } else { run[3] }];
        ensure!(
            pair.iter().all(|&bone| usize::from(bone) < bones),
            "skin run bone is outside the skeleton"
        );
        for _ in 0..count {
            let at = influences.len() * WEIGHT_BYTES;
            let weights_raw = [weights.u16(at)?, weights.u16(at + 2)?];
            let sum = u32::from(weights_raw[0]) + u32::from(weights_raw[1]);
            let one = u32::from(WEIGHT_ONE);
            ensure!(
                (one - WEIGHT_SLACK..=one).contains(&sum),
                "skin weights add up to {sum:#x}, not one"
            );
            ensure!(
                !single || weights_raw[1] == 0,
                "skin weight has no second bone"
            );
            influences.push(Influence {
                bones: pair,
                weights_raw,
            });
        }
    }
    ensure!(
        influences.len() == positions,
        "skin runs cover {} of the mesh's {positions} positions",
        influences.len()
    );
    Ok(Binding {
        address,
        mesh_address,
        runs: run_count,
        influences,
    })
}

#[cfg(test)]
#[path = "tests/parts.rs"]
mod tests;
