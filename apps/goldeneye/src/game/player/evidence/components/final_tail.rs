//! Constructor suffix after the initializer return. Reports reached item stores
//! separately from the user string, constructor return and publication.
use super::super::super::Owned;
use anyhow::{Context, Result};
use ge_core::mission::player::{constructor::final_tail::Stage, world::World};
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FinalTail {
    pub stage: &'static str,
    pub pending_dependency: &'static str,
    pub position_stored: bool,
    pub rotation_stored: bool,
    pub dirty_clears: u8,
    pub zone_word: Option<u32>,
    pub item_zone: Option<u16>,
    pub constructor_returned: bool,
    pub state_sha256: String,
}

fn stage(stage: Stage) -> &'static str {
    match stage {
        Stage::Position => "position",
        Stage::PositionDirty => "position_dirty",
        Stage::Rotation => "rotation",
        Stage::RotationDirty => "rotation_dirty",
        Stage::Zone => "zone",
        Stage::UserString => "user_string",
        Stage::Returned => "returned",
        Stage::Failed => "failed",
    }
}

pub(super) fn build(player: &Owned, world: &World) -> Result<Option<FinalTail>> {
    let Some(tail) = &player.final_tail else {
        return Ok(None);
    };
    let at = tail.stage();
    let failed = at == Stage::Failed;
    let past = |s: Stage| !failed && at as u8 > s as u8;
    let item = world.item(player.base.item().context("final tail item absent")?)?;
    let zone_stored = past(Stage::Zone);
    let state_sha256 = super::super::words(b"ge_player_final_tail_v1\0", |mut emit| {
        emit(at as u32);
        emit(u32::from(tail.zone_word().is_some()));
        emit(tail.zone_word().unwrap_or(0));
        item.visit_state_words(&mut emit);
    });
    Ok(Some(FinalTail {
        stage: stage(at),
        pending_dependency: tail.dependency(),
        position_stored: past(Stage::Position),
        rotation_stored: past(Stage::Rotation),
        dirty_clears: u8::from(past(Stage::PositionDirty)) + u8::from(past(Stage::RotationDirty)),
        zone_word: tail.zone_word(),
        item_zone: zone_stored.then(|| item.zone()),
        constructor_returned: tail.constructor_returned(),
        state_sha256,
    }))
}
