//! Lines along the edges players can vault or climb, one list for each room.
//! They share the slot-six block with the aggregate in [`crate::shape_bounds`].
use crate::{binary::Bytes, edb::Table};
use anyhow::{Result, ensure};
use serde::Serialize;

const SLOT: u8 = 6;
const MAX_LINES: usize = 65_536;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EdgeLine {
    pub flags_raw: u8,
    pub kind_raw: u16,
    pub points: Vec<[f32; 3]>,
}

/// The lines of the room geometry at `address`. The flat areas that follow in
/// the block are not read.
pub(crate) fn read(data: &[u8], address: usize) -> Result<Vec<EdgeLine>> {
    let b = Bytes(data);
    // This block has no type word, so the component's is just its line count.
    let Some(block) = crate::entity_spatial::component_at(data, address, SLOT)? else {
        return Ok(Vec::new());
    };
    let count = b.u32(block.address)? as usize;
    ensure!(count <= MAX_LINES, "invalid edge line count");
    if count == 0 {
        return Ok(Vec::new());
    }
    let mut at = b.relative(block.address + 4)?;
    let mut lines = Vec::new();
    for _ in 0..count {
        let points = usize::from(b.u8(at)?) + 1;
        lines.push(EdgeLine {
            flags_raw: b.u8(at + 1)?,
            kind_raw: b.u16(at + 2)?,
            points: (0..points)
                .map(|i| {
                    let at = at + i * 16 + 4;
                    Ok([b.f32(at)?, b.f32(at + 4)?, b.f32(at + 8)?])
                })
                .collect::<Result<_>>()?,
        });
        at += points * 16;
    }
    Ok(lines)
}

/// Every room's lines in a map, in room order.
pub(crate) fn read_map(data: &[u8], tables: &[Table], hash: u32) -> Result<Vec<EdgeLine>> {
    let b = Bytes(data);
    let map = crate::spatial::map_address(data, tables, hash)?;
    let zones = b.u32(map + 0x84)? as usize;
    ensure!(zones <= 65_536, "invalid spatial zone count");
    let geometry = crate::geometry::GeometryView::new(data, tables);
    let mut lines = Vec::new();
    for zone in 0..zones {
        let reference = b.u32(map + 0x88 + zone * 0x8c)?;
        if let Some(address) = geometry.resolve_reference(reference)? {
            lines.extend(read(data, address)?);
        }
    }
    Ok(lines)
}

#[cfg(test)]
#[path = "tests/edge_lines.rs"]
mod tests;
