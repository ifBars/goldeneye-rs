//! The solid objects that the level's triggers have there now. `game::objects`
//! reads them and says which ones; every line and moving body meets them through
//! [`super::props`].
use std::{
    collections::{BTreeMap, HashMap, btree_map::Entry},
    sync::Arc,
};

use anyhow::{Context, Result};
use ge_assets::edb::Edb;
use ge_core::{
    collision::{
        collector::{CollectionContext, GeometryFilter, RecordBuffer},
        dispatch::{DispatchLimits, DispatchRequest, QuerySphere, collect},
    },
    movement::contact::request::ContactRequest,
};

use super::MissionContext;
use crate::{
    mesh_query::{LivePhysicsContacts, query_physics_contacts},
    world_line::{LineSnapshot, object_contact},
};

/// A model that blocks the way.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Solid {
    pub file: u32,
    /// Address of its geometry for moving bodies.
    pub node: u32,
    /// The one for bullets, which a model can have apart.
    pub line_node: Option<u32>,
    pub matrix: [f32; 16],
}

/// The solid models that are there now.
#[derive(Clone, Default)]
pub(crate) struct Solids {
    pub now: Vec<Solid>,
    /// Files the level itself does not keep.
    pub files: Arc<HashMap<u32, Edb>>,
}

pub(crate) const RECORDS: usize = 4096;
/// The filter the level's own contacts use.
pub(crate) const EVERYTHING: GeometryFilter = GeometryFilter {
    current_slot: 0,
    flags_raw: 0,
};

impl Solid {
    pub fn contact(&self, edb: &Edb, line: &LineSnapshot) -> Result<Option<(f32, [f32; 3])>> {
        let Some(node) = self.line_node else {
            return Ok(None);
        };
        object_contact(edb, node, &self.matrix, line)
    }

    pub fn append(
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
    /// Where a line first meets one of these, as a fraction of its `delta`, and
    /// the unit normal there.
    pub fn contact(
        &self,
        context: &MissionContext,
        line: &LineSnapshot,
    ) -> Result<Option<(f32, [f32; 3])>> {
        self.contact_from(context.retained_resources(), line)
    }

    pub(crate) fn contact_from(
        &self,
        resident: &[Edb],
        line: &LineSnapshot,
    ) -> Result<Option<(f32, [f32; 3])>> {
        let mut nearest = None;
        for solid in &self.now {
            let met = solid.contact(self.file(resident, solid.file)?, line)?;
            nearest = [nearest, met]
                .into_iter()
                .flatten()
                .min_by(|a: &(f32, [f32; 3]), b| a.0.total_cmp(&b.0));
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

    pub(crate) fn collect_from(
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
                let mut request = request.clone();
                let used = u32::try_from(contacts.records.len())?;
                request.contact_capacity = request.contact_capacity.saturating_sub(used);
                contacts.append(query_physics_contacts(
                    file(token)?,
                    records.records(),
                    &request,
                )?)?;
            }
        }
        Ok(())
    }
}
