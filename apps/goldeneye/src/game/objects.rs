//! The objects a level's triggers place: which model each row names, where it
//! stands, and while which triggers are active it shows and blocks the way.
//!
//! A row names a model, or a sequence that shows models between two frames.
//! Every model keeps the pose it has when it first appears; moving ones do not
//! move yet. A destructible object stays at frame 0, before any damage.
use std::{
    collections::{BTreeMap, HashMap, btree_map::Entry},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use anyhow::{Context, Result, ensure};
use ge_assets::{
    edb::Edb,
    frontend_script::{
        InstanceCommand, InstanceKind, LinearKeys, ROTATION, SCALE, Script, TRANSLATION,
    },
    resource::GameAssets,
    scene::ModelInstance,
    transform,
};
use ge_core::{
    collision::{
        collector::{CollectionContext, GeometryFilter, RecordBuffer},
        dispatch::{DispatchLimits, DispatchRequest, QuerySphere, collect},
    },
    frontend_animation::{Key, Pose, sample_quaternion, sample_vector},
    mission::triggers::{Registry, TriggerId, TriggerKind, runtime::property},
    movement::contact::request::ContactRequest,
};
use ge_render::Switches;

use super::{
    live_weapon::LINE_FILTER_SLOT,
    presentation::{ScenePayload, material, used_bindings},
};
use crate::{
    mesh_query::{LivePhysicsContacts, query_physics_contacts},
    mission::MissionContext,
    world_line::{LineSnapshot, node_parameter},
};

const OWN_FILE: u32 = u32::MAX;
const COMMANDS: usize = 4096;
const KEYS: usize = 4096;
const PARENTS: usize = 16;
/// Header bit of a row whose object blocks the way.
const SOLID: u32 = 0x20;

/// One model of an object.
#[derive(Debug, Clone, PartialEq)]
struct Part {
    trigger: TriggerId,
    /// The file it is in.
    file: u32,
    /// Its place in that file's directory.
    entity: usize,
    matrix: [f32; 16],
    /// The frames of the sequence it shows in, or `None` for always.
    frames: Option<[f32; 2]>,
    solid: bool,
}

impl Part {
    fn shows(&self, frame: Option<f32>) -> bool {
        let Some(frame) = frame else {
            return false;
        };
        let during = |[from, to]: [f32; 2]| from <= frame && frame < to;
        self.frames.is_none_or(during)
    }
}

/// A model that blocks the way.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Solid {
    file: u32,
    /// Address of its geometry for moving bodies.
    node: u32,
    /// The one for bullets, which a model can have apart.
    line_node: Option<u32>,
    matrix: [f32; 16],
}

/// The solid models that are there now.
#[derive(Clone, Default)]
pub(super) struct Solids {
    now: Vec<Solid>,
    /// Files the level itself does not keep.
    files: Arc<HashMap<u32, Edb>>,
}

#[derive(Default)]
pub(super) struct Objects {
    /// In the order of the switches.
    parts: Vec<Part>,
    /// The solid form of each part.
    solids: Vec<Option<Solid>>,
    switches: Option<Switches>,
    files: Arc<HashMap<u32, Edb>>,
}

/// Finds files by their token, loading those the level does not keep.
struct Files<'a> {
    context: &'a MissionContext,
    assets: &'a mut GameAssets,
    extra: HashMap<u32, Option<Edb>>,
}

impl Files<'_> {
    fn get(&mut self, token: u32) -> Result<&Edb> {
        let mut resident = self.context.retained_resources().iter();
        if let Some(edb) = resident.find(|edb| edb.header.hash == token) {
            return Ok(edb);
        }
        let Self { assets, extra, .. } = self;
        let load = || assets.load_edb(&format!("0x{token:08x}")).ok();
        let loaded = extra.entry(token).or_insert_with(load);
        loaded.as_ref().context("a file is unavailable")
    }
}

/// What a row places.
struct Row {
    trigger: TriggerId,
    file: u32,
    definition: u32,
    matrix: [f32; 16],
    solid: bool,
}

impl Objects {
    /// Reads every object of the level. The scenes draw them, and `refresh`
    /// says which of them show.
    pub fn read(
        context: &MissionContext,
        assets: &mut GameAssets,
        loaded: Vec<Edb>,
        registry: &Registry,
    ) -> Result<(Self, Vec<ScenePayload>)> {
        let mut files = Files {
            context,
            assets,
            extra: loaded
                .into_iter()
                .map(|edb| (edb.header.hash, Some(edb)))
                .collect(),
        };
        let mut left_out: BTreeMap<String, usize> = BTreeMap::new();
        let mut by_file: BTreeMap<u32, Vec<Part>> = BTreeMap::new();
        for row in rows(context, registry)? {
            match row.parts(&mut files) {
                Ok((parts, nested)) => {
                    if nested > 0 {
                        let reason = "a sequence inside a sequence".to_owned();
                        *left_out.entry(reason).or_default() += nested;
                    }
                    for part in parts {
                        by_file.entry(part.file).or_default().push(part);
                    }
                }
                Err(error) => *left_out.entry(format!("{error:#}")).or_default() += 1,
            }
        }
        let mut objects = Self::default();
        let mut scenes = Vec::new();
        for (token, parts) in by_file {
            let edb = files.get(token)?;
            let instances: Vec<_> = parts
                .iter()
                .map(|part| ModelInstance {
                    entity: part.entity,
                    model: part.matrix,
                })
                .collect();
            let (mut scene, undrawn) = edb.models_scene(&instances)?;
            if !undrawn.is_empty() {
                let reason = "a model cannot be drawn".to_owned();
                *left_out.entry(reason).or_default() += undrawn.len();
            }
            let first = objects.parts.len();
            for batch in &mut scene.geometry.batches {
                batch.placement_index = batch.placement_index.map(|index| first + index);
            }
            for part in &parts {
                objects
                    .solids
                    .push(solid(edb, part).unwrap_or_else(|error| {
                        eprintln!(
                            "model {:x} of {token:08x} does not block the way: {error:#}",
                            part.entity
                        );
                        let reason = "a model's collision".to_owned();
                        *left_out.entry(reason).or_default() += 1;
                        None
                    }));
            }
            objects.parts.extend(parts);
            let mut materials = BTreeMap::new();
            for binding in used_bindings(&scene) {
                match material(edb, &scene, binding) {
                    Ok(image) => {
                        materials.insert(binding, image);
                    }
                    Err(error) => {
                        eprintln!("a texture of {token:08x} is unavailable: {error:#}");
                        *left_out.entry("a texture".to_owned()).or_default() += 1;
                    }
                }
            }
            // Meshes without their texture are not drawn; the rest is.
            let batches = &mut scene.geometry.batches;
            batches.retain(|batch| materials.contains_key(&batch.binding_index));
            if !batches.is_empty() {
                scenes.push(ScenePayload {
                    scene,
                    materials,
                    switches: None,
                });
            }
        }
        let switches: Switches = objects
            .parts
            .iter()
            .map(|_| AtomicBool::new(false))
            .collect();
        for scene in &mut scenes {
            scene.switches = Some(switches.clone());
        }
        objects.switches = Some(switches);
        let extra = files.extra.into_iter();
        let extra = extra.filter_map(|(token, edb)| Some((token, edb?)));
        let needed = |token: u32| objects.solids.iter().flatten().any(|s| s.file == token);
        objects.files = Arc::new(extra.filter(|(token, _)| needed(*token)).collect());
        eprintln!(
            "objects placed by triggers: {} models, {} solid; left out: {left_out:?}",
            objects.parts.len(),
            objects.solids.iter().flatten().count(),
        );
        Ok((objects, scenes))
    }

    /// Shows the parts whose object is there. `frame` gives an object's frame,
    /// or `None` while its trigger has none.
    pub fn refresh(&self, frame: impl Fn(TriggerId) -> Option<f32>) -> Solids {
        let mut now = Vec::new();
        for (index, part) in self.parts.iter().enumerate() {
            let shows = part.shows(frame(part.trigger));
            if let Some(switches) = &self.switches {
                switches[index].store(shows, Ordering::Relaxed);
            }
            if shows {
                now.extend(self.solids[index]);
            }
        }
        Solids {
            now,
            files: self.files.clone(),
        }
    }
}

/// The rows that name an object.
fn rows(context: &MissionContext, registry: &Registry) -> Result<Vec<Row>> {
    let maps = context.trigger_maps()?;
    let mut rows = Vec::new();
    for trigger in registry.objects() {
        let common = trigger.common();
        let definition = common.word_78_raw;
        if !trigger.is_registered()
            || !matches!(trigger.kind(), TriggerKind::Generic | TriggerKind::Object96)
            || definition == 0
        {
            continue;
        }
        let map = maps
            .iter()
            .find(|map| map.loaded.instance == trigger.map().instance)
            .context("trigger map has no retained source")?;
        // An index is into the row's own file; only a global id can be in the
        // file the row names. A Generic's file word needs its mask bit.
        let named = definition >> 31 == 0
            && common.word_74_raw >> 24 == 0x01
            && (trigger.kind() != TriggerKind::Generic
                || common.property_mask_raw & property::WORD74 != 0);
        rows.push(Row {
            trigger: trigger.id(),
            file: if named {
                common.word_74_raw
            } else {
                map.source.header.hash
            },
            definition,
            matrix: transform::placement(
                std::array::from_fn(|i| f32::from_bits(common.position_bits[i])),
                std::array::from_fn(|i| f32::from_bits(common.rotation_bits[i])),
                [1.; 3],
            )?,
            solid: common.header_flags_raw & SOLID != 0,
        });
    }
    Ok(rows)
}

impl Row {
    fn parts(&self, files: &mut Files<'_>) -> Result<(Vec<Part>, usize)> {
        let mut nested = 0;
        let shown = match self.definition & 0x7f00_0000 {
            0x0200_0000 => vec![Shown {
                file: OWN_FILE,
                reference: self.definition,
                local: transform::IDENTITY,
                frames: None,
            }],
            0x0400_0000 => {
                let script = files.get(self.file)?.frontend_script(self.definition)?;
                let script = script.context("a sequence is absent")?;
                let (models, inside) = shown(script)?;
                nested = inside;
                models
            }
            _ => anyhow::bail!("a definition of an unknown type"),
        };
        let mut parts = Vec::new();
        for model in shown {
            let file = match model.file {
                OWN_FILE => self.file,
                token => token,
            };
            let entity = files.get(file)?.entity_reference_index(model.reference)?;
            parts.push(Part {
                trigger: self.trigger,
                file,
                entity: entity.context("a model is absent")?,
                matrix: product(&self.matrix, &model.local),
                frames: model.frames,
                solid: self.solid,
            });
        }
        Ok((parts, nested))
    }
}

/// A model as its object holds it.
struct Shown {
    file: u32,
    reference: u32,
    local: [f32; 16],
    frames: Option<[f32; 2]>,
}

/// The models a sequence shows, and how many sequences it starts, whose models
/// are not read.
fn shown(script: Script<'_>) -> Result<(Vec<Shown>, usize)> {
    let mut placed: Vec<(i16, [f32; 2], InstanceCommand)> = Vec::new();
    for command in script.commands(COMMANDS)? {
        if let Some(instance) = command.instance()? {
            let from = f32::from(command.start);
            let frames = [from, from + f32::from(command.duration)];
            placed.push((command.start, frames, instance));
        }
    }
    let models = placed
        .iter()
        .enumerate()
        .filter(|(_, (_, _, instance))| instance.kind == InstanceKind::Entity);
    let models: Vec<_> = models
        .map(|(index, (_, frames, instance))| {
            Ok(Shown {
                file: instance.file_reference_raw,
                reference: instance.reference_raw,
                local: local(script, &placed, index)?,
                frames: Some(*frames),
            })
        })
        .collect::<Result<_>>()?;
    let nested = placed.len() - models.len();
    Ok((models, nested))
}

/// Where a model stands in its object when it appears.
fn local(
    script: Script<'_>,
    placed: &[(i16, [f32; 2], InstanceCommand)],
    index: usize,
) -> Result<[f32; 16]> {
    let (start, _, _) = placed[index];
    let mut matrix = transform::IDENTITY;
    let mut at = Some(index);
    for _ in 0..PARENTS {
        let Some(index) = at else {
            return Ok(matrix);
        };
        let (own_start, _, instance) = &placed[index];
        let frame = f32::from(start) - f32::from(*own_start);
        matrix = product(&pose(script, instance.track_selector, frame)?, &matrix);
        // A parent is the last model put in that slot before.
        at = placed[..index]
            .iter()
            .rposition(|(_, _, parent)| parent.slot == instance.parent_slot_raw);
    }
    anyhow::bail!("a model's parents have no end")
}

fn pose(script: Script<'_>, selector: u16, frame: f32) -> Result<[f32; 16]> {
    let tracks = script.track_bundle(selector)?;
    let mut pose = Pose::default();
    if let Some(LinearKeys::Vector(keys)) = tracks.linear_keys(TRANSLATION, KEYS)? {
        pose.translation = sample_vector(&core(keys), frame, &mut 0)?.0;
    }
    if let Some(LinearKeys::Quaternion(keys)) = tracks.linear_keys(ROTATION, KEYS)? {
        pose.rotation = sample_quaternion(&core(keys), frame, &mut 0)?.0;
    }
    if let Some(LinearKeys::Vector(keys)) = tracks.linear_keys(SCALE, KEYS)? {
        pose.scale[..3].copy_from_slice(&sample_vector(&core(keys), frame, &mut 0)?.0);
    }
    let mut matrix = pose.matrix()?;
    // The original leaves its unused fourth scale at zero.
    matrix[15] = 1.;
    Ok(matrix)
}

fn core<const N: usize>(keys: Vec<ge_assets::frontend_script::Key<N>>) -> Vec<Key<N>> {
    keys.into_iter()
        .map(|key| Key {
            frame: key.time,
            value: key.value,
        })
        .collect()
}

/// `a * b` for column-major matrices.
fn product(a: &[f32; 16], b: &[f32; 16]) -> [f32; 16] {
    std::array::from_fn(|at| {
        let (row, column) = (at % 4, at / 4 * 4);
        (0..4).map(|i| a[row + i * 4] * b[column + i]).sum()
    })
}

/// The part as something to walk into. A model without collision has none, and
/// one whose collision cannot be read is an error here, not in a later step.
fn solid(edb: &Edb, part: &Part) -> Result<Option<Solid>> {
    if !part.solid {
        return Ok(None);
    }
    let source = crate::geometry_source::Source(edb.geometry());
    // Models are in the entity directory, not the one geometry links name.
    let model = edb.entity_at(part.entity)?.address;
    let Some(node) = source.filter_node(model, EVERYTHING)? else {
        return Ok(None);
    };
    let lines = GeometryFilter {
        current_slot: LINE_FILTER_SLOT,
        flags_raw: 0,
    };
    let solid = Solid {
        file: part.file,
        node,
        line_node: source.filter_node(model, lines)?,
        matrix: part.matrix,
    };
    let everywhere = QuerySphere {
        origin: part.matrix[12..15].try_into()?,
        radius: 1e6,
    };
    let mut records = RecordBuffer::new(RECORDS)?;
    solid.append(edb, everywhere, 0, &mut records)?;
    for record in records.records() {
        ensure!(record.optional_context_key == 0, "its collision moves");
        edb.collision_mesh_at_address(record.geometry_key as usize)?;
    }
    // Finds most models that bullets could not be tested against.
    let [x, y, z] = everywhere.origin;
    let line = LineSnapshot {
        origin: [x, y + 100., z],
        delta: [0., -200., 0.],
        constructor_delta: None,
        maximum_parameter: 1.,
        filter_slot: LINE_FILTER_SLOT,
        filter_flags: 0,
        required_any: 0,
        excluded_any: 0,
        stop_first_raw: 0,
    };
    solid.parameter(edb, &line)?;
    Ok((!records.records().is_empty()).then_some(solid))
}

const RECORDS: usize = 4096;
/// The filter the level's own contacts use.
const EVERYTHING: GeometryFilter = GeometryFilter {
    current_slot: 0,
    flags_raw: 0,
};

impl Solid {
    fn parameter(&self, edb: &Edb, line: &LineSnapshot) -> Result<Option<f32>> {
        let Some(node) = self.line_node else {
            return Ok(None);
        };
        node_parameter(edb, node, &self.matrix, line)
    }

    fn append(
        &self,
        edb: &Edb,
        query: QuerySphere,
        ordinal: u32,
        records: &mut RecordBuffer,
    ) -> Result<()> {
        let request = DispatchRequest {
            query,
            context: CollectionContext::map_placement(self.matrix, ordinal),
            optional_context_key: 0,
            traversal_flags: 0,
            collection_flags: 0,
        };
        let mut source = crate::geometry_source::Source(edb.geometry());
        let limits = DispatchLimits::default();
        collect(&mut source, self.node, &request, records, limits)?;
        Ok(())
    }
}

impl Solids {
    /// Where a line first meets one of these, as a fraction of its `delta`.
    pub fn parameter(&self, context: &MissionContext, line: &LineSnapshot) -> Result<Option<f32>> {
        self.parameter_from(context.retained_resources(), line)
    }

    fn parameter_from(&self, resident: &[Edb], line: &LineSnapshot) -> Result<Option<f32>> {
        let mut nearest: Option<f32> = None;
        for solid in &self.now {
            let met = solid.parameter(self.file(resident, solid.file)?, line)?;
            nearest = nearest.into_iter().chain(met).reduce(f32::min);
        }
        Ok(nearest)
    }

    fn file<'a>(&'a self, resident: &'a [Edb], token: u32) -> Result<&'a Edb> {
        let resident = resident.iter().find(|edb| edb.header.hash == token);
        let edb = resident.or_else(|| self.files.get(&token));
        edb.context("the file of a solid object is not kept")
    }

    /// Adds what a moving body touches of these to `contacts`.
    pub fn collect(
        &self,
        context: &MissionContext,
        request: &ContactRequest,
        contacts: &mut LivePhysicsContacts,
    ) -> Result<()> {
        self.collect_from(context.retained_resources(), request, contacts)
    }

    fn collect_from(
        &self,
        resident: &[Edb],
        request: &ContactRequest,
        contacts: &mut LivePhysicsContacts,
    ) -> Result<()> {
        let file = |token| self.file(resident, token);
        let query = QuerySphere {
            origin: request.origin[..3].try_into()?,
            radius: request.radius,
        };
        let mut by_file: BTreeMap<u32, RecordBuffer> = BTreeMap::new();
        for (solid, ordinal) in self.now.iter().zip(0..) {
            let records = match by_file.entry(solid.file) {
                Entry::Occupied(entry) => entry.into_mut(),
                Entry::Vacant(entry) => {
                    entry.insert(RecordBuffer::new(request.record_capacity as usize)?)
                }
            };
            solid.append(file(solid.file)?, query, ordinal, records)?;
        }
        for (token, records) in by_file {
            if !records.records().is_empty() {
                let touched = query_physics_contacts(file(token)?, records.records(), request)?;
                contacts.extend(touched, request.contact_capacity as usize)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "tests/objects.rs"]
mod tests;
