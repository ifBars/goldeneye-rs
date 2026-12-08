//! Native HUD text-box placement and draw requests.

/// Integer viewport extent read by the native rectangle setter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Viewport {
    pub width: i32,
    pub height: i32,
}

/// Fractions of the viewport: left, top, right, bottom.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NormalizedRect {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl NormalizedRect {
    pub(crate) const fn bits(x0: u32, y0: u32, x1: u32, y1: u32) -> Self {
        Self {
            x0: f32::from_bits(x0),
            y0: f32::from_bits(y0),
            x1: f32::from_bits(x1),
            y1: f32::from_bits(y1),
        }
    }
}

/// Pixel rectangle stored in the native text object: origin and extent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PixelRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

const HALF: f32 = 0.5;
const SQUEEZE: f32 = 0.75;

/// Convert a normalized box exactly as the native setter does: an optional
/// horizontal squeeze about the centre when the global presentation byte is
/// set, then single-precision products truncated toward zero. Extents are the
/// truncated difference of the two products, not a difference of truncations.
pub fn text_box_rect(rect: NormalizedRect, viewport: Viewport, squeeze: bool) -> PixelRect {
    let (mut x0, mut x1) = (rect.x0, rect.x1);
    if squeeze {
        x0 = HALF + SQUEEZE * (x0 - HALF);
        x1 = HALF + SQUEEZE * (x1 - HALF);
    }
    let width = viewport.width as f32;
    let height = viewport.height as f32;
    let left = x0 * width;
    let right = x1 * width;
    let top = rect.y0 * height;
    let bottom = rect.y1 * height;
    PixelRect {
        x: left as i32,
        y: top as i32,
        width: (right - left) as i32,
        height: (bottom - top) as i32,
    }
}

/// One text object configured by a HUD consumer before its native draw.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextRequest {
    /// Font identifier (`0x07xxxxxx`).
    pub font: u32,
    /// Resource holding the font.
    pub font_resource: u32,
    pub rect: NormalizedRect,
    /// Two halfwords written beside the rectangle; their layout meaning is
    /// not established, so they are carried raw.
    pub layout_raw: [u16; 2],
    /// Primary colour RGBA bytes.
    pub color: [u8; 4],
    /// Alpha byte written into the secondary colour.
    pub secondary_alpha: u8,
    pub scale: f32,
    /// Raw text token passed to the shared text lookup.
    pub token: u32,
    /// Native set-text flag; its effect beyond text selection is not decoded.
    pub set_flag: bool,
}
