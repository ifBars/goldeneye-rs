//! The initializer suffix after preload. Reports reached source operations
//! separately from manager, publication or player readiness.
use super::super::super::Owned;
use crate::game::world_hooks::GeoFilesView;
use anyhow::{Context, Result, ensure};
use ge_core::mission::player::{
    constructor::initializer_tail::{PredicateOutcome, PredicateRead, Stage},
    game_global::Provenance,
    world::World,
};
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GameBinding {
    pub owner: u64,
    pub epoch: u64,
    pub slot: u8,
    pub provenance: &'static str,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Selection {
    pub count: Option<u32>,
    pub drawn: bool,
    pub index: Option<u32>,
    pub start: Option<u32>,
    pub key_known: bool,
    pub stored: bool,
    pub associated: bool,
}
/// The static geo-file manager as the suffix left it. Node identities only;
/// load state and section records are not modelled.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GeoFiles {
    pub level_bound: bool,
    pub level_binds: u32,
    pub registered_files: Vec<u32>,
    pub player_file_registered: bool,
    pub not_loaded_releases: usize,
    pub associations: usize,
    pub absent_associations: usize,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InitializerTail {
    pub stage: &'static str,
    pub pending_dependency: &'static str,
    pub predicate_reads: Vec<&'static str>,
    pub predicate_low_byte: Option<u8>,
    pub d08_written: bool,
    pub game_binding: Option<GameBinding>,
    pub state_cache_known_bytes: usize,
    pub physics_present: Option<bool>,
    pub physics_flags: Option<u16>,
    pub vectors_written: usize,
    pub markers_written: usize,
    pub manager_requests_returned: usize,
    pub geo_files: Option<GeoFiles>,
    pub selections: Vec<Selection>,
    pub item_final: Option<[u8; 2]>,
    pub initializer_return: Option<u32>,
    pub failure: bool,
    pub state_sha256: String,
}

fn stage(stage: Stage) -> &'static str {
    match stage {
        Stage::ValidityClear => "validity_clear",
        Stage::Predicate => "predicate",
        Stage::GameBinding => "game_binding",
        Stage::StateCache => "state_cache",
        Stage::Base1bc => "base_1bc",
        Stage::Physics => "physics",
        Stage::Vectors => "vectors",
        Stage::Markers => "markers",
        Stage::ManagerRequests => "manager_requests",
        Stage::Selections => "selections",
        Stage::FinalItem => "final_item",
        Stage::Returned => "returned",
        Stage::Failed => "failed",
    }
}

pub(super) fn build(
    player: &Owned,
    world: &World,
    state_cache_known_bytes: usize,
    provenance: Option<Provenance>,
    geo_files: Option<GeoFilesView>,
) -> Result<Option<InitializerTail>> {
    let Some(tail) = &player.initializer_tail else {
        return Ok(None);
    };
    ensure!(
        player
            .preload
            .as_ref()
            .is_some_and(|p| p.state.helper_returned()),
        "initializer suffix precedes the actual preload helper return"
    );
    let (predicate_reads, predicate_low_byte) = match tail.predicate() {
        None => (Vec::new(), None),
        Some(PredicateOutcome::Unknown { reads }) => (reads.iter().map(read).collect(), None),
        Some(PredicateOutcome::Returned { low_byte, reads }) => {
            (reads.iter().map(read).collect(), Some(*low_byte))
        }
    };
    let game_binding = match player.base.game_settings() {
        None => None,
        Some(reference) => Some(GameBinding {
            owner: reference.owner().get(),
            epoch: reference.epoch(),
            slot: reference.slot(),
            provenance: match provenance.context("game owner provenance absent")? {
                Provenance::SourceBootState15 => "source_boot_state_15",
                Provenance::HostReconstructed => "host_reconstructed",
            },
        }),
    };
    let item = world.item(player.base.item().context("initializer item absent")?)?;
    let physics = player.virtual_init.physics();
    let selections = tail
        .selections()
        .iter()
        .map(|s| Selection {
            count: s.count,
            drawn: s.draw.is_some(),
            index: s.index,
            start: s.start,
            key_known: s.key.is_some(),
            stored: s.stored,
            associated: s.associated,
        })
        .collect();
    let state_sha256 = super::super::words(b"ge_player_initializer_tail_v1\0", |mut emit| {
        tail.visit_state_words(&mut emit);
        player.base.visit_state_words(&mut emit);
        player.reset.visit_state_words(&mut emit);
        item.visit_state_words(&mut emit);
        if let Some(physics) = physics {
            physics.visit_state_words(&mut emit);
        }
    });
    Ok(Some(InitializerTail {
        stage: stage(tail.stage()),
        pending_dependency: tail.dependency(),
        predicate_reads,
        predicate_low_byte,
        d08_written: tail.d08_written(),
        game_binding,
        state_cache_known_bytes,
        physics_present: tail.physics_present(),
        physics_flags: physics.and_then(|p| p.half(0x8)),
        vectors_written: tail.vectors_written(),
        markers_written: tail.markers_written(),
        manager_requests_returned: tail.requested_keys().len(),
        geo_files: geo_files.filter(|g| g.level_bound).map(|g| GeoFiles {
            level_bound: g.level_bound,
            level_binds: g.level_binds,
            player_file_registered: g
                .nodes
                .iter()
                .any(|n| n.file == ge_core::mission::geo_files::PLAYER_FILE),
            registered_files: g.nodes.iter().map(|n| n.file).collect(),
            not_loaded_releases: g.not_loaded_releases,
            associations: g.associations.len(),
            absent_associations: g.absent_associations,
        }),
        selections,
        item_final: item.initializer_final(),
        initializer_return: tail.initializer_return(),
        failure: tail.failure().is_some(),
        state_sha256,
    }))
}

fn read(read: &PredicateRead) -> &'static str {
    match read {
        PredicateRead::Byte5e4(_) => "byte_5e4",
        PredicateRead::Word1024(_) => "word_1024",
        PredicateRead::ByteBd9(_) => "byte_bd9",
        PredicateRead::Word710(_) => "word_710",
        PredicateRead::ByteD24(_) => "byte_d24",
    }
}
