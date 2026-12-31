//! A multiplayer level's maps and spawn poses, for the native versus match.
//!
//! The level's original loader path is not reconstructed: no trigger, script or
//! player of the level is created. Only its static maps, trigger poses and the
//! objects in [`super::props`] are read.
use super::MissionContext;
use anyhow::{Context, Result};
use ge_assets::{
    mission::{TriggerBudget, startpoints},
    resource::GameAssets,
};
use ge_core::{
    collision::world::{StoredBounds, select_loaded_world},
    movement::contact::{
        request::{CONTACT_CAPACITY, ContactRequest, RECORD_CAPACITY},
        shape::PhysicsShape,
    },
    versus::Pose,
};
use serde::Serialize;
use std::{collections::BTreeMap, path::PathBuf};

pub(super) const TRIGGERS: TriggerBudget = TriggerBudget {
    maps: 128,
    rows: 65_536,
    types: 65_536,
};

/// SJBE52 r0 SpawnPoint, class 1e000003 and subtype 1f000098.
pub(crate) const SPAWN_POINT_TYPE: u32 = 53;

/// Normal respawn points across the level's active maps. The original's choice
/// reads property 0 (zero for these, one for team openings) and no flags.
pub(crate) fn spawn_poses(context: &MissionContext) -> Result<Vec<Pose>> {
    poses(context, SPAWN_POINT_TYPE)
}

/// Poses of one native trigger type whose first property is zero or absent.
fn poses(context: &MissionContext, native_type: u32) -> Result<Vec<Pose>> {
    let mut poses = Vec::new();
    for map in context.trigger_maps()? {
        if map.flags[2] == 0 {
            continue;
        }
        let points = map
            .source
            .mission_trigger_poses(
                map.data.descriptor.canonical_reference,
                native_type,
                startpoints::Budget {
                    maps: TRIGGERS.maps,
                    rows: TRIGGERS.rows,
                    types: TRIGGERS.types,
                    points: 4096,
                },
            )?
            .context("arena map reference is absent")?;
        for point in points {
            if point.id != 0 {
                continue;
            }
            let [x, y, z, _] = point.position_bits.map(f32::from_bits);
            poses.push(Pose {
                position: [x, y, z],
                yaw: f32::from_bits(point.rotation_bits[1]),
            });
        }
    }
    Ok(poses)
}

/// Inspect multiplayer levels as versus maps. Reads files only.
#[derive(clap::Args)]
pub struct Options {
    disc: PathBuf,
    /// Level resource hash; repeat for several.
    #[arg(long, required = true, value_parser = crate::parse_hash)]
    level: Vec<u32>,
    /// Native trigger type to check as spawn points.
    #[arg(long, default_value_t = SPAWN_POINT_TYPE)]
    spawn_type: u32,
}

#[derive(Serialize)]
struct MapReport {
    file: String,
    active: bool,
    zones: usize,
    trigger_types: BTreeMap<u32, usize>,
    scene_batches: Option<usize>,
    error: Option<String>,
}

#[derive(Default, Serialize)]
struct SpawnReport {
    native_type: u32,
    count: usize,
    finite: usize,
    /// Points inside a loaded map's declared bounds.
    in_map: usize,
    /// Points with static collision within two units of a player's middle.
    near_collision: usize,
    distinct_yaws: usize,
    errors: Vec<String>,
}

#[derive(Serialize)]
struct Report {
    level: String,
    error: Option<String>,
    maps: Vec<MapReport>,
    /// Scenes whose geometry and textures all decode for drawing.
    drawable_scenes: Option<usize>,
    spawns: Option<SpawnReport>,
}

/// Prints one JSON report per run; a level that fails does not stop the others.
pub fn run(options: Options) -> Result<()> {
    let mut assets = GameAssets::open(&options.disc, "Filelist.bin")?;
    let mut reports = Vec::new();
    for level in options.level {
        let report = MissionContext::load_maps(&mut assets, level)
            .and_then(|context| report(&context, level, options.spawn_type));
        reports.push(report.unwrap_or_else(|error| Report {
            level: format!("{level:08x}"),
            error: Some(format!("{error:#}")),
            maps: Vec::new(),
            drawable_scenes: None,
            spawns: None,
        }));
    }
    println!("{}", serde_json::to_string_pretty(&reports)?);
    Ok(())
}

fn report(context: &MissionContext, level: u32, spawn_type: u32) -> Result<Report> {
    let mut maps = Vec::new();
    for map in context.trigger_maps()? {
        let descriptor = &map.data.descriptor;
        let scene = map.source.renderable_map_scene_with_placements(
            descriptor.stored_hash,
            ge_assets::scene::PlacementPolicy::AllowUnsupported,
        );
        let (scene_batches, error) = match scene {
            Ok(scene) => (scene.map(|scene| scene.geometry.batches.len()), None),
            Err(error) => (None, Some(format!("{error:#}"))),
        };
        maps.push(MapReport {
            file: format!("{:08x}", map.source.header.hash),
            active: map.flags[2] != 0,
            zones: map.data.spatial.zones.len(),
            trigger_types: map
                .source
                .mission_trigger_type_counts(descriptor.canonical_reference, TRIGGERS)?
                .context("arena map reference is absent")?,
            scene_batches,
            error,
        });
    }
    let (drawable_scenes, error) = match crate::game::presentation::World::prepare(context) {
        Ok(world) => (Some(world.scenes.len()), None),
        Err(error) => (None, Some(format!("{error:#}"))),
    };
    Ok(Report {
        level: format!("{level:08x}"),
        error,
        maps,
        drawable_scenes,
        spawns: Some(spawn_report(context, spawn_type)?),
    })
}

fn spawn_report(context: &MissionContext, native_type: u32) -> Result<SpawnReport> {
    let poses = if native_type == SPAWN_POINT_TYPE {
        spawn_poses(context)?
    } else {
        poses(context, native_type)?
    };
    let mut report = SpawnReport {
        native_type,
        count: poses.len(),
        distinct_yaws: poses
            .iter()
            .map(|pose| pose.yaw.to_bits())
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        ..SpawnReport::default()
    };
    for pose in &poses {
        if !pose.yaw.is_finite() || pose.position.iter().any(|value| !value.is_finite()) {
            continue;
        }
        report.finite += 1;
        match check(context, pose) {
            Ok((in_map, near_collision)) => {
                report.in_map += usize::from(in_map);
                report.near_collision += usize::from(near_collision);
            }
            Err(error) => report.errors.push(format!("{error:#}")),
        }
    }
    report.errors.sort();
    report.errors.dedup();
    Ok(report)
}

/// Whether the pose lies in a map, and whether static collision is near it.
fn check(context: &MissionContext, pose: &Pose) -> Result<(bool, bool)> {
    let [x, y, z] = pose.position;
    let origin = [x, y + 1., z];
    let maps = context.trigger_maps()?;
    let selected = select_loaded_world(maps.len(), origin, |index| {
        let bits = maps[index].data.descriptor.declared_bounds_bits;
        Ok(StoredBounds {
            minimum: bits[0].map(f32::from_bits),
            maximum: bits[1].map(f32::from_bits),
        })
    })?;
    let Some(map) = selected.map(|index| &maps[index]) else {
        return Ok((false, false));
    };
    let mut query_frame = [0.; 16];
    for diagonal in [0, 5, 10, 15] {
        query_frame[diagonal] = 1.;
    }
    query_frame[12..15].copy_from_slice(&origin);
    let radius = 2.;
    let request = ContactRequest {
        record_capacity: RECORD_CAPACITY,
        contact_capacity: CONTACT_CAPACITY,
        query_frame,
        shapes: vec![PhysicsShape::Sphere {
            center: [0.; 4],
            radius,
        }],
        origin: [origin[0], origin[1], origin[2], 0.],
        radius,
        resolver_flags: 0,
        collector_flags: 0,
        actor_pass: false,
    };
    let contacts = crate::world_query::live_static_contacts(
        map.source,
        map.data.descriptor.stored_hash,
        &request,
    )?;
    Ok((true, !contacts.records.is_empty()))
}

#[cfg(test)]
#[path = "tests/arena.rs"]
mod tests;
