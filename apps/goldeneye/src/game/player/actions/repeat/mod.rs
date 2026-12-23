//! Same-player repeated invocation. Prior completed evidence is captured before
//! any live heads/history change. No component/reset/capture helper is replayed.
use super::*;
use ge_core::mission::player::actions::{
    mode_call,
    repeat::{self, Stage},
};
mod command;
mod seek;
pub(in crate::game::player) struct CommandOwned {
    pub location: Option<ge_assets::animation_modes::CommandLocation>,
    pub stream: Option<ge_assets::animation_modes::CommandStream>,
}
pub(in crate::game::player) struct Owned {
    pub callback_tail: Option<actions::callback_tail::CallbackTail>,
    pub state: actions::Pending,
    pub mappings: Vec<ge_assets::weapon_static::Remap>,
    pub dispatch: Option<repeat::Dispatch>,
    pub commands: Vec<CommandOwned>,
    pub seek_started: bool,
}
/// Map and enter one secondary invocation on borrowed receivers.
pub(in crate::game::player) fn begin(
    state: actions::Pending,
    slot: &mut Option<Owned>,
    receivers: &mut Receivers,
) -> Result<()> {
    ensure!(slot.is_none(), "repeat action entry replays");
    let owned = slot.insert(Owned {
        callback_tail: None,
        state,
        mappings: Vec::new(),
        dispatch: None,
        commands: Vec::new(),
        seek_started: false,
    });
    receivers.bind_and_map(&mut owned.state, &mut owned.mappings)?;
    owned.dispatch = Some(repeat::Dispatch::begin(
        &mut owned.state,
        receivers.preparation,
        receivers.hook.store_animation_fallback(0x0900_000b)?,
    )?);
    Ok(())
}

pub(super) fn initialize(
    player: &mut Player,
    world: &World,
    hook: &world_hooks::Attempt,
) -> Result<()> {
    hook.ensure_current()?;
    let snapshot = super::super::evidence::capture_initial_action(player, hook)?;
    player
        .action
        .as_mut()
        .context("first action absent")?
        .completed_evidence = Some(snapshot);
    let state = player
        .action
        .as_ref()
        .expect("first action")
        .state
        .begin_repeated(&player.base, &player.reset)?;
    let (mut receivers, _, repeated) = super::split(player, world, hook)?;
    begin(state, repeated, &mut receivers)?;
    let owned = repeated.as_mut().expect("retained repeat");
    if run(owned, &mut receivers)? {
        finish_callback(player, world, hook)?;
    }
    Ok(())
}

/// Advance the retained invocation. `true` is its actual return; `false` leaves
/// the reached command or parameter dependency in place.
pub(in crate::game::player) fn run(owned: &mut Owned, receivers: &mut Receivers) -> Result<bool> {
    let hook = receivers.hook;
    loop {
        hook.ensure_current()?;
        let dispatch = owned
            .dispatch
            .as_mut()
            .context("repeat dispatcher absent")?;
        match dispatch.stage() {
            Stage::FirstThirdPerson | Stage::SecondThirdPerson | Stage::FirstPerson => {
                let is_fp = dispatch.stage() == Stage::FirstPerson;
                let ordinal = match dispatch.stage() {
                    Stage::FirstThirdPerson => 0,
                    Stage::SecondThirdPerson => 1,
                    _ => 2,
                };
                let source = if is_fp {
                    receivers.first_person
                } else {
                    receivers.third_person
                };
                if dispatch.calls().len() == ordinal {
                    let fallback = if is_fp {
                        hook.store_animation_fallback(0x0900_000b)?
                    } else {
                        hook.animation_fallback()?
                    };
                    let tracks = if is_fp {
                        true
                    } else {
                        !receivers
                            .first_person
                            .mode_available(owned.state.resolved()[0].output)?
                    };
                    dispatch.begin_call(
                        tracks,
                        receivers.base,
                        receivers.reset,
                        receivers.preparation,
                        fallback,
                    )?;
                    owned.commands.push(CommandOwned {
                        location: None,
                        stream: None,
                    });
                }
                let returned = command::run(
                    dispatch.current_call_mut()?,
                    &mut owned.commands[ordinal],
                    receivers.preparation,
                    source,
                    receivers.reset,
                    hook,
                )?;
                if !returned {
                    return Ok(false);
                }
                dispatch.call_returned()?;
            }
            Stage::ThirdPersonCoordinate => {
                dispatch.begin_seek(receivers.reset, receivers.preparation)?
            }
            Stage::ThirdPersonSeek => {
                if let Some(node) = dispatch.seek_node()
                    && !seek::run(
                        receivers.preparation,
                        receivers.third_person,
                        receivers.base.player(),
                        node,
                        &mut owned.seek_started,
                        hook,
                    )?
                {
                    return Ok(false);
                }
                dispatch.finish_seek(receivers.preparation)?;
            }
            Stage::EnablingOverride => {
                hook.store_animation_slot_override(1, 1)?;
                dispatch.override_stored(true)?;
            }
            Stage::DisablingOverride => {
                hook.store_animation_slot_override(0, 0)?;
                dispatch.override_stored(false)?;
            }
            Stage::FirstPersonCoordinate => dispatch.finish_fp_coordinate(
                receivers.reset,
                receivers.preparation,
                &hook.animation_parameter_globals()?,
            )?,
            Stage::Returned => {
                owned.state.finish_repeat_dispatch(dispatch)?;
                super::suffix::apply(&mut owned.state, receivers)?;
                return Ok(owned.state.stage() == actions::Stage::Returned);
            }
        }
    }
}

fn finish_callback(player: &mut Player, world: &World, hook: &world_hooks::Attempt) -> Result<()> {
    let first = &player
        .action
        .as_ref()
        .context("callback first invocation absent")?
        .state;
    let second = player
        .repeat_action
        .as_mut()
        .context("callback repeat invocation absent")?;
    hook.ensure_current()?;
    second.callback_tail = Some(actions::callback_tail::CallbackTail::begin(
        first,
        &second.state,
        second
            .dispatch
            .as_ref()
            .context("callback repeated dispatcher absent")?,
    )?);
    let item = world.item(player.base.item().context("callback item absent")?)?;
    second
        .callback_tail
        .as_mut()
        .expect("retained callbacktail")
        .advance(
            &mut player.base,
            &mut player.reset,
            item,
            player.virtual_init.physics_mut(),
        )?;
    hook.ensure_current()?;
    Ok(())
}
