//! Finds places on a multiplayer map where a player would fall forever, and
//! describes what the loaded data holds there. Reads files only.
//!
//! The search walks a grid outwards from the spawn points. Its steps are a rough
//! stand-in for walking, so a reported hole still has to be tried in the game.
use super::{MissionContext, arena, world::TriggerMap};
use anyhow::{Context, Result, ensure};
use ge_assets::{mission::startpoints, resource::GameAssets, scene::Geometry};
use ge_core::{
    collision::{
        collector::GeometryFilter,
        dispatch::QuerySphere,
        world::{StoredBounds, select_loaded_world},
    },
    movement::contact::{
        request::{CONTACT_CAPACITY, ContactRequest, RECORD_CAPACITY, bounding_sphere},
        shape::PhysicsShape,
    },
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeSet, VecDeque},
    path::PathBuf,
};

const HEIGHT: f32 = 1.75;
const RADIUS: f32 = 0.35;
/// How far above the feet a floor may be and still be stepped onto.
const STEP_UP: f32 = 0.6;
const DEPTH: f32 = 400.;
/// Holes closer together than this are one place.
const CLUSTER: f32 = 4.;
const FLOOR_NORMAL: f32 = 0.8;

/// Search a multiplayer level for missing floors.
#[derive(clap::Args)]
pub struct Options {
    disc: PathBuf,
    /// Level resource hash; repeat for several.
    #[arg(long, required = true, value_parser = crate::parse_hash)]
    level: Vec<u32>,
    /// Describe the data around this point; repeat for several. Skips the search.
    #[arg(long, num_args = 3, value_names = ["X", "Y", "Z"], allow_hyphen_values = true)]
    at: Vec<f32>,
    /// Grid size of the search, in metres.
    #[arg(long, default_value_t = 1.)]
    step: f32,
    /// Most grid cells to visit per level.
    #[arg(long, default_value_t = 20_000)]
    cells: usize,
}

pub fn run(options: Options) -> Result<()> {
    ensure!(
        options.step.is_finite() && options.step >= 0.25,
        "--step must be at least 0.25"
    );
    let mut assets = GameAssets::open(&options.disc, "Filelist.bin")?;
    let mut reports = Vec::new();
    for &level in &options.level {
        let report = MissionContext::load_maps(&mut assets, level).and_then(|context| {
            let maps = context.trigger_maps()?;
            if options.at.is_empty() {
                search(&context, &maps, options.step, options.cells)
            } else {
                let points = options.at.chunks_exact(3);
                points
                    .map(|p| describe(&context, &maps, [p[0], p[1], p[2]]))
                    .collect::<Result<Vec<_>>>()
                    .map(Value::from)
            }
        });
        reports.push(match report {
            Ok(report) => json!({"level": format!("{level:08x}"), "report": report}),
            Err(error) => json!({"level": format!("{level:08x}"), "error": format!("{error:#}")}),
        });
    }
    println!("{}", serde_json::to_string_pretty(&reports)?);
    Ok(())
}

fn bounds(map: &TriggerMap<'_>) -> StoredBounds {
    let bits = map.data.descriptor.declared_bounds_bits;
    StoredBounds {
        minimum: bits[0].map(f32::from_bits),
        maximum: bits[1].map(f32::from_bits),
    }
}

/// The map that supplies collision at a point.
fn selected(maps: &[TriggerMap<'_>], origin: [f32; 3]) -> Result<Option<usize>> {
    select_loaded_world(maps.len(), origin, |index| Ok(bounds(&maps[index])))
}

/// Distance to the first static surface along a line, as metres of `delta`.
fn line(
    context: &MissionContext,
    map: &TriggerMap<'_>,
    origin: [f32; 3],
    delta: [f32; 3],
    slot: u32,
) -> Result<Option<f32>> {
    let line = crate::world_line::LineSnapshot {
        origin,
        delta,
        constructor_delta: None,
        maximum_parameter: 1.,
        filter_slot: slot,
        filter_flags: 0,
        required_any: 0,
        excluded_any: 0,
        stop_first_raw: 0,
    };
    let length = delta.iter().map(|n| n * n).sum::<f32>().sqrt();
    let hit = crate::world_line::map_parameter(map.source, map.data.descriptor.stored_hash, &line)?;
    let prop = context.props().line(context, &line)?;
    let nearest = [hit, prop].into_iter().flatten().reduce(f32::min);
    Ok(nearest.map(|parameter| parameter * length))
}

/// Height of the first surface under a player standing at `feet`.
fn floor(
    context: &MissionContext,
    map: &TriggerMap<'_>,
    [x, y, z]: [f32; 3],
    slot: u32,
) -> Result<Option<f32>> {
    let top = y + STEP_UP;
    Ok(line(context, map, [x, top, z], [0., -DEPTH, 0.], slot)?.map(|down| top - down))
}

struct Standing {
    zone_origin: [f32; 3],
    radius: f32,
    contacts: usize,
    floors: usize,
}

/// The contacts of a player-sized capsule with its feet just below `feet`.
fn standing(
    context: &MissionContext,
    map: &TriggerMap<'_>,
    [x, y, z]: [f32; 3],
) -> Result<Standing> {
    let mut query_frame = [0.; 16];
    for diagonal in [0, 5, 10, 15] {
        query_frame[diagonal] = 1.;
    }
    query_frame[12..15].copy_from_slice(&[x, y - 0.03, z]);
    let shapes = vec![PhysicsShape::Capsule {
        point: [0., RADIUS, 0., 0.],
        segment: [0., HEIGHT - 2. * RADIUS, 0., 0.],
        radius: RADIUS,
    }];
    let (origin, radius) = bounding_sphere(&shapes, &query_frame)?;
    let request = ContactRequest {
        record_capacity: RECORD_CAPACITY,
        contact_capacity: CONTACT_CAPACITY,
        query_frame,
        shapes,
        origin,
        radius,
        resolver_flags: 0,
        collector_flags: 0,
        actor_pass: false,
    };
    let mut contacts = crate::world_query::live_static_contacts(
        map.source,
        map.data.descriptor.stored_hash,
        &request,
    )?;
    context
        .props()
        .add_contacts(context, &request, &mut contacts)?;
    Ok(Standing {
        zone_origin: [origin[0], origin[1], origin[2]],
        radius,
        contacts: contacts.records.len(),
        floors: contacts
            .records
            .iter()
            .filter(|record| record.normal[1].abs() >= FLOOR_NORMAL)
            .count(),
    })
}

fn search(
    context: &MissionContext,
    maps: &[TriggerMap<'_>],
    step: f32,
    limit: usize,
) -> Result<Value> {
    let key = |[x, y, z]: [f32; 3]| [x / step, y / 1.5, z / step].map(|value| value.round() as i32);
    let mut seen = BTreeSet::new();
    let mut open = VecDeque::new();
    let mut heights = [f32::INFINITY, f32::NEG_INFINITY];
    for pose in arena::spawn_poses(context)? {
        heights = [
            heights[0].min(pose.position[1]),
            heights[1].max(pose.position[1]),
        ];
        if seen.insert(key(pose.position)) {
            open.push_back(pose.position);
        }
    }
    let (mut visited, mut errors) = (0, BTreeSet::new());
    let mut holes: Vec<([f32; 3], usize)> = Vec::new();
    let mut unsupported: Vec<([f32; 3], usize)> = Vec::new();
    while let Some(from) = open.pop_front() {
        if visited >= limit {
            break;
        }
        visited += 1;
        for [dx, dz] in [[step, 0.], [-step, 0.], [0., step], [0., -step]] {
            let next = [from[0] + dx, from[1], from[2] + dz];
            if seen.contains(&key(next)) {
                continue;
            }
            match cell(context, maps, from, next) {
                Ok(Cell::Blocked) => {}
                Ok(Cell::Hole) => {
                    seen.insert(key(next));
                    note(&mut holes, next);
                }
                Ok(Cell::Floor(height, supported)) => {
                    let feet = [next[0], height, next[2]];
                    if !supported {
                        note(&mut unsupported, feet);
                    }
                    if seen.insert(key(feet)) {
                        open.push_back(feet);
                    }
                }
                Err(error) => {
                    errors.insert(format!("{error:#}"));
                }
            }
        }
    }
    let list = |places: &[([f32; 3], usize)]| -> Result<Vec<Value>> {
        places
            .iter()
            .take(12)
            .map(|&(point, cells)| {
                Ok(json!({"cells": cells, "place": describe(context, maps, point)?}))
            })
            .collect()
    };
    Ok(json!({
        "spawn_heights": heights,
        "trigger_objects_placed_solid_skipped": context.props().counts(),
        "cells_visited": visited,
        "cells_left": open.len(),
        "errors": errors,
        "hole_places": holes.len(),
        "holes": list(&holes)?,
        "unsupported_places": unsupported.len(),
        "unsupported": list(&unsupported)?,
    }))
}

fn note(places: &mut Vec<([f32; 3], usize)>, point: [f32; 3]) {
    let near = |other: &[f32; 3]| {
        (0..3)
            .map(|axis| (other[axis] - point[axis]).powi(2))
            .sum::<f32>()
            < CLUSTER * CLUSTER
    };
    match places.iter_mut().find(|(place, _)| near(place)) {
        Some((_, cells)) => *cells += 1,
        None => places.push((point, 1)),
    }
}

enum Cell {
    Blocked,
    Hole,
    /// Height, and whether the player's contacts find that floor too.
    Floor(f32, bool),
}

fn cell(
    context: &MissionContext,
    maps: &[TriggerMap<'_>],
    from: [f32; 3],
    next: [f32; 3],
) -> Result<Cell> {
    let chest = [next[0], next[1] + HEIGHT * 0.5, next[2]];
    let Some(index) = selected(maps, chest)? else {
        return Ok(Cell::Hole);
    };
    let map = &maps[index];
    for height in [STEP_UP + 0.05, HEIGHT * 0.5, HEIGHT - 0.1] {
        let origin = [from[0], from[1] + height, from[2]];
        let reach = 1.4;
        let delta = [(next[0] - from[0]) * reach, 0., (next[2] - from[2]) * reach];
        if line(context, map, origin, delta, 0)?.is_some() {
            return Ok(Cell::Blocked);
        }
    }
    let Some(height) = floor(context, map, next, 0)? else {
        return Ok(Cell::Hole);
    };
    let supported = standing(context, map, [next[0], height, next[2]])?.floors > 0;
    Ok(Cell::Floor(height, supported))
}

/// What every loaded map holds at one point.
fn describe(context: &MissionContext, maps: &[TriggerMap<'_>], feet: [f32; 3]) -> Result<Value> {
    let chest = [feet[0], feet[1] + HEIGHT * 0.5, feet[2]];
    let selected = selected(maps, chest)?;
    let maps = maps
        .iter()
        .map(|map| {
            describe_map(context, map, feet, chest)
                .unwrap_or_else(|error| json!({"error": format!("{error:#}")}))
        })
        .collect::<Vec<_>>();
    Ok(json!({"feet": feet, "selected_map": selected, "maps": maps}))
}

fn describe_map(
    context: &MissionContext,
    map: &TriggerMap<'_>,
    feet: [f32; 3],
    chest: [f32; 3],
) -> Result<Value> {
    let hash = map.data.descriptor.stored_hash;
    let contains = bounds(map).contains(chest)?;
    let mut report = json!({
        "file": format!("{:08x}", map.source.header.hash),
        "map": format!("{hash:08x}"),
        "flags": map.flags,
        "contains_point": contains,
    });
    if !contains {
        return Ok(report);
    }
    report["floor_below"] = json!({
        "slot_0": floor(context, map, feet, 0)?,
        "slot_1": floor(context, map, feet, 1)?,
    });
    report["drawn_floor_below"] = json!(drawn_floor(map, feet)?);
    let standing = standing(context, map, feet)?;
    report["contacts"] = json!({"all": standing.contacts, "floors": standing.floors});
    let zones =
        crate::world_line::bind_zones(&map.data.spatial, standing.zone_origin, [0., -3., 0.])?
            .zones;
    report["zones_down"] = json!(zones);
    if let Some(&zone) = zones.first() {
        let filter = GeometryFilter {
            current_slot: 0,
            flags_raw: 0,
        };
        let query = QuerySphere {
            origin: standing.zone_origin,
            radius: standing.radius,
        };
        let collected =
            crate::static_collect::snapshot(map.source, hash, zone, query, filter, 4096)?;
        report["collected"] = json!({
            "records": collected["records"].as_array().map(Vec::len),
            "player_limit": RECORD_CAPACITY,
            "entity_missing": collected["placement_entity_missing"],
            "filter_rejected": collected["placement_filter_rejected"],
        });
    }
    report["placements"] = json!(placements(map, chest)?);
    report["triggers"] = json!(triggers(map, feet)?);
    Ok(report)
}

/// Height of the first drawn triangle under the feet.
fn drawn_floor(map: &TriggerMap<'_>, [x, y, z]: [f32; 3]) -> Result<Option<f32>> {
    let scene = map.source.renderable_map_scene_with_placements(
        map.data.descriptor.stored_hash,
        ge_assets::scene::PlacementPolicy::AllowUnsupported,
    )?;
    let Some(scene) = scene else {
        return Ok(None);
    };
    Ok(triangle_heights(&scene.geometry, x, z)?
        .into_iter()
        .filter(|&height| height <= y + STEP_UP)
        .max_by(f32::total_cmp))
}

fn triangle_heights(geometry: &Geometry, x: f32, z: f32) -> Result<Vec<f32>> {
    let mut heights = Vec::new();
    for batch in &geometry.batches {
        let first = batch.first_index as usize;
        let indices = geometry
            .indices
            .get(first..first + batch.index_count as usize)
            .context("batch indices are out of range")?;
        let m = &batch.model;
        let point = |index: u32| -> Result<[f32; 3]> {
            let [x, y, z] = geometry
                .vertices
                .get(index as usize)
                .context("batch vertex is out of range")?
                .position;
            Ok([0, 1, 2].map(|row| m[row] * x + m[row + 4] * y + m[row + 8] * z + m[row + 12]))
        };
        for triangle in indices.chunks_exact(3) {
            let [a, b, c] = [
                point(triangle[0])?,
                point(triangle[1])?,
                point(triangle[2])?,
            ];
            heights.extend(height_in(a, b, c, x, z));
        }
    }
    Ok(heights)
}

/// Height of a triangle at a horizontal position inside it.
fn height_in(a: [f32; 3], b: [f32; 3], c: [f32; 3], x: f32, z: f32) -> Option<f32> {
    let area = (b[0] - a[0]) * (c[2] - a[2]) - (c[0] - a[0]) * (b[2] - a[2]);
    if area.abs() < 1e-6 {
        return None;
    }
    let along_b = ((x - a[0]) * (c[2] - a[2]) - (c[0] - a[0]) * (z - a[2])) / area;
    let along_c = ((b[0] - a[0]) * (z - a[2]) - (x - a[0]) * (b[2] - a[2])) / area;
    (along_b >= 0. && along_c >= 0. && along_b + along_c <= 1.)
        .then(|| a[1] + along_b * (b[1] - a[1]) + along_c * (c[1] - a[1]))
}

/// Placed objects whose bounds reach within 1.5 m of the point.
fn placements(map: &TriggerMap<'_>, chest: [f32; 3]) -> Result<Vec<Value>> {
    let source = crate::geometry_source::Source(map.source.geometry());
    let mut near = Vec::new();
    for (index, placement) in map.data.placements.iter().enumerate() {
        let entity_type = placement.entity_type;
        let placement = &placement.source;
        let Some(entity) = map.source.entity_reference(placement.object_hash)? else {
            continue;
        };
        let Ok(bounds) = crate::initial_bounds::placement(map.source, placement) else {
            continue;
        };
        if !bounds.contains_with_margin(chest, 1.5)? {
            continue;
        }
        let kept = |slot| {
            source
                .filter_node(
                    entity.entity.address,
                    GeometryFilter {
                        current_slot: slot,
                        flags_raw: 0,
                    },
                )
                .map(|node| node.is_some())
        };
        near.push(json!({
            "index": index,
            "object": format!("{:08x}", placement.object_hash),
            "entity_type": format!("{entity_type:x}"),
            "entity_flags": format!("{:x}", map.source.geometry().flags(entity.entity.address as usize)?),
            "flags": format!("{:x}", placement.flags),
            "engine_flags": format!("{:x}", placement.engine_flags),
            "map_on": placement.map_on,
            "group": placement.group,
            "collides": [kept(0)?, kept(1)?],
            "bounds": [bounds.minimum, bounds.maximum],
        }));
    }
    Ok(near)
}

/// Triggers within 8 m of the feet, with their first property words.
fn triggers(map: &TriggerMap<'_>, feet: [f32; 3]) -> Result<Vec<Value>> {
    let reference = map.data.descriptor.canonical_reference;
    let types = map
        .source
        .mission_trigger_type_counts(reference, arena::TRIGGERS)?
        .context("map reference is absent")?;
    let mut near = Vec::new();
    for &native_type in types.keys() {
        let points = map
            .source
            .mission_trigger_poses(
                reference,
                native_type,
                startpoints::Budget {
                    maps: arena::TRIGGERS.maps,
                    rows: arena::TRIGGERS.rows,
                    types: arena::TRIGGERS.types,
                    points: 65_536,
                },
            )?
            .context("map reference is absent")?;
        for point in points {
            let [x, y, z, _] = point.position_bits.map(f32::from_bits);
            let offset = [x - feet[0], y - feet[1], z - feet[2]];
            if offset.iter().map(|n| n * n).sum::<f32>() <= 64. {
                near.push(json!({
                    "type": native_type,
                    "offset": offset,
                    "flags": format!("{:x}", point.trigger_flags_raw),
                    "properties": format!("{:x}", point.property_mask_raw),
                    "property_0": format!("{:x}", point.id),
                }));
            }
        }
    }
    Ok(near)
}

#[cfg(test)]
#[path = "tests/floors.rs"]
mod tests;
