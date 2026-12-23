//! Action invocations (80132e00) on the retained PlayerNew. Target availability
//! queries use actual component wrappers; mapping itself creates no animation
//! controls.
use super::{Owned as Player, loadout, world_hooks};
use crate::game::world::post_trigger_resources::FileBinding;
use anyhow::{Context, Result, ensure};
use ge_core::mission::player::{
    actions::{self, Target},
    base_handler,
    components::Preparation,
    constructor::PendingReset,
    inventory::Inventory,
    item::Item,
    world::World,
};
mod first_person;
pub(super) mod repeat;
mod selector;
mod suffix;
mod tail;
pub(super) struct Owned {
    pub completed_evidence: Option<super::evidence::InitialAction>,
    pub state: actions::Pending,
    pub mappings: Vec<ge_assets::weapon_static::Remap>,
    pub tp_command: Option<ge_assets::animation_modes::CommandLocation>,
    pub tp_command_stream: Option<ge_assets::animation_modes::CommandStream>,
    pub fp_command: Option<ge_assets::animation_modes::CommandLocation>,
    pub fp_command_stream: Option<ge_assets::animation_modes::CommandStream>,
}

/// The retained owners one invocation borrows. The constructor and the
/// post-publication virtual lend the same ones.
pub(super) struct Receivers<'a> {
    pub preparation: &'a mut Preparation,
    pub first_person: &'a FileBinding,
    pub third_person: &'a FileBinding,
    pub base: &'a mut base_handler::Owner,
    pub reset: &'a mut PendingReset,
    pub inventory: &'a Inventory,
    pub loadout: &'a loadout::Sources,
    pub item: &'a Item,
    pub hook: &'a world_hooks::Attempt,
}

impl Receivers<'_> {
    fn source(&self, target: Target) -> &FileBinding {
        if target == Target::FirstPerson {
            self.first_person
        } else {
            self.third_person
        }
    }

    /// Component lookups, the current weapon and the three remaps in source
    /// order.
    fn bind_and_map(
        &self,
        state: &mut actions::Pending,
        mappings: &mut Vec<ge_assets::weapon_static::Remap>,
    ) -> Result<()> {
        state.bind_components(self.preparation, self.item)?;
        state.bind_inventory(self.base, self.inventory)?;
        while let Some(request) = state.next_remap()? {
            self.hook.ensure_current()?;
            let source = self.source(request.target);
            ensure!(
                self.preparation
                    .mode_animator(request.component)?
                    .component()
                    .is_some_and(|binding| binding.file == source.file()),
                "action map availability receiver differs"
            );
            let mapped = self
                .loadout
                .map_initial_action(request, |mode| source.mode_available(mode))?;
            let (output, accepted) = (mapped.output, mapped.mapped);
            mappings.push(mapped);
            state.mapped(request, output, accepted)?;
            self.hook.ensure_current()?;
        }
        Ok(())
    }
}

type Split<'a> = (
    Receivers<'a>,
    &'a mut Option<Owned>,
    &'a mut Option<repeat::Owned>,
);

/// Borrow the constructor's receivers beside its two invocation slots.
fn split<'a>(
    player: &'a mut Player,
    world: &'a World,
    hook: &'a world_hooks::Attempt,
) -> Result<Split<'a>> {
    let item = world.item(player.base.item().context("action item is absent")?)?;
    Ok((
        Receivers {
            preparation: &mut player.components.preparation,
            first_person: player
                .components
                .first_person
                .component_source
                .as_ref()
                .context("action FP wrapper is absent")?,
            third_person: player
                .components
                .component_source
                .as_ref()
                .context("action TP wrapper is absent")?,
            base: &mut player.base,
            reset: &mut player.reset,
            inventory: player.prelude.inventory(),
            loadout: &player.loadout,
            item,
            hook,
        },
        &mut player.action,
        &mut player.repeat_action,
    ))
}

/// The constructor's first invocation, then the second and its callback tail.
pub(super) fn initialize(
    player: &mut Player,
    world: &World,
    hook: &world_hooks::Attempt,
) -> Result<()> {
    if player.flag.is_none() {
        return Ok(());
    }
    hook.ensure_current()?;
    ensure!(
        player.action.is_none(),
        "initial action callback was already entered"
    );
    player.action = Some(Owned {
        completed_evidence: None,
        state: actions::Pending::begin(&player.base, &mut player.reset)?,
        mappings: Vec::new(),
        tp_command: None,
        tp_command_stream: None,
        fp_command: None,
        fp_command_stream: None,
    });
    let (mut receivers, action, _) = split(player, world, hook)?;
    let owner = action.as_mut().context("initial action owner is absent")?;
    receivers.bind_and_map(&mut owner.state, &mut owner.mappings)?;
    hook.capture_initial_tp(&mut owner.state, receivers.preparation)?;
    primary(owner, &mut receivers)?;
    if owner.state.stage() == actions::Stage::Returned {
        owner.state.prepare_repeated_action(receivers.reset)?;
        hook.ensure_current()?;
        repeat::initialize(player, world, hook)?;
    }
    Ok(())
}

/// 8010d4f0's standing action: the same primary dispatch, entered with scalar
/// one. The receivers already hold the constructor's history.
pub(super) fn standing(slot: &mut Option<Owned>, receivers: &mut Receivers) -> Result<()> {
    ensure!(slot.is_none(), "standing action entry replays");
    let state = actions::Pending::begin_reset_mode(receivers.base, receivers.reset)?;
    let owner = slot.insert(Owned {
        completed_evidence: None,
        state,
        mappings: Vec::new(),
        tp_command: None,
        tp_command_stream: None,
        fp_command: None,
        fp_command_stream: None,
    });
    receivers.bind_and_map(&mut owner.state, &mut owner.mappings)?;
    receivers
        .hook
        .enter_reset_mode(&mut owner.state, receivers.preparation, receivers.reset)?;
    primary(owner, receivers)
}

/// TP then FP dispatch and the invocation's own mask/parameter suffix.
fn primary(owner: &mut Owned, receivers: &mut Receivers) -> Result<()> {
    selector::run(owner, receivers)?;
    if owner.state.stage() == actions::Stage::AwaitingFirstPersonDispatch {
        first_person::run(owner, receivers)?;
    }
    if owner.state.stage() == actions::Stage::AwaitingActionSuffix {
        suffix::apply(&mut owner.state, receivers)?;
    }
    Ok(())
}
