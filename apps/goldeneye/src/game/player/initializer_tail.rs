//! The initializer suffix after the whole preload helper returns. Effects run
//! on the same retained base, reset, item, physics, Shared and RNG owners.
//! The fourteen ReleaseFileObject calls and five association records go to the
//! static geo-file manager. A release that finds a registered node stays a
//! named pending dependency rather than a fabricated success.
use super::{Owned, world_hooks};
use crate::game::{actors::Definitions, world::post_trigger_resources};
use anyhow::{Context, Result, ensure};
use ge_assets::{resource::GameAssets, supplied_data::InitializerTable};
use ge_core::mission::{
    geo_files::{self, Node, Release, Site},
    player::{
        constructor::initializer_tail::{Marker, Pending, PredicateFields, Step, Table, Target},
        world::World,
    },
};

struct Supplied(InitializerTable);
impl Table for Supplied {
    fn key(&mut self, index: usize) -> Result<u32> {
        self.0.key(index)
    }
    fn start(&mut self, selection: usize) -> Result<u32> {
        self.0.start(selection)
    }
    fn count(&mut self, selection: usize) -> Result<u32> {
        self.0.count(selection)
    }
}

pub(super) struct Sources<'a> {
    pub definitions: &'a mut Definitions,
    pub resources: &'a mut post_trigger_resources::Owned,
    pub assets: &'a mut GameAssets,
}

struct Owners<'a> {
    player: &'a mut Owned,
    world: &'a mut World,
    sources: Sources<'a>,
    hook: &'a world_hooks::Attempt,
}
impl Owners<'_> {
    fn item(&mut self) -> Result<&mut ge_core::mission::player::item::Item> {
        let id = self.player.base.item().context("initializer item absent")?;
        self.world.item_mut(id)
    }
    /// GetFile registrations this attempt reached before the initializer, in
    /// source order: post-trigger object requests, then the third-person
    /// visual row. Other loader stages are not reproduced by this host.
    fn reached_registrations(&self) -> Vec<Node> {
        let mut reached: Vec<Node> = self
            .sources
            .resources
            .reached_file_requests()
            .map(|(ordinal, file)| Node {
                file,
                site: Site::PostTriggerObject { ordinal },
            })
            .collect();
        if let Some(visual) = self.player.components.preparation.visual() {
            reached.push(Node {
                file: visual.file(),
                site: Site::PlayerVisual,
            });
        }
        reached
    }
}
impl PredicateFields for Owners<'_> {
    fn byte_5e4(&mut self) -> Result<Option<u8>> {
        Ok(self.player.base.byte(0x5e4))
    }
    fn word_1024(&mut self) -> Result<Option<u32>> {
        Ok(self.player.reset.word(0x1024))
    }
    fn byte_bd9(&mut self) -> Result<Option<u8>> {
        Ok(self.player.reset.byte(0xbd9))
    }
    fn word_710(&mut self) -> Result<Option<u32>> {
        // Action history stores after the base reset land in the derived owner;
        // the later store is the current value of the same field.
        Ok(self
            .player
            .reset
            .word(0x710)
            .or_else(|| self.player.base.word(0x710)))
    }
    fn byte_d24(&mut self) -> Result<Option<u8>> {
        Ok(self.player.reset.byte(0xd24))
    }
}
impl Target for Owners<'_> {
    fn invalidate_selected_cache(&mut self) -> Result<Step<()>> {
        self.hook.invalidate_player_selected_cache()?;
        Ok(Step::Done(()))
    }
    fn store_d08_literal(&mut self) -> Result<()> {
        self.player.reset.store_initializer_d08()
    }
    fn bind_game_settings_slot(&mut self) -> Result<Step<()>> {
        let slot = self.hook.player_game_settings_slot()?;
        self.player.base.bind_initializer_game_settings(slot)?;
        Ok(Step::Done(()))
    }
    fn reset_state_cache(&mut self) -> Result<Step<()>> {
        self.hook.reset_player_state_cache(self.player.lease)?;
        Ok(Step::Done(()))
    }
    fn store_base_1bc(&mut self) -> Result<()> {
        self.player.base.store_initializer_1bc()
    }
    fn mark_physics(&mut self) -> Result<Step<bool>> {
        // The source loads the linked item's physics pointer; NULL skips.
        if self.item()?.physics().is_none() {
            return Ok(Step::Done(false));
        }
        let item = self.player.base.item();
        let physics = self
            .player
            .virtual_init
            .physics_mut()
            .context("linked physics owner is not retained")?;
        ensure!(
            physics.item_identity() == item,
            "initializer physics belongs to another item"
        );
        physics.mark_initializer_tail()?;
        Ok(Step::Done(true))
    }
    fn store_default_vector(&mut self, index: usize) -> Result<()> {
        self.player.reset.store_initializer_vector(
            index,
            ge_core::mission::player::constructor::initializer_tail::default_vector_lanes(),
        )
    }
    fn store_marker(&mut self, marker: Marker) -> Result<()> {
        match marker {
            Marker::Byte618 => self.player.base.store_initializer_618(),
            _ => self
                .player
                .reset
                .store_initializer_marker(marker.offset(), marker.value()),
        }
    }
    fn manager_request(&mut self, ordinal: usize, key: u32) -> Result<Step<()>> {
        if ordinal == 0 {
            // The level bind precedes every registration reached this attempt.
            let reached = self.reached_registrations();
            self.hook.bind_geo_files_level(&reached)?;
        }
        Ok(
            match self
                .hook
                .release_geo_file_object(geo_files::PLAYER_FILE, key)?
            {
                Step::Done(Release::FileNotLoaded) => Step::Done(()),
                Step::Pending(reason) => Step::Pending(reason),
            },
        )
    }
    fn draw_u32(&mut self) -> Result<u32> {
        self.hook.ensure_current()?;
        self.sources.definitions.draw_u32()
    }
    fn store_selection(&mut self, selection: usize, key: u32) -> Result<()> {
        self.player
            .reset
            .store_initializer_selection(selection, key)
    }
    fn manager_associate(&mut self, _: usize, key: u32) -> Result<Step<()>> {
        // The common-file preload owns this wrapper; the host binding is the
        // same supplied-data adaptation used by the component helpers.
        let file = self
            .sources
            .resources
            .lookup_player_file(geo_files::PLAYER_FILE, self.sources.assets)?;
        let section = file.script_section_key(key)?;
        self.hook.ensure_current()?;
        self.hook
            .associate_geo_file_object(geo_files::PLAYER_FILE, section)?;
        Ok(Step::Done(()))
    }
    fn store_item_final(&mut self) -> Result<()> {
        self.item()?.store_initializer_final()
    }
}

pub(super) fn initialize(
    player: &mut Owned,
    world: &mut World,
    sources: Sources<'_>,
    hook: &world_hooks::Attempt,
) -> Result<()> {
    hook.ensure_current()?;
    let returned = player
        .preload
        .as_ref()
        .is_some_and(|preload| preload.state.helper_returned());
    if !returned {
        return Ok(());
    }
    if player.initializer_tail.is_none() {
        player.initializer_tail = Some(Pending::new());
    }
    let mut tail = player
        .initializer_tail
        .take()
        .expect("retained initializer tail");
    let mut table = Supplied(player.loadout.supplied_data().initializer_table());
    let result = tail.advance(
        &mut Owners {
            player,
            world,
            sources,
            hook,
        },
        &mut table,
    );
    // The cursor retains its reached prefix even when a provider fails.
    player.initializer_tail = Some(tail);
    result?;
    hook.ensure_current()
}
