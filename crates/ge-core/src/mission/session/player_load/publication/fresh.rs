//! Live adapter for the single-local-user mode-3 publication.
//! Runs through the user link and both user+38 stores, then the player's
//! post-publication virtual through [`PlayerVirtual`]. Only after that returns
//! does the caller set the user's created byte.
use anyhow::{Context, Result, bail, ensure};

use super::{MEMBER_SLOTS, OwnedCompletion, Pending, Step, Target};
use crate::mission::{
    loader::phase::AttemptId,
    player::{base_handler, constructor::final_tail},
    session::{LoadBinding, Session, SessionId, UserId, player_load::PlayerRequest},
};

/// The replication notice the link sends through the user's connection. It is
/// retained here; transport and delivery are not reconstructed, and no local
/// game field depends on them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinkNotice {
    pub user: UserId,
    pub completion: crate::mission::player::identity::CompletionId,
}

/// The player's virtual +13c, owned by whoever holds the player's inventory and
/// components. It resumes its own cursor and reports the first absent provider.
pub trait PlayerVirtual {
    fn run(
        &mut self,
        base: &mut base_handler::Owner,
        completion: Option<&mut OwnedCompletion>,
    ) -> Result<Step<()>>;
}

/// Cursor tied to the session, user and generation that consumed the return.
pub struct FreshPrefix {
    owner: (SessionId, UserId, AttemptId),
    cursor: Pending,
    completion: Option<OwnedCompletion>,
    completion_registered: bool,
    link_notice: Option<LinkNotice>,
}

impl FreshPrefix {
    pub fn link_notice(&self) -> Option<LinkNotice> {
        self.link_notice
    }
    pub fn completion(&self) -> Option<OwnedCompletion> {
        self.completion
    }
    pub fn completion_registered(&self) -> bool {
        self.completion_registered
    }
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
    virtual_13c: &mut dyn PlayerVirtual,
) -> Result<()> {
    if !returned.constructor_returned() {
        ensure!(
            cursor.is_none(),
            "creation cursor already passed the constructor"
        );
        return Ok(());
    }
    session.require_player_binding(binding)?;
    // The returned operation has already stored the created byte.
    if cursor
        .as_ref()
        .is_some_and(|prefix| prefix.cursor.returned())
    {
        return Ok(());
    }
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
            completion: None,
            completion_registered: false,
            link_notice: None,
        });
    }
    let cursor = cursor.as_mut().expect("creation cursor retained");
    ensure!(
        cursor.owner == owner,
        "creation cursor belongs to a different owner"
    );
    cursor.cursor.advance(&mut Owners {
        base,
        session,
        completion: &mut cursor.completion,
        completion_registered: &mut cursor.completion_registered,
        link_notice: &mut cursor.link_notice,
        virtual_13c,
    })?;
    if cursor.cursor.returned() {
        // The caller of the creation operation, after it returns.
        session
            .managers
            .as_mut()
            .context("creation manager absent")?
            .user
            .created_byte_raw = 1;
    }
    Ok(())
}

struct Owners<'a> {
    base: &'a mut base_handler::Owner,
    session: &'a mut Session,
    completion: &'a mut Option<OwnedCompletion>,
    completion_registered: &'a mut bool,
    link_notice: &'a mut Option<LinkNotice>,
    virtual_13c: &'a mut dyn PlayerVirtual,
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
        Ok(if self.base.completion().is_some() {
            Some(true)
        } else {
            self.base.word(0x4f8).map(|word| word != 0)
        })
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
        let Some(kind) = self.base.completion_interface_kind() else {
            return Ok(Step::Pending("player_creation_embedded_interface"));
        };
        if self.base.word(0x4f8) != Some(0) {
            return Ok(Step::Pending("player_creation_completion_backlink"));
        }
        let completion = OwnedCompletion::new(self.base.player(), kind)?;
        ensure!(self.completion.is_none(), "completion construction replays");
        // Interface +10 and player +4f8 alias. Replace the known NULL with
        // the real object identity, not another independent receiver slot.
        self.base.bind_completion(completion.id())?;
        *self.completion = Some(completion);
        Ok(Step::Done(true))
    }

    fn notify_completion(&mut self) -> Result<Step<()>> {
        let object = self
            .completion
            .as_mut()
            .context("completion object absent")?;
        ensure!(
            self.base.completion() == Some(object.id()) && object.player() == self.base.player(),
            "completion notification lacks the matching backlink"
        );
        object.notify_linked();
        Ok(Step::Done(()))
    }
    fn register_completion(&mut self) -> Result<Step<()>> {
        let object = self.completion.context("completion object absent")?;
        ensure!(
            self.base.completion() == Some(object.id()) && object.dirty_mask() & 1 != 0,
            "completion registration precedes linkage or notification"
        );
        let managers = self
            .session
            .managers
            .as_mut()
            .context("creation manager absent")?;
        ensure!(
            managers.completion.is_none() && !*self.completion_registered,
            "completion registry already contains a player"
        );
        // This is the supported one-local-user semantic collection, not the
        // source's SDK backing allocation, bucket ordering or slot index.
        managers.completion = Some(object.id());
        *self.completion_registered = true;
        Ok(Step::Done(()))
    }
    /// 803f8da8 then 803e2ecc. Registration calls the object's vtable +28,
    /// which reaches the player's embedded +10 callback, a bare return. The
    /// link removes any earlier entry for this object, maps it to the user and
    /// stores user+10. Network object ids, the connection channel reset and
    /// notice delivery stay outside this host owner.
    fn link_user_interface(&mut self) -> Result<Step<()>> {
        let object = self.completion.context("completion object absent")?;
        ensure!(
            *self.completion_registered && self.base.completion() == Some(object.id()),
            "user link precedes completion registration"
        );
        let user = self.session.user_id;
        let managers = self
            .session
            .managers
            .as_mut()
            .context("creation manager absent")?;
        ensure!(
            managers.completion == Some(object.id()),
            "user link lacks the registered object"
        );
        // A fresh local user's constructor stores NULL. Replacing an earlier
        // object has removal effects this adapter does not own.
        ensure!(
            managers.user_completion.is_none(),
            "local user already links a completion object"
        );
        managers.user_completion = Some(object.id());
        *self.link_notice = Some(LinkNotice {
            user,
            completion: object.id(),
        });
        Ok(Step::Done(()))
    }
    fn publish_user_player(&mut self) -> Result<()> {
        let player = self.base.player();
        self.session
            .managers
            .as_mut()
            .context("creation manager absent")?
            .user
            .player_association
            .publish(player)
    }
    fn publish_canonical_user(&mut self) -> Result<Step<bool>> {
        // 801d0a60 matches the user's index byte in the local-user list; the
        // supported list holds only this user.
        self.publish_user_player()?;
        Ok(Step::Done(true))
    }
    fn post_publication_virtual(&mut self) -> Result<Step<()>> {
        ensure!(
            self.base.completion() == self.completion.map(OwnedCompletion::id),
            "post-publication virtual lacks the linked completion"
        );
        self.virtual_13c.run(self.base, self.completion.as_mut())
    }
    fn apply_mode_tail(&mut self) -> Result<Step<()>> {
        bail!("unexpected mode tail")
    }
}
