//! Skin mesh parts and the outline of their vertex-binding data.
//!
//! Body +0x6c addresses 0x14-byte part records, counted by the words at +0x68,
//! +0x70 and +0x78. A record holds a relative pointer (+0) and count (+4) of
//! binding pointers, an opaque word (+8), the entity reference the texture
//! traversal follows (+0xc) and an opaque word (+0x10). Each binding pointer
//! addresses a 12-byte header: a count and two relative data pointers.
//!
//! That outline is a layout observation shared with the Eurochef metadata
//! descriptions; neither establishes what the two data blocks mean. How a
//! vertex selects bones and weights is unresolved, so this reader reports
//! counts, addresses and value ranges and never returns a vertex binding.
use super::Skin;
use crate::{binary::Bytes, edb::Table};
use anyhow::{Context, Result, ensure};
use serde::Serialize;

const PART_STRIDE: usize = 0x14;
const HEADER_BYTES: usize = 12;
const ENTITY_STRIDE: usize = 0x14;

#[derive(Debug, Clone, Copy)]
pub struct PartBudget {
    pub parts: usize,
    /// Binding headers across every part.
    pub bindings: usize,
}

impl Default for PartBudget {
    fn default() -> Self {
        Self {
            parts: 4096,
            bindings: 65_536,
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

/// Bytes from a data pointer to the next address this skin's binding data
/// refers to: an upper bound on the block, not a decoded length.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Block {
    pub address: usize,
    pub span: Option<usize>,
    pub byte_min: Option<u8>,
    pub byte_max: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Binding {
    pub header_address: usize,
    pub count: u32,
    pub blocks: [Block; 2],
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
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

    let mut remaining = budget.bindings;
    let mut parts = Vec::new();
    // Every address the binding data names, to bound each opaque block.
    let mut known = vec![data.len()];
    for (index, group) in groups.into_iter().enumerate() {
        let record = offset(records, index, PART_STRIDE)?;
        let count = usize::try_from(b.u32(record + 4)?)?;
        ensure!(count <= remaining, "skin binding budget exhausted");
        remaining -= count;
        let entity_reference_raw = b.u32(record + 0xc)?;
        let entity_index = (entity_reference_raw & 0x00ff_ffff) as usize;
        ensure!(
            entity_index < usize::from(entities.count),
            "skin part entity index {entity_index} outside directory"
        );
        let descriptor = offset(entities.offset, entity_index, ENTITY_STRIDE)?;
        let entity_type = b.u32(b.u32(offset(descriptor, 8, 1)?)? as usize)?;
        let mut bindings = Vec::new();
        if count != 0 {
            ensure!(b.u32(record)? != 0, "skin binding list is absent");
            let list = b.relative(record)?;
            known.push(list);
            for slot in 0..count {
                let slot = offset(list, slot, 4)?;
                ensure!(b.u32(slot)? != 0, "skin binding header is absent");
                let header = b.relative(slot)?;
                b.range(header, HEADER_BYTES)?;
                known.push(header);
                let mut block = |at: usize| -> Result<Block> {
                    let address = b.relative(header + at)?;
                    known.push(address);
                    Ok(Block {
                        address,
                        span: None,
                        byte_min: None,
                        byte_max: None,
                    })
                };
                bindings.push(Binding {
                    header_address: header,
                    count: b.u32(header)?,
                    blocks: [block(4)?, block(8)?],
                });
            }
        }
        parts.push(Part {
            group,
            word_8_raw: b.u32(record + 8)?,
            entity_reference_raw,
            word_10_raw: b.u32(record + 0x10)?,
            entity_index,
            entity_type,
            bindings,
        });
    }
    known.push(records);
    known.sort_unstable();
    known.dedup();
    for block in parts
        .iter_mut()
        .flat_map(|part| &mut part.bindings)
        .flat_map(|binding| &mut binding.blocks)
    {
        // The last block is bounded only by the file, which says nothing.
        let next = known[known.partition_point(|&at| at <= block.address)..]
            .first()
            .copied()
            .filter(|&next| next != data.len());
        if let Some(next) = next {
            let bytes = b.range(block.address, next - block.address)?;
            block.span = Some(bytes.len());
            block.byte_min = bytes.iter().min().copied();
            block.byte_max = bytes.iter().max().copied();
        }
    }
    Ok(parts)
}

#[cfg(test)]
#[path = "tests/parts.rs"]
mod tests;
