//! Builds the live triggers from the registered level.
use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
};

use anyhow::{Context, Result, ensure};
use ge_assets::{
    edb::Edb,
    mission::{OBJECTIVE_RESOURCE, objectives::ObjectiveSheet, trigger_sequences::TriggerSequence},
    resource::GameAssets,
};
use ge_core::mission::{
    objectives::{LoadSource, ObjectiveRegistry, ObjectiveRow},
    triggers::{
        Registry, Trigger, TriggerKind,
        runtime::{Graph, NodeSeed, property},
        shape71,
    },
};

use super::{
    Cover, Level, LiveTriggers, Placed, Sequence, Shape, UnreadSequence, Volume,
    character::SmartObject, door, evidence,
};
use crate::{
    game::{original_gun::Rack, world::factory},
    mission::{MissionContext, world::TriggerMap},
};

const OBJECTIVE_LIMIT: usize = 4096;
/// The rows script op 0x7f compares the gun in hand with.
const DEFAULT_GUNS: [u32; 2] = [0x4b00_0009, 0x4b00_000e];
const SEQUENCE_COMMANDS: usize = 4096;

/// Identities of the admitted New Game request.
#[derive(Debug, Clone, Copy)]
pub(in crate::game) struct Request {
    pub level: u32,
    pub difficulty: u8,
    pub start_point: u32,
}

pub(in crate::game) fn build(
    context: &MissionContext,
    assets: &mut GameAssets,
    registry: &Registry,
    request: Request,
) -> Result<LiveTriggers> {
    ensure!(registry.is_usable(), "trigger registry is incomplete");
    let maps = context.trigger_maps()?;
    let seeds = registry
        .objects()
        .iter()
        .filter(|trigger| trigger.is_registered())
        .map(NodeSeed::from_trigger)
        .collect::<Result<Vec<_>>>()?;
    // Sequence files no part of the level load retained.
    let mut extra: HashMap<u32, Option<Edb>> = HashMap::new();
    let mut level = Level {
        hash: request.level,
        difficulty: request.difficulty,
        requested_start: request.start_point,
        programs: HashMap::new(),
        unread_programs: Vec::new(),
        unread_sequences: Vec::new(),
        gaps: BTreeMap::new(),
        volumes: HashMap::new(),
        cover: Cover::default(),
        start_points: HashMap::new(),
        sequences: HashMap::new(),
        guns: HashMap::new(),
        doors: HashMap::new(),
        smart_objects: HashMap::new(),
        default_guns: Vec::new(),
    };
    for (_, _, reason) in registry.gaps() {
        *level.gaps.entry(evidence::gap(reason)).or_default() += 1;
    }
    place_guns(assets, &seeds, &mut level);
    for seed in &seeds {
        let trigger = registry.trigger(seed.id)?;
        let map = maps
            .iter()
            .find(|map| map.loaded.instance == seed.map.instance)
            .context("trigger map has no retained source")?;
        level.volumes.insert(
            seed.id,
            Volume {
                row: seed.ordinal,
                position: std::array::from_fn(|i| f32::from_bits(seed.position_bits[i])),
                yaw: f32::from_bits(trigger.common().rotation_bits[1]),
                radius_squared: seed.radius_squared_bits.map(f32::from_bits),
                shape: (seed.property_mask & property::SHAPE != 0).then(|| shape(map, trigger)),
            },
        );
        if let Some(kind) = door::Kind::of(request.level, seed.kind, seed.word78) {
            let volume = &level.volumes[&seed.id];
            let closed = kind.closed(volume.position, volume.yaw);
            level.doors.insert(seed.id, closed);
        }
        if seed.property_mask & property::ANIMATOR != 0 && seed.animator_index_raw >= 0 {
            let reference = map.data.descriptor.canonical_reference;
            match factory::map_program(map.source, reference, seed.animator_index_raw) {
                Ok(Some(program)) => {
                    level.programs.insert(seed.id, Arc::new(program));
                }
                Ok(None) => {}
                Err(_) => level.unread_programs.push(seed.id),
            }
        }
        match seed.kind {
            TriggerKind::SmartObjectA4 => {
                let numeric = &seed.numeric;
                let volume = &level.volumes[&seed.id];
                let object = SmartObject {
                    place: seed.id,
                    position: volume.position,
                    yaw: volume.yaw,
                    radius: numeric[2] as i32 as f32 * 0.1,
                    sort: numeric[0],
                    modes: [numeric[1], numeric[6]],
                    options: numeric[4],
                    path: numeric[5],
                };
                level.smart_objects.entry(numeric[3]).or_insert(object);
            }
            TriggerKind::StartPoint => {
                level.start_points.insert(seed.id, seed.numeric[0]);
            }
            // A Generic's file word counts only with its mask bit.
            TriggerKind::Radius03 | TriggerKind::Generic => {
                let file = seed.kind == TriggerKind::Radius03
                    || seed.property_mask & property::WORD74 != 0;
                // An index is into the row's own file.
                let own = seed.kind == TriggerKind::Generic && seed.word78 >> 31 != 0;
                let token = if file && !own { seed.word74 } else { 0 };
                let named = seed.word78 & 0x7f00_0000 == 0x0400_0000 && token >> 24 == 0x01;
                let source = if !named {
                    Some(map.source)
                } else {
                    let resident = context.retained_resources().iter();
                    let mut resident = resident.filter(|edb| edb.header.hash == token);
                    resident.next().or_else(|| {
                        extra
                            .entry(token)
                            .or_insert_with(|| load_extra(assets, token))
                            .as_ref()
                    })
                };
                match sequence(source, seed.word78) {
                    Ok(Some(sequence)) => {
                        level.sequences.insert(seed.id, sequence);
                    }
                    Ok(None) => {}
                    Err(reason) => level.unread_sequences.push(UnreadSequence {
                        map_selector: seed.map.map_selector,
                        ordinal: seed.ordinal,
                        resource: seed.word74,
                        definition: seed.word78,
                        reason,
                    }),
                }
            }
            _ => {}
        }
    }
    level.cover = Cover::new(&seeds, &level.volumes);
    for unread in &level.unread_sequences {
        // A Radius03 stalls at its spawn; a Generic goes on without it.
        eprintln!(
            "the sequence of trigger {} could not be read: {}",
            unread.ordinal, unread.reason
        );
    }
    let objectives = match objectives(assets) {
        Ok(objectives) => Some(objectives),
        Err(error) => {
            eprintln!("mission objectives are unavailable: {error:#}");
            None
        }
    };
    Ok(LiveTriggers::new(Graph::new(seeds)?, level, objectives))
}

/// Reads the gun of every `Range27`. One that cannot be read is left out, and
/// its trigger then names the missing answer.
fn place_guns(assets: &mut GameAssets, seeds: &[NodeSeed], level: &mut Level) {
    let mut placed = seeds
        .iter()
        .filter(|seed| seed.kind == TriggerKind::Range27)
        .peekable();
    if placed.peek().is_none() {
        return;
    }
    let rack = match Rack::load(assets) {
        Ok(rack) => rack,
        Err(error) => {
            eprintln!("the level's guns are unavailable: {error:#}");
            return;
        }
    };
    for seed in placed {
        match rack.gun(seed.word78, seed.numeric[5]) {
            Ok((inventory_key, spec)) => {
                let gun = Placed {
                    inventory_key,
                    attachments: seed.numeric[5],
                    spec,
                };
                level.guns.insert(seed.id, gun);
            }
            Err(error) => eprintln!(
                "trigger {} gives {:08x}, which is not supported: {error:#}",
                seed.ordinal, seed.word78
            ),
        }
    }
    for key in DEFAULT_GUNS {
        match rack.gun(key, 0) {
            Ok((inventory_key, _)) => level.default_guns.push(inventory_key),
            Err(error) => eprintln!("gun {key:08x} is unavailable: {error:#}"),
        }
    }
}

fn shape(map: &TriggerMap<'_>, trigger: &Trigger) -> Shape {
    let common = trigger.common();
    let placed = || -> Option<Shape> {
        let input = factory::map_shape(
            map.source,
            map.data.descriptor.canonical_reference,
            common.shape_index_raw?,
        )
        .ok()??;
        shape71::placed_box(
            input,
            std::array::from_fn(|i| common.position_bits[i]),
            std::array::from_fn(|i| common.rotation_bits[i]),
        )
        .ok()
        .map(Shape::Box)
    };
    placed().unwrap_or(Shape::Unreadable)
}

/// The original loads such a file with a zone; here it is read once.
fn load_extra(assets: &mut GameAssets, token: u32) -> Option<Edb> {
    assets
        .load_edb(&format!("0x{token:08x}"))
        .inspect_err(|error| eprintln!("sequence file {token:08x} is unavailable: {error:#}"))
        .ok()
}

/// The definition's script from `source`, the file the trigger names or its
/// own map. `None` when the trigger creates
/// no sequence, which is not an error.
fn sequence(source: Option<&Edb>, definition: u32) -> Result<Option<Sequence>, &'static str> {
    if definition & 0x7f00_0000 != 0x0400_0000 {
        return Ok(None);
    }
    let source = source.ok_or("its file could not be loaded")?;
    let script = TriggerSequence::read(source, definition, SEQUENCE_COMMANDS)
        .map_err(|_| "its script is malformed")?
        .ok_or("its file has no such script")?;
    Sequence::new(script)
        .map(Some)
        .ok_or("a message or hold in its script has unknown operands")
}

/// The native objective load, run once per level start.
fn objectives(assets: &mut GameAssets) -> Result<ObjectiveRegistry> {
    let edb = assets.load_edb(&format!("0x{OBJECTIVE_RESOURCE:08x}"))?;
    let sheet = ObjectiveSheet::read(
        &edb,
        ge_assets::mission::objectives::Budget {
            rows: OBJECTIVE_LIMIT,
        },
    )?;
    let rows: Vec<ObjectiveRow> = sheet
        .rows()
        .iter()
        .map(|row| ObjectiveRow {
            key: row.key,
            level_resource_raw: row.level_resource_raw,
            title_text_raw: row.title_text_raw,
            detail_text_raw: row.detail_text_raw,
            hint_raw: row.hint_raw,
            flag_raw: row.flag_raw,
            difficulty_raw: row.difficulty_raw,
            state_raw: row.state_raw,
        })
        .collect();
    let mut registry = ObjectiveRegistry::new(OBJECTIVE_LIMIT, 64);
    registry.load(LoadSource::Rows(&rows))?;
    Ok(registry)
}
