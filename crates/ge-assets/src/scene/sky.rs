//! Skies a map lists apart from its zones and placements.
//!
//! A map's words +0x40/+0x44 give a count and a list of references, and each
//! zone's common record picks one at +0x38. A reference is an entity or a
//! script that shows entities at fixed poses. See "Map skies" in
//! docs/asset-formats.md.
use super::{Batch, Geometry, append_prototype, map_address, read_entity_meshes};
use crate::{
    binary::Bytes,
    edb::{Table, Texture},
    frontend_script::{self, InstanceKind, LinearKeys, Script, TrackBundle},
    transform,
};
use anyhow::{Context, Result, bail, ensure};
use std::collections::BTreeSet;

const MAXIMUM_SKIES: usize = 64;
const MAXIMUM_COMMANDS: usize = 1024;
const NO_PARENT: u8 = 0xff;
const FOLLOWS_CAMERA: u32 = 1;

struct Instance {
    entity: usize,
    model: [f32; 16],
    follows_camera: bool,
}

/// Append every sky that a zone selects. The original shows only the skies of
/// zones in view; drawing all of them is the native stand-in. Returns the
/// number of instances added.
pub(super) fn append(
    data: &[u8],
    tables: &[Table],
    textures: &[Texture],
    hash: u32,
    geometry: &mut Geometry,
) -> Result<usize> {
    let mut seen = BTreeSet::new();
    let mut added = 0;
    for instance in instances(data, tables, hash)? {
        // Skies of one map share entities, for example the same backdrop.
        let key = (
            instance.entity,
            instance.model.map(f32::to_bits),
            instance.follows_camera,
        );
        if !seen.insert(key) {
            continue;
        }
        let meshes = read_entity_meshes(data, tables, textures, instance.entity)?;
        let prototype = append_prototype(geometry, meshes)?;
        geometry
            .batches
            .extend(prototype.batches.into_iter().map(|batch| Batch {
                model: instance.model,
                follows_camera: instance.follows_camera,
                ..batch
            }));
        added += 1;
    }
    Ok(added)
}

fn instances(data: &[u8], tables: &[Table], hash: u32) -> Result<Vec<Instance>> {
    let b = Bytes(data);
    let map = map_address(b, tables, hash)?;
    let count = b.u32(map + 0x40)? as usize;
    if count == 0 {
        return Ok(Vec::new());
    }
    ensure!(count <= MAXIMUM_SKIES, "invalid map sky count");
    let list = b.relative(map + 0x44)?;
    let zones = b.u32(map + 0x84)? as usize;
    let mut selected = BTreeSet::new();
    for zone in 0..zones {
        let record = b.relative(map + 0x88 + zone * 0x8c + 4)?;
        let index = b.u32(record + 0x38)? as i32;
        // A negative index means the zone shows no sky.
        let Ok(index) = usize::try_from(index) else {
            continue;
        };
        ensure!(index < count, "map zone selects a missing sky");
        let follows_camera = b.u32(record + 0x20)? & FOLLOWS_CAMERA != 0;
        selected.insert((index, follows_camera, b.u32(record + 0x3c)?));
    }
    let mut output = Vec::new();
    for (index, follows_camera, height) in selected {
        let mut base = transform::IDENTITY;
        if follows_camera {
            base[13] = f32::from_bits(height);
        }
        let reference = b.u32(list + index * 4)?;
        for (entity, model) in shown(data, tables, reference)
            .with_context(|| format!("map sky {index}, reference {reference:#010x}"))?
        {
            output.push(Instance {
                entity,
                model: transform::multiply(base, model),
                follows_camera,
            });
        }
    }
    Ok(output)
}

/// Entity addresses and poses one sky reference shows on its first frame.
fn shown(data: &[u8], tables: &[Table], reference: u32) -> Result<Vec<(usize, [f32; 16])>> {
    match reference >> 24 {
        0x82 => Ok(vec![(
            entity_address(data, tables, reference)?,
            transform::IDENTITY,
        )]),
        0x84 => {
            let script = frontend_script::read(data, &tables[5], reference)?
                .context("sky script is absent")?;
            script_entities(data, tables, script)
        }
        _ => bail!("unsupported sky reference"),
    }
}

fn script_entities(
    data: &[u8],
    tables: &[Table],
    script: Script<'_>,
) -> Result<Vec<(usize, [f32; 16])>> {
    let mut slots = std::collections::BTreeMap::new();
    let mut output = Vec::new();
    for command in script.commands(MAXIMUM_COMMANDS)? {
        let Some(instance) = command.instance()? else {
            continue;
        };
        if command.start > 0 {
            continue;
        }
        ensure!(
            instance.kind == InstanceKind::Entity && instance.file_reference_raw == u32::MAX,
            "sky script shows something other than a local entity"
        );
        let local = first_pose(script.track_bundle(instance.track_selector)?)?;
        let model = match instance.parent_slot_raw {
            NO_PARENT => local,
            parent => transform::multiply(
                *slots.get(&parent).context("sky parent slot is empty")?,
                local,
            ),
        };
        slots.insert(instance.slot, model);
        output.push((entity_address(data, tables, instance.reference_raw)?, model));
    }
    Ok(output)
}

fn entity_address(data: &[u8], tables: &[Table], reference: u32) -> Result<usize> {
    let table = &tables[2];
    let index =
        crate::reference::resolve(data, table, 20, reference)?.context("sky entity is absent")?;
    Ok(Bytes(data).u32(table.offset + index * 20 + 8)? as usize)
}

/// Translation * rotation * scale from each track's first key. Later keys
/// would animate the sky; none of the checked maps has any.
fn first_pose(bundle: TrackBundle<'_>) -> Result<[f32; 16]> {
    let first = |channel| -> Result<Option<Vec<f32>>> {
        Ok(match bundle.linear_keys(channel, 4096)? {
            Some(LinearKeys::Vector(keys)) => keys.first().map(|key| key.value.to_vec()),
            Some(LinearKeys::Quaternion(keys)) => keys.first().map(|key| key.value.to_vec()),
            Some(LinearKeys::Scalar(_)) | None => None,
        })
    };
    let mut matrix = transform::IDENTITY;
    if let Some(rotation) = first(frontend_script::ROTATION)? {
        let [x, y, z, w]: [f32; 4] = rotation[..].try_into()?;
        matrix = [
            1. - 2. * (y * y + z * z),
            2. * (x * y + z * w),
            2. * (x * z - y * w),
            0.,
            2. * (x * y - z * w),
            1. - 2. * (x * x + z * z),
            2. * (y * z + x * w),
            0.,
            2. * (x * z + y * w),
            2. * (y * z - x * w),
            1. - 2. * (x * x + y * y),
            0.,
            0.,
            0.,
            0.,
            1.,
        ];
    }
    if let Some(scale) = first(frontend_script::SCALE)? {
        for (column, scale) in scale.into_iter().enumerate() {
            for row in 0..3 {
                matrix[column * 4 + row] *= scale;
            }
        }
    }
    if let Some(translation) = first(frontend_script::TRANSLATION)? {
        matrix[12..15].copy_from_slice(&translation);
    }
    ensure!(matrix.iter().all(|v| v.is_finite()), "non-finite sky pose");
    Ok(matrix)
}
