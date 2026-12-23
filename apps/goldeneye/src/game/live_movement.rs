//! Host binding from one translated window channel to the retained player
//! movement owners: the on-foot part of the think stage (`80108350`,
//! `8010dbe0`), the locomotion commit (`8012a1d0`), physics with static
//! contacts, and the handler's second animation-parameter pass (`8010cec0`).
//!
//! On foot `8010dbe0` clears the root-motion byte (+0x57c), so the commit
//! moves by the `8010c880` velocity, not by animation root motion.
use anyhow::{Context, Result, ensure};
use ge_core::{
    animation::rotation::euler_order4_matrix,
    camera::{BobGlobals, BobPosture, BobPresets, BobState, update_bob_state},
    input::{
        AutoCentre, CommandExtras, DEFAULT_AXIS_REMAP, Extrapolation, LOOK_GAIN, LayoutInputs,
        LookActor, LookInputs, LookLayout, LookOutcome, LookState, LookTuning, MoveInputs,
        PROFILE_DEFAULT_SETTINGS_BYTE, PitchStep, PlayerCommand, PlayerTurnSets, PointerInputs,
        PointerOutcome, PointerStage, PointerState, ProfileControlFloats, RemoteExtension,
        RemoteFrameContext, RemoteStatus, TurnRamp, TurnSettings, TurnSettingsInputs, auto_level,
        command_actions, pointer_turn, read_look_with_pointer, read_move, resolve_look_layout,
        step_pitch, turn_rate, turn_settings, wrap_pitch, yaw_input,
    },
    movement::{
        body::{CONTACT_GROUND, CONTACT_TOUCH, FrameTiming, ItemPose, PathBody},
        commit::{self, PlayerMotion},
        contact::{
            pass::{self, ItemComponent, PassEnvironment},
            record::{ContactRecord, RecordTriangle, TriangleSource},
            request::ContactRequest,
        },
        locomotion,
        math::{Vec4, ZERO},
        stick::{self, Intake},
    },
};
use serde::Serialize;
use std::{cell::RefCell, collections::BTreeSet, f32::consts::FRAC_PI_4, time::Duration};

use crate::{game::player::MovementOwners, gameplay_input::channel::HostChannel};

/// `8010c290` speed factors (`806e947c..806e9488`) by crouch and aim.
pub(in crate::game) const STAND_SPEED: f32 = 4.2;
pub(in crate::game) const AIM_SPEED: f32 = f32::from_bits(0x4026_6666);
pub(in crate::game) const CROUCH_SPEED: f32 = f32::from_bits(0x400c_cccd);
pub(in crate::game) const CROUCH_AIM_SPEED: f32 = f32::from_bits(0x3ff3_3333);
/// Aim entry, weapons and the other command actions; the third-person pose
/// writes; the first-person bone bob and height offsets.
const UNBOUND: [&str; 3] = [
    "player_actions_8010a260",
    "third_person_pose_80132340",
    "aim_bone_offsets_80138ef0_8013ce30",
];
const SCOPE: &str = "Window keyboard and mouse stand for the first Wii Remote and Nunchuk. The Nunchuk stick is the move input and the mouse cursor is the IR pointer: the pointer filter and the original edge-turn curve rate the view. On foot the commit uses the original 8010c880 velocity (the source clears root motion in this state), then physics and static Tutorial contacts run. The host selects aim option 0 unless the fresh profile's mode 1 is requested, and starts from new-profile turn settings. No reference trajectory or look rate has been compared.";

#[derive(Debug, Clone, PartialEq, Serialize, Default)]
pub(crate) struct Evidence {
    pub translated_frames: u64,
    pub command_frames: u64,
    pub movement_commits: u64,
    pub probe_commits: u64,
    pub static_maps: usize,
    pub static_contact_queries: u64,
    pub static_contact_candidates: usize,
    pub resolved_contact_passes: u64,
    pub grounded_frames: u64,
    pub floor_stable_frames: u64,
    pub wall_contact_frames: u64,
    pub wall_stopped_frames: u64,
    pub retained_actor_items: usize,
    pub other_physics_actor_items: usize,
    pub actor_contact_items: usize,
    pub manager_item_listed: bool,
    pub item_component_matches_enemy_new: bool,
    pub last_contact_word: u16,
    pub last_step: [f32; 3],
    pub before: Option<[f32; 3]>,
    pub after: Option<[f32; 3]>,
    pub last_move: [f32; 2],
    pub last_missing_command_fields: Vec<String>,
    pub aim_mode: u8,
    /// Frames with a valid window pointer.
    pub pointer_frames: u64,
    /// Frames whose pointer rate turned the item.
    pub turn_frames: u64,
    pub last_cursor: [f32; 2],
    pub last_look: [f32; 2],
    /// Item Euler y before the first commit and after the latest one.
    pub yaw_before: Option<f32>,
    pub yaw: f32,
    /// Player +0xc64; negative looks up.
    pub pitch: f32,
    /// Player +0x99c, the walk animation and view bob amount.
    pub speed_coordinate: f32,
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
    ) -> Result<crate::mesh_query::LivePhysicsContacts> {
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
            return Ok(crate::mesh_query::LivePhysicsContacts::empty());
        };
        let map = &maps[index];
        crate::world_query::live_static_contacts(
            map.source,
            map.data.descriptor.stored_hash,
            request,
        )
    }
}

struct LiveContactEnvironment<'a> {
    collision: &'a StaticCollisionWorld,
    context: &'a crate::mission::MissionContext,
    manager_item_listed: bool,
    actor_contact_items: usize,
    triangles: &'a RefCell<Option<crate::mesh_query::LiveTriangleSource>>,
    static_candidates: usize,
}

impl PassEnvironment for LiveContactEnvironment<'_> {
    fn rotation_frame(&mut self, order: u8, angles: Vec4) -> Result<[f32; 16]> {
        match order {
            3 => ge_core::animation::rotation::euler_order3_matrix(angles),
            4 => euler_order4_matrix(angles),
            _ => anyhow::bail!("player item contact Euler order {order} is unsupported"),
        }
    }

    fn item_listed(&mut self) -> Result<bool> {
        Ok(self.manager_item_listed)
    }

    fn collect(&mut self, request: &ContactRequest) -> Result<Vec<ContactRecord>> {
        if request.actor_pass {
            ensure!(
                self.actor_contact_items == 0,
                "live actor contact collection has unresolved retained physics items"
            );
        }
        let collected = self.collision.collect(self.context, request)?;
        self.static_candidates = collected.records.len();
        self.triangles.replace(Some(collected.triangles));
        Ok(collected.records)
    }

    fn item_component(&mut self) -> Result<ItemComponent> {
        // item+0x154 is the retained PlayerNew handler. Its class chain does
        // not contain the EnemyNew type record at 0x8053cce0.
        Ok(ItemComponent::OtherClass)
    }

    fn contact_callback(&mut self, _: &ContactRecord) -> Result<()> {
        // Every record this environment emits belongs to the immutable static
        // world pass, so the moving-platform callback has no actor owner.
        Ok(())
    }
}

struct LiveTriangleProvider<'a>(&'a RefCell<Option<crate::mesh_query::LiveTriangleSource>>);

impl TriangleSource for LiveTriangleProvider<'_> {
    fn triangle(&mut self, record: &ContactRecord) -> Result<RecordTriangle> {
        self.0
            .borrow_mut()
            .as_mut()
            .context("live static triangle source was not collected")?
            .triangle(record)
    }
}

/// Look state the source keeps on the player between frames.
struct Look {
    /// Player +0x50/+0x54.
    cursor: [f32; 2],
    pointer: PointerState,
    ramp: TurnRamp,
    /// Player +0xdc8, the mode 1 and 2 auto-level delay.
    level_delay: f32,
    /// The standing view bob preset the reset stored at +0xeb0.
    bob_standing: [f32; 3],
}

pub(super) struct LiveMovement {
    channel: HostChannel,
    previous_move: [f32; 2],
    locomotion: locomotion::State,
    look: Option<Look>,
    body: Option<PathBody>,
    motion: PlayerMotion,
    collision: StaticCollisionWorld,
    evidence: Evidence,
    pending: BTreeSet<&'static str>,
}

impl LiveMovement {
    pub fn build(context: &crate::mission::MissionContext) -> Result<Self> {
        let collision = StaticCollisionWorld::build(context)?;
        Ok(Self {
            channel: HostChannel::new(DEFAULT_AXIS_REMAP),
            previous_move: [0.; 2],
            // The reset zeroes +0xc74/+0xc78/+0x9a4 and stores 1 at +0xc7c.
            locomotion: locomotion::State {
                approached_magnitude: 0.,
                low_speed_turn: 0.,
                direction_coordinate: 0.,
                direction_latch: 1,
            },
            look: None,
            body: None,
            motion: PlayerMotion {
                dt: 0.,
                local_velocity: ZERO,
                angular_velocity: ZERO,
                world_displacement: ZERO,
                angular_displacement: ZERO,
                root_motion_enabled: false,
                facing_override: None,
                mode_hash: locomotion::MODE_STAND_NEGATIVE,
                local_velocity_copy: ZERO,
                accumulated_displacement: ZERO,
            },
            evidence: Evidence {
                static_maps: collision.maps.len(),
                pending: UNBOUND.to_vec(),
                scope: SCOPE,
                ..Evidence::default()
            },
            pending: BTreeSet::new(),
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
        aim_mode: u8,
        elapsed: Duration,
    ) -> Result<()> {
        self.collision.validate(context)?;
        ensure!(aim_mode <= 1, "aim option {aim_mode} is not reconstructed");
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
        self.evidence.aim_mode = aim_mode;
        let facts = owners.facts;
        // 80131750 dispatches +0x704 states 2 and 3 to the on-foot update.
        // Aiming needs the aimed turn set and zoom, which are not bound.
        if !matches!(facts.state_704, 2 | 3) || facts.stumbling || facts.aiming {
            self.pending
                .insert("off_foot_or_aimed_player_state_80131750");
            self.publish_pending();
            return Ok(());
        }
        let axes = std::array::from_fn(|index| self.channel.state().axis(index).unwrap_or(0.));
        let dt = elapsed.as_secs_f32().clamp(0., 0.1);
        let movement = read_move(
            MoveInputs {
                axes,
                held: self.channel.state().held[0],
                preset_key: 0x7c30_0002,
                dual_analog: false,
                restricted: false,
                aim_mode,
                layout: LookLayout::SecondStick,
                player_actor_aiming: Some(facts.aiming),
                frame_step: dt,
                time_scale: 1.,
            },
            self.previous_move,
        );
        self.previous_move = movement.smoothed;
        let settings = player_turn_settings(&facts, aim_mode)?;
        let reset_word = |offset: u16| -> Result<f32> {
            Ok(f32::from_bits(owners.reset.word(offset).with_context(
                || format!("player word {offset:#x} is unknown"),
            )?))
        };
        let look_state = match &mut self.look {
            Some(look) => look,
            none => none.insert(Look {
                // Host start: the centred cursor with an idle filter.
                cursor: [0.5; 2],
                pointer: PointerState {
                    pointer: [0.5; 2],
                    previous_pointer: [0.5; 2],
                    target: [0.5; 2],
                    held: [0.5; 2],
                    idle: 0.,
                    gesture_hold: 0.,
                    blend: 0.,
                },
                ramp: facts.turn_ramp,
                level_delay: reset_word(0xdc8)?,
                bob_standing: [reset_word(0xeb0)?, reset_word(0xeb4)?, reset_word(0xeb8)?],
            }),
        };
        // 801ca8b0: the look reader runs the pointer filter on this path.
        let pointer = self.channel.state().pointer;
        let (outcome, filtered) = read_look_with_pointer(
            LookInputs {
                axes,
                held: self.channel.state().held[0],
                preset_key: 0x7c30_0002,
                dual_analog: false,
                restricted: false,
                aim_mode,
                layout: resolve_look_layout(LayoutInputs {
                    restricted: false,
                    restricted_row: None,
                    dual_analog: false,
                    gamecube_channel: false,
                    wii_layout: 0,
                    gamecube_layout: 0,
                    aim_mode,
                    actor_layout_locked: Some(facts.look_lock),
                }),
                invert_y: false,
                actor: LookActor::Player {
                    aiming: facts.aiming,
                },
                stick_cursor: true,
            },
            LookState {
                look: [0.; 2],
                cursor: Some(look_state.cursor),
                reset_smoothing: false,
            },
            LookTuning::RETAINED,
            PointerStage {
                state: look_state.pointer,
                inputs: PointerInputs {
                    sample: pointer.valid.then_some(pointer.position),
                    smoothing: settings.pointer_smoothing(),
                    frame_step: dt,
                    time_scale: 1.,
                    auto_centre: AutoCentre::PROFILE_DEFAULT,
                    // Consulted only with auto-centre off.
                    extrapolation: Extrapolation::Unavailable,
                },
            },
        );
        let (LookOutcome::Frame(frame), Some(PointerOutcome::Frame(filtered))) =
            (outcome, filtered)
        else {
            anyhow::bail!("player pointer filter did not return a frame");
        };
        look_state.pointer = filtered.state;
        look_state.cursor = filtered.cursor;
        if pointer.valid {
            self.evidence.pointer_frames += 1;
        }
        let command = PlayerCommand::build(
            movement,
            LookOutcome::Frame(frame),
            command_actions(&Default::default()),
            CommandExtras::default(),
        );
        self.evidence.command_frames += 1;
        self.evidence.last_move = command.movement;
        self.evidence.last_cursor = filtered.cursor;
        self.evidence.last_missing_command_fields = command
            .missing()
            .into_iter()
            .map(|field| format!("{field:?}"))
            .collect();

        // 80108350: on the pointer path the cursor becomes the look pair
        // through virtual +0x1b8. The fresh profile enables the pointer.
        let turn = pointer_turn(filtered.cursor, settings, true, &mut look_state.ramp, dt);
        self.evidence.last_look = turn;
        // This is the exact known pair-B slice. Unknown command fields remain
        // recorded above and are not filled with invented values.
        let intake = movement_intake(command.raw_move, command.movement)?;

        // 8010c880: velocity, then the turn and pitch rates.
        let rates = turn_rate(settings, facts.look_lock, aim_mode);
        let mut ctx = locomotion::Context {
            dt,
            speed_factor: facts.speed_factor(),
            yaw_velocity: 0.,
            turn_rate: rates[0],
            unclamped_move: false,
            crouched: facts.crouched,
            aiming: facts.aiming,
            crouch_aim_variant: facts.crouch_aim_variant,
            first_person_lateral_scale: facts.first_person_lateral_scale,
            secondary_mode: facts.secondary_mode,
        };
        let velocity = locomotion::velocity(self.locomotion.approached_magnitude, &intake, ctx)?;
        self.locomotion.approached_magnitude = velocity.approached_magnitude;
        let mut pitch = reset_word(0xc64)?;
        if !facts.turn_blocked {
            ctx.yaw_velocity = yaw_input(turn[0], 0., LOOK_GAIN, false) * rates[0];
            if !filtered.auto_centred {
                pitch = step_pitch(PitchStep {
                    pitch,
                    look_y: turn[1],
                    rate_y: rates[1],
                    gain: LOOK_GAIN,
                    actor_scale: dt,
                    gated: false,
                    limits: [-FRAC_PI_4, FRAC_PI_4],
                });
            }
            if aim_mode == 1 {
                // 80167c30 levels the pitch on its own in modes 1 and 2.
                (pitch, look_state.level_delay) = auto_level(
                    pitch,
                    look_state.level_delay,
                    turn[1],
                    velocity.approached_magnitude,
                    dt,
                );
            } else if filtered.auto_centred {
                // A lost pointer levels mode 0 (0x80104b80 toward zero).
                pitch *= 0.75f64.powf(f64::from(dt) * 10.) as f32;
            }
        }
        if ctx.yaw_velocity != 0. {
            self.evidence.turn_frames += 1;
        }

        // 8010cec0, then the 8010d2a0 mode pick. Its action change is unbound:
        // +0x70c keeps the standing action the constructor selected.
        let (state, parameters) =
            locomotion::parameters(self.locomotion, velocity.local_velocity, ctx)?;
        let (mode, latch) = locomotion::select_primary_mode(
            parameters.direction_coordinate,
            state.direction_latch,
            facts.crouched,
            false,
        )?;
        self.locomotion = locomotion::State {
            direction_latch: latch,
            ..state
        };
        if mode != facts.primary_mode {
            self.pending.insert("primary_mode_change_80132e00");
        }

        // 80138900, standing posture only.
        if facts.crouched {
            self.pending.insert("crouched_view_bob_80138900");
        } else {
            let bob = update_bob_state(
                &BobState {
                    horizontal: reset_word(0xeb0)?,
                    vertical: reset_word(0xeb4)?,
                    gain: reset_word(0xeb8)?,
                    phase: reset_word(0xebc)?,
                    gain_scale: reset_word(0xec0)?,
                    gain_scale_initial: reset_word(0xec4)?,
                    dip_active: false,
                    dip_phase: 0.,
                    dip_rising: 1.,
                },
                &BobPosture {
                    e59: false,
                    c54: false,
                    d00: false,
                    speed_scale: parameters.speed_coordinate,
                    state_704: facts.state_704,
                    step: dt,
                },
                &BobPresets {
                    standing: look_state.bob_standing,
                    c54: look_state.bob_standing,
                    d00: look_state.bob_standing,
                    c54_d00: look_state.bob_standing,
                    e59: look_state.bob_standing,
                },
                &BobGlobals::initial(),
            );
            owners.reset.store_live_word(0xebc, bob.phase.to_bits())?;
            owners
                .reset
                .store_live_word(0xec0, bob.gain_scale.to_bits())?;
        }

        // The 80131750 tail: the aim offsets 800f86b0 and the eye read.
        let word = |offset: u16| -> Result<f32> {
            Ok(f32::from_bits(owners.reset.word(offset).with_context(
                || format!("player word {offset:#x} is unknown"),
            )?))
        };
        let aim_pitch = bounded_angle(pitch - word(0xcc8)? - word(0xce0)? * word(0xce8)?);
        let aim_yaw = bounded_angle(word(0xcdc)? * word(0xce8)?);
        for (offset, value) in [(0xc5c, aim_pitch), (0xc60, aim_yaw), (0xc64, pitch)] {
            owners.reset.store_live_word(offset, value.to_bits())?;
        }

        // 8012a1d0 with +0x57c clear.
        self.motion.dt = dt;
        self.motion.local_velocity = velocity.local_velocity;
        self.motion.angular_velocity = [0., ctx.yaw_velocity, 0., 0.];
        self.motion.mode_hash = facts.primary_mode;
        let item = owners.item;
        let before4 = item.position_bits().map(f32::from_bits);
        self.evidence
            .before
            .get_or_insert([before4[0], before4[1], before4[2]]);
        if self.body.is_none() {
            self.body = Some(PathBody::from_physics_owner(owners.physics)?);
        }
        let mut pose = ItemPose {
            position: before4,
            rotation: item.rotation_bits().map(f32::from_bits),
            flags: item.flags(),
        };
        self.evidence.yaw_before.get_or_insert(pose.rotation[1]);
        let body = self
            .body
            .as_mut()
            .context("retained movement body is absent")?;
        commit::locomotion_stage(
            &mut self.motion,
            &mut pose,
            Some(body),
            false,
            None,
            &euler_order4_matrix,
        )?;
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
        let order = item
            .rotation_mode_93()
            .context("player item contact Euler order is unknown")?;
        let triangle_source = RefCell::new(None);
        let mut environment = LiveContactEnvironment {
            collision: &self.collision,
            context,
            manager_item_listed: facts.manager_item_listed,
            actor_contact_items: facts.actor_contact_items,
            triangles: &triangle_source,
            static_candidates: 0,
        };
        let pass = pass::run(
            body,
            &mut pose,
            order,
            shape,
            &mut environment,
            &mut LiveTriangleProvider(&triangle_source),
        )?;
        self.evidence.static_contact_queries += 1;
        self.evidence.static_contact_candidates = environment.static_candidates;
        self.evidence.resolved_contact_passes += 1;
        self.evidence.retained_actor_items = facts.retained_actor_items;
        self.evidence.other_physics_actor_items = facts.other_physics_actor_items;
        self.evidence.actor_contact_items = facts.actor_contact_items;
        self.evidence.manager_item_listed = facts.manager_item_listed;
        self.evidence.item_component_matches_enemy_new = false;
        self.evidence.last_contact_word = body.contact;
        self.evidence.last_step = [
            pose.position[0] - before4[0],
            pose.position[1] - before4[1],
            pose.position[2] - before4[2],
        ];
        if body.contact & CONTACT_GROUND != 0 {
            self.evidence.grounded_frames += 1;
            if self.evidence.last_step[1].abs() <= 1e-4 {
                self.evidence.floor_stable_frames += 1;
            } else {
                self.evidence.floor_stable_frames = 0;
            }
        } else {
            self.evidence.floor_stable_frames = 0;
        }
        if body.contact & CONTACT_TOUCH != 0 {
            self.evidence.wall_contact_frames += 1;
            if self.evidence.last_step[0].hypot(self.evidence.last_step[2]) <= 1e-3 {
                self.evidence.wall_stopped_frames += 1;
            } else {
                self.evidence.wall_stopped_frames = 0;
            }
        } else {
            self.evidence.wall_stopped_frames = 0;
        }
        ensure!(
            pass.records.len() == environment.static_candidates,
            "live contact collection count changed during resolution"
        );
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
        self.evidence.probe_commits += u64::from(authored_probe.is_some());
        self.evidence.after = Some([pose.position[0], pose.position[1], pose.position[2]]);
        self.evidence.yaw = pose.rotation[1];
        self.evidence.pitch = pitch;

        // 801314b0 runs 8010cec0 again on the committed velocities before the
        // pose writes read +0x99c, +0x9a0 and +0x9a4.
        ctx.yaw_velocity = self.motion.angular_velocity[1];
        let (state, parameters) =
            locomotion::parameters(self.locomotion, self.motion.local_velocity, ctx)?;
        self.locomotion = state;
        for (offset, value) in [
            (0x99c, parameters.speed_coordinate),
            (0x9a0, parameters.lateral_coordinate),
            (0x9a4, parameters.direction_coordinate),
        ] {
            owners.reset.store_live_word(offset, value.to_bits())?;
        }
        self.evidence.speed_coordinate = parameters.speed_coordinate;
        self.publish_pending();
        Ok(())
    }

    fn publish_pending(&mut self) {
        self.evidence.pending = UNBOUND
            .into_iter()
            .chain(self.pending.iter().copied())
            .collect();
    }
}

/// Player virtual +0x1d4 for the fresh profile's sets, not aiming.
fn player_turn_settings(
    facts: &crate::game::player::MovementFacts,
    aim_mode: u8,
) -> Result<TurnSettings> {
    let floats = ProfileControlFloats::PROFILE_DEFAULT;
    // Virtual +0x144 returns nonzero outside pointer modes 1 and 2.
    let blocked = !matches!(aim_mode, 1 | 2)
        || facts.state_704 == 6
        || facts
            .attached_view
            .context("player byte 0x5e4 is unknown")?
        || facts.word_708 & 0x80 != 0;
    turn_settings(TurnSettingsInputs {
        aiming: false,
        aim_mode,
        alternate_aim: None,
        player_sets: Some(PlayerTurnSets {
            unaimed: floats.unaimed(false, PROFILE_DEFAULT_SETTINGS_BYTE),
            aimed: floats.aimed(false, PROFILE_DEFAULT_SETTINGS_BYTE),
        }),
        alternate_aim_set: None,
        pointer_mode_set: None,
        zoom: None,
        override_blocked: Some(blocked),
        override_exempt: Some(false),
    })
    .map_err(|pending| anyhow::anyhow!("player turn settings are pending: {pending:?}"))
}

/// Wrap into (-pi, pi) and clamp to a quarter turn, upper bound first.
#[allow(
    clippy::manual_clamp,
    reason = "Source comparisons test the upper bound first"
)]
fn bounded_angle(angle: f32) -> f32 {
    let angle = wrap_pitch(angle);
    if angle >= FRAC_PI_4 {
        FRAC_PI_4
    } else if angle <= -FRAC_PI_4 {
        -FRAC_PI_4
    } else {
        angle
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
