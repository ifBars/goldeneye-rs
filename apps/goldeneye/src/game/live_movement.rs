//! Narrow host binding from one translated window channel to the retained
//! player movement owners. Animator root motion remains owned by the separate
//! player-update path; the bounded developer probe is the only direct-motion
//! fallback.
use anyhow::{Context, Result, ensure};
use ge_core::{
    animation::rotation::euler_order4_matrix,
    input::{
        CommandExtras, DEFAULT_AXIS_REMAP, LookFrame, LookLayout, LookOutcome, LookState,
        MoveInputs, PlayerCommand, RemoteExtension, RemoteFrameContext, RemoteStatus,
        command_actions, read_move,
    },
    movement::{
        body::{FrameTiming, ItemPose, PathBody},
        commit::{self, PlayerMotion},
        locomotion,
        math::ZERO,
        stick::{self, Intake},
    },
};
use serde::Serialize;
use std::time::Duration;

use crate::{game::player::MovementOwners, gameplay_input::channel::HostChannel};

const FRESH_WALK_SPEED: f32 = 4.2;

#[derive(Debug, Clone, PartialEq, Serialize, Default)]
pub(crate) struct Evidence {
    pub translated_frames: u64,
    pub command_frames: u64,
    pub movement_commits: u64,
    pub probe_commits: u64,
    pub static_maps: usize,
    pub static_contact_queries: u64,
    pub static_contact_candidates: usize,
    pub before: Option<[f32; 3]>,
    pub after: Option<[f32; 3]>,
    pub last_move: [f32; 2],
    pub last_missing_command_fields: Vec<String>,
    pub pending: Vec<&'static str>,
    pub scope: &'static str,
}

/// Retained identities for the loaded static collision sources. The actual
/// EDB owners stay in `MissionContext`; queries validate this list before use.
struct StaticCollisionWorld {
    maps: Vec<(u32, u32, usize)>,
}

impl StaticCollisionWorld {
    fn build(context: &crate::mission::MissionContext) -> Result<Self> {
        let maps = context
            .trigger_maps()?
            .iter()
            .map(|map| {
                (
                    map.source.header.hash,
                    map.data.descriptor.stored_hash,
                    map.data.spatial.zones.len(),
                )
            })
            .collect::<Vec<_>>();
        ensure!(!maps.is_empty(), "live collision world has no loaded maps");
        Ok(Self { maps })
    }

    fn validate(&self, context: &crate::mission::MissionContext) -> Result<()> {
        let current = context.trigger_maps()?;
        ensure!(
            current.len() == self.maps.len(),
            "live collision map count changed"
        );
        for (map, &(resource, stored, zones)) in current.iter().zip(&self.maps) {
            ensure!(
                map.source.header.hash == resource
                    && map.data.descriptor.stored_hash == stored
                    && map.data.spatial.zones.len() == zones,
                "live collision map identity changed"
            );
        }
        Ok(())
    }

    fn collect(
        &self,
        context: &crate::mission::MissionContext,
        request: &ge_core::movement::contact::request::ContactRequest,
    ) -> Result<Vec<ge_core::movement::contact::record::ContactRecord>> {
        self.validate(context)?;
        let maps = context.trigger_maps()?;
        let origin: [f32; 3] = request.origin[..3]
            .try_into()
            .expect("three contact origin lanes");
        let selected =
            ge_core::collision::world::select_loaded_world(maps.len(), origin, |index| {
                let bits = maps[index].data.descriptor.declared_bounds_bits;
                Ok(ge_core::collision::world::StoredBounds {
                    minimum: bits[0].map(f32::from_bits),
                    maximum: bits[1].map(f32::from_bits),
                })
            })?;
        let Some(index) = selected else {
            return Ok(Vec::new());
        };
        let map = &maps[index];
        crate::world_query::live_static_contacts(
            map.source,
            map.data.descriptor.stored_hash,
            request,
        )
    }
}

pub(super) struct LiveMovement {
    channel: HostChannel,
    previous_move: [f32; 2],
    locomotion: locomotion::State,
    body: Option<PathBody>,
    motion: PlayerMotion,
    collision: StaticCollisionWorld,
    evidence: Evidence,
}

impl LiveMovement {
    pub fn build(context: &crate::mission::MissionContext) -> Result<Self> {
        let collision = StaticCollisionWorld::build(context)?;
        Ok(Self {
            channel: HostChannel::new(DEFAULT_AXIS_REMAP),
            previous_move: [0.; 2],
            locomotion: locomotion::State {
                approached_magnitude: 0.,
                low_speed_turn: 0.,
                direction_coordinate: 0.,
                direction_latch: 0,
            },
            body: None,
            motion: PlayerMotion {
                dt: 0.,
                local_velocity: ZERO,
                angular_velocity: ZERO,
                world_displacement: ZERO,
                angular_displacement: ZERO,
                root_motion_enabled: true,
                facing_override: None,
                mode_hash: locomotion::MODE_STAND_NEGATIVE,
                local_velocity_copy: ZERO,
                accumulated_displacement: ZERO,
            },
            evidence: Evidence {
                static_maps: collision.maps.len(),
                pending: vec![
                    "posed_player_root_motion_801314b0_80306d70",
                    "live_actor_contact_collection_8027f410",
                    "item_component_class_80539ce0",
                    "world_manager_item_list_805d62f0",
                ],
                scope: "Window keyboard/mouse samples translate on the retained worker channel and build the known movement portion of one player command. Locomotion parameters bind to the retained player item/physics owners. Normal play waits for the separately reconstructed posed root-motion sample. The hidden developer stick probe alone uses the derived fresh walk velocity as a direct host check; it is not native gameplay parity. Static Tutorial collision source identities are retained, while contact response remains pending on named live owners.",
                ..Evidence::default()
            },
            collision,
        })
    }

    pub fn evidence(&self) -> &Evidence {
        &self.evidence
    }

    pub fn step(
        &mut self,
        context: &crate::mission::MissionContext,
        owners: MovementOwners<'_>,
        window_sample: RemoteStatus,
        authored_probe: Option<[f32; 2]>,
        elapsed: Duration,
    ) -> Result<()> {
        self.collision.validate(context)?;
        let sample = authored_probe.map_or(window_sample, authored_sample);
        self.channel.frame(
            true,
            Some(&sample),
            RemoteFrameContext {
                classic_allowed: true,
                home_suppressed: false,
                auxiliary: 0,
            },
        );
        self.evidence.translated_frames += 1;
        let axes = std::array::from_fn(|index| self.channel.state().axis(index).unwrap_or(0.));
        let dt = elapsed.as_secs_f32().clamp(0., 0.1);
        let movement = read_move(
            MoveInputs {
                axes,
                held: self.channel.state().held[0],
                preset_key: 0x7c30_0002,
                dual_analog: false,
                restricted: false,
                aim_mode: 0,
                layout: LookLayout::SecondStick,
                player_actor_aiming: Some(owners.facts.aiming),
                frame_step: dt,
                time_scale: 1.,
            },
            self.previous_move,
        );
        self.previous_move = movement.smoothed;
        let command = PlayerCommand::build(
            movement,
            LookOutcome::Frame(LookFrame {
                look: [0.; 2],
                cursor: None,
                cursor_active: None,
                cursor_is_position: true,
                pointer_byte: None,
                state: LookState {
                    look: [0.; 2],
                    cursor: None,
                    reset_smoothing: false,
                },
            }),
            command_actions(&Default::default()),
            CommandExtras::default(),
        );
        self.evidence.command_frames += 1;
        self.evidence.last_move = command.movement;
        self.evidence.last_missing_command_fields = command
            .missing()
            .into_iter()
            .map(|field| format!("{field:?}"))
            .collect();

        // This is the exact known pair-B slice. Unknown command fields remain
        // recorded above and are not filled with invented values.
        let intake = movement_intake(command.raw_move, command.movement)?;
        let tick = locomotion::tick(
            self.locomotion,
            &intake,
            locomotion::Context {
                dt,
                speed_factor: FRESH_WALK_SPEED,
                yaw_velocity: 0.,
                turn_rate: 1.,
                unclamped_move: false,
                crouched: owners.facts.crouched,
                aiming: owners.facts.aiming,
                crouch_aim_variant: owners.facts.crouch_aim_variant,
                first_person_lateral_scale: owners.facts.first_person_lateral_scale,
                secondary_mode: owners.facts.secondary_mode,
            },
        )?;
        self.locomotion = tick.state;
        self.motion.dt = dt;
        self.motion.local_velocity = tick.parameters.local_velocity;
        self.motion.root_motion_enabled = owners.facts.root_motion_enabled;
        self.motion.mode_hash = tick.primary_mode;

        let item = owners.item;
        let before4 = item.position_bits().map(f32::from_bits);
        self.evidence
            .before
            .get_or_insert([before4[0], before4[1], before4[2]]);
        if self.body.is_none() {
            self.body = Some(PathBody::from_physics_owner(owners.physics)?);
        }

        // The native on-foot path overwrites this velocity from posed root
        // motion. Only the explicit hidden probe may bypass that missing owner.
        if authored_probe.is_none() {
            return Ok(());
        }
        let mut pose = ItemPose {
            position: before4,
            rotation: item.rotation_bits().map(f32::from_bits),
            flags: item.flags(),
        };
        let body = self
            .body
            .as_mut()
            .context("retained movement body is absent")?;
        let root_motion_enabled = self.motion.root_motion_enabled;
        self.motion.root_motion_enabled = false;
        commit::locomotion_stage(
            &mut self.motion,
            &mut pose,
            Some(body),
            false,
            None,
            &euler_order4_matrix,
        )?;
        self.motion.root_motion_enabled = root_motion_enabled;
        let shape = ge_core::movement::contact::shape::PhysicsShape::from_physics_owner(
            owners.physics,
            ge_core::movement::contact::shape::BODY_SHAPE_OFFSET,
        )?;
        let outcome = body.step(
            &mut pose,
            FrameTiming {
                frame_seconds: dt,
                scale: 1.,
            },
            || Ok(shape.extent()),
        )?;
        let contact_frame = match item
            .rotation_mode_93()
            .context("player item contact Euler order is unknown")?
        {
            3 => ge_core::animation::rotation::euler_order3_matrix(pose.rotation)?,
            4 => euler_order4_matrix(pose.rotation)?,
            order => anyhow::bail!("player item contact Euler order {order} is unsupported"),
        };
        let request = ge_core::movement::contact::request::prepare(
            body.flags,
            &pose,
            contact_frame,
            shape,
            false,
        )?;
        // The retained environment currently supplies the world pass only.
        // Actor contacts and the component/list predicates remain named
        // pending, so these candidates are not promoted to resolved contacts.
        let contacts = self.collision.collect(context, &request)?;
        self.evidence.static_contact_queries += 1;
        self.evidence.static_contact_candidates = contacts.len();
        let zone = crate::game::world::zones::player_origin(
            context,
            outcome.zone_probe.map(f32::to_bits),
        )?;
        item.set_pose(
            pose.position.map(f32::to_bits),
            pose.rotation.map(f32::to_bits),
        );
        item.set_zone(zone.callback_zone);
        self.evidence.movement_commits += 1;
        self.evidence.probe_commits += 1;
        self.evidence.after = Some([pose.position[0], pose.position[1], pose.position[2]]);
        Ok(())
    }
}

fn authored_sample(stick: [f32; 2]) -> RemoteStatus {
    let mut sample = RemoteStatus::from_hold(0, 0, ge_core::input::DeviceType::Nunchuk);
    sample.extension = RemoteExtension::Nunchuk { stick };
    sample
}

fn movement_intake(raw: [f32; 2], movement: [f32; 2]) -> Result<Intake> {
    for value in raw.into_iter().chain(movement) {
        ensure!(value.is_finite(), "nonfinite live movement pair");
    }
    Ok(Intake {
        raw,
        movement,
        aim: [0.; 2],
        look: [0.; 2],
        raw_polar: stick::polar(raw, 1.),
        movement_polar: stick::polar(movement, 1.),
        look_polar: stick::polar([0.; 2], 1.),
    })
}
