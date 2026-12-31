//! An offscreen view whose pixels are read back without waiting for the GPU.
use crate::depth_texture;
use anyhow::{Result, ensure};
use std::sync::{
    Arc,
    atomic::{AtomicU8, Ordering},
};

/// Copies on their way back. The GPU finishes one about a frame after it is
/// submitted, so two keep every frame available.
const SLOTS: usize = 2;

const IDLE: u8 = 0;
const WAITING: u8 = 1;
const READY: u8 = 2;
const FAILED: u8 = 3;

struct Slot {
    buffer: wgpu::Buffer,
    state: Arc<AtomicU8>,
    /// Submission order, so frames leave in the order they were drawn.
    number: u64,
}

pub struct ViewStream {
    size: [u32; 2],
    stride: u32,
    color: wgpu::Texture,
    depth: wgpu::Texture,
    slots: Vec<Slot>,
    next: u64,
}

/// A frame encoded but not yet submitted.
#[must_use]
pub struct PendingCopy(usize);

impl ViewStream {
    /// `format` must have four bytes per pixel; the pixels keep its order.
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat, size: [u32; 2]) -> Result<Self> {
        ensure!(
            format.block_copy_size(None) == Some(4),
            "unsupported readback target format"
        );
        let [width, height] = size;
        let depth = depth_texture(device, width, height)?;
        let color = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Streamed view"),
            size: extent(size),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let stride = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let slots = (0..SLOTS)
            .map(|_| Slot {
                buffer: device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("Streamed view readback"),
                    size: u64::from(stride) * u64::from(height),
                    usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                    mapped_at_creation: false,
                }),
                state: Arc::new(AtomicU8::new(IDLE)),
                number: 0,
            })
            .collect();
        Ok(Self {
            size,
            stride,
            color,
            depth,
            slots,
            next: 0,
        })
    }

    pub fn size(&self) -> [u32; 2] {
        self.size
    }

    /// Color and depth views to draw into.
    pub fn targets(&self) -> [wgpu::TextureView; 2] {
        [&self.color, &self.depth].map(|texture| texture.create_view(&Default::default()))
    }

    /// False while every copy is still on its way.
    pub fn has_room(&self) -> bool {
        self.idle().is_some()
    }

    fn idle(&self) -> Option<usize> {
        self.slots
            .iter()
            .position(|slot| slot.state.load(Ordering::Acquire) == IDLE)
    }

    /// Copies the drawn view. Submit the encoder, then pass the result to
    /// [`ViewStream::submitted`]. `None` without room.
    pub fn copy(&self, encoder: &mut wgpu::CommandEncoder) -> Option<PendingCopy> {
        let index = self.idle()?;
        encoder.copy_texture_to_buffer(
            self.color.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &self.slots[index].buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(self.stride),
                    rows_per_image: Some(self.size[1]),
                },
            },
            extent(self.size),
        );
        Some(PendingCopy(index))
    }

    pub fn submitted(&mut self, copy: PendingCopy) {
        let slot = &mut self.slots[copy.0];
        slot.number = self.next;
        self.next += 1;
        slot.state.store(WAITING, Ordering::Release);
        let state = slot.state.clone();
        slot.buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                let next = if result.is_ok() { READY } else { FAILED };
                state.store(next, Ordering::Release);
            });
    }

    /// The oldest finished frame, without row padding. Poll the device first;
    /// this never waits.
    pub fn take(&mut self) -> Result<Option<Vec<u8>>> {
        let Some(slot) = self
            .slots
            .iter()
            .filter(|slot| slot.state.load(Ordering::Acquire) != IDLE)
            .min_by_key(|slot| slot.number)
        else {
            return Ok(None);
        };
        match slot.state.load(Ordering::Acquire) {
            READY => {}
            FAILED => {
                slot.state.store(IDLE, Ordering::Release);
                anyhow::bail!("streamed view readback failed");
            }
            _ => return Ok(None),
        }
        let row = self.size[0] as usize * 4;
        let mut pixels = Vec::with_capacity(row * self.size[1] as usize);
        {
            let data = slot.buffer.slice(..).get_mapped_range()?;
            for line in data.chunks_exact(self.stride as usize) {
                pixels.extend_from_slice(&line[..row]);
            }
        }
        slot.buffer.unmap();
        slot.state.store(IDLE, Ordering::Release);
        Ok(Some(pixels))
    }
}

fn extent([width, height]: [u32; 2]) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    }
}

#[cfg(test)]
#[path = "tests/stream.rs"]
mod tests;
