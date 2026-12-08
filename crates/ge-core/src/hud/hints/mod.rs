//! Tutorial hint table, variant selection and hint panel rules.
//!
//! The native catalog loader copies 0x68-byte rows from sheet `1400004e` of
//! resource `01090054` into a key-sorted table. A hint request finds its row,
//! selects one of twenty body tokens from player/controller state, and drives a
//! panel with a fade, a shown-time clock and a delayed prompt ramp. Rows with
//! flag bit 0 clear are blocking: they request a pause, hide two HUD elements
//! and wait for a continue input before chaining to their follow-up hint.
//!
//! The pause owner, the continue input, the owner-mode value and the variant
//! inputs are supplied by the caller as raw values; their native sources are
//! outside this module and partly unverified.
mod layout;
mod panel;
mod table;
mod variant;

pub use layout::{ElementUpdate, PROMPT_TEXT_TOKEN, PanelElement, PanelFrame, Visibility, layout};
pub use panel::{
    HintOwner, HintPanel, ShowOutcome, SuppressedElements, UpdateEffects, UpdateInputs,
    WORK_HIDDEN_264, WORK_HIDDEN_B98, WORK_PICTURE_SET, WORK_SUPPRESSED,
};
pub use table::{
    HINT_BODY_TOKENS, HintDiagnostic, HintLoadOutcome, HintRow, HintSource, HintTable, ICON_PREFIX,
    TEXT_PREFIX,
};
pub use variant::{VariantInputs, select_variant};
