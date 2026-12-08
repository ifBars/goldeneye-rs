//! Live adapter for the single-local-user mode-3 publication prefix.
//! Completion allocation/linkage and later publication are deliberately pending.
use anyhow::{Context, Result, bail, ensure};

use super::{MEMBER_SLOTS, Pending, Step, Target};
use crate::mission::{
    loader::phase::AttemptId,
    player::{base_handler, constructor::final_tail},
    session::{LoadBinding, Session, SessionId, UserId, player_load::PlayerRequest},
};

/// Cursor tied to the session, user and generation that consumed the return.
pub struct FreshPrefix {
    owner: (SessionId, UserId, AttemptId),
    cursor: Pending,
}

impl FreshPrefix {
    pub fn cursor(&self) -> &Pending {
        &self.cursor
    }
}

/// Advance the actual same-session creation cursor only after the constructor
/// tail returns. Missing completion owners cannot simulate a NULL allocation.
pub fn advance_fresh_prefix(
    cursor: &mut Option<FreshPrefix>,
    returned: &final_tail::Pending,
    base: &mut base_handler::Owner,
    session: &mut Session,
    binding: &LoadBinding,
    request: &PlayerRequest,
) -> Result<()> {
    if !returned.constructor_returned() {
        ensure!(
            cursor.is_none(),
            "creation cursor already passed the constructor"
        );
        return Ok(());
    }
    session.require_player_binding(binding)?;
    ensure!(
        session.mode() == 3
            && session.backend() == 2
            && session.player_attempt().is_some_and(|attempt| {
                attempt.attempt() == binding.attempt()
                    && attempt.attempt() == request.attempt()
                    && attempt.session() == request.session()
                    && attempt.user() == request.user()
            })
            && base.player().get() == request.attempt().get(),
        "creation publication does not own this session and player"
    );
    ensure!(
        session.managers().is_some_and(|managers| {
            managers.local_user_count == 1
                && managers.user.identity == request.user()
                && managers.user.created_byte_raw == 0
        }),
        "creation publication requires the uncreated local user"
    );
    let owner = (binding.session(), binding.user(), binding.attempt());
    if cursor.is_none() {
        *cursor = Some(FreshPrefix {
            owner,
            cursor: Pending::begin(returned.constructor_returned())?,
        });
    }
    let cursor = cursor.as_mut().expect("creation cursor retained");
    ensure!(
        cursor.owner == owner,
        "creation cursor belongs to a different owner"
    );
    cursor.cursor.advance(&mut Owners { base, session })
}

struct Owners<'a> {
    base: &'a mut base_handler::Owner,
    session: &'a mut Session,
}

impl Target for Owners<'_> {
    fn member_slots(&mut self) -> Result<[i8; MEMBER_SLOTS]> {
        Ok(self
            .session
            .managers()
            .context("creation manager absent")?
            .member_slots)
    }

    fn store_member_slot(&mut self, slot: u8) -> Result<()> {
        let field = self
            .session
            .managers
            .as_mut()
            .context("creation manager absent")?
            .member_slots
            .get_mut(usize::from(slot))
            .context("invalid member slot")?;
        ensure!(*field == 0, "member slot already occupied");
        // Check the actual base before either write so a failed guard leaves
        // the manager available to the real owner.
        self.base.validate_creation_member_slot(slot)?;
        *field = 1;
        self.base.store_creation_member_slot(slot)
    }

    fn completion_interface_present(&mut self) -> Result<Option<bool>> {
        Ok(self.base.word(0x4f8).map(|word| word != 0))
    }

    fn notify_interface(&mut self, kind: u32) -> Result<Step<()>> {
        ensure!(kind == 2, "unexpected creation slot notification");
        Ok(Step::Pending("player_creation_interface_notification"))
    }

    fn update_member_metadata(&mut self) -> Result<Step<()>> {
        let slot = self
            .base
            .word(0x998)
            .context("player member slot is unknown")?;
        self.session
            .member_records
            .as_mut()
            .context("creation metadata owner absent")?
            .update_player_slot(self.session.session_id, self.session.user_id, slot)?;
        Ok(Step::Done(()))
    }

    fn session_mode(&mut self) -> Result<(u32, bool)> {
        // Mode 3 skips both metadata branches regardless of alternate class.
        Ok((self.session.mode(), false))
    }

    fn apply_mode_metadata(&mut self) -> Result<Step<()>> {
        bail!("unexpected mode metadata")
    }

    fn construct_completion(&mut self) -> Result<Step<bool>> {
        Ok(Step::Pending("player_creation_completion_object"))
    }

    fn notify_completion(&mut self) -> Result<Step<()>> {
        bail!("completion not bound")
    }
    fn register_completion(&mut self) -> Result<Step<()>> {
        bail!("completion not registered")
    }
    fn link_user_interface(&mut self) -> Result<Step<()>> {
        bail!("completion not linked")
    }
    fn publish_user_player(&mut self) -> Result<()> {
        bail!("player publication not bound")
    }
    fn publish_canonical_user(&mut self) -> Result<Step<bool>> {
        bail!("canonical user not bound")
    }
    fn post_publication_virtual(&mut self) -> Result<Step<()>> {
        bail!("player virtual not bound")
    }
    fn apply_mode_tail(&mut self) -> Result<Step<()>> {
        bail!("unexpected mode tail")
    }
}
