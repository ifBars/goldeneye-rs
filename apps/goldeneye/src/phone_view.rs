//! Draws a player's own view for their phone and hands the pixels to the phone
//! server. Nothing here waits for the GPU, the encoder or the network.
use crate::phone_join::PhoneJoin;
use anyhow::Result;
use ge_render::stream::ViewStream;
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

/// A little under a 60 Hz frame, so a 60 Hz window streams every frame and a
/// faster one does not draw views no phone can show.
const MIN_INTERVAL: Duration = Duration::from_millis(14);

struct Stream {
    view: ViewStream,
    drawn: Option<Instant>,
}

#[derive(Default)]
pub struct PhoneViews {
    streams: BTreeMap<u32, Stream>,
}

impl PhoneViews {
    /// `players` pairs each phone with the player it controls. `draw` encodes
    /// that player's view into color and depth targets of the given size.
    pub fn update(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        phones: &PhoneJoin,
        players: &[(u32, usize)],
        mut draw: impl FnMut(
            &mut wgpu::CommandEncoder,
            [&wgpu::TextureView; 2],
            [u32; 2],
            usize,
        ) -> Result<()>,
    ) -> Result<()> {
        self.streams
            .retain(|id, _| players.iter().any(|(phone, _)| phone == id));
        if players.is_empty() {
            return Ok(());
        }
        device.poll(wgpu::PollType::Poll)?;
        for (id, stream) in &mut self.streams {
            while let Some(pixels) = stream.view.take()? {
                phones.send_view(*id, stream.view.size(), pixels, format);
            }
        }
        for &(id, player) in players {
            let Some(size) = phones.wanted_view(id) else {
                continue;
            };
            if self.streams.get(&id).is_none_or(|s| s.view.size() != size) {
                let view = ViewStream::new(device, format, size)?;
                self.streams.insert(id, Stream { view, drawn: None });
            }
            let stream = self.streams.get_mut(&id).expect("inserted above");
            if !stream.view.has_room() || stream.drawn.is_some_and(|at| at.elapsed() < MIN_INTERVAL)
            {
                continue;
            }
            let [color, depth] = stream.view.targets();
            let mut encoder = device.create_command_encoder(&Default::default());
            draw(&mut encoder, [&color, &depth], size, player)?;
            let copy = stream.view.copy(&mut encoder);
            queue.submit(Some(encoder.finish()));
            if let Some(copy) = copy {
                stream.view.submitted(copy);
            }
            stream.drawn = Some(Instant::now());
        }
        Ok(())
    }
}
