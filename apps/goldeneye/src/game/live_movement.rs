//! Host binding from one translated window channel to the retained player
//! movement owners: the on-foot part of the think stage (`80108350`,
//! `8010dbe0`), the locomotion commit (`8012a1d0`), physics with static
//! contacts, and the handler's second animation-parameter pass (`8010cec0`).
//!
//! On foot `8010dbe0` clears the root-motion byte (+0x57c), so the commit
//! moves by the `8010c880` velocity, not by animation root motion.
use anyhow::{Context, Result, ensure};
use ge_assets::edge_lines::EdgeLine;
use ge_core::{
    animation::rotation::euler_order4_matrix,
    camera::{BobGlobals, BobPosture, BobPresets, BobState, update_bob_state},
    combat::Board,
    input::{
        Buttons, ControlDevice, LOOK_GAIN, PROFILE_DEFAULT_SETTINGS_BYTE, PitchStep,
        PlayerTurnSets, ProfileControlFloats, RemoteExtension, RemoteStatus, TurnSettings,
        TurnSettingsInputs, auto_level, step_pitch, turn_rate, turn_settings, wrap_pitch,
        yaw_input,
    },
    movement::{
        barrier,
        body::{CONTACT_GROUND, CONTACT_TOUCH, FrameTiming, ItemPose, PathBody},
        commit::{self, PlayerMotion},
        contact::{
            pass::{self, ItemComponent, PassEnvironment},
            record::{ContactRecord, RecordTriangle, TriangleSource},
            request::ContactRequest,
            shape::{BODY_SHAPE_OFFSET, PhysicsShape},
        },
        crouch::{CROUCHED_BODY, Crouch, STANDING_ROOM},
        locomotion,
        math::{Vec4, ZERO},
        stick::{self, Intake},
        vault::{Edge, Kind, Vault},
    },
};
use serde::Serialize;
use std::{cell::RefCell, collections::BTreeSet, f32::consts::FRAC_PI_4, time::Duration};

use super::{
    host_aim::{self, HostAim},
    live_input::{Actor, LiveInput, dual_analog},
    presentation::AimPoint,
    split::PlayerPose,
    stick_aim::{self, Stick, StickAim},
};
use crate::{
    game::player::MovementOwners,
    gameplay_input::{
        aim::{AimInput, AimStyle},
        devices::ChannelInput,
        local_players::LocalInput,
        player::PlayerInput,
    },
};

/// `8010c290` speed factors (`806e947c..806e9488`) by crouch and aim.
pub(in crate::game) const STAND_SPEED: f32 = 4.2;
pub(in crate::game) const AIM_SPEED: f32 = f32::from_bits(0x4026_6666);
pub(in crate::game) const CROUCH_SPEED: f32 = f32::from_bits(0x400c_cccd);
pub(in crate::game) const CROUCH_AIM_SPEED: f32 = f32::from_bits(0x3ff3_3333);
/// The standing body, for closed doors.
const BODY_HEIGHT: f32 = 1.65;
/// Aim entry, weapons and the other command actions; the third-person pose
/// writes; the first-person bone bob and height offsets.
const UNBOUND: [&str; 3] = [
    "player_actions_8010a260",
    "third_person_pose_80132340",
    "aim_bone_offsets_80138ef0_8013ce30",
];
const SCOPE: &str = "The last device used drives the player. Window keyboard and mouse stand for the first Wii Remote and Nunchuk: the Nunchuk stick is the move input and the mouse cursor is the IR pointer, and the pointer filter and the original edge-turn curve rate the view. A Classic Controller or GameCube record moves with the left stick and looks with the smoothed right stick at the fresh profile's dual-analog rates. On foot the commit uses the original 8010c880 velocity (the source clears root motion in this state), then physics and static Tutorial contacts run. The host selects aim option 0 unless the fresh profile's mode 1 is requested, and starts from new-profile turn settings. No reference trajectory or look rate has been compared.";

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
    /// Edges in the loaded maps, and moves over or onto them.
    pub vault_edges: usize,
    pub vaults: u64,
    pub floor_stable_frames: u64,
    pub wall_contact_frames: u64,
    pub wall_stopped_frames: u64,
    /// Frames a closed door held the player back.
    pub door_stopped_frames: u64,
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
    pub aim_style: AimStyle,
    /// The device class that drove the latest frame.
    pub device: Option<ControlDevice>,
    /// Frames with a valid window pointer.
    pub pointer_frames: u64,
    /// Frames whose pointer rate turned the item.
    pub turn_frames: u64,
    /// Dual-analog frames an enemy slowed the turn, and pulled the view.
    pub assist_slow_frames: u64,
    pub assist_pull_frames: u64,
    pub assist_checks: stick_aim::AssistChecks,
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
    /// The edges to vault or climb of every loaded map. A level's edges can all
    /// be in another map than the one whose walls surround the player.
    edges: Vec<Edge>,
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
        let edges = edges(
            context
                .trigger_maps()?
                .iter()
                .map(|map| map.source.map_edge_lines(map.data.descriptor.stored_hash)),
        );
        Ok(Self { maps, edges })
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

    /// Whether nothing in the level is right above a player's feet for as far
    /// as standing up needs. The original's probe is not reconstructed.
    fn room_to_stand(
        &self,
        context: &crate::mission::MissionContext,
        feet: [f32; 3],
    ) -> Result<bool> {
        // Starts a little up so the floor itself does not count.
        const LIFT: f32 = 0.2;
        let [x, y, z] = feet;
        let above = super::live_weapon::level_distance(
            context,
            [x, y + LIFT, z],
            [0., 1., 0.],
            STANDING_ROOM - LIFT,
        )?;
        Ok(above.is_none())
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
        let mut contacts = match selected.map(|index| &maps[index]) {
            Some(map) => crate::world_query::live_static_contacts(
                map.source,
                map.data.descriptor.stored_hash,
                request,
            )?,
            None => crate::mesh_query::LivePhysicsContacts::empty(),
        };
        context
            .props()
            .add_contacts(context, request, &mut contacts)?;
        Ok(contacts)
    }
}

/// The edges of all the maps together. A map that cannot be read has none.
fn edges(maps: impl Iterator<Item = Result<Vec<EdgeLine>>>) -> Vec<Edge> {
    maps.flat_map(|lines| {
        lines.unwrap_or_else(|error| {
            eprintln!("a map has no vaulting: {error:#}");
            Vec::new()
        })
    })
    .filter_map(|line| {
        Some(Edge {
            kind: Kind::from_raw(line.kind_raw)?,
            points: line.points,
        })
    })
    .collect()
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
    /// Player +0xdc8, the mode 1 and 2 auto-level delay.
    level_delay: f32,
    /// The standing view bob preset the reset stored at +0xeb0.
    bob_standing: [f32; 3],
}

pub(super) struct LiveMovement {
    input: LiveInput,
    host_aim: HostAim,
    stick_aim: StickAim,
    aim_point: Option<AimPoint>,
    /// The latest aim settings, kept while the player has no device.
    last_aim: AimInput,
    frozen: bool,
    held: Option<(ControlDevice, Buttons)>,
    locomotion: locomotion::State,
    look: Option<Look>,
    body: Option<PathBody>,
    motion: PlayerMotion,
    fall: super::live_fall::LiveFall,
    crouch: Crouch,
    vault: Option<Vault>,
    /// Use went down in the last frame and nothing has answered it yet.
    use_pressed: bool,
    presses: super::live_input::Presses,
    collision: StaticCollisionWorld,
    /// Closed doors.
    barriers: Vec<Board>,
    /// Where the other local player's feet are, while they are alive.
    neighbour: Option<[f32; 3]>,
    /// Whether this player is the one to step off a spot both stand on.
    yields: bool,
    evidence: Evidence,
    pending: BTreeSet<&'static str>,
}

impl LiveMovement {
    pub fn build(context: &crate::mission::MissionContext) -> Result<Self> {
        let collision = StaticCollisionWorld::build(context)?;
        Ok(Self {
            input: LiveInput::new(),
            host_aim: HostAim::default(),
            stick_aim: StickAim::default(),
            aim_point: None,
            last_aim: AimInput::default(),
            frozen: false,
            held: None,
            locomotion: standing_locomotion(),
            look: None,
            body: None,
            motion: standing_motion(),
            fall: Default::default(),
            crouch: Crouch::default(),
            vault: None,
            use_pressed: false,
            presses: Default::default(),
            evidence: Evidence {
                static_maps: collision.maps.len(),
                vault_edges: collision.edges.len(),
                pending: UNBOUND.to_vec(),
                scope: SCOPE,
                ..Evidence::default()
            },
            pending: BTreeSet::new(),
            barriers: Vec::new(),
            neighbour: None,
            yields: false,
            collision,
        })
    }

    /// The placed objects the next steps cannot pass.
    /// The closed doors the next steps cannot pass.
    pub fn set_barriers(&mut self, barriers: Vec<Board>) {
        self.barriers = barriers;
    }

    pub fn evidence(&self) -> &Evidence {
        &self.evidence
    }

    /// The other player to keep apart from in the next steps.
    pub fn set_neighbour(&mut self, feet: Option<[f32; 3]>) {
        self.neighbour = feet;
    }

    /// Makes this the player who steps off a spot both stand on.
    pub fn yielding(mut self) -> Self {
        self.yields = true;
        self
    }

    /// Whether the latest step stood on a floor.
    pub fn grounded(&self) -> bool {
        self.body
            .as_ref()
            .is_some_and(|body| body.contact & CONTACT_GROUND != 0)
    }

    /// Where the player aims in the view this frame commits.
    pub fn aim_point(&self) -> Option<AimPoint> {
        self.aim_point
    }

    /// Ignores input until cleared; gravity and contacts still run.
    pub fn set_frozen(&mut self, frozen: bool) {
        self.frozen = frozen;
    }

    /// Host placement for spawns: stands the player still at `pose`, looking
    /// level.
    pub fn place(
        &mut self,
        context: &crate::mission::MissionContext,
        owners: MovementOwners<'_>,
        pose: PlayerPose,
    ) -> Result<()> {
        ensure!(
            pose.position
                .iter()
                .chain([&pose.yaw])
                .all(|n| n.is_finite()),
            "nonfinite player placement"
        );
        let [x, y, z] = pose.position;
        let position = [x, y, z, 0.].map(f32::to_bits);
        let zone = crate::game::world::zones::player_origin(context, position)?;
        let yaw = wrap_pitch(pose.yaw);
        owners
            .item
            .set_pose(position, [0., yaw, 0., 0.].map(f32::to_bits));
        owners.item.set_zone(zone.callback_zone);
        for offset in [0xc5c, 0xc60, 0xc64, 0x99c, 0x9a0, 0x9a4] {
            owners.reset.store_live_word(offset, 0)?;
        }
        // The next step rebuilds the body from its constructor state.
        self.body = None;
        self.motion = standing_motion();
        self.fall = Default::default();
        self.crouch = Crouch::default();
        self.vault = None;
        self.locomotion = standing_locomotion();
        Ok(())
    }

    /// The device and buttons of the latest frame that read input.
    pub fn held(&self) -> Option<(ControlDevice, Buttons)> {
        self.held
    }

    /// Buttons down in the next frame count as already held.
    pub fn forget_presses(&mut self) {
        self.presses.end_frame(None);
    }

    /// How far the move stick was pushed in the last frame, from 0 to 1.
    pub fn push(&self) -> f32 {
        let [x, y] = self.evidence.last_move;
        x.hypot(y).min(1.)
    }

    pub fn lower(&mut self) {
        self.crouch.lower();
    }

    pub fn crouch(&self) -> Crouch {
        self.crouch
    }

    /// The player left the ground in a fall and cannot aim.
    pub fn falling(&self) -> bool {
        self.fall.falling()
    }

    /// Whether Use went down in the last frame. The first to ask answers the
    /// press, so what a press does is decided by the order of the callers.
    pub fn take_use(&mut self) -> bool {
        std::mem::take(&mut self.use_pressed)
    }

    /// Starts a vault or a climb if the player at `pose` can do one.
    pub fn start_vault(
        &mut self,
        context: &crate::mission::MissionContext,
        pose: PlayerPose,
    ) -> Result<()> {
        if self.vault.is_some() || self.fall.falling() {
            return Ok(());
        }
        let edges = &self.collision.edges;
        self.vault = Vault::start(edges, pose.position, pose.yaw, |origin, way, length| {
            // An edge beside something unreadable counts as blocked.
            super::level_line::trace(context, origin, way, length)
                .map_or(Some(0.), |contact| contact.map(|contact| contact.distance))
        });
        self.evidence.vaults += u64::from(self.vault.is_some());
        Ok(())
    }

    /// The player is on the way over or up and cannot use a gun.
    pub fn vaulting(&self) -> bool {
        self.vault.is_some()
    }

    /// Damage from falls since the last call, as a fraction of full health.
    pub fn take_fall_damage(&mut self) -> Option<f32> {
        self.fall.take_damage()
    }

    /// What this frame's movement sounded like. Takes the landing.
    pub fn feet(&mut self) -> super::sounds::Feet {
        super::sounds::Feet {
            at: self.evidence.after,
            // A slope can lose the ground contact of a walking player.
            grounded: !self.fall.falling(),
            crouched: self.crouch.crouched(),
            landing: self.fall.take_landing(),
        }
    }

    pub fn step(
        &mut self,
        context: &crate::mission::MissionContext,
        owners: MovementOwners<'_>,
        local: Option<LocalInput>,
        authored_probe: Option<[f32; 2]>,
        elapsed: Duration,
    ) -> Result<()> {
        self.held = None;
        self.use_pressed = false;
        self.collision.validate(context)?;
        // Motion totals run on, so a player who gets a device back or thaws
        // does not turn by what they missed.
        self.last_aim = local.map_or(self.last_aim, |local| local.aim);
        let aim = self.last_aim;
        let window_input = local
            .filter(|_| !self.frozen)
            .map_or_else(idle_input, |local| local.input);
        ensure!(
            aim.mode <= 1,
            "aim option {} is not reconstructed",
            aim.mode
        );
        let zoom = aim.sights.zoom;
        let mut motion = self
            .host_aim
            .take_motion(aim.motion)
            .map(|angle| angle * zoom);
        if self.frozen {
            motion = [0.; 2];
        }
        let mut input = authored_probe.map_or(window_input, |stick| {
            PlayerInput::keyboard_mouse(authored_sample(stick))
        });
        self.evidence.translated_frames += 1;
        self.evidence.aim_mode = aim.mode;
        self.evidence.aim_style = aim.style;
        let facts = owners.facts;
        // 80131750 dispatches +0x704 states 2 and 3 to the on-foot update.
        // Aiming needs the aimed turn set and zoom, which are not bound.
        if !matches!(facts.state_704, 2 | 3) || facts.stumbling || facts.aiming {
            self.pending
                .insert("off_foot_or_aimed_player_state_80131750");
            self.publish_pending();
            return Ok(());
        }
        let dt = elapsed.as_secs_f32().clamp(0., 0.1);
        let dual = dual_analog(input.device);
        // The pointer aim option has no meaning for a dual-analog player; the
        // readers gate it the same way.
        let centred = aim.style == AimStyle::Centred;
        let mouse_look = centred && (!dual || aim.drag);
        let aim_mode = if dual || centred { 0 } else { aim.mode };
        if centred && let ChannelInput::Remote(remote) = &mut input.sample {
            // Mouse motion replaces the pointer, which rests at the centre.
            remote.pointer = [0.; 2];
            remote.pointer_valid = 1;
        }
        let mut settings = player_turn_settings(&facts, aim_mode, dual)?;
        if dual {
            settings = stick_aim::with_speeds(settings, &aim);
        }
        let reset_word = |offset: u16| -> Result<f32> {
            Ok(f32::from_bits(owners.reset.word(offset).with_context(
                || format!("player word {offset:#x} is unknown"),
            )?))
        };
        let look_state = match &mut self.look {
            Some(look) => look,
            none => none.insert(Look {
                level_delay: reset_word(0xdc8)?,
                bob_standing: [reset_word(0xeb0)?, reset_word(0xeb4)?, reset_word(0xeb8)?],
            }),
        };
        let frame = self.input.frame(
            &input,
            Actor {
                aiming: facts.aiming,
                look_lock: facts.look_lock,
                invert_y: aim.stick.invert,
                turn_ramp: facts.turn_ramp,
            },
            settings,
            aim_mode,
            dt,
        )?;
        self.held = Some((input.device, frame.held));
        let toggles = self.presses.pressed(self.held, crouch_button(input.device));
        let room = !toggles
            || !self.crouch.crouched()
            || self
                .collision
                .room_to_stand(context, item_pose(owners.item).position)?;
        self.crouch.step(toggles, !self.fall.falling(), || room, dt);
        // The GameCube's A does something else while Z is held.
        let shifted = input.device == ControlDevice::GameCube && frame.held.contains(Buttons::ZR);
        self.use_pressed = !shifted && self.presses.pressed(self.held, use_button(input.device));
        self.presses.end_frame(self.held);
        if frame.pointer_valid {
            self.evidence.pointer_frames += 1;
        }
        let command = frame.command;
        let turn = frame.look;
        self.evidence.device = Some(input.device);
        self.evidence.command_frames += 1;
        self.evidence.last_move = command.movement;
        self.evidence.last_cursor = frame.cursor;
        self.evidence.last_look = turn;
        self.evidence.last_missing_command_fields = command
            .missing()
            .into_iter()
            .map(|field| format!("{field:?}"))
            .collect();

        // This is the exact known pair-B slice. Unknown command fields remain
        // recorded above and are not filled with invented values.
        let intake = movement_intake(command.raw_move, command.movement)?;

        // 8010c880: velocity, then the turn and pitch rates.
        // A stick has its own aimed speeds instead of the zoom.
        let rates = turn_rate(settings, facts.look_lock, aim_mode)
            .map(|rate| if dual { rate } else { rate * zoom });
        let mut ctx = locomotion::Context {
            dt,
            speed_factor: facts.speed_factor(self.crouch.crouched(), aim.sights.aiming)
                * aim.sights.pace,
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
        if mouse_look {
            if !facts.turn_blocked
                && !facts.look_lock
                && let Some((yaw_velocity, next)) = host_aim::turn(motion, pitch, dt)
            {
                ctx.yaw_velocity = yaw_velocity;
                pitch = next;
            }
        } else if !facts.turn_blocked {
            let mut pitch_rate = rates[1];
            if dual {
                let item = &owners.item;
                let [x, y, z, _] = item.position_bits().map(f32::from_bits);
                let [move_x, move_y] = command.movement;
                let stick = Stick {
                    look: turn,
                    rates,
                    push: move_x.hypot(move_y).min(1.),
                    position: [x, y, z],
                    yaw: f32::from_bits(item.rotation_bits()[1]),
                };
                let turned = self.stick_aim.turn(&stick, &aim, dt);
                ctx.yaw_velocity = turned.yaw_velocity;
                pitch_rate = turned.pitch_rate;
                self.evidence.assist_slow_frames += u64::from(turned.slowed);
                self.evidence.assist_pull_frames += u64::from(turned.pulled);
            } else {
                ctx.yaw_velocity = yaw_input(turn[0], 0., LOOK_GAIN, false) * rates[0];
            }
            if !frame.auto_centred {
                pitch = step_pitch(PitchStep {
                    pitch,
                    look_y: turn[1],
                    rate_y: pitch_rate,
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
            } else if frame.auto_centred {
                // A lost pointer levels mode 0 (0x80104b80 toward zero).
                pitch *= 0.75f64.powf(f64::from(dt) * 10.) as f32;
            }
        }
        self.aim_point = frame.aim_point(centred || dual);
        if ctx.yaw_velocity != 0. {
            self.evidence.turn_frames += 1;
        }

        // A mouse can turn faster than any original input. The gait and view
        // bob see at most the original top rate.
        let yaw_velocity = ctx.yaw_velocity;
        let gait_yaw = |velocity: f32| {
            let top = LOOK_GAIN * rates[0];
            if mouse_look {
                velocity.clamp(-top, top)
            } else {
                velocity
            }
        };
        ctx.yaw_velocity = gait_yaw(yaw_velocity);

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

        if let Some(vault) = &mut self.vault {
            let (position, yaw) = vault.step(dt);
            if vault.finished() {
                // The next step rebuilds the body from its constructor state,
                // and a landing without a floor falls.
                self.vault = None;
                self.body = None;
                self.motion = standing_motion();
                self.fall = Default::default();
            }
            self.locomotion = standing_locomotion();
            for offset in [0x99c, 0x9a0, 0x9a4] {
                owners.reset.store_live_word(offset, 0)?;
            }
            let bits = [position[0], position[1], position[2], 0.].map(f32::to_bits);
            let zone = crate::game::world::zones::player_origin(context, bits)?;
            let yaw = wrap_pitch(yaw);
            owners
                .item
                .set_pose(bits, [0., yaw, 0., 0.].map(f32::to_bits));
            owners.item.set_zone(zone.callback_zone);
            self.evidence.after = Some(position);
            self.evidence.yaw = yaw;
            self.evidence.pitch = pitch;
            self.evidence.speed_coordinate = 0.;
            self.publish_pending();
            return Ok(());
        }

        // 8012a1d0 with +0x57c clear.
        self.motion.dt = dt;
        self.motion.local_velocity = velocity.local_velocity;
        if let Some(displacement) = self.fall.displacement(dt) {
            // 80121500 replaces the steered velocity while airborne.
            self.motion.local_velocity = ZERO;
            self.motion.world_displacement = displacement;
        }
        self.motion.angular_velocity = [0., yaw_velocity, 0., 0.];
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
        let (shape, height) = if self.crouch.crouched() {
            let [height, width] = CROUCHED_BODY;
            (PhysicsShape::upright(height, width), height)
        } else {
            let shape = PhysicsShape::from_physics_owner(owners.physics, BODY_SHAPE_OFFSET)?;
            (shape, BODY_HEIGHT)
        };
        let outcome = body.step(
            &mut pose,
            FrameTiming {
                frame_seconds: dt,
                scale: 1.,
            },
            || Ok(shape.extent()),
        )?;
        if let Some(other) = self.neighbour {
            let feet = |at: Vec4| [at[0], at[1], at[2]];
            let [x, _, z] = super::bodies::keep_apart(
                feet(before4),
                feet(pose.position),
                other,
                &shape,
                dt,
                self.yields,
            );
            (pose.position[0], pose.position[2]) = (x, z);
        }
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
        for barrier in &self.barriers {
            let [from, to] = [before4, pose.position].map(|[x, y, z, _]| [x, y, z]);
            let held = barrier::hold(barrier, shape.extent(), height, from, to);
            if held != to {
                self.evidence.door_stopped_frames += 1;
                pose.position[..3].copy_from_slice(&held);
            }
        }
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
        if dt > 0. {
            let velocity = std::array::from_fn(|i| (pose.position[i] - before4[i]) / dt);
            self.fall.observe(body, velocity, dt);
        }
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
        ctx.yaw_velocity = gait_yaw(self.motion.angular_velocity[1]);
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
    dual_analog: bool,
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
            unaimed: floats.unaimed(dual_analog, PROFILE_DEFAULT_SETTINGS_BYTE),
            aimed: floats.aimed(dual_analog, PROFILE_DEFAULT_SETTINGS_BYTE),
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

/// The reset zeroes +0xc74/+0xc78/+0x9a4 and stores 1 at +0xc7c.
fn standing_locomotion() -> locomotion::State {
    locomotion::State {
        approached_magnitude: 0.,
        low_speed_turn: 0.,
        direction_coordinate: 0.,
        direction_latch: 1,
    }
}

/// Crouch in the fresh profile's preset for each device.
const fn crouch_button(device: ControlDevice) -> Buttons {
    match device {
        ControlDevice::Remote => Buttons::C,
        ControlDevice::Classic => Buttons::A,
        ControlDevice::GameCube => Buttons::ONE_X,
    }
}

/// Use in the fresh profile's preset for each device.
const fn use_button(device: ControlDevice) -> Buttons {
    match device {
        ControlDevice::Remote | ControlDevice::GameCube => Buttons::A,
        ControlDevice::Classic => Buttons::B,
    }
}

fn standing_motion() -> PlayerMotion {
    PlayerMotion {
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
    }
}

pub(super) fn item_pose(item: &ge_core::mission::player::item::Item) -> PlayerPose {
    let [x, y, z, _] = item.position_bits().map(f32::from_bits);
    PlayerPose {
        position: [x, y, z],
        yaw: f32::from_bits(item.rotation_bits()[1]),
    }
}

/// No device: a centred stick and a pointer resting at the screen centre.
fn idle_input() -> PlayerInput {
    let mut sample = authored_sample([0.; 2]);
    sample.pointer = [0.; 2];
    sample.pointer_valid = 1;
    PlayerInput::keyboard_mouse(sample)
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

#[cfg(test)]
#[path = "tests/live_movement.rs"]
mod tests;
