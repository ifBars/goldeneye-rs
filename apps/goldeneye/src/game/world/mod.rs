//! Partial live trigger ownership. Unsupported rows retain their original slots
//! and block catalog completion; source metadata is never a ready game world.
mod animators;
mod evidence;
pub(super) mod factory;
mod late;
mod navigation;
pub(crate) mod post_trigger_resources;
pub(super) mod zones;

use anyhow::{Context, Result, ensure};
use ge_assets::{
    mission::common_triggers::{Admission, Common},
    supplied_data::SuppliedData,
};
use ge_core::frame::step::StepGlobals;
use ge_core::mission::session::CampaignLevel;
use ge_core::mission::triggers::{
    self, CommonInput, Descriptor, MapContext, RowInput, Unsupported,
};

use crate::mission::MissionContext;
pub use evidence::Evidence;
pub use navigation::Evidence as NavigationEvidence;
pub use post_trigger_resources::Evidence as PostTriggerResourceEvidence;

pub(super) struct OwnedWorld {
    _data: SuppliedData,
    registry: triggers::Registry,
    animators: animators::Owned,
    evidence: Evidence,
    shapes: Vec<factory::ShapeSource>,
    definitions: super::actors::Definitions,
    _resource_states: super::resource_states::Attempt,
    navigation: Option<navigation::Owned>,
    post_trigger_resources: Option<post_trigger_resources::Owned>,
    _world_hooks: super::world_hooks::Attempt,
    loader: Option<super::world_hooks::loader::Run>,
    player: Option<ge_core::mission::player::identity::PlayerId>,
    /// The view the latest reconstructed camera update committed.
    camera: Option<super::presentation::CameraSnapshot>,
    triggers: Result<super::live_triggers::LiveTriggers, &'static str>,
    objects: super::objects::Objects,
}

/// Trigger access to the attempt's retained resource values.
struct TriggerResources<'a> {
    states: &'a mut super::resource_states::Attempt,
    hooks: &'a super::world_hooks::Attempt,
}

impl super::live_triggers::Resources for TriggerResources<'_> {
    fn read(&mut self, token: u32) -> Option<u32> {
        self.states.read(token).ok()
    }
    fn write(&mut self, token: u32, value: u32) -> bool {
        self.states
            .set(token, value, || self.hooks.ensure_current())
            .is_ok()
    }
}

impl OwnedWorld {
    /// Builds the live triggers once the player has its camera, then starts the
    /// scripts of the triggers registered active. A level whose triggers cannot
    /// be built still runs without them; the evidence says why.
    fn start_triggers(
        &mut self,
        session: &ge_core::mission::session::Session,
        context: &MissionContext,
        assets: &mut ge_assets::resource::GameAssets,
    ) -> Result<()> {
        let request = session.request();
        let Some((player, start_point)) =
            self.trigger_player(|player| player.start_point_script())?
        else {
            return Ok(());
        };
        let built = super::live_triggers::build::build(
            context,
            assets,
            &self.registry,
            super::live_triggers::build::Request {
                level: request.level_hash(),
                difficulty: request.difficulty().value(),
                start_point: request.start_point_id(),
            },
        );
        match built {
            Ok(mut triggers) => {
                triggers.serve_characters();
                let step = StepGlobals::initial();
                triggers.start(
                    &trigger_frame(player, &step),
                    &mut TriggerResources {
                        states: &mut self._resource_states,
                        hooks: &self._world_hooks,
                    },
                    start_point,
                );
                self.triggers = Ok(triggers);
            }
            Err(error) => {
                eprintln!("live triggers are unavailable: {error:#}");
                self.triggers = Err("the trigger graph could not be built");
            }
        }
        Ok(())
    }

    fn trigger_player<T>(
        &self,
        extra: impl FnOnce(&super::player::Owned) -> T,
    ) -> Result<Option<(super::live_triggers::Player, T)>> {
        let Some(id) = self.player else {
            return Ok(None);
        };
        self._world_hooks.with_player_actors(|actors| {
            let player = actors
                .players
                .get(&id)
                .context("trigger player owner is absent")?;
            Ok(player
                .trigger_player(&actors.world)?
                .map(|facts| (facts, extra(player))))
        })
    }

    /// The trigger part of the world tree pass.
    /// Returns what the HUD should show, in order.
    pub fn trigger_pass(
        &mut self,
        step: &StepGlobals,
        stance: super::live_triggers::Stance,
        hands: &mut super::live_triggers::Hands<'_>,
    ) -> Result<Vec<super::live_triggers::HudRequest>> {
        let Some((mut player, ())) = self.trigger_player(|_| ())? else {
            return Ok(Vec::new());
        };
        let Ok(triggers) = &mut self.triggers else {
            return Ok(Vec::new());
        };
        player.byte_c54 = stance.crouched;
        player.byte_d00 = stance.aiming;
        Ok(triggers.pass(
            &trigger_frame(player, step),
            &mut TriggerResources {
                states: &mut self._resource_states,
                hooks: &self._world_hooks,
            },
            Some(hands),
        ))
    }

    pub fn take_trigger_sounds(&mut self) -> Vec<super::live_triggers::TriggerSound> {
        self.triggers
            .as_mut()
            .map_or_else(|_| Vec::new(), |triggers| triggers.take_sounds())
    }

    /// The guns the level's triggers can give.
    pub fn gun_ids(&self) -> Vec<ge_core::combat::GunId> {
        self.triggers
            .as_ref()
            .map_or_else(|_| Vec::new(), |triggers| triggers.gun_ids())
    }

    /// The level's boards that wait for a shot.
    pub fn boards(
        &self,
    ) -> Vec<(
        ge_core::mission::triggers::TriggerId,
        ge_core::combat::Board,
    )> {
        let triggers = self.triggers.as_ref().ok();
        triggers.map_or_else(Vec::new, |triggers| triggers.boards())
    }

    /// The character definition key and the gun row key of every spawner.
    pub fn cast(&self) -> Vec<(ge_core::mission::triggers::TriggerId, u32, u32)> {
        self.registry
            .objects()
            .iter()
            .filter_map(|trigger| {
                let record = trigger.actor12()?.definition()?;
                let definition = self.definitions.key(record)?;
                Some((trigger.id(), definition, trigger.runtime_numeric()[6]))
            })
            .collect()
    }

    pub fn character_orders(&mut self) -> Vec<super::live_triggers::CharacterOrder> {
        let triggers = self.triggers.as_mut().ok();
        triggers.map_or_else(Vec::new, |triggers| triggers.take_character_orders())
    }

    pub fn report_character(
        &mut self,
        trigger: ge_core::mission::triggers::TriggerId,
        report: super::live_triggers::CharacterReport,
    ) {
        if let Ok(triggers) = &mut self.triggers {
            triggers.report_character(trigger, report);
        }
    }

    pub fn trigger_stand(&self, row: u16) -> Option<super::split::PlayerPose> {
        self.triggers.as_ref().ok()?.stand(row)
    }

    pub fn take_crouch(&mut self) -> bool {
        let triggers = self.triggers.as_mut().ok();
        triggers.is_some_and(|triggers| triggers.take_crouch())
    }

    /// Reads the objects the level's triggers place and returns what draws them.
    pub fn place_objects(
        &mut self,
        context: &crate::mission::MissionContext,
        assets: &mut ge_assets::resource::GameAssets,
    ) -> Vec<super::presentation::ScenePayload> {
        let loader = self.loader.as_mut();
        let files = loader.map_or_else(Vec::new, |loader| loader.take_object_files());
        match super::objects::Objects::read(context, assets, files, &self.registry) {
            Ok((objects, scenes)) => {
                self.objects = objects;
                scenes
            }
            Err(error) => {
                eprintln!("the objects of the level's triggers are unavailable: {error:#}");
                Vec::new()
            }
        }
    }

    /// Shows the objects that are there after the last trigger pass. Returns
    /// the solid ones.
    pub fn refresh_objects(&mut self) -> crate::mission::solids::Solids {
        let Ok(triggers) = &self.triggers else {
            return Default::default();
        };
        self.objects
            .refresh(|trigger| triggers.object_frame(trigger))
    }

    /// The level's closed doors.
    pub fn barriers(&self) -> Vec<ge_core::combat::Board> {
        let triggers = self.triggers.as_ref().ok();
        triggers.map_or_else(Vec::new, |triggers| triggers.barriers())
    }

    pub fn board_shot(&mut self, trigger: ge_core::mission::triggers::TriggerId) {
        if let Ok(triggers) = &mut self.triggers {
            triggers.shot(trigger);
        }
    }

    /// Where the level's guns lie now.
    pub fn placed_guns(&self) -> Vec<[f32; 3]> {
        let triggers = self.triggers.as_ref().ok();
        triggers.map_or_else(Vec::new, |triggers| triggers.lying().collect())
    }

    pub fn trigger_evidence(&self) -> Option<super::live_triggers::Evidence> {
        Some(match &self.triggers {
            Ok(triggers) => triggers.evidence(),
            Err(reason) => super::live_triggers::Evidence::unavailable(reason),
        })
    }

    pub fn movement_pass(
        &mut self,
        context: &crate::mission::MissionContext,
        movement: &mut super::live_movement::LiveMovement,
        input: Option<crate::gameplay_input::local_players::LocalInput>,
        probe: Option<[f32; 2]>,
        elapsed: std::time::Duration,
    ) -> Result<()> {
        let Some(id) = self.player else {
            return Ok(());
        };
        self._world_hooks.with_player_actors(|actors| {
            let player = actors
                .players
                .get_mut(&id)
                .context("movement player owner is absent")?;
            let Some(owners) = player.movement_owners(&mut actors.world)? else {
                return Ok(());
            };
            movement.step(context, owners, input, probe, elapsed)
        })?;
        Ok(())
    }

    /// The first player's item position and yaw, once its movement runs.
    pub fn player_pose(&self) -> Option<super::split::PlayerPose> {
        let id = self.player?;
        self._world_hooks
            .with_player_actors(|actors| {
                let Some(player) = actors.players.get_mut(&id) else {
                    return Ok(None);
                };
                Ok(player
                    .movement_owners(&mut actors.world)?
                    .map(|owners| super::live_movement::item_pose(owners.item)))
            })
            .ok()
            .flatten()
    }

    pub fn place_player(
        &mut self,
        context: &MissionContext,
        movement: &mut super::live_movement::LiveMovement,
        pose: super::split::PlayerPose,
    ) -> Result<()> {
        let id = self.player.context("no player to place")?;
        self._world_hooks.with_player_actors(|actors| {
            let owners = actors
                .players
                .get_mut(&id)
                .context("placed player owner is absent")?
                .movement_owners(&mut actors.world)?
                .context("placed player cannot move yet")?;
            movement.place(context, owners, pose)
        })
    }

    /// A second local player copied from the first, once the first can move.
    pub fn guest(&mut self) -> Result<Option<super::player::guest::Guest>> {
        let Some(id) = self.player else {
            return Ok(None);
        };
        self._world_hooks.with_player_actors(|actors| {
            actors
                .players
                .get_mut(&id)
                .context("guest source player is absent")?
                .guest(&mut actors.world)
        })
    }

    pub fn build(
        context: &MissionContext,
        data: SuppliedData,
        shared_resource_states: super::resource_states::Shared,
        assets: &mut ge_assets::resource::GameAssets,
        world_hooks: super::world_hooks::Attempt,
        work: ge_core::mission::loader::work::WorkOwner,
    ) -> Result<Self> {
        let mut loader = world_hooks.start_loader(work)?;
        let mut resource_states = super::resource_states::Attempt::new(shared_resource_states);
        let mut definitions = super::actors::Definitions::bind(context)?;
        let maps = context.trigger_maps()?;
        loader.construct_maps(&world_hooks, &maps)?;
        let mut registry = triggers::Registry::new(triggers::Budget {
            maps: 128,
            rows: 65_536,
            objects: 65_536,
            filter_words: 65_536,
            fixups: 65_536 * 8,
            catalog_entries: 65_536,
        });
        // The Tutorial's rows are all reconstructed, so there a gap is a defect.
        if context.registry().current_hash() != CampaignLevel::Tutorial.hash() {
            registry.accept_gaps();
        }
        let mut animators = animators::Owned::default();
        let mut zones = zones::Worlds(&maps);
        let mut shapes = Vec::new();
        let mut audit = evidence::Audit::new(data.identity());
        let mut activated = 0;
        let mut bsp_work_remaining = 1_000_000;
        for map in &maps {
            if map.flags[2] == 0 {
                continue;
            }
            let reference = map.data.descriptor.canonical_reference;
            let rows = map
                .source
                .mission_common_triggers(
                    reference,
                    ge_assets::mission::common_triggers::Budget {
                        maps: 128,
                        rows: 65_536,
                        types: 65_536,
                    },
                )?
                .context("registered trigger map is absent")?;
            let map_context = MapContext {
                instance: map.loaded.instance,
                map_selector: i8::try_from(map.loaded.slot)?,
            };
            registry.begin_map(map_context, rows.row_count(), map.filter)?;
            audit.map(map_context, map.filter, rows.row_count());
            let mut factory = factory::Factory {
                source: map.source,
                reference,
                owned: &mut animators,
                map: map_context,
                map_index: activated,
                shapes: &mut shapes,
                definitions: &mut definitions,
                resource_states: &mut resource_states,
            };
            for ordinal in 0..rows.row_count() {
                let row = rows.row(ordinal)?;
                // The source world query precedes callback classification/filter.
                let position = row.query_position_bits()?;
                let zone = triggers::zone::select(
                    &mut zones,
                    [position[0], position[1], position[2]],
                    triggers::zone::Budget {
                        maps: 128,
                        nodes: bsp_work_remaining.min(65_536),
                    },
                )?;
                bsp_work_remaining -= zone.nodes_visited;
                let index = row.locator().native_type_index;
                audit.query(ordinal, index, zone);
                if !ge_assets::trigger_classes::supports(index) {
                    registry.mark_unsupported(
                        ordinal,
                        Unsupported::Unclassified {
                            native_type_index: index,
                        },
                    )?;
                    continue;
                }
                let descriptor = data.trigger_classes().descriptor(index)?;
                registry.visit(
                    RowInput {
                        ordinal,
                        zone: zone.callback_zone,
                        descriptor: Descriptor {
                            native_type_index: index,
                            class: descriptor.class,
                            subtype: descriptor.subtype,
                            enable_byte_raw: descriptor.enable_byte_raw as u8,
                        },
                    },
                    || {
                        let Admission::Admitted(common) =
                            row.read_common(&descriptor, map.filter, 28)?
                        else {
                            anyhow::bail!(
                                "common reader admission differs from runtime classification"
                            )
                        };
                        Ok(common_input(common))
                    },
                    &mut factory,
                )?;
            }
            registry.fix_references()?;
            registry.link_parents()?;
            registry.initialize_map()?;
            audit.slots(registry.slots(activated)?);
            activated += 1;
        }
        if registry.is_usable() {
            registry.rebuild_catalog()?;
        }
        world_hooks.bind_world_scratch(registry.scratch())?;
        let navigation = if registry.is_usable() {
            Some(navigation::Owned::build(context, &maps)?)
        } else {
            None
        };
        let post_trigger_resources = if navigation.is_some() {
            let operation = definitions.prepare_post_trigger(context)?;
            Some(post_trigger_resources::Owned::build(
                operation,
                assets,
                world_hooks.resource_registry()?,
            )?)
        } else {
            None
        };
        let mut evidence = audit.finish(&registry, &animators, activated)?;
        evidence.navigation = navigation.as_ref().map(|owned| owned.evidence().clone());
        evidence.post_trigger_resources = post_trigger_resources
            .as_ref()
            .map(|owned| owned.evidence().clone());
        evidence.world_hooks = if post_trigger_resources
            .as_ref()
            .is_some_and(|owned| owned.is_complete())
        {
            Some(world_hooks.run()?)
        } else {
            None
        };
        let loader = if let Some(resources) = post_trigger_resources
            .as_ref()
            .filter(|owned| owned.is_complete())
        {
            loader.execute_to_phase19(&world_hooks, context, &mut registry, resources, assets)?;
            evidence.loader = Some(loader.evidence(&world_hooks)?);
            Some(loader)
        } else {
            None
        };
        let actors = registry
            .objects()
            .iter()
            .filter_map(|trigger| trigger.actor12())
            .collect::<Vec<_>>();
        for actor in &actors {
            if let Some(record) = actor.definition() {
                ensure!(
                    definitions.owns_definition(record),
                    "actor definition ownership differs"
                );
            }
        }
        let actors_ready = !actors.is_empty()
            && actors.iter().all(|actor| {
                actor.stage() == triggers::actor12::ConstructorStage::Complete
                    && actor.map_initialization() == triggers::actor12::MapInitialization::Complete
            });
        definitions.refresh(context, actors_ready)?;
        evidence.actor_definitions = Some(definitions.evidence().clone());
        evidence.resource_states = Some(resource_states.evidence()?);
        ensure!(
            evidence.shape_selectors_initialized == shapes.len(),
            "shape source ownership count differs"
        );
        for source in &shapes {
            let id = registry.slots(source.map_index)?[usize::from(source.ordinal)]
                .retained_trigger()
                .context("checked shape source has no retained trigger")?;
            let trigger = registry.trigger(id)?;
            ensure!(
                trigger.map() == source.map
                    && trigger
                        .common_shape()
                        .is_some_and(|binding| binding.selector() == source.binding.raw_selector
                            && binding.type_raw() == source.binding.type_raw),
                "checked shape source differs from owned common binding"
            );
        }
        ensure!(
            evidence.animators_initialized == animators.values.len(),
            "animator ownership differs"
        );
        Ok(Self {
            _data: data,
            registry,
            animators,
            evidence,
            shapes,
            definitions,
            objects: Default::default(),
            _resource_states: resource_states,
            navigation,
            post_trigger_resources,
            _world_hooks: world_hooks,
            loader,
            player: None,
            camera: None,
            triggers: Err("the player has no camera yet"),
        })
    }

    pub fn camera_snapshot(&self) -> Option<super::presentation::CameraSnapshot> {
        self.camera
    }

    /// The player's seconds-stage component tick (`80129ed0`), which the
    /// source runs before the locomotion commit.
    pub fn player_animation_stage(&mut self, step: &StepGlobals) -> Result<()> {
        let Some(id) = self.player else {
            return Ok(());
        };
        self._world_hooks.with_player_actors(|actors| {
            actors
                .players
                .get_mut(&id)
                .context("animation player owner is absent")?
                .animation_stage(step)
        })
    }

    /// The reconstructed part of the world's item handler passes: the player
    /// item's update, then each user's camera update, which the source runs
    /// after every other handler.
    pub fn item_handler_passes(&mut self) -> Result<()> {
        let Some(id) = self.player else {
            return Ok(());
        };
        let rng = self.definitions.rng_mut();
        let view = self._world_hooks.with_player_actors(|actors| {
            let player = actors
                .players
                .get_mut(&id)
                .context("frame player owner is absent")?;
            player.item_update(&mut actors.world)?;
            player.camera_pass(&mut actors.world, rng)?;
            Ok(player.committed_view())
        })?;
        if let Some(view) = view {
            self.camera = Some(super::presentation::CameraSnapshot::live(view)?);
        }
        Ok(())
    }

    /// What the HUD reads from the player and its user.
    pub fn hud_player(&self) -> super::live_hud::Player {
        let absent = super::live_hud::Player::ABSENT;
        let Some(id) = self.player else {
            return absent;
        };
        self._world_hooks
            .with_player_actors(|actors| {
                Ok(actors
                    .players
                    .get(&id)
                    .and_then(|player| player.hud_player()))
            })
            .ok()
            .flatten()
            .unwrap_or(absent)
    }

    pub fn player_progress(&self) -> Option<super::player::update::Progress> {
        let id = self.player?;
        self._world_hooks
            .with_player_actors(|actors| {
                Ok(actors
                    .players
                    .get(&id)
                    .map(|player| player.update_progress()))
            })
            .ok()
            .flatten()
    }

    /// Hands a completed in-mission update to the late loader phases.
    pub fn in_mission_update_completed(
        &mut self,
    ) -> Result<Option<super::world_hooks::loader::LateStatus>> {
        let Some(loader) = self.loader.as_mut() else {
            return Ok(None);
        };
        loader.late_update_completed(
            &self._world_hooks,
            &self.registry,
            self.post_trigger_resources
                .as_ref()
                .context("loader mission resource owner is absent")?,
        )
    }

    pub fn evidence(&self) -> &Evidence {
        debug_assert_eq!(self.registry.objects().len(), self.evidence.owned_triggers);
        debug_assert_eq!(
            self.animators.values.len(),
            self.evidence.animators_initialized
        );
        debug_assert_eq!(self.shapes.len(), self.evidence.shape_selectors_initialized);
        debug_assert_eq!(
            self.navigation.as_ref().map(|owned| owned.evidence()),
            self.evidence.navigation.as_ref()
        );
        debug_assert_eq!(
            self.post_trigger_resources
                .as_ref()
                .map(|owned| owned.evidence()),
            self.evidence.post_trigger_resources.as_ref()
        );
        debug_assert_eq!(
            self.evidence.actor_definitions.as_ref(),
            Some(self.definitions.evidence())
        );
        &self.evidence
    }

    pub fn finish_session_load(
        &mut self,
        session: &mut ge_core::mission::session::Session,
        binding: &ge_core::mission::session::LoadBinding,
        context: &MissionContext,
        assets: &mut ge_assets::resource::GameAssets,
    ) -> Result<bool> {
        ensure!(
            context.registry().current_hash() == session.request().level_hash(),
            "loader/session level identity differs"
        );
        let Some(loader) = self.loader.as_mut() else {
            return Ok(false);
        };
        let resources = self
            .post_trigger_resources
            .as_ref()
            .context("loader mission resource owner is absent")?;
        loader.finish_session(
            &self._world_hooks,
            session,
            binding,
            &self.registry,
            resources,
            assets,
        )?;
        self.evidence.loader = Some(loader.evidence(&self._world_hooks)?);
        let (attempt, operations) =
            self._world_hooks
                .begin_player_attempt(session, binding, &self.registry)?;
        match attempt {
            ge_core::mission::session::player_load::PlayerAttemptOutcome::Started(request) => {
                ensure!(
                    self.player.is_none(),
                    "player constructor has already been dispatched"
                );
                let hook = &self._world_hooks;
                let (player, evidence, dependency) = hook.with_player_actors(|actors| {
                    let player = super::player::Owned::build(
                        request,
                        operations,
                        self.registry.catalog().len(),
                        super::player::Bindings {
                            session,
                            mission: context,
                            assets,
                        },
                        &mut self.definitions,
                        &mut self._resource_states,
                        hook,
                    )?;
                    let id = player.identity();
                    ensure!(
                        !actors.players.contains_key(&id),
                        "player identity is already retained"
                    );
                    // Install the real owner before any EXItem can reference it.
                    // A later failure/cancellation preserves that owner and links.
                    actors.players.insert(id, player);
                    let player = actors.players.get_mut(&id).expect("just inserted player");
                    player.initialize_virtual(
                        context,
                        session,
                        &mut actors.world,
                        &mut actors.registry,
                        hook,
                    )?;
                    player.initialize_components(
                        context,
                        super::player::components::Sources {
                            session,
                            definitions: &mut self.definitions,
                            resources: self
                                .post_trigger_resources
                                .as_mut()
                                .context("player resource owner is absent")?,
                            assets,
                            identities: &mut actors.components,
                        },
                        &mut actors.world,
                        hook,
                    )?;
                    player.advance_creation_publication(
                        session,
                        binding,
                        context,
                        &actors.world,
                        hook,
                    )?;
                    player.advance_phase21(super::player::Phase21World {
                        session,
                        rng: self.definitions.rng_mut(),
                        world: &mut actors.world,
                        items: &mut actors.registry,
                        triggers: &mut self.registry,
                        scripts: &self.animators.programs,
                    })?;
                    if player.phase22_queued() {
                        let pending = loader.enter_late_phases(
                            hook,
                            &self.registry,
                            self.post_trigger_resources
                                .as_ref()
                                .context("loader mission resource owner is absent")?,
                            super::world_hooks::loader::LateSources {
                                level: session.request().level_hash(),
                                last_map_portals: late::last_map_portals(context)?,
                                player_present: player.user_item_linked(),
                            },
                        )?;
                        player.record_late_loader(pending);
                        self.evidence.loader = Some(loader.evidence(hook)?);
                    }
                    if let Some(view) = player.committed_view() {
                        self.camera = Some(super::presentation::CameraSnapshot::live(view)?);
                    }
                    let evidence = player.evidence(
                        &actors.world,
                        &actors.registry,
                        &actors.components,
                        hook,
                    )?;
                    Ok((id, evidence, player.dependency()))
                })?;
                self.evidence.player_initialization = Some(evidence);
                self.player = Some(player);
                session.record_player_dependency(binding, dependency)?;
                self.start_triggers(session, context, assets)?;
            }
            ge_core::mission::session::player_load::PlayerAttemptOutcome::InProgress(attempt) => {
                let id = self
                    .player
                    .context("player attempt lost its arena binding")?;
                self._world_hooks.with_player_actors(|actors| {
                    ensure!(
                        actors
                            .players
                            .get(&id)
                            .is_some_and(|player| player.matches_attempt(attempt)),
                        "player attempt lost its actual matching retained owner"
                    );
                    Ok(())
                })?;
            }
            ge_core::mission::session::player_load::PlayerAttemptOutcome::Gated(_) => {}
        }
        let actor_ready = self.definitions.evidence().native9_constructor_ready;
        self.definitions.refresh(context, actor_ready)?;
        self.evidence.actor_definitions = Some(self.definitions.evidence().clone());
        self.evidence.resource_states = Some(self._resource_states.evidence()?);
        Ok(true)
    }
}

fn common_input(value: Common) -> CommonInput {
    CommonInput {
        header_flags_raw: value.header_flags_raw,
        property_mask_raw: value.property_mask_raw,
        position_bits: value.position_bits,
        rotation_bits: value.rotation_bits,
        numeric: value.numeric,
        reference_ordinals: value.reference_ordinals,
        word_74_raw: value.word_74_raw,
        word_78_raw: value.word_78_raw,
        animator_present: value.animator_present,
        animator_index_raw: value.animator_index_raw,
        shape_index_raw: value.shape_index_raw,
    }
}

fn trigger_frame(
    player: super::live_triggers::Player,
    step: &StepGlobals,
) -> super::live_triggers::Frame {
    super::live_triggers::Frame {
        player,
        seconds: step.seconds_step,
        time_scale: step.timescale,
    }
}
