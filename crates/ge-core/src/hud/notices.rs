//! HUD notice list fed by objective announcements and other notice tokens.
//!
//! The native sink appends one timed text item per token. Each item reveals
//! one UTF-16 unit per updated frame (a literal backslash-`n` pair counts as
//! one step), then holds, then fades over its final second. The list stacks
//! completed items below each other and is not updated while a hint panel is
//! visible. Text resolution and measurement belong to the host.
use crate::hud::text_box::{PixelRect, Viewport};
use anyhow::{Result, ensure};

/// Font of a notice item.
pub const NOTICE_FONT: u32 = 0x0700_002e;
pub const NOTICE_FONT_RESOURCE: u32 = 0x0109_002a;
/// Raw layout halfwords written beside the item rectangle.
pub const NOTICE_LAYOUT_RAW: [u16; 2] = [0, 3];
/// Sound token started and stopped by the reveal.
pub const NOTICE_SOUND: u32 = 0x2d70_0909;
/// Seconds an item lives after its text is fully revealed.
pub const NOTICE_DURATION: f32 = 5.0;
/// Text scale applied when the HUD's reduced-scale word is nonzero.
pub const REDUCED_SCALE: f32 = 0.5;

const FADE_SECONDS: f32 = 1.0;
const LEFT: f32 = f32::from_bits(0x3d54_fdf4);
const TOP: f32 = f32::from_bits(0x3d85_1eb9);
const RIGHT: f32 = f32::from_bits(0x3ef0_a3d7);
const BOTTOM: f32 = f32::from_bits(0x3f11_eb85);
const SPACE: u16 = 0x20;
const BACKSLASH: u16 = 0x5c;
const LETTER_N: u16 = 0x6e;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundEvent {
    Start(u32),
    Stop(u32),
}

/// One retained notice item.
#[derive(Debug, Clone, PartialEq)]
pub struct Notice {
    pub token: u32,
    /// Resolved UTF-16 text; empty when the lookup failed.
    pub text: Vec<u16>,
    /// The shared text lookup returned nothing for `token`.
    pub text_missing: bool,
    /// `None` text scale means the text object's default was kept.
    pub scale: Option<f32>,
    pub duration: f32,
    pub revealed: usize,
    pub complete: bool,
    pub expired: bool,
    pub sound_playing: bool,
    pub alpha: u8,
    pub rect: Option<PixelRect>,
}

impl Notice {
    fn new(token: u32, text: Option<Vec<u16>>, reduced_scale: bool) -> Self {
        let text_missing = text.is_none();
        Self {
            token,
            text: text.unwrap_or_default(),
            text_missing,
            scale: reduced_scale.then_some(REDUCED_SCALE),
            duration: NOTICE_DURATION,
            revealed: 0,
            complete: false,
            expired: false,
            // The native constructor leaves this byte set.
            sound_playing: true,
            alpha: 0xff,
            rect: None,
        }
    }

    /// Visible UTF-16 prefix.
    pub fn visible_text(&self) -> &[u16] {
        &self.text[..self.revealed.min(self.text.len())]
    }

    fn update(&mut self, dt: f32, sounds: &mut Vec<SoundEvent>) {
        if self.revealed < self.text.len() {
            self.alpha = 0xff;
            let unit = self.text[self.revealed];
            let mut boundary = unit == SPACE;
            if unit == BACKSLASH && self.text.get(self.revealed + 1) == Some(&LETTER_N) {
                self.revealed += 2;
                boundary = true;
            } else {
                self.revealed += 1;
            }
            if boundary {
                sounds.push(SoundEvent::Start(NOTICE_SOUND));
                self.sound_playing = true;
            } else if self.sound_playing {
                sounds.push(SoundEvent::Stop(NOTICE_SOUND));
                self.sound_playing = false;
            }
            return;
        }
        if !self.complete {
            sounds.push(SoundEvent::Start(NOTICE_SOUND));
        }
        self.complete = true;
        if self.duration != f32::MAX {
            self.duration -= dt;
            if self.duration <= 0. {
                self.duration = 0.;
            }
        }
        if self.duration < FADE_SECONDS {
            self.alpha = (255. * self.duration) as i32 as u8;
            if self.alpha == 0 {
                self.expired = true;
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct NoticeFrame {
    pub sounds: Vec<SoundEvent>,
    /// Tokens of items removed this frame, in native removal order.
    pub removed: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct NoticeQueue {
    items: Vec<Notice>,
    /// Native scroll offset in pixels, halved toward zero each frame.
    pub scroll: i32,
}

impl NoticeQueue {
    pub fn new() -> Self {
        Self::default()
    }

    /// Native sink: append an item. `text` is the host's lookup result.
    pub fn push(
        &mut self,
        token: u32,
        text: Option<Vec<u16>>,
        reduced_scale: bool,
        budget: usize,
    ) -> Result<()> {
        ensure!(self.items.len() < budget, "notice list budget exhausted");
        self.items.push(Notice::new(token, text, reduced_scale));
        Ok(())
    }

    pub fn items(&self) -> &[Notice] {
        &self.items
    }

    /// Native per-frame list pass. `measure` returns an item's measured text
    /// height in pixels, or `None` when the native measurement fails.
    pub fn frame(
        &mut self,
        hint_visible: bool,
        viewport: Viewport,
        dt: f32,
        mut measure: impl FnMut(&Notice) -> Option<i32>,
    ) -> NoticeFrame {
        let mut out = NoticeFrame::default();
        if hint_visible {
            return out;
        }
        self.scroll = if self.items.is_empty() || self.scroll < 2 {
            0
        } else {
            self.scroll - (self.scroll >> 1)
        };
        let width = viewport.width as f32;
        let height = viewport.height as f32;
        let left = LEFT * width;
        let top = TOP * height;
        let x = left as i32;
        let y = top as i32;
        let box_width = (RIGHT * width - left) as i32;
        let box_height = (BOTTOM * height - top) as i32;
        let mut offset = self.scroll;
        for item in &mut self.items {
            item.rect = Some(PixelRect {
                x,
                y: y.wrapping_add(offset),
                width: box_width,
                height: box_height,
            });
            item.update(dt, &mut out.sounds);
            if item.complete
                && let Some(measured) = measure(item)
            {
                offset = offset.wrapping_add(measured);
            }
        }
        for index in (0..self.items.len()).rev() {
            if !self.items[index].expired {
                continue;
            }
            if let Some(measured) = measure(&self.items[index]) {
                self.scroll = measured;
            }
            out.removed.push(self.items.remove(index).token);
        }
        out
    }
}
