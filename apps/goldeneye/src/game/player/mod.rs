//! The actual one-shot player constructor prefix on the retained CPU worker.
//! The reset precedes still-required constructor flags and virtual initialization.
mod actions;
mod component_tail;
pub(super) mod components;
mod constructor_tail;
mod evidence;
mod final_tail;
pub(super) mod guest;
mod initializer;
mod initializer_tail;
mod loadout;
pub(crate) mod phase21;
pub(super) use phase21::Phase21World;
mod pose;
mod preload;
mod providers;
mod publication_reset;
pub(super) use publication_reset::LEVEL_LOADOUT_WORD;
pub(super) mod update;
mod virtual_init;
use super::{actors::Definitions, resource_states, world_hooks};
use anyhow::{Context, Result, ensure};
pub use evidence::Evidence;
use ge_core::mission::{
    player::{
        base_handler,
        constructor::{Lease, PendingPrelude, PendingReset, continuation},
        identity::PlayerId,
        world::World,
    },
    session::{
        LoadBinding, Session,
        player_load::{PlayerRequest, publication},
    },
};
use providers::Provider;

#[derive(Clone, Copy)]
pub(in crate::game) struct MovementFacts {
    /// Player +0x704, the on-foot state machine.
    pub state_704: u32,
    /// Player +0x708; bit 7 keeps the pointer mode override off.
    pub word_708: u32,
    /// Player +0x70c, the standing or walking action.
    pub primary_mode: u32,
    /// Byte +0xe59: the stumble state that changes speed and posture.
    pub stumbling: bool,
    pub crouched: bool,
    pub aiming: bool,
    pub crouch_aim_variant: bool,
    pub first_person_lateral_scale: f32,
    pub secondary_mode: u32,
    /// Byte +0xd25 or +0xd53: the turn update skips both rates.
    pub turn_blocked: bool,
    /// Byte +0xf58.
    pub look_lock: bool,
    /// Byte +0x5e4, read by virtual +0x144 in pointer modes 1 and 2.
    pub attached_view: Option<bool>,
    /// `8010c290` multipliers from bytes +0x5ee and +0x5ed.
    pub speed_scale: f32,
    /// Player +0x748 and +0x74c as the reset stored them.
    pub turn_ramp: ge_core::input::TurnRamp,
    /// `800f12d0` scans the retained first user's +0x3c camera item.
    pub manager_item_listed: bool,
    /// Every actor in the retained world list, including the player itself.
    pub retained_actor_items: usize,
    /// Non-self actors with a retained physics identity before source filters.
    pub other_physics_actor_items: usize,
    /// Other physics actors left after `8027f410`'s self and flag filters.
    pub actor_contact_items: usize,
}

impl MovementFacts {
    /// Re-reads the fields a player's own reset owner stores.
    pub fn refresh(&mut self, reset: &PendingReset) -> Result<()> {
        let word = |offset: u16| {
            reset
                .word(offset)
                .with_context(|| format!("player word {offset:#x} is unknown"))
        };
        let flag = |offset: u16| -> Result<bool> {
            Ok(reset
                .byte(offset)
                .with_context(|| format!("player byte {offset:#x} is unknown"))?
                != 0)
        };
        self.primary_mode = word(0x70c)?;
        self.secondary_mode = word(0x710)?;
        self.stumbling = flag(0xe59)?;
        self.crouched = flag(0xc54)?;
        self.aiming = flag(0xd00)?;
        self.crouch_aim_variant = flag(0xd01)?;
        self.first_person_lateral_scale = f32::from_bits(word(0xec4)?);
        self.turn_blocked = flag(0xd25)? || flag(0xd53)?;
        self.look_lock = flag(0xf58)?;
        Ok(())
    }

    /// `8010c290(..., 1)` for the reached single-player branch.
    /// `down` and `raised`: the host crouches or aims, which `crouched` and
    /// `aiming` do not show.
    pub fn speed_factor(&self, down: bool, raised: bool) -> f32 {
        use super::live_movement::{AIM_SPEED, CROUCH_AIM_SPEED, CROUCH_SPEED, STAND_SPEED};
        let base = match (self.crouched || down, self.aiming || raised) {
            (false, false) => STAND_SPEED,
            (false, true) => AIM_SPEED,
            (true, false) => CROUCH_SPEED,
            (true, true) => CROUCH_AIM_SPEED,
        };
        base * self.speed_scale
    }
}

pub(in crate::game) struct MovementOwners<'a> {
    pub item: &'a mut ge_core::mission::player::item::Item,
    /// Only the per-frame words are written through this borrow.
    pub reset: &'a mut PendingReset,
    pub physics: &'a ge_core::mission::player::physics::Owner,
    pub facts: MovementFacts,
}

pub(super) struct Bindings<'a> {
    pub session: &'a Session,
    pub mission: &'a crate::mission::MissionContext,
    pub assets: &'a mut ge_assets::resource::GameAssets,
}

pub(super) struct Owned {
    request: PlayerRequest,
    base: base_handler::Owner,
    prelude: PendingPrelude,
    lease: Lease,
    reset: PendingReset,
    loadout: loadout::Sources,
    flag: Option<base_handler::ConstructorFlagReceipt>,
    virtual_init: virtual_init::Owned,
    components: components::Owned,
    action: Option<actions::Owned>,
    repeat_action: Option<actions::repeat::Owned>,
    callback_entry: Option<continuation::CallbackEntry>,
    completed_callback_evidence: Option<evidence::CallbackTail>,
    completed_repeat_evidence: Option<evidence::RepeatAction>,
    completed_constructor_evidence: Option<evidence::ConstructorTail>,
    completed_pose_evidence: Option<evidence::PoseSetup>,
    completed_component_evidence: Option<evidence::ComponentTail>,
    completed_initializer_evidence: Option<evidence::InitializerPrefix>,
    constructor_tail: Option<continuation::Pending>,
    pose_setup: Option<pose::Owned>,
    component_tail: Option<ge_core::mission::player::constructor::component_tail::Pending>,
    initializer_prefix: Option<ge_core::mission::player::constructor::initializer_prefix::Pending>,
    preload: Option<preload::Owned>,
    initializer_tail: Option<ge_core::mission::player::constructor::initializer_tail::Pending>,
    final_tail: Option<ge_core::mission::player::constructor::final_tail::Pending>,
    publication: Option<publication::FreshPrefix>,
    publication_reset: publication_reset::Retained,
    phase21: Option<phase21::Retained>,
    progress: update::Progress,
    final_name: Option<ge_core::mission::player::constructor::final_tail::name::Application>,
    operations: usize,
    catalog_entries: usize,
    rng_reads: usize,
    resource_resets: usize,
}
impl Owned {
    /// The player as triggers read it, once loader phase 21 bound its camera.
    pub(in crate::game) fn trigger_player(
        &self,
        world: &World,
    ) -> Result<Option<super::live_triggers::Player>> {
        let Some(phase21) = self.phase21.as_ref().filter(|phase| phase.scheduled()) else {
            return Ok(None);
        };
        let item = phase21
            .user_item
            .context("trigger player item is not linked")?;
        let position = world.item(item)?.position_bits();
        let reset = |offset: u16| {
            self.reset
                .byte(offset)
                .with_context(|| format!("player byte {offset:#x} is unknown"))
                .map(|byte| byte != 0)
        };
        Ok(Some(super::live_triggers::Player {
            position: std::array::from_fn(|i| f32::from_bits(position[i])),
            yaw: f32::from_bits(world.item(item)?.rotation_bits()[1]),
            state_704: self.base.word(0x704).context("player state is unknown")?,
            word_3a8: f32::from_bits(
                self.reset
                    .word(0x3a8)
                    .context("player word 0x3a8 is unknown")?,
            ),
            byte_5e4: self
                .base
                .byte(0x5e4)
                .context("player byte 0x5e4 is unknown")?
                != 0,
            byte_c54: reset(0xc54)?,
            byte_d00: reset(0xd00)?,
        }))
    }

    /// The first StartPoint's script, which phase 21 posted its creation event
    /// to.
    pub(in crate::game) fn start_point_script(
        &self,
    ) -> Option<(
        ge_core::mission::triggers::TriggerId,
        Box<ge_core::mission::trigger_scripts::Vm>,
    )> {
        let phase21 = self.phase21.as_ref()?;
        Some((phase21.startpoint?, phase21.script.clone()?))
    }

    pub(in crate::game) fn movement_owners<'a>(
        &'a mut self,
        world: &'a mut World,
    ) -> Result<Option<MovementOwners<'a>>> {
        let Some(item_id) = self.virtual_init.item() else {
            return Ok(None);
        };
        let Some(phase21) = self.phase21.as_ref() else {
            return Ok(None);
        };
        let Some(user_item) = phase21.user_item else {
            return Ok(None);
        };
        let Some(camera) = phase21.camera.as_ref().filter(|_| phase21.user_camera) else {
            return Ok(None);
        };
        ensure!(
            user_item == item_id,
            "movement item differs from the first local user's retained item"
        );
        let manager_item_listed = camera.item == item_id;
        let actors = world.actors()?;
        ensure!(
            actors.contains(&item_id),
            "movement item is absent from the retained actor list"
        );
        let retained_actor_items = actors.len();
        let mut other_physics_actor_items = 0usize;
        let mut actor_contact_items = 0usize;
        for actor in actors.into_iter().filter(|&actor| actor != item_id) {
            let item = world.item(actor)?;
            if item.physics().is_none() {
                continue;
            }
            other_physics_actor_items = other_physics_actor_items
                .checked_add(1)
                .context("retained physics actor count overflow")?;
            if actor == camera.item && camera.excluded_from_player_actor_contacts() {
                continue;
            }
            actor_contact_items = actor_contact_items
                .checked_add(1)
                .context("live actor contact item count overflow")?;
        }
        let reset_byte = |offset: u16| -> Result<bool> {
            Ok(self
                .reset
                .byte(offset)
                .with_context(|| format!("player byte {offset:#x} is unknown"))?
                != 0)
        };
        let reset_word = |offset: u16| {
            self.reset
                .word(offset)
                .with_context(|| format!("player word {offset:#x} is unknown"))
        };
        let base_word = |offset: u16| {
            self.base
                .word(offset)
                .with_context(|| format!("player word {offset:#x} is unknown"))
        };
        let base_flag = |offset: u16| -> Result<bool> {
            Ok(self
                .base
                .byte(offset)
                .with_context(|| format!("player byte {offset:#x} is unknown"))?
                != 0)
        };
        let mut speed_scale = 1.0f32;
        if base_flag(0x5ee)? {
            speed_scale *= 1.15;
        }
        if base_flag(0x5ed)? {
            speed_scale *= 0.8;
        }
        let facts = MovementFacts {
            state_704: base_word(0x704)?,
            word_708: base_word(0x708)?,
            primary_mode: reset_word(0x70c)?,
            stumbling: reset_byte(0xe59)?,
            crouched: reset_byte(0xc54)?,
            aiming: reset_byte(0xd00)?,
            crouch_aim_variant: reset_byte(0xd01)?,
            first_person_lateral_scale: f32::from_bits(reset_word(0xec4)?),
            secondary_mode: reset_word(0x710)?,
            turn_blocked: reset_byte(0xd25)? || reset_byte(0xd53)?,
            look_lock: reset_byte(0xf58)?,
            attached_view: self.base.byte(0x5e4).map(|byte| byte != 0),
            speed_scale,
            turn_ramp: ge_core::input::TurnRamp {
                remaining: f32::from_bits(base_word(0x748)?),
                duration: f32::from_bits(base_word(0x74c)?),
            },
            manager_item_listed,
            retained_actor_items,
            other_physics_actor_items,
            actor_contact_items,
        };
        let physics = self
            .virtual_init
            .physics()
            .context("player movement physics owner is absent")?;
        let item = world.item_mut(item_id)?;
        ensure!(
            item.handler() == Some(self.base.player()),
            "movement item does not retain its PlayerNew handler"
        );
        Ok(Some(MovementOwners {
            item,
            reset: &mut self.reset,
            physics,
            facts,
        }))
    }

    pub fn build(
        request: PlayerRequest,
        operations: usize,
        catalog_entries: usize,
        bindings: Bindings<'_>,
        definitions: &mut Definitions,
        resources: &mut resource_states::Attempt,
        hook: &world_hooks::Attempt,
    ) -> Result<Self> {
        hook.ensure_current()?;
        // Player identity is scoped to the actual creation generation, not the
        // user slot reused across cancelled attempts.
        let player = PlayerId::new(request.attempt().get())?;
        let mut base = base_handler::Owner::new(player);
        let mut provider = Provider {
            definitions,
            resources,
            hook,
            session: bindings.session,
            rng_reads: 0,
            resource_resets: 0,
        };
        base.initialize_generic(&mut provider)?;
        hook.ensure_current()?;
        base.initialize_basic()?;
        base.initialize_player_basic_prefix()?;
        base.apply_reset(hook.player_reset_input()?, &mut provider)?;
        hook.ensure_current()?;
        let basic = base.finish_basic()?;
        let mut prelude = PendingPrelude::after_basic(&basic);
        ensure!(
            prelude.player() == player,
            "player constructor receipt identity differs"
        );
        let lease = hook.begin_player_constructor(player)?;
        base.apply_reset(hook.player_reset_input()?, &mut provider)?;
        base.finish_reset_prefix()?;
        base.finish_runtime_reset(&mut provider)?;
        let mut reset = PendingReset::after_base(&base)?;
        hook.prepare_player_scratch(lease, &mut reset)?;
        let loadout = loadout::Sources::load(bindings.assets, bindings.mission, bindings.session)?;
        hook.ensure_current()?;
        let character = loadout.selected_character();
        reset.bind_character(ge_core::mission::player::constructor::CharacterBinding {
            registry_resource: ge_assets::character::CATALOG_RESOURCE,
            key: character.key(),
            source_index: character.source_index(),
        })?;
        reset.begin_inventory()?;
        let inputs = ge_core::mission::player::inventory::PoseInputs {
            blend_bits: reset
                .word(0xd10)
                .ok_or_else(|| anyhow::anyhow!("player reset blend is unknown"))?,
            c54_raw: reset.byte(0xc54),
            player_flags_raw: reset
                .halfword(0xc56)
                .ok_or_else(|| anyhow::anyhow!("inventory flags are unknown"))?,
            flag_5ee_raw: base
                .byte(0x5ee)
                .ok_or_else(|| anyhow::anyhow!("player multiplier flag is unknown"))?,
            flag_95c_raw: base
                .byte(0x95c)
                .ok_or_else(|| anyhow::anyhow!("player modifier flag is unknown"))?,
            multiplayer_raw: hook.player_multiplayer_byte()?,
        };
        let mut flags = providers::InventoryFlags { base: &base, hook };
        loadout.initialize_inventory(prelude.inventory_mut(), inputs, &mut flags)?;
        reset.record_inventory(prelude.inventory())?;
        let mut tail = providers::Tail {
            hook,
            sources: &loadout,
        };
        reset.finish_tail(&mut prelude, &mut tail)?;
        hook.complete_player_reset(lease, &reset)?;
        let flag = if let Some(raw) = request.source_flag_raw() {
            Some(base.apply_constructor_flag(
                &reset.completion()?,
                raw,
                0,
                &mut providers::FlagNotifications { hook },
            )?)
        } else {
            None
        };
        hook.ensure_current()?;
        Ok(Self {
            request,
            base,
            prelude,
            lease,
            reset,
            loadout,
            flag,
            virtual_init: virtual_init::Owned::new(),
            components: components::Owned::new(),
            action: None,
            repeat_action: None,
            callback_entry: None,
            completed_callback_evidence: None,
            completed_repeat_evidence: None,
            completed_constructor_evidence: None,
            completed_pose_evidence: None,
            completed_component_evidence: None,
            completed_initializer_evidence: None,
            constructor_tail: None,
            pose_setup: None,
            component_tail: None,
            initializer_prefix: None,
            preload: None,
            initializer_tail: None,
            final_tail: None,
            publication: None,
            publication_reset: publication_reset::Retained::default(),
            phase21: None,
            progress: update::Progress::default(),
            final_name: None,
            operations,
            catalog_entries,
            rng_reads: provider.rng_reads,
            resource_resets: provider.resource_resets,
        })
    }
    pub fn identity(&self) -> PlayerId {
        self.base.player()
    }
    pub fn matches_attempt(
        &self,
        attempt: ge_core::mission::session::player_load::PlayerAttempt,
    ) -> bool {
        self.request.attempt() == attempt.attempt()
            && self.request.session() == attempt.session()
            && self.request.user() == attempt.user()
            && self.request.source_flag_raw() == attempt.source_flag_raw()
    }
    pub fn advance_creation_publication(
        &mut self,
        session: &mut Session,
        binding: &LoadBinding,
        context: &crate::mission::MissionContext,
        world: &World,
        hook: &world_hooks::Attempt,
    ) -> Result<()> {
        hook.ensure_current()?;
        if let Some(tail) = self.final_tail.take() {
            let mut cursor = self.publication.take();
            let result = publication_reset::virtual_13c(self, world, context, hook).and_then(
                |(mut virtual_13c, base, request)| {
                    publication::advance_fresh_prefix(
                        &mut cursor,
                        &tail,
                        base,
                        session,
                        binding,
                        request,
                        &mut virtual_13c,
                    )
                },
            );
            // The reached prefix stays retained when a provider fails.
            self.final_tail = Some(tail);
            self.publication = cursor;
            result?;
        }
        hook.ensure_current()
    }

    pub fn dependency(&self) -> ge_core::mission::session::player_load::PlayerDependency {
        use ge_core::mission::session::player_load::PlayerDependency;
        if self.created() {
            PlayerDependency::PostPublicationInitialization
        } else if self.publication.is_some() {
            PlayerDependency::CompletionRegistry
        } else if self.flag.is_none() {
            PlayerDependency::SourceUserFlag
        } else if self.virtual_init.stage() == virtual_init::Stage::BasicComplete {
            PlayerDependency::ComponentInitialization
        } else {
            PlayerDependency::OwnerInitialization
        }
    }
    pub fn initialize_virtual(
        &mut self,
        context: &crate::mission::MissionContext,
        session: &Session,
        world: &mut World,
        registry: &mut ge_core::mission::player::item_registry::Registry,
        hook: &world_hooks::Attempt,
    ) -> Result<()> {
        hook.ensure_current()?;
        if self.flag.is_none() {
            return Ok(());
        }
        self.virtual_init.initialize(
            &mut self.base,
            world,
            registry,
            &mut providers::VirtualEnvironment {
                context,
                session,
                hook,
            },
        )?;
        hook.ensure_current()?;
        Ok(())
    }
    pub fn evidence(
        &self,
        world: &World,
        registry: &ge_core::mission::player::item_registry::Registry,
        components: &ge_core::mission::player::components::Registry,
        hook: &world_hooks::Attempt,
    ) -> Result<Evidence> {
        hook.ensure_current()?;
        evidence::build(self, world, registry, components, hook)
    }
    pub fn initialize_components(
        &mut self,
        mission: &crate::mission::MissionContext,
        sources: components::Sources<'_>,
        world: &mut World,
        hook: &world_hooks::Attempt,
    ) -> Result<()> {
        let session = sources.session;
        components::initialize(
            self,
            components::Sources {
                session: sources.session,
                definitions: &mut *sources.definitions,
                resources: &mut *sources.resources,
                assets: &mut *sources.assets,
                identities: &mut *sources.identities,
            },
            world,
            hook,
        )?;
        if self.flag.is_some() {
            ensure!(
                self.callback_entry.is_none(),
                "constructor callback entry replays"
            );
            // Save state704 after the FP masks and before the initial callback.
            // The callback's later tail overwrites the live field.
            self.callback_entry = Some(continuation::CallbackEntry::capture(&self.base)?);
        }
        actions::initialize(self, world, hook)?;
        constructor_tail::initialize(self, world, hook)?;
        pose::initialize(self, session, world, hook)?;
        component_tail::initialize(self, session, world, hook)?;
        initializer::initialize(self, world, hook)?;
        preload::initialize(self, world, sources.identities, hook)?;
        initializer_tail::initialize(
            self,
            world,
            initializer_tail::Sources {
                definitions: sources.definitions,
                resources: sources.resources,
                assets: sources.assets,
            },
            hook,
        )?;
        final_tail::initialize(self, world, mission, session, hook)
    }
}
