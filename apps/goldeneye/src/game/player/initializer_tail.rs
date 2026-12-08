//! The initializer suffix after the whole preload helper returns. Effects run
//! on the same retained base, reset, item, physics, Shared and RNG owners.
//! The resource-manager request has no source-faithful provider yet, so it
//! stays a named pending dependency rather than a fabricated success.
use super::{Owned, world_hooks};
use crate::game::actors::Definitions;
use anyhow::{Context, Result, ensure};
use ge_assets::supplied_data::InitializerTable;
use ge_core::mission::player::{
    constructor::initializer_tail::{Marker, Pending, PredicateFields, Step, Table, Target},
    world::World,
};

/// The 800e4070 manager request is not reconstructed yet.
pub(super) const MANAGER_REQUEST_DEPENDENCY: &str = "player_initializer_manager_request";
/// The 800e3480 manager association is not reconstructed yet.
pub(super) const MANAGER_ASSOCIATION_DEPENDENCY: &str = "player_initializer_manager_association";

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

struct Owners<'a> {
    player: &'a mut Owned,
    world: &'a mut World,
    definitions: &'a mut Definitions,
    hook: &'a world_hooks::Attempt,
}
impl Owners<'_> {
    fn item(&mut self) -> Result<&mut ge_core::mission::player::item::Item> {
        let id = self.player.base.item().context("initializer item absent")?;
        self.world.item_mut(id)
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
    fn manager_request(&mut self, _: usize, _: u32) -> Result<Step<()>> {
        Ok(Step::Pending(MANAGER_REQUEST_DEPENDENCY))
    }
    fn draw_u32(&mut self) -> Result<u32> {
        self.hook.ensure_current()?;
        self.definitions.draw_u32()
    }
    fn store_selection(&mut self, selection: usize, key: u32) -> Result<()> {
        self.player
            .reset
            .store_initializer_selection(selection, key)
    }
    fn manager_associate(&mut self, _: usize, _: u32) -> Result<Step<()>> {
        Ok(Step::Pending(MANAGER_ASSOCIATION_DEPENDENCY))
    }
    fn store_item_final(&mut self) -> Result<()> {
        self.item()?.store_initializer_final()
    }
}

pub(super) fn initialize(
    player: &mut Owned,
    world: &mut World,
    definitions: &mut Definitions,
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
            definitions,
            hook,
        },
        &mut table,
    );
    // The cursor retains its reached prefix even when a provider fails.
    player.initializer_tail = Some(tail);
    result?;
    hook.ensure_current()
}
