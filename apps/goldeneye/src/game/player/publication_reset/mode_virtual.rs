//! Player virtual +134 (8010d4f0) on the default +e59 == 0 branch: the standing
//! action, the reset action again unless the secondary history keeps the
//! current one, then the same closing stores as the constructor callback.
use super::{super::actions, Action, Owners};
use anyhow::{Context, Result, ensure};
use ge_core::mission::player::{
    actions::{Stage, callback_tail::CallbackTail, keeps_reset_action},
    publication_reset::Step,
};

const PENDING: &str = "player_reset_mode_virtual_8010d4f0";

#[derive(Default)]
pub(in crate::game::player) struct Retained {
    pub standing: Option<actions::Owned>,
    pub again: Option<actions::repeat::Owned>,
    pub tail: Option<CallbackTail>,
}

pub(super) fn run(owners: &mut Owners) -> Result<Step<()>> {
    ensure!(
        owners.reset.byte(0xe59) == Some(0),
        "mode virtual +e59 branch is unsupported"
    );
    let mut standing = owners.mode.standing.take();
    let result = (|| {
        if standing.is_none() {
            actions::standing(&mut standing, &mut owners.receivers())?;
            let mask = standing
                .as_ref()
                .context("standing action owner is absent")?
                .state
                .interface_dirty();
            owners.mark_interface(mask)?;
        }
        Ok::<_, anyhow::Error>(())
    })();
    owners.mode.standing = standing;
    result?;
    let standing = owners
        .mode
        .standing
        .as_ref()
        .context("standing action owner is absent")?;
    if standing.state.stage() != Stage::Returned {
        return Ok(Step::Pending(PENDING));
    }
    let secondary = owners
        .reset
        .word(0x710)
        .context("mode virtual secondary history is unknown")?;
    let alternate = owners
        .reset
        .byte(0xd00)
        .context("mode virtual alternate flag is unknown")?;
    if !keeps_reset_action(secondary, alternate) {
        let mut again = owners.mode.again.take();
        let result = (|| {
            if again.is_none() {
                let state = Action::begin_reset_replay(owners.base, owners.reset)?;
                actions::repeat::begin(state, &mut again, &mut owners.receivers())?;
            }
            let owned = again
                .as_mut()
                .context("mode reset action owner is absent")?;
            actions::repeat::run(owned, &mut owners.receivers())
        })();
        owners.mode.again = again;
        if !result? {
            return Ok(Step::Pending(PENDING));
        }
    }
    let tail = CallbackTail::after_reset_mode(
        &owners
            .mode
            .standing
            .as_ref()
            .context("standing action owner is absent")?
            .state,
    )?;
    let tail = owners.mode.tail.insert(tail);
    tail.advance(
        owners.base,
        owners.reset,
        owners.item,
        owners.physics.as_deref_mut(),
    )?;
    Ok(if tail.callback_returned() {
        Step::Done(())
    } else {
        Step::Pending(PENDING)
    })
}
