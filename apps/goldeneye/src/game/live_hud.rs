//! The mission worker's text HUD: the hint panel and the notice list.
//!
//! Callers feed tokens in source order (`show_hint`, `hide_hint`, `notice`)
//! and advance the HUD once per in-mission frame. The rules live in
//! `ge_core::hud`; text and glyph placement live in `crate::hud`. This owner
//! never pauses the mission or reads a device: `show_hint` returns the pause
//! request and `advance` takes the continue input.
//!
//! The panel's sprite elements and the button highlight are counted, not
//! presented. The reveal sound waits for the caller to take it.
use std::collections::BTreeSet;

use anyhow::{Context, Result};
use ge_assets::{
    mission::tutorial_hints::{Budget, HintSheet},
    resource::GameAssets,
};
use ge_core::hud::{
    hints::{
        HintOwner, HintPanel, HintRow, HintSource, HintTable, ShowOutcome, SuppressedElements,
        UpdateInputs, VariantInputs, layout, select_variant,
    },
    notices::NoticeQueue,
};
use ge_core::input::{ControlDevice, PresetIndices, select_preset};
use ge_render::frontend::Layer;
use serde::Serialize;

use crate::hud::{CANVAS, HudAssets, HudLayers};

pub(crate) mod probe;
pub(super) mod stage;

/// Host bounds, not source limits.
const MAXIMUM_ROWS: usize = 4096;
const CHAIN_BUDGET: usize = 256;
const MAXIMUM_NOTICES: usize = 64;

/// Raw player and user state the native HUD reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Player {
    pub owner: HintOwner,
    /// User bytes +0x136 and +0x137, which select the body text.
    pub user_bytes: [u8; 2],
}

impl Player {
    /// Before a player exists the native request refuses every hint.
    pub const ABSENT: Self = Self {
        owner: HintOwner::Absent,
        user_bytes: [0; 2],
    };
}

/// One frame's inputs.
#[derive(Debug, Clone, Copy)]
pub(super) struct Inputs {
    pub player: Player,
    pub device: ControlDevice,
    pub continue_requested: bool,
    pub seconds: f32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct Evidence {
    /// The hint table, text and fonts loaded. Otherwise nothing is drawn.
    pub available: bool,
    pub hint_rows: usize,
    pub hints_requested: u64,
    pub hints_shown: u64,
    pub notices: u64,
    pub notices_refused: u64,
    pub panel_visible: bool,
    pub glyph_layers: usize,
    /// Distinct tokens whose text lookup returned nothing.
    pub missing_text: BTreeSet<u32>,
    /// Panel sprites the latest frame asked for but the host cannot draw; a plain
    /// backing stands in for the backdrop.
    pub undrawn_panel_sprites: usize,
    /// Starts and stops of the notice reveal sound.
    pub sound_requests: u64,
}

pub(super) struct LiveHud {
    sounds: Vec<ge_core::hud::notices::SoundEvent>,
    assets: HudAssets,
    table: HintTable,
    panel: HintPanel,
    notices: NoticeQueue,
    elements: SuppressedElements,
    player: Player,
    device: ControlDevice,
    evidence: Evidence,
}

/// The controller-dependent body text. The controller-kind query (Nunchuk,
/// Classic or another attachment) has no reconstructed producer, so the host
/// passes 0, which the selector treats as none of the kinds it knows.
fn variant(player: Player, device: ControlDevice) -> u8 {
    select_variant(VariantInputs {
        slot_test: device == ControlDevice::GameCube,
        user_byte_136: player.user_bytes[0] as i8,
        user_byte_137: player.user_bytes[1],
        binding_token: select_preset(device, PresetIndices::PROFILE_DEFAULT, false).key,
        controller_kind: 0,
    })
}

impl LiveHud {
    pub fn load(assets: &mut GameAssets) -> Result<Self> {
        let sheet = HintSheet::read(
            &assets.load_edb("o_tutorial.edb")?,
            Budget { rows: MAXIMUM_ROWS },
        )?;
        let rows: Vec<HintRow> = sheet
            .rows()
            .iter()
            .map(|row| HintRow {
                key: row.key,
                title_text_raw: row.title_text_raw,
                body_text_raw: row.body_text_raw,
                picture_raw: row.picture_raw,
                icon_raw: row.icon_raw,
                next_hint_raw: row.next_hint_raw,
                flags_raw: row.flags_raw,
            })
            .collect();
        Ok(Self::new(HudAssets::load(assets)?, &rows))
    }

    fn new(assets: HudAssets, rows: &[HintRow]) -> Self {
        let mut table = HintTable::new();
        table.load(HintSource::Rows(rows));
        Self {
            sounds: Vec::new(),
            evidence: Evidence {
                available: true,
                hint_rows: table.rows().len(),
                ..Evidence::default()
            },
            assets,
            table,
            panel: HintPanel::new(),
            notices: NoticeQueue::new(),
            // The two gameplay HUD elements a blocking hint hides are not
            // reconstructed, so there is nothing visible to suppress.
            elements: SuppressedElements {
                b98_visible: false,
                e264_visible: false,
            },
            player: Player::ABSENT,
            device: ControlDevice::Remote,
        }
    }

    /// Refresh the player state that requests in the coming frame consult.
    pub fn bind_player(&mut self, player: Player, device: ControlDevice) {
        self.player = player;
        self.device = device;
    }

    /// The caller owns the pause a blocking hint asks for.
    pub fn show_hint(&mut self, token: u32) -> Result<ShowOutcome> {
        self.evidence.hints_requested += 1;
        let outcome = self.panel.show(
            &self.table,
            token,
            variant(self.player, self.device),
            self.player.owner,
            CHAIN_BUDGET,
        )?;
        self.evidence.hints_shown += u64::from(outcome.shown());
        Ok(outcome)
    }

    /// True when the panel closed, which always releases the pause owner.
    pub fn hide_hint(&mut self, token: u32) -> bool {
        self.panel.hide(&self.table, token)
    }

    pub fn notice(&mut self, token: u32) -> Result<()> {
        self.notice_with(token, "")
    }

    /// A notice whose text is followed by `suffix`.
    pub fn notice_with(&mut self, token: u32, suffix: &str) -> Result<()> {
        if self.notices.items().len() >= MAXIMUM_NOTICES {
            self.evidence.notices_refused += 1;
            return Ok(());
        }
        let mut text = self.assets.text(token)?;
        if let Some(text) = &mut text {
            text.extend(suffix.encode_utf16());
        }
        // The HUD's reduced-scale word has no reconstructed producer.
        self.notices.push(token, text, false, MAXIMUM_NOTICES)?;
        self.evidence.notices += 1;
        Ok(())
    }

    /// A hint that waits for the continue input is up.
    pub fn blocking_active(&self) -> bool {
        self.panel.blocking_active(&self.table)
    }

    /// Key of the sorted row at `index`, for developer probes.
    pub fn hint_key(&self, index: usize) -> Option<u32> {
        self.table.row(index).map(|row| row.key)
    }

    /// One in-mission frame: the player update, then the draw-time pass.
    /// Returns the update's effects and this frame's layers.
    pub fn advance(
        &mut self,
        inputs: Inputs,
    ) -> Result<(ge_core::hud::hints::UpdateEffects, Vec<Layer>)> {
        self.bind_player(inputs.player, inputs.device);
        let variant = variant(inputs.player, inputs.device);
        let effects = self.panel.update(
            &self.table,
            UpdateInputs {
                owner: inputs.player.owner,
                variant,
                continue_requested: inputs.continue_requested,
                highlight_available: false,
            },
            &mut self.elements,
            CHAIN_BUDGET,
        )?;
        let assets = &self.assets;
        let sounds = self
            .notices
            .frame(
                self.panel.notices_suppressed,
                CANVAS,
                inputs.seconds,
                |item| assets.measure(item),
            )
            .sounds;
        self.evidence.sound_requests += sounds.len() as u64;
        self.sounds.extend(sounds);

        self.panel.animate(inputs.seconds);
        let frame = layout(&self.panel, &self.table, variant, false)
            .context("laying out the hint panel")?;
        let mut layers = Vec::new();
        // An active panel stops the list's update; its items are not drawn.
        if !self.panel.notices_suppressed {
            let notices = self.assets.notice_layers(self.notices.items());
            self.take(notices, &mut layers);
        }
        let panel = self.assets.panel_layers(&frame, false)?;
        self.evidence.panel_visible = !frame.texts.is_empty();
        self.evidence.undrawn_panel_sprites = panel.undrawn_elements;
        self.take(panel, &mut layers);
        self.evidence.glyph_layers = layers.len();
        Ok((effects, layers))
    }

    pub fn take_sounds(&mut self) -> Vec<ge_core::hud::notices::SoundEvent> {
        std::mem::take(&mut self.sounds)
    }

    fn take(&mut self, drawn: HudLayers, layers: &mut Vec<Layer>) {
        self.evidence.missing_text.extend(drawn.missing_text);
        layers.extend(drawn.layers);
    }

    pub fn evidence(&self) -> &Evidence {
        &self.evidence
    }
}

#[cfg(test)]
#[path = "tests/live_hud.rs"]
mod tests;
