//! Finds and decodes source sounds on a worker, from the supplied image only.
use std::{
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, Sender},
    thread::{self, JoinHandle},
};

use anyhow::{Context, Result, ensure};
use ge_assets::{frontend_stream, sound_info};
use ge_core::sound::Range;

use super::Clip;
use crate::frontend_cue::{BANK, INFO_BYTE_LIMIT, INFO_ROW_LIMIT, Resource, SOUND_INFO};

const BANK_BYTES: u64 = 64 * 1024 * 1024;
const LONGEST_SECONDS: u64 = 30;
/// Runtime sound-info flag of a sound that has a place in the world.
const POSITIONED: u32 = 1 << 26;

enum Request {
    Banks(Vec<u32>),
    Sound(u32),
}

pub(super) struct Reply {
    pub sound: u32,
    pub clip: Result<Clip>,
}

pub(super) struct Library {
    disc: PathBuf,
    banks: Vec<u32>,
    worker: Option<Worker>,
}

struct Worker {
    requests: Option<Sender<Request>>,
    replies: Receiver<Reply>,
    handle: Option<JoinHandle<()>>,
}

impl Library {
    pub fn new(disc: PathBuf) -> Self {
        Self {
            disc,
            banks: Vec::new(),
            worker: None,
        }
    }

    /// The level's banks, searched after the common one.
    pub fn use_banks(&mut self, banks: Vec<u32>) {
        self.banks = banks;
        if let Some(worker) = &self.worker {
            worker.send(Request::Banks(self.banks.clone()));
        }
    }

    /// Queues one sound. False when no worker can run.
    pub fn request(&mut self, sound: u32) -> bool {
        if self.worker.is_none() {
            self.worker = Worker::start(self.disc.clone(), self.banks.clone());
        }
        self.worker
            .as_ref()
            .is_some_and(|worker| worker.send(Request::Sound(sound)))
    }

    pub fn poll(&self) -> Option<Reply> {
        self.worker.as_ref()?.replies.try_recv().ok()
    }
}

impl Worker {
    fn start(disc: PathBuf, banks: Vec<u32>) -> Option<Self> {
        let (requests, incoming) = mpsc::channel();
        let (outgoing, replies) = mpsc::channel();
        let handle = thread::Builder::new()
            .name("game-sounds".into())
            .spawn(move || {
                let mut source = Source::new(&disc, banks);
                while let Ok(request) = incoming.recv() {
                    match request {
                        Request::Banks(banks) => source.banks = banks,
                        Request::Sound(sound) => {
                            let clip = source.decode(sound);
                            if outgoing.send(Reply { sound, clip }).is_err() {
                                break;
                            }
                        }
                    }
                }
            })
            .inspect_err(|error| eprintln!("in-game sounds unavailable: {error}"))
            .ok()?;
        Some(Self {
            requests: Some(requests),
            replies,
            handle: Some(handle),
        })
    }

    fn send(&self, request: Request) -> bool {
        self.requests
            .as_ref()
            .is_some_and(|requests| requests.send(request).is_ok())
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        // Closing both channels ends the worker after at most one decode.
        self.requests.take();
        self.replies = mpsc::channel().1;
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

struct Source<'a> {
    disc: &'a Path,
    banks: Vec<u32>,
    open: Vec<(u32, Resource)>,
    info: Option<Vec<u8>>,
}

impl<'a> Source<'a> {
    fn new(disc: &'a Path, banks: Vec<u32>) -> Self {
        Self {
            disc,
            banks,
            open: Vec::new(),
            info: None,
        }
    }

    fn decode(&mut self, sound: u32) -> Result<Clip> {
        let range = self.range(sound)?;
        let mut last = None;
        for bank in std::iter::once(BANK).chain(self.banks.clone()) {
            let result = self.bank(bank).and_then(|bank| {
                let bytes = bank.origin.bytes;
                decode_bank_sound(bytes, sound, range, |at, count| bank.read(at, count))
            });
            match result {
                Ok(clip) => return Ok(clip),
                Err(error) => last = Some(error.context(format!("sound bank {bank:#010x}"))),
            }
        }
        Err(last.context("no sound bank to search")?)
    }

    fn bank(&mut self, hash: u32) -> Result<&mut Resource> {
        let index = match self.open.iter().position(|(open, _)| *open == hash) {
            Some(index) => index,
            None => {
                let bank = Resource::open(self.disc, "File_COM.bin", hash, BANK_BYTES)?;
                self.open.push((hash, bank));
                self.open.len() - 1
            }
        };
        Ok(&mut self.open[index].1)
    }

    fn range(&mut self, sound: u32) -> Result<Option<Range>> {
        if self.info.is_none() {
            let mut info =
                Resource::open(self.disc, "File_USA.bin", SOUND_INFO, INFO_BYTE_LIMIT)?;
            let bytes = usize::try_from(info.origin.bytes)?;
            self.info = Some(info.read(0, bytes)?);
        }
        let info = self.info.as_deref().context("sound info is absent")?;
        let row = sound_info::read(info, INFO_ROW_LIMIT)?
            .lookup(sound)?
            .context("sound has no runtime metadata")?;
        Ok(positioned_range(&row))
    }
}

/// `None` for a sound without a place, or whose ranges cannot place it.
pub(super) fn positioned_range(row: &sound_info::Entry) -> Option<Range> {
    let range = Range {
        minimum: row.minimum_range(),
        maximum: row.maximum_range(),
    };
    let usable = range.minimum.is_finite()
        && range.maximum.is_finite()
        && range.minimum >= 0.
        && range.maximum > range.minimum;
    (row.flags_raw & POSITIONED != 0 && usable).then_some(range)
}

pub(super) fn decode_bank_sound(
    bank_bytes: u64,
    sound: u32,
    range: Option<Range>,
    mut read: impl FnMut(u64, usize) -> Result<Vec<u8>>,
) -> Result<Clip> {
    let info = frontend_stream::read_bank_sound(bank_bytes, sound, &mut read)?;
    ensure!(
        info.sample_frames <= u64::from(info.sample_rate) * LONGEST_SECONDS,
        "sound is longer than an in-game effect"
    );
    let mut samples = Vec::new();
    let mut decoder = info.decoder();
    while decoder.remaining_blocks(&info) > 0 {
        let count = decoder.remaining_blocks(&info).min(1024) as usize;
        samples.extend(decoder.decode_blocks(&info, count, &mut read)?.samples);
    }
    Ok(Clip {
        samples: samples.into(),
        rate: info.sample_rate,
        channels: info.channels,
        range,
    })
}
