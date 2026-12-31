//! Long sounds, read from the supplied image a little at a time: music, and
//! any sound whose program names a stream.
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, SyncSender, TryRecvError},
    thread,
};

use anyhow::{Context, Result, ensure};
use ge_assets::frontend_stream::{self, StreamInfo};
use serde::Serialize;

use crate::{
    frontend_audio::{FrontendAudio, StreamStart},
    frontend_cue::Resource,
};

const STREAM_BYTES: u64 = 256 * 1024 * 1024;
/// About 1.8 seconds at the source's 32,000 Hz.
const CHUNK_BLOCKS: u64 = 1024;
/// More is read once less than this is waiting, in seconds.
const LOW_WATER: f32 = 2.;

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct StreamReport {
    /// Times it was started.
    pub started: u64,
    pub seconds: f32,
    /// Where it goes back to at its end, in seconds. `None` plays once.
    pub loops_from: Option<f32>,
    pub sample_rate: u32,
    pub channels: u16,
    /// Loudest sample read so far. Only the opening is read when muted.
    pub peak: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

struct Chunk {
    format: Format,
    samples: Vec<i16>,
}

#[derive(Clone, Copy)]
struct Format {
    rate: u32,
    channels: u16,
    frames: u64,
    loop_start: Option<u64>,
}

struct Live {
    id: u64,
    stream: u32,
    /// The sound whose program named it.
    sound: u32,
    music: bool,
    gains: [f32; 2],
    chunks: Receiver<Result<Chunk>>,
}

pub(super) struct Streams {
    disc: PathBuf,
    live: Vec<Live>,
    next_id: u64,
    pub reports: BTreeMap<u32, StreamReport>,
}

impl Streams {
    pub fn new(disc: PathBuf) -> Self {
        Self {
            disc,
            live: Vec::new(),
            next_id: 1,
            reports: BTreeMap::new(),
        }
    }

    pub fn start(&mut self, stream: u32, sound: u32, music: bool, gains: [f32; 2]) {
        self.reports.entry(stream).or_default().started += 1;
        // Holds one chunk; the reader waits until it is taken.
        let (sender, chunks) = mpsc::sync_channel(1);
        let disc = self.disc.clone();
        let reader = thread::Builder::new()
            .name("game-stream".into())
            .spawn(move || {
                if let Err(error) = read(&disc, stream, &sender) {
                    drop(sender.send(Err(error)));
                }
            });
        if let Err(error) = reader {
            self.fail(stream, &error.into());
            return;
        }
        self.live.push(Live {
            id: self.next_id,
            stream,
            sound,
            music,
            gains,
            chunks,
        });
        self.next_id += 1;
    }

    /// Fades out the streams `which` picks, by sound and whether it is music.
    pub fn stop(
        &mut self,
        which: impl Fn(u32, bool) -> bool,
        seconds: f32,
        mut output: Option<&mut FrontendAudio>,
    ) {
        // Dropping the receiver ends the reader.
        self.live.retain(|live| {
            let stops = which(live.sound, live.music);
            if stops && let Some(output) = &mut output {
                output.fade_stream(live.id, seconds);
            }
            !stops
        });
    }

    pub fn forget(&mut self) {
        self.live.clear();
    }

    /// Hands over what was read. Without an output each stream's opening is
    /// read and reported, and nothing more. True when something was queued.
    pub fn pump(&mut self, mut output: Option<&mut FrontendAudio>) -> bool {
        let mut queued = false;
        let mut failures = Vec::new();
        let reports = &mut self.reports;
        self.live.retain(|live| {
            if output
                .as_ref()
                .is_some_and(|output| output.stream_seconds(live.id) >= LOW_WATER)
            {
                return true;
            }
            match live.chunks.try_recv() {
                Ok(Ok(chunk)) => {
                    report(reports.entry(live.stream).or_default(), &chunk);
                    let Some(output) = &mut output else {
                        return false;
                    };
                    let start = StreamStart {
                        id: live.id,
                        rate: chunk.format.rate,
                        channels: chunk.format.channels,
                        gains: live.gains,
                        music: live.music,
                    };
                    match output.queue_stream(start, &chunk.samples) {
                        Ok(()) => queued = true,
                        Err(error) => {
                            failures.push((live.stream, error));
                            return false;
                        }
                    }
                    true
                }
                Ok(Err(error)) => {
                    failures.push((live.stream, error));
                    false
                }
                Err(TryRecvError::Empty) => true,
                Err(TryRecvError::Disconnected) => {
                    if let Some(output) = &mut output {
                        output.end_stream(live.id);
                    }
                    false
                }
            }
        });
        for (stream, error) in failures {
            self.fail(stream, &error);
        }
        queued
    }

    fn fail(&mut self, stream: u32, error: &anyhow::Error) {
        eprintln!("sound stream {stream:#010x} unavailable: {error:#}");
        self.reports.entry(stream).or_default().error = Some(format!("{error:#}"));
    }

    #[cfg(test)]
    pub fn live(&self) -> Vec<(u32, bool)> {
        self.live
            .iter()
            .map(|live| (live.stream, live.music))
            .collect()
    }
}

fn report(report: &mut StreamReport, chunk: &Chunk) {
    let seconds = |frames: u64| frames as f32 / chunk.format.rate as f32;
    report.seconds = seconds(chunk.format.frames);
    report.loops_from = chunk.format.loop_start.map(seconds);
    report.sample_rate = chunk.format.rate;
    report.channels = chunk.format.channels;
    let peak = chunk.samples.iter().map(|sample| sample.unsigned_abs());
    report.peak = report.peak.max(peak.max().unwrap_or(0));
}

fn read(disc: &Path, stream: u32, sender: &SyncSender<Result<Chunk>>) -> Result<()> {
    let mut resource = Resource::open(disc, "File_COM.bin", stream, STREAM_BYTES)?;
    let info =
        frontend_stream::read_header(resource.origin.bytes, |at, count| resource.read(at, count))?;
    ensure!(info.resource_hash == stream, "stream identity differs");
    ensure!(
        matches!(info.channels, 1 | 2),
        "stream has {} channels",
        info.channels
    );
    let format = Format {
        rate: info.sample_rate,
        channels: info.channels,
        frames: info.sample_frames,
        loop_start: info.loop_start_frame,
    };
    let mut at = Some(0);
    while let Some(frame) = at {
        let (samples, next) = section(&info, frame, |at, count| resource.read(at, count))?;
        at = next;
        if sender.send(Ok(Chunk { format, samples })).is_err() {
            break;
        }
    }
    Ok(())
}

/// The samples from `frame` on, and the frame to go on from: the loop start
/// after the last one, or `None` at the end of a stream that plays once.
fn section(
    info: &StreamInfo,
    frame: u64,
    read: impl FnMut(u64, usize) -> Result<Vec<u8>>,
) -> Result<(Vec<i16>, Option<u64>)> {
    let block = frame / frontend_stream::BLOCK_FRAMES;
    let count = info.block_count().saturating_sub(block).min(CHUNK_BLOCKS);
    let mut chunk = info.decode_blocks(block, usize::try_from(count)?, read)?;
    let skipped = usize::try_from(frame - chunk.first_frame)? * usize::from(chunk.channels);
    ensure!(
        skipped < chunk.samples.len(),
        "stream position outside samples"
    );
    chunk.samples.drain(..skipped);
    let end = chunk
        .first_frame
        .checked_add(chunk.frame_count as u64)
        .context("stream position overflow")?;
    let next = if end < info.sample_frames {
        Some(end)
    } else {
        info.loop_start_frame
    };
    Ok((chunk.samples, next))
}

#[cfg(test)]
#[path = "tests/streams.rs"]
mod tests;
