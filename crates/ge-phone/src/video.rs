//! Pictures of a player's view. Each one is a JPEG of its own: every browser
//! decodes it without HTTPS, and a dropped picture costs nothing later.
use anyhow::{Result, ensure};
use jpeg_encoder::{ColorType, Encoder, SamplingFactor};

/// The longest side sent. Encoding and Wi-Fi time grow with the area.
pub const MAX_VIEW_SIDE: u32 = 1280;
const MIN_VIEW_SIDE: u32 = 64;
const QUALITY: u8 = 70;

/// One rendered picture, four bytes per pixel with no row padding.
pub struct Frame {
    pub size: [u32; 2],
    pub pixels: Vec<u8>,
    /// Blue comes first, as in most window surfaces.
    pub bgra: bool,
}

/// Fits a phone's screen size into the limits, keeping its shape. `None` for
/// zero or an extreme shape.
pub(crate) fn fit(size: [u16; 2]) -> Option<[u32; 2]> {
    let [width, height] = size.map(u32::from);
    let longest = width.max(height);
    if longest == 0 {
        return None;
    }
    let side = |n: u32| (n * MAX_VIEW_SIDE.min(longest) / longest) & !1;
    let fitted = [side(width), side(height)];
    fitted.iter().all(|&n| n >= MIN_VIEW_SIDE).then_some(fitted)
}

pub(crate) fn encode(frame: &Frame) -> Result<Vec<u8>> {
    let [width, height] = frame.size;
    ensure!(
        frame.pixels.len() == width as usize * height as usize * 4,
        "picture bytes do not match its size"
    );
    let mut jpeg = Vec::with_capacity(frame.pixels.len() / 16);
    let mut encoder = Encoder::new(&mut jpeg, QUALITY);
    encoder.set_sampling_factor(SamplingFactor::F_2_2);
    let color = if frame.bgra {
        ColorType::Bgra
    } else {
        ColorType::Rgba
    };
    encoder.encode(
        &frame.pixels,
        u16::try_from(width)?,
        u16::try_from(height)?,
        color,
    )?;
    Ok(jpeg)
}

/// The header of one unmasked binary WebSocket message (RFC 6455, 5.2).
pub(crate) fn message_head(length: usize) -> Vec<u8> {
    let mut head = vec![0x82];
    match length {
        0..=125 => head.push(length as u8),
        126..=0xffff => {
            head.push(126);
            head.extend((length as u16).to_be_bytes());
        }
        _ => {
            head.push(127);
            head.extend((length as u64).to_be_bytes());
        }
    }
    head
}

#[cfg(test)]
#[path = "tests/video.rs"]
mod tests;
