//! Controller-lived owners reached by the player initializer suffix.
use super::super::Attempt;
use anyhow::Result;
use ge_core::mission::player::{
    constructor::Lease,
    game_global::{Provenance, SettingsSlotRef},
};

impl Attempt {
    fn with_player_state<T>(
        &self,
        operation: impl FnOnce(&mut super::Persistent) -> Result<T>,
    ) -> Result<T> {
        self.ensure_current()?;
        let mut state = self
            .shared
            .0
            .state
            .lock()
            .map_err(|_| anyhow::anyhow!("player initializer owner lock is poisoned"))?;
        self.ensure_current()?;
        let result = operation(&mut state.player);
        self.ensure_current()?;
        result
    }
    /// 800ff660 on the controller's actual selected transform cache.
    pub(in crate::game) fn invalidate_player_selected_cache(&self) -> Result<()> {
        self.with_player_state(|player| player.transform_caches.invalidate_selected())
    }
    /// Address-taking only: the typed reference to the game owner's slot 0.
    pub(in crate::game) fn player_game_settings_slot(&self) -> Result<SettingsSlotRef> {
        self.with_player_state(|player| player.game.settings_slot(0))
    }
    pub(in crate::game) fn player_game_provenance(&self) -> Result<Provenance> {
        self.with_player_state(|player| Ok(player.game.provenance()))
    }
    /// 8012ba20 on the same retained Shared Array64 allocation.
    pub(in crate::game) fn reset_player_state_cache(&self, lease: Lease) -> Result<()> {
        self.with_player_state(|player| player.constructor.reset_player_state_cache(lease))
    }
}
