//! Reached HUD sprite mutations, separate from asset loading and drawing.
//!
//! `801a3ff0` stores position and marks bit 2. `801a4380` seeks the
//! bound animation before changing bit 0. No constructor, texture lookup,
//! animation evaluation or quad geometry is implied by this partial state.
use super::hints::{ElementUpdate, Visibility};

pub const VISIBLE: u32 = 2;
pub const POSITION_SET: u32 = 4;

/// Fields supplied by the actual retained sprite owner; no fabricated defaults.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpriteState {
    pub flags: u32,
    pub color: [u8; 4],
    pub position: [f32; 2],
}

/// The two null checks in the selector remain distinct from unknown bindings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AnimationBinding {
    Unknown,
    NoObject,
    NoAnimation,
    /// Sprite `+0x10`, read only for a nonzero selector.
    Bound {
        divisor: f32,
    },
}

/// Raw virtual slot selected by the caller's final byte, not a texture index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeekMethod {
    Slot28,
    Slot2c,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SeekRequest {
    pub position: f32,
    pub method: SeekMethod,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeekOutcome {
    PendingBinding,
    SkippedNoObject,
    SkippedNoAnimation,
    Applied,
}

impl SpriteState {
    pub fn visible(&self) -> bool {
        self.flags & VISIBLE != 0
    }

    pub fn set_visible(&mut self, visible: bool) {
        self.flags = (self.flags & !VISIBLE) | if visible { VISIBLE } else { 0 };
    }

    pub fn set_position(&mut self, position: [f32; 2]) {
        self.position = position;
        self.flags |= POSITION_SET;
    }

    /// Apply one layout write to its already selected owner. The caller maps
    /// `update.element` to that owner and preserves the frame's write order.
    pub fn apply_panel_update(&mut self, update: &ElementUpdate) {
        if let Some(alpha) = update.alpha {
            self.color = [255, 255, 255, alpha];
        }
        self.flags |= update.flags_or;
        if let Some(position) = update.position {
            self.set_position(position);
        }
        match update.visibility {
            Visibility::Show => self.set_visible(true),
            Visibility::Hide => self.set_visible(false),
            Visibility::Unchanged => {}
        }
    }

    /// Source selector helper. A failed host callback leaves flags unchanged;
    /// it must retain its own partial effects. Bytes are tested for nonzero,
    /// including values with the high bit set. Division is not clamped: zero
    /// selectors skip it, while nonzero selectors preserve IEEE results.
    pub fn select<E>(
        &mut self,
        binding: AnimationBinding,
        selector: u32,
        playback_byte: u8,
        method_byte: u8,
        seek: impl FnOnce(SeekRequest) -> Result<(), E>,
    ) -> Result<SeekOutcome, E> {
        let divisor = match binding {
            AnimationBinding::Unknown => return Ok(SeekOutcome::PendingBinding),
            AnimationBinding::NoObject => return Ok(SeekOutcome::SkippedNoObject),
            AnimationBinding::NoAnimation => return Ok(SeekOutcome::SkippedNoAnimation),
            AnimationBinding::Bound { divisor } => divisor,
        };
        let position = if selector == 0 {
            0.0
        } else {
            selector as f32 / divisor
        };
        seek(SeekRequest {
            position,
            method: if method_byte == 0 {
                SeekMethod::Slot28
            } else {
                SeekMethod::Slot2c
            },
        })?;
        if playback_byte == 0 {
            self.flags |= 1;
        } else {
            self.flags &= !1;
        }
        Ok(SeekOutcome::Applied)
    }
}
