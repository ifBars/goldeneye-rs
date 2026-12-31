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
    /// Which placements show now. `None` shows all.
    pub switches: Option<ge_render::Switches>,
}

pub(crate) struct World {
    pub scenes: Vec<ScenePayload>,
    /// What other players see of each player; empty leaves box figures.
    pub characters: Vec<crate::character::Model>,
    /// The arms and weapon a player sees in their own view.
    pub arms: Vec<crate::character::Arms>,
    /// Each kind of enemy the level can bring.
    pub enemies: Vec<(super::enemies::Part, crate::character::Model)>,
    developer_startpoint_pose: Option<ge_core::mission::spawn::Pose>,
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
            scenes.push(ScenePayload {
                scene,
                materials,
                switches: None,
            });
        }
        for (source, scene) in context.props().scenes(context)? {
            let materials = scene_materials(source, &scene)?;
            scenes.push(ScenePayload {
                scene,
                materials,
                switches: None,
            });
        }
        ensure!(
            !scenes.is_empty(),
            "registered mission owns no renderable static maps"
        );
        Ok(Self {
            scenes,
            characters: Vec::new(),
            arms: Vec::new(),
            enemies: Vec::new(),
            developer_startpoint_pose: context.source_spawn_plan().pose(),
        })
    }

    pub fn developer_startpoint_camera(&self) -> Result<Option<CameraSnapshot>> {
        self.developer_startpoint_pose
            .map(CameraSnapshot::developer_startpoint_probe)
            .transpose()
    }
}

fn scene_materials(
    edb: &ge_assets::edb::Edb,
    scene: &Scene,
) -> Result<BTreeMap<usize, MaterialImage>> {
    let used = used_bindings(scene).into_iter();
    used.map(|binding| Ok((binding, material(edb, scene, binding)?)))
        .collect()
}

pub(super) fn used_bindings(scene: &Scene) -> BTreeSet<usize> {
    scene
        .geometry
        .batches
        .iter()
        .map(|batch| batch.binding_index)
        .collect()
}

pub(super) fn material(
    edb: &ge_assets::edb::Edb,
    scene: &Scene,
    binding: usize,
) -> Result<MaterialImage> {
    let texture_hash = *scene
        .geometry
        .texture_bindings
        .get(binding)
        .context("static-world texture binding is absent")?;
    MaterialImage::read(edb, texture_hash)
}

/// Where the player aims, relative to the camera published with it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AimPoint {
    /// The original pointer: fractions of the view, (0, 0) at the top left.
    Screen([f32; 2]),
    /// Radians from the camera's direction, x right and y up.
    Angles([f32; 2]),
}

impl AimPoint {
    /// Fractions of the view, (0, 0) at the top left. `None` when the aim
    /// point is behind the view.
    pub fn on_screen(self, camera: &CameraSnapshot, aspect: f32) -> Result<Option<[f32; 2]>> {
        match self {
            Self::Screen(point) => Ok(Some(point)),
            Self::Angles(_) => {
                let direction = self.direction(camera, aspect)?;
                let eye = camera.view.eye;
                camera.project(
                    std::array::from_fn(|i| eye[i] + direction[i] * 100.),
                    aspect,
                )
            }
        }
    }

    /// The unit direction from the eye through the aim point.
    pub fn direction(self, camera: &CameraSnapshot, aspect: f32) -> Result<[f32; 3]> {
        let direction = match self {
            Self::Screen([x, y]) => {
                // The eye projects to x = y = w = 0, so a direction's clip
                // coordinates come from the matrix's 3x3 part alone. Solve for
                // the direction with w = 1.
                let matrix = camera.view_projection(aspect)?;
                let row = |r: usize| [matrix[r], matrix[4 + r], matrix[8 + r]];
                let (rx, ry, rw) = (row(0), row(1), row(3));
                let scale = dot(rx, cross(ry, rw));
                let [a, b, c] = [cross(ry, rw), cross(rw, rx), cross(rx, ry)];
                let (x, y) = (2. * x - 1., 1. - 2. * y);
                std::array::from_fn(|i| (x * a[i] + y * b[i] + c[i]) / scale)
            }
            Self::Angles([right, up]) => {
                let CameraView { eye, target, .. } = camera.view;
                let forward: [f32; 3] = std::array::from_fn(|i| target[i] - eye[i]);
                let yaw = forward[0].atan2(forward[2]) + right;
                let pitch = forward[1].atan2(forward[0].hypot(forward[2])) + up;
                [
                    pitch.cos() * yaw.sin(),
                    pitch.sin(),
                    pitch.cos() * yaw.cos(),
                ]
            }
        };
        let length = dot(direction, direction).sqrt();
        ensure!(
            length.is_finite() && length > 0.,
            "aim direction is not usable"
        );
        Ok(direction.map(|value| value / length))
    }
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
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
    const NEAR: f32 = f32::from_bits(0x3ca3_d70a);
    const FAR: f32 = f32::from_bits(0x464b_2000);

    /// The view one reconstructed camera update committed.
    pub(crate) fn live(view: CameraView) -> Result<Self> {
        let snapshot = Self {
            source: CameraSource::Live,
            view,
            near: Self::NEAR,
            far: Self::FAR,
            origin: [0.0; 3],
        };
        snapshot.view_projection(1.0)?;
        Ok(snapshot)
    }

    /// The view from `drop` lower, for a crouching player.
    pub(crate) fn lowered(mut self, drop: f32) -> Self {
        self.view.eye[1] -= drop;
        self.view.target[1] -= drop;
        self
    }

    /// The view narrowed to `zoom` of its size, a ratio of tangents.
    pub(crate) fn zoomed(mut self, zoom: f32) -> Self {
        if zoom != 1. {
            let half = (self.view.fov_degrees.to_radians() * 0.5).tan() * zoom;
            self.view.fov_degrees = (half.atan() * 2.).to_degrees();
        }
        self
    }

    /// The same view for half of a split screen.
    pub(crate) fn for_split(mut self, layout: ge_core::versus::SplitLayout) -> Self {
        self.view.fov_degrees = super::split::split_fov(self.view.fov_degrees, layout);
        self
    }

    /// Undoes [`CameraSnapshot::for_split`].
    pub(crate) fn for_whole(mut self, layout: ge_core::versus::SplitLayout) -> Self {
        self.view.fov_degrees = super::split::whole_fov(self.view.fov_degrees, layout);
        self
    }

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

    /// A world point as fractions of the view, (0, 0) at the top left. `None`
    /// when it is behind the view.
    pub fn project(&self, point: [f32; 3], aspect: f32) -> Result<Option<[f32; 2]>> {
        let matrix = self.view_projection(aspect)?;
        let row = |r: usize| {
            matrix[r] * point[0]
                + matrix[4 + r] * point[1]
                + matrix[8 + r] * point[2]
                + matrix[12 + r]
        };
        let w = row(3);
        Ok((w > 0.).then(|| [0.5 + 0.5 * row(0) / w, 0.5 - 0.5 * row(1) / w]))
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
            near: Self::NEAR,
            far: Self::FAR,
            origin: [0.0; 3],
        };
        snapshot.view_projection(1.0)?;
        Ok(Some(snapshot))
    }

    /// Authored inspection view from the retained StartPoint position and yaw.
    /// This deliberately does not claim to be the missing phase-21 camera.
    pub(crate) fn developer_startpoint_probe(pose: ge_core::mission::spawn::Pose) -> Result<Self> {
        ensure!(
            pose.rotation_mode == 3,
            "StartPoint probe requires rotation mode 3"
        );
        let position = pose.position_bits.map(f32::from_bits);
        let yaw = f32::from_bits(pose.rotation_bits[1]);
        ensure!(
            position[..3]
                .iter()
                .chain([&yaw])
                .all(|value| value.is_finite()),
            "StartPoint probe requires a finite position and yaw"
        );
        let height = ge_core::camera::HandlerInitGlobals::initial().height;
        let eye = [position[0], position[1] + height, position[2]];
        let distance = 10.0;
        let target = [
            eye[0] + yaw.sin() * distance,
            eye[1],
            eye[2] + yaw.cos() * distance,
        ];
        let snapshot = Self {
            source: CameraSource::DeveloperProbe,
            view: CameraView {
                eye,
                target,
                up: [0.0, 1.0, 0.0],
                fov_degrees: 55.0,
            },
            near: Self::NEAR,
            far: Self::FAR,
            origin: [0.0; 3],
        };
        snapshot.view_projection(1.0)?;
        Ok(snapshot)
    }
}
