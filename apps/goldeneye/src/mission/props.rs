//! Objects that belong to Generic triggers, such as the gates that close the
//! edges of a multiplayer map. The match runs no triggers, so without this they
//! would be missing.
//!
//! A native stand-in: the objects stay where their records place them, always
//! present and solid wherever their triangles are. What the original's trigger
//! does with them is not reconstructed.
use super::{MissionContext, arena::TRIGGERS};
use crate::{geometry_source::Source, mesh_query::LivePhysicsContacts, world_line::LineSnapshot};
use anyhow::{Context, Result};
use ge_assets::{
    edb::Edb,
    mission::common_triggers::TriggerObject,
    scene::{Placement, Scene},
};
use ge_core::{
    collision::{
        bounds::Bounds,
        collector::{CollectionContext, GeometryFilter, RecordBuffer},
        dispatch::{DispatchLimits, DispatchRequest, QuerySphere, collect},
        line_bounds,
        world::StoredBounds,
    },
    mission::triggers::shape71::trigger_placement,
    movement::contact::request::ContactRequest,
};

/// SJBE52 r0 Generic trigger.
const GENERIC_TYPE: u32 = 0;
const FILTER: GeometryFilter = GeometryFilter {
    current_slot: 0,
    flags_raw: 0,
};

struct Prop {
    /// The map whose file holds the trigger and its object.
    map: usize,
    reference: u32,
    model: [f32; 16],
    bounds: Bounds,
    /// The geometry to collide with; `None` for one that never stops anything.
    solid: Option<u32>,
}

#[derive(Default)]
pub(crate) struct Props {
    placed: Vec<Prop>,
    /// Objects this build can't place, such as animated ones.
    skipped: usize,
    /// What the triggers of a level that runs them have there now.
    pub solids: super::solids::Solids,
}

impl Props {
    pub fn read(context: &MissionContext) -> Result<Self> {
        let mut props = Self::default();
        for (index, map) in context.trigger_maps()?.iter().enumerate() {
            if map.flags[2] == 0 {
                continue;
            }
            let objects = map
                .source
                .mission_trigger_objects(
                    map.data.descriptor.canonical_reference,
                    GENERIC_TYPE,
                    TRIGGERS,
                )?
                .context("trigger object map reference is absent")?;
            for object in objects {
                // A match can do without an object it can't read.
                match place(map.source, index, &object) {
                    Ok(prop) => props.placed.push(prop),
                    Err(_) => props.skipped += 1,
                }
            }
        }
        Ok(props)
    }

    /// Placed objects, how many of them are solid, and those left out.
    pub fn counts(&self) -> [usize; 3] {
        let solid = self.placed.iter().filter(|prop| prop.solid.is_some());
        [self.placed.len(), solid.count(), self.skipped]
    }

    /// One scene for each file that supplies objects.
    pub fn scenes<'a>(&self, context: &'a MissionContext) -> Result<Vec<(&'a Edb, Scene)>> {
        let mut scenes = Vec::new();
        for (index, map) in context.trigger_maps()?.iter().enumerate() {
            let objects: Vec<_> = self
                .placed
                .iter()
                .filter(|prop| prop.map == index)
                .map(|prop| (prop.reference, prop.model))
                .collect();
            if !objects.is_empty() {
                scenes.push((map.source, map.source.objects_scene(&objects)?));
            }
        }
        Ok(scenes)
    }

    /// Adds the objects a body touches to what it touches of the map.
    pub fn add_contacts(
        &self,
        context: &MissionContext,
        request: &ContactRequest,
        contacts: &mut LivePhysicsContacts,
    ) -> Result<()> {
        self.solids.collect(context, request, contacts)?;
        if self.placed.is_empty() {
            return Ok(());
        }
        let maps = context.trigger_maps()?;
        let [x, y, z, _] = request.origin;
        let query = QuerySphere {
            origin: [x, y, z],
            radius: request.radius,
        };
        for prop in &self.placed {
            let Some(root) = prop.solid else { continue };
            if !prop
                .bounds
                .contains_with_margin(query.origin, query.radius)?
            {
                continue;
            }
            let source = maps[prop.map].source;
            let mut records = RecordBuffer::new(request.record_capacity as usize)?;
            collect(
                &mut Source(source.geometry()),
                root,
                &DispatchRequest {
                    query,
                    context: CollectionContext::map_placement(prop.model, 0),
                    optional_context_key: 0,
                    traversal_flags: 0,
                    collection_flags: 0,
                },
                &mut records,
                DispatchLimits::default(),
            )?;
            let mut request = request.clone();
            let used = u32::try_from(contacts.records.len())?;
            request.contact_capacity = request.contact_capacity.saturating_sub(used);
            contacts.append(crate::mesh_query::query_physics_contacts(
                source,
                records.records(),
                &request,
            )?)?;
        }
        Ok(())
    }

    /// Where a line first meets an object, as a fraction of its length.
    pub fn line(&self, context: &MissionContext, line: &LineSnapshot) -> Result<Option<f32>> {
        Ok(self.contact(context, line)?.map(|(parameter, _)| parameter))
    }

    /// Like [`Self::line`], with the unit normal there.
    pub fn contact(
        &self,
        context: &MissionContext,
        line: &LineSnapshot,
    ) -> Result<Option<(f32, [f32; 3])>> {
        let mut nearest = self.solids.contact(context, line)?;
        if self.placed.is_empty() {
            return Ok(nearest);
        }
        let maps = context.trigger_maps()?;
        for prop in &self.placed {
            let Some(root) = prop.solid else { continue };
            let corner = |[x, y, z, _]: [f32; 4]| [x, y, z];
            let bounds = StoredBounds {
                minimum: corner(prop.bounds.minimum),
                maximum: corner(prop.bounds.maximum),
            };
            if !line_bounds::segment_overlaps(bounds, line.origin, line.delta)? {
                continue;
            }
            let source = maps[prop.map].source;
            let hit = crate::world_line::object_contact(source, root, &prop.model, line)?;
            nearest = [nearest, hit]
                .into_iter()
                .flatten()
                .min_by(|a, b| a.0.total_cmp(&b.0));
        }
        Ok(nearest)
    }
}

fn place(source: &Edb, map: usize, object: &TriggerObject) -> Result<Prop> {
    let model = trigger_placement(object.position_bits, object.rotation_bits)?.map(f32::from_bits);
    // Proves the object can be drawn before the match depends on it.
    source.objects_scene(&[(object.reference, model)])?;
    let bounds = crate::initial_bounds::placement(
        source,
        &Placement {
            hash: 0,
            position: object.position_bits.map(f32::from_bits),
            flags: 0,
            rotation: object.rotation_bits.map(f32::from_bits),
            scale: [1.; 3],
            engine_flags: 0,
            map_on: 0,
            object_hash: object.reference,
            light_set: 0,
            group: 0,
            unknown_word: 0,
            model,
            status: None,
        },
    )?;
    let entity = source
        .entity_reference(object.reference)?
        .context("trigger object is absent")?
        .entity;
    let solid = Source(source.geometry()).filter_node(entity.address, FILTER)?;
    Ok(Prop {
        map,
        reference: object.reference,
        model,
        bounds,
        solid,
    })
}

#[cfg(test)]
#[path = "tests/props.rs"]
mod tests;
