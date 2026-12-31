//! Player virtual +13c on the retained owners: the same inventory, reset view,
//! completion object and FP/TP animators the constructor used. It stops at the
//! first action replay, which has no provider yet.
use super::{Owned as Player, actions, constructor_tail, loadout, world_hooks};
use crate::game::world::post_trigger_resources::FileBinding;
use crate::mission::MissionContext;
use anyhow::{Context, Result, ensure};
mod mode_virtual;
use ge_core::mission::{
    player::{
        actions::Pending as Action,
        base_handler,
        components::{Identity, Preparation, SlotFlush},
        constructor::{PendingPrelude, PendingReset, continuation},
        inventory::PoseInputs,
        item::Item,
        physics,
        publication_reset::{Component, Pending, Step, Target},
        world::World,
    },
    session::player_load::{
        PlayerRequest,
        publication::{OwnedCompletion, PlayerVirtual},
    },
};

/// Level row word +80, the loadout code 800c0030 switches on.
pub(in crate::game) const LEVEL_LOADOUT_WORD: usize = 0x80 / 4;

/// Cursors retained with the player across loader ticks.
#[derive(Default)]
pub(super) struct Retained {
    pub cursor: Pending,
    pub first_person: SlotFlush,
    pub third_person: SlotFlush,
    /// The 8010d450 invocation, retained with its reached prefix.
    pub replay: Option<actions::repeat::Owned>,
    pub mode: mode_virtual::Retained,
    /// The 8015df90/801536c0 cursor.
    pub script: Option<continuation::Pending>,
}

pub(super) struct Virtual<'a> {
    pub retained: &'a mut Retained,
    pub prelude: &'a mut PendingPrelude,
    pub reset: &'a mut PendingReset,
    pub components: &'a mut Preparation,
    pub loadout: &'a loadout::Sources,
    pub item: &'a Item,
    pub first_person_source: &'a FileBinding,
    pub third_person_source: &'a FileBinding,
    pub physics: Option<&'a mut physics::Owner>,
    pub context: &'a MissionContext,
    pub hook: &'a world_hooks::Attempt,
}

/// The borrowed owners for one [`Virtual::run`].
pub(super) fn virtual_13c<'a>(
    player: &'a mut Player,
    world: &'a World,
    context: &'a MissionContext,
    hook: &'a world_hooks::Attempt,
) -> Result<(Virtual<'a>, &'a mut base_handler::Owner, &'a PlayerRequest)> {
    let item = world.item(player.base.item().context("reset item is absent")?)?;
    Ok((
        Virtual {
            retained: &mut player.publication_reset,
            prelude: &mut player.prelude,
            reset: &mut player.reset,
            components: &mut player.components.preparation,
            loadout: &player.loadout,
            item,
            first_person_source: player
                .components
                .first_person
                .component_source
                .as_ref()
                .context("reset FP wrapper is absent")?,
            third_person_source: player
                .components
                .component_source
                .as_ref()
                .context("reset TP wrapper is absent")?,
            physics: player.virtual_init.physics_mut(),
            context,
            hook,
        },
        &mut player.base,
        &player.request,
    ))
}

impl PlayerVirtual for Virtual<'_> {
    fn run(
        &mut self,
        base: &mut base_handler::Owner,
        completion: Option<&mut OwnedCompletion>,
    ) -> Result<Step<()>> {
        self.hook.ensure_current()?;
        let Retained {
            cursor,
            first_person,
            third_person,
            replay,
            mode,
            script,
        } = self.retained;
        let result = cursor.advance(&mut Owners {
            first_person,
            third_person,
            prelude: self.prelude,
            reset: self.reset,
            components: self.components,
            loadout: self.loadout,
            item: self.item,
            replay,
            mode,
            script,
            physics: self.physics.as_deref_mut(),
            first_person_source: self.first_person_source,
            third_person_source: self.third_person_source,
            context: self.context,
            hook: self.hook,
            base,
            completion,
        })?;
        self.hook.ensure_current()?;
        Ok(result)
    }
}

struct Owners<'a> {
    first_person: &'a mut SlotFlush,
    third_person: &'a mut SlotFlush,
    prelude: &'a mut PendingPrelude,
    reset: &'a mut PendingReset,
    components: &'a mut Preparation,
    loadout: &'a loadout::Sources,
    item: &'a Item,
    replay: &'a mut Option<actions::repeat::Owned>,
    first_person_source: &'a FileBinding,
    third_person_source: &'a FileBinding,
    mode: &'a mut mode_virtual::Retained,
    script: &'a mut Option<continuation::Pending>,
    physics: Option<&'a mut physics::Owner>,
    context: &'a MissionContext,
    hook: &'a world_hooks::Attempt,
    base: &'a mut base_handler::Owner,
    completion: Option<&'a mut OwnedCompletion>,
}

impl Owners<'_> {
    /// The item component for one of the two file lookups; absent is NULL.
    fn component(&self, component: Component) -> Result<Option<Identity>> {
        let (owner, file) = match component {
            Component::FirstPerson => (
                self.components
                    .first_person()
                    .context("reset FP owner is absent")?
                    .animator(),
                0x0102_0016,
            ),
            Component::ThirdPerson => (
                self.components
                    .animator()
                    .context("reset TP owner is absent")?,
                0x0102_0017,
            ),
        };
        ensure!(
            self.item.components().contains(&owner.identity().id())
                && owner
                    .component()
                    .is_some_and(|binding| binding.file == file),
            "reset component lookup differs from the retained item"
        );
        Ok(Some(owner.identity()))
    }
    fn byte(&self, at: u16, name: &'static str) -> Result<u8> {
        self.base.byte(at).context(name)
    }
    fn mark_interface(&mut self, mask: u32) -> Result<()> {
        match self.completion.as_deref_mut() {
            Some(completion) => completion.mark_dirty(mask),
            None => ensure!(
                self.base.completion().is_none(),
                "linked completion owner is absent"
            ),
        }
        Ok(())
    }
    /// The action receivers, borrowed from the same retained owners.
    fn receivers(&mut self) -> actions::Receivers<'_> {
        actions::Receivers {
            preparation: self.components,
            first_person: self.first_person_source,
            third_person: self.third_person_source,
            base: self.base,
            reset: self.reset,
            inventory: self.prelude.inventory(),
            loadout: self.loadout,
            item: self.item,
            hook: self.hook,
        }
    }
}

impl Target for Owners<'_> {
    fn multiplayer_byte(&mut self) -> Result<u8> {
        self.hook.player_multiplayer_byte()
    }
    fn clear_inventory(&mut self) -> Result<()> {
        self.prelude.inventory_mut().reset();
        Ok(())
    }
    fn level_code(&mut self) -> Result<u32> {
        Ok(self
            .context
            .registry()
            .selected_primary()
            .context("reset selected level is absent")?
            .words_raw()[LEVEL_LOADOUT_WORD])
    }
    fn grant_weapon(&mut self, key: u32) -> Result<Step<()>> {
        if !self.loadout.grants_single_weapon(key)? {
            return Ok(Step::Pending("player_reset_weapon_forms_8014b9f0"));
        }
        self.prelude
            .inventory_mut()
            .grant_single_weapon(key, loadout::INVENTORY_BUDGET)?;
        Ok(Step::Done(()))
    }
    fn grant_gadget(&mut self, key: u32) -> Result<()> {
        self.prelude
            .inventory_mut()
            .store_item(key, 1, 1, 0, 0xff, loadout::INVENTORY_BUDGET)?;
        Ok(())
    }
    fn mark_dirty(&mut self, mask: u32) -> Result<()> {
        self.mark_interface(mask)
    }
    fn reselect(&mut self) -> Result<()> {
        ensure!(
            self.byte(0x5ed, "reset +5ed is unknown")? == 0,
            "reset selection with +5ed set is unsupported"
        );
        let inputs = PoseInputs {
            blend_bits: self.reset.word(0xd10).context("reset blend is unknown")?,
            c54_raw: self.reset.byte(0xc54),
            player_flags_raw: self
                .reset
                .halfword(0xc56)
                .context("reset inventory flags are unknown")?,
            flag_5ee_raw: self.byte(0x5ee, "reset multiplier flag is unknown")?,
            flag_95c_raw: self.byte(0x95c, "reset modifier flag is unknown")?,
            multiplayer_raw: self.hook.player_multiplayer_byte()?,
        };
        self.loadout
            .reselect_inventory(self.prelude.inventory_mut(), inputs)?;
        self.reset.record_reselection(self.prelude.inventory())
    }
    fn flush_component(&mut self, component: Component) -> Result<Step<()>> {
        let Some(receiver) = self.component(component)? else {
            return Ok(Step::Done(()));
        };
        let flush = match component {
            Component::FirstPerson => &mut *self.first_person,
            Component::ThirdPerson => &mut *self.third_person,
        };
        self.components.flush_mode_slots(receiver, flush)
    }
    fn store_mode_word(&mut self, word: u32) -> Result<()> {
        self.base.store_publication_reset_mode(word)
    }
    fn reset_action(&mut self) -> Result<Step<()>> {
        let mut slot = self.replay.take();
        let result = (|| {
            if slot.is_none() {
                let state = Action::begin_reset_replay(self.base, self.reset)?;
                actions::repeat::begin(state, &mut slot, &mut self.receivers())?;
            }
            let owned = slot.as_mut().context("reset action owner is absent")?;
            actions::repeat::run(owned, &mut self.receivers())
        })();
        *self.replay = slot;
        Ok(if result? {
            Step::Done(())
        } else {
            Step::Pending("player_reset_action_80132e00")
        })
    }
    fn mode_virtual(&mut self) -> Result<Step<()>> {
        mode_virtual::run(self)
    }
    fn select_script(&mut self) -> Result<Step<()>> {
        if self.script.is_none() {
            *self.script = Some(continuation::Pending::reselect_script(self.base)?);
        }
        let script = self.script.as_mut().context("script cursor is absent")?;
        script.advance(
            self.base,
            self.reset,
            self.prelude,
            &mut constructor_tail::Metadata {
                sources: self.loadout,
                inventory: self.prelude.inventory(),
            },
        )?;
        Ok(if script.stage() == continuation::Stage::Returned {
            Step::Done(())
        } else {
            Step::Pending("player_reset_script_selection_801536c0")
        })
    }
}
