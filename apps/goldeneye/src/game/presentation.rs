//! Owned static-world payloads and typed gameplay camera hand-off.
//!
//! Mission owners decode the CPU payload on their worker. The native window
//! consumes that detached payload on its own GPU device. Neither transfer nor
//! upload establishes camera or gameplay readiness.
use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};
use ge_assets::scene::{PlacementPolicy, Scene};
use ge_core::camera::{CameraView, ProjectionInputs, column_major_view_projection};
use ge_render::MaterialImage;
use serde::Serialize;

use crate::mission::MissionContext;

pub(crate) struct ScenePayload {
    pub scene: Scene,
    pub materials: BTreeMap<usize, MaterialImage>,
}

pub(crate) struct World {
    pub scenes: Vec<ScenePayload>,
}

impl World {
    pub fn prepare(context: &MissionContext) -> Result<Self> {
        let maps = context.trigger_maps()?;
        let mut scenes = Vec::new();
        for map in maps.into_iter().filter(|map| map.flags[2] != 0) {
            let map_hash = map.data.descriptor.stored_hash;
            let scene = map
                .source
                .renderable_map_scene_with_placements(map_hash, PlacementPolicy::AllowUnsupported)
                .with_context(|| format!("preparing retained map {map_hash:#010x} for upload"))?;
            let Some(scene) = scene else {
                continue;
            };
            let materials = scene_materials(map.source, &scene)?;
            scenes.push(ScenePayload { scene, materials });
        }
        ensure!(
            !scenes.is_empty(),
            "registered mission owns no renderable static maps"
        );
        Ok(Self { scenes })
    }
}

fn scene_materials(
    edb: &ge_assets::edb::Edb,
    scene: &Scene,
) -> Result<BTreeMap<usize, MaterialImage>> {
    let mut materials = BTreeMap::new();
    let used = scene
        .geometry
        .batches
        .iter()
        .map(|batch| batch.binding_index)
        .collect::<BTreeSet<_>>();
    for binding in used {
        let texture_hash = *scene
            .geometry
            .texture_bindings
            .get(binding)
            .context("static-world texture binding is absent")?;
        let tpl = edb.texture_tpl(texture_hash, 0)?;
        let image = tpl.decode(0, 0)?;
        materials.insert(
            binding,
            MaterialImage {
                image,
                wrap_s: tpl.images[0].wrap_s,
                wrap_t: tpl.images[0].wrap_t,
            },
        );
    }
    Ok(materials)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CameraSource {
    Live,
    DeveloperProbe,
}

/// A view snapshot whose aspect ratio is supplied by the current native
/// surface. The source camera owns all other projection inputs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraSnapshot {
    pub source: CameraSource,
    pub view: CameraView,
    pub near: f32,
    pub far: f32,
    pub origin: [f32; 3],
}

impl CameraSnapshot {
    pub fn view_projection(self, aspect: f32) -> Result<[f32; 16]> {
        Ok(column_major_view_projection(
            &self.view,
            &ProjectionInputs {
                aspect,
                near: self.near,
                far: self.far,
                origin: self.origin,
            },
        )?)
    }

    pub fn developer_probe(values: &[f32]) -> Result<Option<Self>> {
        if values.is_empty() {
            return Ok(None);
        }
        ensure!(
            values.len() == 7 && values.iter().all(|value| value.is_finite()),
            "--dev-gameplay-camera requires finite EYE_X EYE_Y EYE_Z TARGET_X TARGET_Y TARGET_Z FOV values"
        );
        let snapshot = Self {
            source: CameraSource::DeveloperProbe,
            view: CameraView {
                eye: values[0..3].try_into().expect("checked camera eye length"),
                target: values[3..6]
                    .try_into()
                    .expect("checked camera target length"),
                up: [0.0, 1.0, 0.0],
                fov_degrees: values[6],
            },
            near: f32::from_bits(0x3ca3_d70a),
            far: f32::from_bits(0x464b_2000),
            origin: [0.0; 3],
        };
        snapshot.view_projection(1.0)?;
        Ok(Some(snapshot))
    }
}
