use super::panel::HintPanel;
use super::table::{HINT_BODY_TOKENS, HintTable};
use crate::hud::text_box::{NormalizedRect, TextRequest};
use anyhow::{Context, Result, ensure};

/// Text token drawn as the full panel's delayed prompt.
pub const PROMPT_TEXT_TOKEN: u32 = 0x4300_1643;

const FONT_RESOURCE: u32 = 0x0109_002a;
const BODY_FONT: u32 = 0x0700_0030;
const TITLE_FONT: u32 = 0x0700_002f;
const COMPACT_RECT: NormalizedRect =
    NormalizedRect::bits(0x3e19_999a, 0x3d4c_cccd, 0x3f59_999a, 0x3e33_3333);
const TITLE_RECT: NormalizedRect =
    NormalizedRect::bits(0x3e70_a3d7, 0x3dae_147b, 0x3f43_d70a, 0x3df5_c28f);
const BODY_RECT: NormalizedRect =
    NormalizedRect::bits(0x3e4c_cccd, 0x3ecc_cccd, 0x3f4c_cccd, 0x3f33_3333);
const PROMPT_RECT: NormalizedRect =
    NormalizedRect::bits(0x3e4c_cccd, 0x3f37_0a3d, 0x3f4c_cccd, 0x3f40_0000);
const PICTURE_WITH_ICON: [f32; 2] = [f32::from_bits(0x3f26_6666), f32::from_bits(0x3e99_999a)];
const PICTURE_PLAIN: [f32; 2] = [0.5, f32::from_bits(0x3e99_999a)];

/// Player HUD sprite elements touched by the panel, by native player offset.
/// Their textures and sizes are not yet established.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelElement {
    /// `+0xcc8`: full-panel backdrop.
    Backdrop,
    /// `+0xd14`: compact-form backdrop.
    CompactBackdrop,
    /// `+0xd60`: picture element.
    Picture,
    /// `+0xbe4`: first button-icon element.
    IconA,
    /// `+0xc30`: second button-icon element.
    IconB,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Visibility {
    Show,
    Hide,
    Unchanged,
}

/// One element write, in native order.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ElementUpdate {
    pub element: PanelElement,
    pub visibility: Visibility,
    /// Colour alpha with white RGB, when written.
    pub alpha: Option<u8>,
    /// Extra raw flag bits ORed into the element word.
    pub flags_or: u32,
    pub position: Option<[f32; 2]>,
}

impl ElementUpdate {
    const fn hide(element: PanelElement) -> Self {
        Self {
            element,
            visibility: Visibility::Hide,
            alpha: None,
            flags_or: 0,
            position: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct PanelFrame {
    pub elements: Vec<ElementUpdate>,
    pub texts: Vec<TextRequest>,
}

fn text(
    font: u32,
    rect: NormalizedRect,
    layout: [u16; 2],
    alpha: u8,
    token: u32,
    set_flag: bool,
) -> TextRequest {
    TextRequest {
        font,
        font_resource: FONT_RESOURCE,
        rect,
        layout_raw: layout,
        color: [0xff, 0xff, 0xff, alpha],
        secondary_alpha: alpha,
        scale: 1.,
        token,
        set_flag,
    }
}

/// Native truncating float-to-integer conversion; only the low byte is kept.
fn byte(value: f32) -> u8 {
    (value as i32) as u8
}

/// Native panel layout after `HintPanel::animate`. `variant` is reselected
/// every drawn frame by the caller. `final_gate` is the raw global byte that
/// hides the three panel backdrops after layout.
pub fn layout(
    panel: &HintPanel,
    table: &HintTable,
    variant: u8,
    final_gate: bool,
) -> Result<PanelFrame> {
    let mut frame = PanelFrame::default();
    if !panel.visible() {
        frame.elements.extend([
            ElementUpdate::hide(PanelElement::Backdrop),
            ElementUpdate::hide(PanelElement::CompactBackdrop),
            ElementUpdate::hide(PanelElement::Picture),
        ]);
    } else {
        ensure!(
            usize::from(variant) < HINT_BODY_TOKENS,
            "hint variant outside the native body table"
        );
        let row = panel
            .row
            .and_then(|index| table.row(index))
            .context("visible hint panel has no row")?;
        let full = byte(255. * panel.alpha);
        let text_alpha = byte(128. * panel.alpha);
        let body = row.body_text_raw[usize::from(variant)];
        if row.compact() {
            frame.elements.extend([
                ElementUpdate::hide(PanelElement::Backdrop),
                ElementUpdate::hide(PanelElement::Picture),
                ElementUpdate {
                    element: PanelElement::CompactBackdrop,
                    visibility: Visibility::Show,
                    alpha: Some(full),
                    flags_or: 0,
                    position: None,
                },
            ]);
            frame.texts.push(text(
                BODY_FONT,
                COMPACT_RECT,
                [2, 5],
                text_alpha,
                body,
                true,
            ));
        } else {
            let icon = row.icon() != 0;
            frame.elements.extend([
                ElementUpdate::hide(PanelElement::CompactBackdrop),
                ElementUpdate {
                    element: PanelElement::Backdrop,
                    visibility: Visibility::Show,
                    alpha: Some(full),
                    flags_or: 0,
                    position: None,
                },
                ElementUpdate {
                    element: PanelElement::Picture,
                    visibility: Visibility::Show,
                    alpha: Some(full),
                    flags_or: 0x101,
                    position: Some(if icon {
                        PICTURE_WITH_ICON
                    } else {
                        PICTURE_PLAIN
                    }),
                },
            ]);
            for element in [PanelElement::IconA, PanelElement::IconB] {
                frame.elements.push(if icon {
                    ElementUpdate {
                        element,
                        visibility: Visibility::Unchanged,
                        alpha: Some(full),
                        flags_or: 0x100,
                        position: None,
                    }
                } else {
                    ElementUpdate::hide(element)
                });
            }
            let prompt = byte(255. * (panel.alpha * panel.prompt.min(1.)));
            frame.texts.extend([
                text(
                    TITLE_FONT,
                    TITLE_RECT,
                    [0, 5],
                    text_alpha,
                    row.title_text_raw,
                    false,
                ),
                text(BODY_FONT, BODY_RECT, [2, 5], text_alpha, body, true),
                text(
                    BODY_FONT,
                    PROMPT_RECT,
                    [2, 5],
                    prompt,
                    PROMPT_TEXT_TOKEN,
                    true,
                ),
            ]);
        }
    }
    if final_gate {
        frame.elements.extend([
            ElementUpdate::hide(PanelElement::Backdrop),
            ElementUpdate::hide(PanelElement::CompactBackdrop),
            ElementUpdate::hide(PanelElement::Picture),
        ]);
    }
    Ok(frame)
}
