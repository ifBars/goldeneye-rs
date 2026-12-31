//! The join address as a QR code.
use anyhow::{Result, anyhow};
use qrcodegen::QrCodeEcc;

pub struct QrCode {
    size: u32,
    dark: Vec<bool>,
}

impl QrCode {
    pub(crate) fn new(text: &str) -> Result<Self> {
        let code = qrcodegen::QrCode::encode_text(text, QrCodeEcc::Medium)
            .map_err(|error| anyhow!("join address does not fit a QR code: {error}"))?;
        let size = code.size();
        let dark = (0..size)
            .flat_map(|y| (0..size).map(move |x| (x, y)))
            .map(|(x, y)| code.get_module(x, y))
            .collect();
        Ok(Self {
            size: size.unsigned_abs(),
            dark,
        })
    }

    /// Modules per side, without the four-module quiet border a scanner needs.
    pub fn size(&self) -> u32 {
        self.size
    }

    /// Rows of dark modules as `(x, y, length)`, so a renderer draws few quads.
    pub fn dark_runs(&self) -> Vec<(u32, u32, u32)> {
        let mut runs = Vec::new();
        for (y, row) in (0..).zip(self.dark.chunks(self.size as usize)) {
            let mut x = 0;
            for run in row.chunk_by(|a, b| a == b) {
                let length = run.len() as u32;
                if run[0] {
                    runs.push((x, y, length));
                }
                x += length;
            }
        }
        runs
    }
}

#[cfg(test)]
#[path = "tests/qr.rs"]
mod tests;
