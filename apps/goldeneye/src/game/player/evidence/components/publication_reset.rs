//! Reached effects of the player's post-publication virtual.
use super::Owned;
use ge_core::mission::player::{actions, publication_reset::Stage};
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PublicationReset {
    pub stage: &'static str,
    pub level_code: Option<u32>,
    /// The level's own gun is not in this inventory; the host hands it out.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub host_gun: bool,
    pub inventory_records: usize,
    pub current_slot: Option<u8>,
    pub metadata_slot: Option<u8>,
    pub first_person_scripts: usize,
    pub first_person_controls: usize,
    pub third_person_scripts: usize,
    pub third_person_controls: usize,
    pub completion_dirty_mask: u32,
    /// Generic action of each invocation the virtual replayed to its return.
    pub replayed_actions: Vec<u32>,
}

fn name(stage: Stage) -> &'static str {
    match stage {
        Stage::Multiplayer => "multiplayer",
        Stage::ClearInventory => "clear_inventory",
        Stage::LevelCode => "level_code",
        Stage::GrantWeapon => "grant_weapon",
        Stage::GrantGadget => "grant_gadget",
        Stage::GrantDirty => "grant_dirty",
        Stage::Reselect => "reselect",
        Stage::SelectionDirty => "selection_dirty",
        Stage::FlushFirstPerson => "flush_first_person",
        Stage::FlushThirdPerson => "flush_third_person",
        Stage::ModeWord => "mode_word",
        Stage::ResetAction => "reset_action",
        Stage::ModeVirtual => "mode_virtual",
        Stage::SelectScript => "select_script",
        Stage::Returned => "returned",
        Stage::Failed => "failed",
    }
}

/// Absent until the creation cursor reaches the virtual.
pub(super) fn build(player: &Owned) -> Option<PublicationReset> {
    let completion = player.publication.as_ref()?.completion();
    let retained = &player.publication_reset;
    if retained.cursor.stage() == Stage::Multiplayer && retained.cursor.pending().is_none() {
        return None;
    }
    let inventory = player.prelude.inventory();
    Some(PublicationReset {
        stage: name(retained.cursor.stage()),
        level_code: retained.cursor.level_code(),
        host_gun: retained.cursor.host_gun(),
        inventory_records: inventory.records().len(),
        current_slot: inventory.slots().c96,
        metadata_slot: inventory.slots().c98,
        first_person_scripts: retained.first_person.scripts(),
        first_person_controls: retained.first_person.controls(),
        third_person_scripts: retained.third_person.scripts(),
        third_person_controls: retained.third_person.controls(),
        completion_dirty_mask: completion.map_or(0, |completion| completion.dirty_mask()),
        replayed_actions: {
            let returned = |state: &actions::Pending| {
                (state.stage() == actions::Stage::Returned).then(|| state.generic())
            };
            [
                retained.replay.as_ref().and_then(|o| returned(&o.state)),
                retained
                    .mode
                    .standing
                    .as_ref()
                    .and_then(|o| returned(&o.state)),
                retained
                    .mode
                    .again
                    .as_ref()
                    .and_then(|o| returned(&o.state)),
            ]
            .into_iter()
            .flatten()
            .collect()
        },
    })
}
