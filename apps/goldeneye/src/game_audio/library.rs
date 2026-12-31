//! Finds and decodes source sounds on a worker, from the supplied image only.
use std::{
    collections::{BTreeMap, BTreeSet, btree_map::Entry},
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, Sender},
    thread::{self, JoinHandle},
};

use super::program::Program;
use crate::frontend_cue::{BANK, INFO_BYTE_LIMIT, INFO_ROW_LIMIT, Resource, SOUND_INFO};
use anyhow::{Context, Result, bail};
use ge_assets::{
    resource::GameAssets,
    sound_bank::{self, Bank},
    sound_info,
    weapon_metadata::{self, WeaponSounds},
};

/// Banks in memory whatever the level: common sounds, player movement and, in
/// any match, the multiplayer weapons.
const SHARED_BANKS: [u32; 3] = [BANK, 0x2d50_0014, 0x2d50_0019];
const GUNS_BYTES: u32 = 16 * 1024 * 1024;
const GUNS_ROWS: usize = 1024;

const BANK_BYTES: u64 = 64 * 1024 * 1024;

enum Request {
    Banks(Vec<u32>),
    /// The epoch comes back with the reply.
    Sound(u32, u32),
}

pub(super) enum Reply {
    /// The worker's first reply, unless the sheet could not be read.
    Weapons(BTreeMap<u32, WeaponSounds>),
    Sound {
        sound: u32,
        /// The library's epoch when it was asked for.
        epoch: u32,
        program: Result<Program>,
    },
}

pub(super) struct Library {
    disc: PathBuf,
    banks: Vec<u32>,
    /// Counts bank changes, so an old "not found" can be told from a new one.
    pub epoch: u32,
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
            epoch: 0,
            worker: None,
        }
    }

    /// The level's banks, searched after the common one.
    pub fn use_banks(&mut self, banks: Vec<u32>) {
        self.banks = banks;
        self.epoch += 1;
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
            .is_some_and(|worker| worker.send(Request::Sound(sound, self.epoch)))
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
                match weapons(&disc) {
                    Ok(weapons) => {
                        source.weapon_banks = weapon_banks(&weapons);
                        drop(outgoing.send(Reply::Weapons(weapons)));
                    }
                    Err(error) => eprintln!("weapon sounds unavailable: {error:#}"),
                }
                while let Ok(request) = incoming.recv() {
                    match request {
                        Request::Banks(banks) => source.use_banks(banks),
                        Request::Sound(sound, epoch) => {
                            let program = source.decode(sound);
                            let reply = Reply::Sound {
                                sound,
                                epoch,
                                program,
                            };
                            if outgoing.send(reply).is_err() {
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

fn weapons(disc: &Path) -> Result<BTreeMap<u32, WeaponSounds>> {
    let mut assets = GameAssets::open(disc, "Filelist.bin")?;
    let guns = crate::mission::resource::load(&mut assets, weapon_metadata::RESOURCE, GUNS_BYTES)?;
    weapon_metadata::weapon_sounds(&guns, GUNS_ROWS)
}

/// The banks of the weapons that name each sound.
fn weapon_banks(weapons: &BTreeMap<u32, WeaponSounds>) -> BTreeMap<u32, BTreeSet<u32>> {
    let mut banks = BTreeMap::<u32, BTreeSet<u32>>::new();
    for weapon in weapons.values() {
        for sound in weapon.all() {
            banks.entry(sound).or_default().extend(weapon.bank);
        }
    }
    banks
}

struct Source<'a> {
    disc: &'a Path,
    banks: Vec<u32>,
    /// By sound. Searched after the level's, only for a weapon's own sounds.
    weapon_banks: BTreeMap<u32, BTreeSet<u32>>,
    /// Whole banks: a level uses few, and most of their sounds are short.
    open: BTreeMap<u32, Vec<u8>>,
    info: Option<Vec<u8>>,
}

impl<'a> Source<'a> {
    fn new(disc: &'a Path, banks: Vec<u32>) -> Self {
        Self {
            disc,
            banks,
            weapon_banks: BTreeMap::new(),
            open: BTreeMap::new(),
            info: None,
        }
    }

    /// Keeps the shared banks and drops those of a level left behind.
    fn use_banks(&mut self, banks: Vec<u32>) {
        self.open
            .retain(|bank, _| SHARED_BANKS.contains(bank) || banks.contains(bank));
        self.banks = banks;
    }

    fn decode(&mut self, sound: u32) -> Result<Program> {
        let ranges = self.ranges(sound)?;
        let mut reasons = Vec::new();
        let own = self.weapon_banks.get(&sound).into_iter().flatten();
        let banks: Vec<u32> = SHARED_BANKS
            .into_iter()
            .chain(self.banks.iter().copied())
            .chain(own.copied())
            .collect();
        for hash in banks {
            let result = self.bank(hash).and_then(|bytes| {
                let bank = Bank::read(bytes, hash, sound_bank::Budget::default())?;
                let sound = bank.find_sound(sound)?.context("not in this bank")?;
                Program::decode(bank, sound, ranges)
            });
            match result {
                Ok(program) => return Ok(program),
                Err(error) => reasons.push(format!("{hash:#010x}: {error:#}")),
            }
        }
        bail!("in no usable sound bank ({})", reasons.join("; "))
    }

    fn bank(&mut self, hash: u32) -> Result<&[u8]> {
        if let Entry::Vacant(slot) = self.open.entry(hash) {
            slot.insert(whole(self.disc, "File_COM.bin", hash, BANK_BYTES)?);
        }
        Ok(&self.open[&hash])
    }

    fn ranges(&mut self, sound: u32) -> Result<[f32; 2]> {
        if self.info.is_none() {
            let info = whole(self.disc, "File_USA.bin", SOUND_INFO, INFO_BYTE_LIMIT)?;
            self.info = Some(info);
        }
        let info = self.info.as_deref().context("sound info is absent")?;
        let row = sound_info::read(info, INFO_ROW_LIMIT)?
            .lookup(sound)?
            .context("sound has no runtime metadata")?;
        Ok([row.minimum_range(), row.maximum_range()])
    }
}

fn whole(disc: &Path, index: &'static str, hash: u32, limit: u64) -> Result<Vec<u8>> {
    let mut resource = Resource::open(disc, index, hash, limit)?;
    let bytes = usize::try_from(resource.origin.bytes)?;
    resource.read(0, bytes)
}

#[cfg(test)]
#[path = "tests/library.rs"]
mod tests;
