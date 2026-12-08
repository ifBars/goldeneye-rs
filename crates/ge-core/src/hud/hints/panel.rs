use super::table::{HINT_BODY_TOKENS, HintTable, TEXT_PREFIX};
use crate::mission::objectives::{HINT_PREFIX, typed_token};
use anyhow::{Result, ensure};

/// Work flag: the picture element received this row's selector.
pub const WORK_PICTURE_SET: u8 = 1;
/// Work flag: the two HUD elements were captured and hidden.
pub const WORK_SUPPRESSED: u8 = 2;
/// Work flag: element `+0xb98` was visible before suppression.
pub const WORK_HIDDEN_B98: u8 = 4;
/// Work flag: element `+0x264` was visible before suppression.
pub const WORK_HIDDEN_264: u8 = 8;

const FADE_FLOOR: f32 = f32::from_bits(0x3a83_126f);
const CONTINUE_AFTER: f32 = 1.0;
const PROMPT_AFTER: f32 = 0.75;
const RAMP_RATE: f32 = 2.0;

/// The user object the native request consults through its player handle.
/// `mode_raw` is its word at `+0x704`; mode 5 refuses and cancels hints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HintOwner {
    Absent,
    Present { mode_raw: u32 },
}

impl HintOwner {
    const fn refuses(self) -> bool {
        matches!(self, Self::Absent | Self::Present { mode_raw: 5 })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShowOutcome {
    /// The panel now shows `row`; blocking rows also request a pause.
    Shown {
        row: usize,
        pause_requested: bool,
    },
    NotShown,
    /// A follow-up chain exceeded the host step budget (the native code has
    /// no cycle guard).
    ChainBudgetExceeded,
}

impl ShowOutcome {
    pub const fn shown(self) -> bool {
        matches!(self, Self::Shown { .. })
    }
}

/// Raw per-frame inputs for the native update.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpdateInputs {
    pub owner: HintOwner,
    /// Variant used if the continue path chains to a follow-up hint.
    pub variant: u8,
    /// Native continue query; consulted only when the gate is reached.
    pub continue_requested: bool,
    /// Combined native highlight availability checks.
    pub highlight_available: bool,
}

/// Visible bits of the two HUD elements a blocking hint suppresses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SuppressedElements {
    pub b98_visible: bool,
    pub e264_visible: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct UpdateEffects {
    /// Picture selector applied to the panel picture element.
    pub picture: Option<u32>,
    /// Button highlight request: bit mask and the row's highlight flag.
    pub highlight: Option<(u32, bool)>,
    /// The pause/freeze owner was told to release.
    pub pause_released: bool,
    /// A follow-up hint was shown by the continue path.
    pub chained: Option<ShowOutcome>,
    /// The native input-consume call ran after a continue.
    pub input_consumed: bool,
}

/// Player-owned hint state. Field comments name native player offsets.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct HintPanel {
    /// `+0x2523`.
    pub active: bool,
    /// `+0x2524`.
    pub work_flags: u8,
    /// `+0x2528`: panel alpha in 0..=1.
    pub alpha: f32,
    /// `+0x252c`: seconds since the current row was shown.
    pub shown: f32,
    /// `+0x2530`: prompt ramp, unclamped.
    pub prompt: f32,
    /// `+0x2534`: current row index.
    pub row: Option<usize>,
    /// `+0x1a3c`: suppresses the HUD notice list while set.
    pub notices_suppressed: bool,
}

impl HintPanel {
    pub fn new() -> Self {
        Self::default()
    }

    /// Native request: find the row, admit its variant text, or walk the
    /// follow-up chain when the text is not admitted.
    pub fn show(
        &mut self,
        table: &HintTable,
        token: u32,
        variant: u8,
        owner: HintOwner,
        chain_budget: usize,
    ) -> Result<ShowOutcome> {
        let mut steps = 0;
        self.show_inner(table, token, variant, owner, chain_budget, &mut steps)
    }

    fn show_inner(
        &mut self,
        table: &HintTable,
        token: u32,
        variant: u8,
        owner: HintOwner,
        budget: usize,
        steps: &mut usize,
    ) -> Result<ShowOutcome> {
        ensure!(
            usize::from(variant) < HINT_BODY_TOKENS,
            "hint variant outside the native body table"
        );
        *steps += 1;
        if *steps > budget {
            return Ok(ShowOutcome::ChainBudgetExceeded);
        }
        let Some(index) = table.find(token) else {
            return Ok(ShowOutcome::NotShown);
        };
        let row = table.rows()[index];
        if typed_token(row.body_text_raw[usize::from(variant)], TEXT_PREFIX) != 0 {
            if owner.refuses() {
                return Ok(ShowOutcome::NotShown);
            }
            self.active = true;
            self.shown = 0.;
            self.prompt = 0.;
            self.work_flags = 0;
            self.row = Some(index);
            return Ok(ShowOutcome::Shown {
                row: index,
                pause_requested: !row.compact(),
            });
        }
        self.follow(table, row.next_hint_raw, variant, owner, budget, steps)
    }

    fn follow(
        &mut self,
        table: &HintTable,
        mut next: u32,
        variant: u8,
        owner: HintOwner,
        budget: usize,
        steps: &mut usize,
    ) -> Result<ShowOutcome> {
        loop {
            if typed_token(next, HINT_PREFIX) == 0 {
                return Ok(ShowOutcome::NotShown);
            }
            match self.show_inner(table, next, variant, owner, budget, steps)? {
                ShowOutcome::NotShown => {}
                other => return Ok(other),
            }
            let Some(index) = table.find(next) else {
                return Ok(ShowOutcome::NotShown);
            };
            next = table.rows()[index].next_hint_raw;
            *steps += 1;
            if *steps > budget {
                return Ok(ShowOutcome::ChainBudgetExceeded);
            }
        }
    }

    /// Native hide: only the current row's raw key deactivates the panel. A
    /// match always releases the pause owner, even for compact rows.
    pub fn hide(&mut self, table: &HintTable, token: u32) -> bool {
        let matches = self
            .row
            .and_then(|index| table.row(index))
            .is_some_and(|row| row.key == token);
        if matches {
            self.active = false;
        }
        matches
    }

    /// Native query: an active blocking hint.
    pub fn blocking_active(&self, table: &HintTable) -> bool {
        self.active
            && self
                .row
                .and_then(|index| table.row(index))
                .is_some_and(|row| !row.compact())
    }

    /// Native per-player update. The chain budget bounds follow-up walks.
    pub fn update(
        &mut self,
        table: &HintTable,
        inputs: UpdateInputs,
        elements: &mut SuppressedElements,
        chain_budget: usize,
    ) -> Result<UpdateEffects> {
        let mut effects = UpdateEffects::default();
        let row = self.row.and_then(|index| table.row(index)).copied();
        if self.alpha > FADE_FLOOR
            && let Some(row) = row
            && !row.compact()
        {
            if self.work_flags & WORK_PICTURE_SET == 0 {
                effects.picture = Some(row.picture_raw);
                self.work_flags |= WORK_PICTURE_SET;
            }
            if self.work_flags & WORK_SUPPRESSED == 0 {
                self.work_flags &= !WORK_HIDDEN_B98;
                if elements.b98_visible {
                    self.work_flags |= WORK_HIDDEN_B98;
                    elements.b98_visible = false;
                }
                self.work_flags &= !WORK_HIDDEN_264;
                if elements.e264_visible {
                    self.work_flags |= WORK_HIDDEN_264;
                    elements.e264_visible = false;
                }
                self.work_flags |= WORK_SUPPRESSED;
            }
            let icon = row.icon();
            if icon != 0 && inputs.highlight_available {
                // Native `slw`: six shift bits, and shifts of 32 or more give zero.
                let shift = ((icon & 0xffff) - 1) & 0x3f;
                let mask = if shift < 32 { 1_u32 << shift } else { 0 };
                effects.highlight = Some((mask, row.highlight_flag()));
            }
        }
        if !self.active {
            self.notices_suppressed = false;
            return Ok(effects);
        }
        self.notices_suppressed = true;
        if matches!(inputs.owner, HintOwner::Present { mode_raw: 5 }) {
            self.active = false;
            effects.pause_released = true;
        }
        let Some(row) = row else {
            return Ok(effects);
        };
        if row.compact() || self.shown <= CONTINUE_AFTER || !inputs.continue_requested {
            return Ok(effects);
        }
        if self.work_flags & WORK_HIDDEN_B98 != 0 {
            elements.b98_visible = true;
            self.work_flags &= !WORK_HIDDEN_B98;
        }
        if self.work_flags & WORK_HIDDEN_264 != 0 {
            elements.e264_visible = true;
            self.work_flags &= !WORK_HIDDEN_264;
        }
        let mut steps = 0;
        let chained = self.follow(
            table,
            row.next_hint_raw,
            inputs.variant,
            inputs.owner,
            chain_budget,
            &mut steps,
        )?;
        if !chained.shown() {
            self.active = false;
            effects.pause_released = true;
        }
        effects.chained = Some(chained);
        effects.input_consumed = true;
        Ok(effects)
    }

    /// Native draw-time ramp, run before layout each drawn frame.
    pub fn animate(&mut self, dt: f32) {
        if self.active {
            self.alpha = (self.alpha + RAMP_RATE * dt).clamp(0., 1.);
            self.shown += dt;
            if self.shown > PROMPT_AFTER {
                self.prompt += RAMP_RATE * dt;
            }
        } else {
            self.alpha = (self.alpha - RAMP_RATE * dt).clamp(0., 1.);
        }
    }

    pub(super) const fn visible(&self) -> bool {
        self.alpha > FADE_FLOOR
    }
}
