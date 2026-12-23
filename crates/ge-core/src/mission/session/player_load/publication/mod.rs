//! Player creation tail after the actual constructor return, and the phase-21
//! completion poll that consumes it.
//!
//! Source order after the constructor returns: member-slot scan and store,
//! optional completion-interface notification, member metadata update, the
//! mode-1/2-only branch, completion object construction and linkage, manager
//! registration, user association, user publication, canonical user
//! publication, then the player's post-publication virtual. Only after the
//! whole operation returns does the caller set the snapshot created byte.
//!
//! Effects go through [`Target`]; the module owns order, branching and the
//! resumable cursor. Nothing here marks the camera ready.
mod completion;
mod fresh;
pub use completion::OwnedCompletion;
pub use fresh::{FreshPrefix, LinkNotice, PlayerVirtual, advance_fresh_prefix};

use anyhow::{Result, ensure};

pub use crate::mission::player::constructor::initializer_tail::Step;

pub const MEMBER_SLOTS: usize = 8;

/// First free member slot in source order; `None` is the source -1 result.
pub fn select_member_slot(slots: &[i8; MEMBER_SLOTS]) -> Option<u8> {
    slots.iter().position(|&b| b == 0).map(|i| i as u8)
}

/// Session mode branch: only modes 1 and 2 run the alternate metadata stores.
pub fn mode_branch_runs(mode: u32, alternate_class: bool) -> bool {
    !alternate_class && matches!(mode, 1 | 2)
}

pub trait Target {
    /// Signed bytes +c4..+cb of the actual manager.
    fn member_slots(&mut self) -> Result<[i8; MEMBER_SLOTS]>;
    /// Marks the slot byte and stores the player's slot index.
    fn store_member_slot(&mut self, slot: u8) -> Result<()>;
    /// Whether the player's +4f8 completion interface is present.
    fn completion_interface_present(&mut self) -> Result<Option<bool>>;
    /// Notification (kind) through the present +4f8 interface.
    fn notify_interface(&mut self, kind: u32) -> Result<Step<()>>;
    /// Same-user metadata lookup and its member update with this player.
    fn update_member_metadata(&mut self) -> Result<Step<()>>;
    /// Current session mode and the alternate-class predicate.
    fn session_mode(&mut self) -> Result<(u32, bool)>;
    /// Mode 1/2 metadata stores (not reached in Tutorial mode 3).
    fn apply_mode_metadata(&mut self) -> Result<Step<()>>;
    /// Allocate and construct the completion object for embedded +4e8 and
    /// link interface+10 and object+4c. `false` is a genuine NULL object.
    fn construct_completion(&mut self) -> Result<Step<bool>>;
    /// Object notification (1) through the linked embedded interface.
    fn notify_completion(&mut self) -> Result<Step<()>>;
    /// Register the completion handle in the user's manager collection.
    fn register_completion(&mut self) -> Result<Step<()>>;
    /// Link the user with the player's +4f8 interface.
    fn link_user_interface(&mut self) -> Result<Step<()>>;
    /// user+38 = player.
    fn publish_user_player(&mut self) -> Result<()>;
    /// Canonical user lookup; stores +38 when the user exists. Returns found.
    fn publish_canonical_user(&mut self) -> Result<Step<bool>>;
    /// Player virtual +13c (80139d90, the weapon and animation reset).
    fn post_publication_virtual(&mut self) -> Result<Step<()>>;
    /// Mode 1/2 tail call (not reached in mode 3).
    fn apply_mode_tail(&mut self) -> Result<Step<()>>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    SlotScan,
    SlotNotify,
    Metadata,
    ModeBranch,
    Completion,
    CompletionNotify,
    Register,
    UserLink,
    UserPublish,
    CanonicalUser,
    Virtual13c,
    ModeTail,
    Returned,
    Failed,
}

#[derive(Debug, Default)]
pub struct Pending {
    stage: Option<Stage>,
    slot: Option<Option<u8>>,
    slot_notified: bool,
    mode: Option<(u32, bool)>,
    mode_metadata: bool,
    completion: Option<bool>,
    canonical: Option<bool>,
    pending: Option<&'static str>,
}

macro_rules! step {
    ($self:ident, $expr:expr) => {
        match $expr? {
            Step::Done(value) => value,
            Step::Pending(reason) => {
                $self.pending = Some(reason);
                return Ok(());
            }
        }
    };
}

impl Pending {
    /// Begins only at the actual constructor return.
    pub fn begin(constructor_returned: bool) -> Result<Self> {
        ensure!(
            constructor_returned,
            "creation tail precedes the actual constructor return"
        );
        Ok(Self {
            stage: Some(Stage::SlotScan),
            ..Self::default()
        })
    }
    pub fn stage(&self) -> Stage {
        self.stage.unwrap_or(Stage::SlotScan)
    }
    pub fn advance(&mut self, target: &mut impl Target) -> Result<()> {
        ensure!(self.stage() != Stage::Failed, "creation tail failed");
        self.pending = None;
        let result = self.run(target);
        if result.is_err() {
            self.stage = Some(Stage::Failed);
        }
        result
    }
    fn set(&mut self, stage: Stage) {
        self.stage = Some(stage);
    }
    fn run(&mut self, t: &mut impl Target) -> Result<()> {
        loop {
            match self.stage() {
                Stage::SlotScan => {
                    let slot = select_member_slot(&t.member_slots()?);
                    if let Some(slot) = slot {
                        t.store_member_slot(slot)?;
                    }
                    self.slot = Some(slot);
                    // The interface notification is inside the found-slot branch.
                    self.set(if slot.is_some() {
                        Stage::SlotNotify
                    } else {
                        Stage::Metadata
                    });
                }
                Stage::SlotNotify => {
                    match t.completion_interface_present()? {
                        None => {
                            self.pending = Some("completion_interface_unknown");
                            return Ok(());
                        }
                        Some(true) => {
                            step!(self, t.notify_interface(2));
                            self.slot_notified = true;
                        }
                        Some(false) => {}
                    }
                    self.set(Stage::Metadata);
                }
                Stage::Metadata => {
                    step!(self, t.update_member_metadata());
                    self.set(Stage::ModeBranch);
                }
                Stage::ModeBranch => {
                    let (mode, alternate) = match self.mode {
                        Some(m) => m,
                        None => {
                            let m = t.session_mode()?;
                            self.mode = Some(m);
                            m
                        }
                    };
                    if mode_branch_runs(mode, alternate) {
                        step!(self, t.apply_mode_metadata());
                        self.mode_metadata = true;
                    }
                    self.set(Stage::Completion);
                }
                Stage::Completion => {
                    let present = step!(self, t.construct_completion());
                    self.completion = Some(present);
                    // A NULL object skips linkage notification and registration.
                    self.set(if present {
                        Stage::CompletionNotify
                    } else {
                        Stage::UserLink
                    });
                }
                Stage::CompletionNotify => {
                    step!(self, t.notify_completion());
                    self.set(Stage::Register);
                }
                Stage::Register => {
                    step!(self, t.register_completion());
                    self.set(Stage::UserLink);
                }
                Stage::UserLink => {
                    step!(self, t.link_user_interface());
                    self.set(Stage::UserPublish);
                }
                Stage::UserPublish => {
                    t.publish_user_player()?;
                    self.set(Stage::CanonicalUser);
                }
                Stage::CanonicalUser => {
                    self.canonical = Some(step!(self, t.publish_canonical_user()));
                    self.set(Stage::Virtual13c);
                }
                Stage::Virtual13c => {
                    step!(self, t.post_publication_virtual());
                    self.set(Stage::ModeTail);
                }
                Stage::ModeTail => {
                    let (mode, alternate) = self.mode.expect("mode read before tail");
                    if mode_branch_runs(mode, alternate) {
                        step!(self, t.apply_mode_tail());
                    }
                    self.set(Stage::Returned);
                }
                Stage::Returned | Stage::Failed => return Ok(()),
            }
        }
    }
    pub fn slot(&self) -> Option<Option<u8>> {
        self.slot
    }
    pub fn slot_notified(&self) -> bool {
        self.slot_notified
    }
    pub fn mode_metadata_applied(&self) -> bool {
        self.mode_metadata
    }
    pub fn completion_present(&self) -> Option<bool> {
        self.completion
    }
    pub fn canonical_user_found(&self) -> Option<bool> {
        self.canonical
    }
    pub fn pending(&self) -> Option<&'static str> {
        self.pending
    }
    /// The creation operation returned; the caller then sets created byte 1.
    pub fn returned(&self) -> bool {
        self.stage() == Stage::Returned
    }
    pub fn dependency(&self) -> &'static str {
        match (self.stage(), self.pending) {
            (Stage::Returned, _) => "phase21_completion_poll",
            (Stage::Failed, _) => "player_creation_publication_failed",
            (_, Some(reason)) => reason,
            _ => "player_creation_publication",
        }
    }
}

/// One local user's completion view during the phase-21 poll.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UserCompletion {
    pub user_present: bool,
    /// Completion object resolved for the user, if any.
    pub object: Option<CompletionObject>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompletionObject {
    /// Object +44 kind word.
    pub kind: u32,
    /// Object +4c interface link.
    pub interface_linked: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase21Poll {
    /// Count differs from the user count; the phase is unchanged.
    Waiting { complete: usize, users: usize },
    /// Every local user has a linked completion; per-user binding may run.
    Ready { users: usize },
}

/// Phase 21 counts users whose user, object and object+4c are all present.
/// It requires every user; zero users is trivially ready, as in the source.
pub fn poll_phase21(users: &[UserCompletion]) -> Phase21Poll {
    let complete = users
        .iter()
        .filter(|u| u.user_present && u.object.is_some_and(|o| o.interface_linked))
        .count();
    if complete == users.len() {
        Phase21Poll::Ready { users: users.len() }
    } else {
        Phase21Poll::Waiting {
            complete,
            users: users.len(),
        }
    }
}

/// Per-user binding in the phase-21 success path: the user's player is the
/// interface's owning player only for kind 4 with a linked interface; any
/// other case stores NULL (`false`).
pub fn binds_player(object: Option<CompletionObject>) -> bool {
    object.is_some_and(|o| o.kind == 4 && o.interface_linked)
}

#[cfg(test)]
mod tests;
