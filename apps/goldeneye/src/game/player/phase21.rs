//! Loader phase 21 on the published player. The gate, completion poll, user
//! binding and item link read the retained owners. The user snapshot refresh
//! (801c82f0 and its four siblings) has no provider, so the cursor stops at the
//! first one; nothing after it runs.
use super::Owned;
use anyhow::{Context, Result, bail, ensure};
use ge_core::mission::{
    player::identity::{CompletionId, ItemId, PlayerId},
    session::{
        Session,
        local_users::State,
        player_load::{
            phase21::{Advance, Phase21, SnapshotRefresh, Step, Target},
            publication::{CompletionObject, OwnedCompletion, UserCompletion},
        },
    },
};

#[derive(Default)]
pub(super) struct Retained {
    pub cursor: Phase21,
    /// The user+34 store: the player's own EXItem.
    pub user_item: Option<ItemId>,
    pub pending: Option<&'static str>,
}

impl Owned {
    /// The creation operation has returned and the caller stored the created
    /// byte.
    pub(super) fn created(&self) -> bool {
        self.publication
            .as_ref()
            .is_some_and(|prefix| prefix.cursor().returned())
    }

    /// One poll of loader case 21 for the returned creation operation.
    pub fn advance_phase21(&mut self, session: &Session) -> Result<()> {
        if !self.created() {
            return Ok(());
        }
        ensure!(self.phase21.is_none(), "phase21 poll replays");
        let mut owners = Owners {
            session,
            player: self.base.player(),
            item: self.base.item(),
            backlink: self.base.completion(),
            completion: self.publication.as_ref().and_then(|p| p.completion()),
            user_item: None,
        };
        let mut cursor = Phase21::new();
        let pending = match cursor.advance(&mut owners)? {
            Advance::Waiting { .. } => "phase21_completion_poll",
            Advance::Pending(reason) => reason,
            Advance::QueuePhase22 => "loader_phase22",
        };
        self.phase21 = Some(Retained {
            cursor,
            user_item: owners.user_item,
            pending: Some(pending),
        });
        Ok(())
    }
}

struct Owners<'a> {
    session: &'a Session,
    player: PlayerId,
    item: Option<ItemId>,
    backlink: Option<CompletionId>,
    completion: Option<OwnedCompletion>,
    user_item: Option<ItemId>,
}

impl Owners<'_> {
    fn user_completion(&self, user: usize) -> Result<UserCompletion> {
        ensure!(user == 0, "phase21 local user is absent");
        let managers = self.session.managers().context("phase21 manager absent")?;
        let object = match managers.user_completion {
            None => None,
            Some(id) => {
                let object = self
                    .completion
                    .filter(|object| object.id() == id)
                    .context("phase21 linked completion has no owner")?;
                Some(CompletionObject {
                    kind: object.kind(),
                    interface_linked: self.backlink == Some(id),
                })
            }
        };
        Ok(UserCompletion {
            user_present: true,
            object,
        })
    }
}

fn refresh_name(call: SnapshotRefresh) -> &'static str {
    match call {
        SnapshotRefresh::At801c82f0 => "phase21_user_snapshot_801c82f0",
        SnapshotRefresh::At801cd900 => "phase21_user_snapshot_801cd900",
        SnapshotRefresh::At801cdaa0 => "phase21_user_snapshot_801cdaa0",
        SnapshotRefresh::At801cdc30 => "phase21_user_snapshot_801cdc30",
        SnapshotRefresh::At801cde70 => "phase21_user_snapshot_801cde70",
    }
}

/// Providers past the snapshot refresh are not reconstructed. The cursor cannot
/// reach them while the refresh is pending.
fn unreached<T>() -> Result<T> {
    bail!("phase21 provider past the user snapshot refresh is not reconstructed")
}

impl Target for Owners<'_> {
    fn phase_resource_word(&mut self) -> Result<u32> {
        // 8000c10c copies the current level word into the gate at level load.
        Ok(self.session.request().level_hash())
    }
    fn user_completions(&mut self) -> Result<Vec<UserCompletion>> {
        Ok(vec![self.user_completion(0)?])
    }
    fn binding_resource_word(&mut self) -> Result<u32> {
        Ok(self.session.request().level_hash())
    }
    fn user_count(&mut self) -> Result<usize> {
        let managers = self.session.managers().context("phase21 manager absent")?;
        Ok(usize::try_from(managers.local_user_count)?)
    }
    fn resolve_completion(&mut self, user: usize) -> Result<UserCompletion> {
        self.user_completion(user)
    }
    fn store_user_player(&mut self, user: usize, bound: bool) -> Result<()> {
        // Publication already stored the same player through user+38.
        let managers = self.session.managers().context("phase21 manager absent")?;
        ensure!(
            user == 0
                && bound
                && managers.user.player_association.state() == State::Bound(self.player),
            "phase21 user player differs from publication"
        );
        Ok(())
    }
    fn link_user_item(&mut self, user: usize) -> Result<bool> {
        ensure!(user == 0, "phase21 local user is absent");
        self.user_item = self.item;
        Ok(self.user_item.is_some())
    }
    fn refresh_snapshot(&mut self, _: usize, call: SnapshotRefresh) -> Result<Step<bool>> {
        Ok(Step::Pending(refresh_name(call)))
    }
    fn session_mode(&mut self) -> Result<u32> {
        Ok(self.session.mode())
    }
    fn network_join_active(&mut self) -> Result<bool> {
        unreached()
    }
    fn clear_snapshot_tail(&mut self, _: usize) -> Result<()> {
        unreached()
    }
    fn link_player_tuning(&mut self, _: usize) -> Result<()> {
        unreached()
    }
    fn user_item_position(&mut self, _: usize) -> Result<[f32; 4]> {
        unreached()
    }
    fn startpoint_positions(&mut self) -> Result<Vec<[f32; 4]>> {
        unreached()
    }
    fn attach_startpoint(&mut self, _: usize, _: usize) -> Result<()> {
        unreached()
    }
    fn startpoint_attached(&mut self, _: usize, _: usize) -> Result<Step<()>> {
        unreached()
    }
    fn set_camera_creation_flag(&mut self, _: usize, _: bool) -> Result<()> {
        unreached()
    }
    fn create_camera_item(&mut self, _: usize) -> Result<Step<bool>> {
        unreached()
    }
    fn store_user_camera(&mut self, _: usize, _: bool) -> Result<()> {
        unreached()
    }
    fn register_camera(&mut self, _: usize) -> Result<Step<()>> {
        unreached()
    }
    fn ensure_camera_physics(&mut self, _: usize) -> Result<Step<()>> {
        unreached()
    }
    fn set_camera_mode_zero(&mut self, _: usize) -> Result<Step<()>> {
        unreached()
    }
    fn restore_byte_set(&mut self) -> Result<bool> {
        unreached()
    }
    fn call_800caf40(&mut self) -> Result<Step<()>> {
        unreached()
    }
    fn game_byte_646(&mut self) -> Result<u8> {
        unreached()
    }
    fn call_80009a40(&mut self) -> Result<Step<()>> {
        unreached()
    }
    fn lookup_801ad470(&mut self) -> Result<bool> {
        unreached()
    }
    fn call_80170c90(&mut self) -> Result<Step<()>> {
        unreached()
    }
    fn render_view_rect_words(&mut self) -> Result<Option<[i32; 4]>> {
        unreached()
    }
    fn configure_listener(&mut self) -> Result<Step<()>> {
        unreached()
    }
    fn store_game_view_defaults(&mut self) -> Result<()> {
        unreached()
    }
    fn configure_game_view(&mut self, _: [f32; 4]) -> Result<Step<()>> {
        unreached()
    }
    fn copy_loader_scalars(&mut self) -> Result<()> {
        unreached()
    }
    fn render_view_virtual(&mut self) -> Result<Step<()>> {
        unreached()
    }
    fn register_world_view(&mut self) -> Result<Step<()>> {
        unreached()
    }
    fn finish_view_registration(&mut self) -> Result<Step<()>> {
        unreached()
    }
    fn camera_handler_present(&mut self, _: usize) -> Result<bool> {
        unreached()
    }
    fn update_camera(&mut self, _: usize) -> Result<Step<()>> {
        unreached()
    }
    fn clear_restore_byte(&mut self) -> Result<()> {
        unreached()
    }
    fn manager_14_present(&mut self) -> Result<bool> {
        unreached()
    }
    fn set_owner_flag_200(&mut self) -> Result<Step<()>> {
        unreached()
    }
}
