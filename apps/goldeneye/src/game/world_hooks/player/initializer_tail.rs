//! Controller-lived owners reached by the player initializer suffix.
use super::super::Attempt;
use anyhow::Result;
use ge_core::mission::{
    geo_files::{Association, Node, Release, Step},
    player::{
        constructor::Lease,
        game_global::{Provenance, SettingsSlotRef},
    },
};

/// The manager view reported with the initializer suffix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::game) struct GeoFilesView {
    pub level_bound: bool,
    pub level_binds: u32,
    pub nodes: Vec<Node>,
    pub not_loaded_releases: usize,
    pub associations: Vec<Association>,
    pub absent_associations: usize,
}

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
    /// The level bind's clear-all for this attempt, then the GetFile
    /// registrations it reached, in source order.
    pub(in crate::game) fn bind_geo_files_level(&self, reached: &[Node]) -> Result<()> {
        let attempt = self.identity;
        self.with_player_state(|player| player.geo_files.bind_level(attempt, reached))
    }
    /// 800e4070 ReleaseFileObject on the static manager.
    pub(in crate::game) fn release_geo_file_object(
        &self,
        file: u32,
        object: u32,
    ) -> Result<Step<Release>> {
        let attempt = self.identity;
        self.with_player_state(|player| player.geo_files.release_object(attempt, file, object))
    }
    /// 800e3480 association record for an already resolved section key.
    pub(in crate::game) fn associate_geo_file_object(
        &self,
        file: u32,
        section_key: Option<u32>,
    ) -> Result<Option<usize>> {
        let attempt = self.identity;
        self.with_player_state(|player| player.geo_files.associate(attempt, file, section_key))
    }
    pub(in crate::game) fn geo_files_view(&self) -> Result<GeoFilesView> {
        let attempt = self.identity;
        self.with_player_state(|player| {
            let m = &player.geo_files;
            Ok(GeoFilesView {
                level_bound: m.level_bind() == Some(attempt),
                level_binds: m.level_binds(),
                nodes: m.nodes().to_vec(),
                not_loaded_releases: m.not_loaded_releases(),
                associations: m.associations().to_vec(),
                absent_associations: m.absent_associations(),
            })
        })
    }
}
