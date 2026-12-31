//! Profile files on this PC.
//!
//! `profiles/<id>.json` holds one profile each and `players.json` holds who
//! plays as each local player. A malformed file is reported and left as it is,
//! never replaced.
use crate::{
    gameplay_input::{
        aim::{AimStyle, StickSettings},
        bindings::Bindings,
    },
    menu::preferences::write_atomic,
};
use anyhow::{Context, Result, ensure};
use ge_core::profile::Name;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    fs,
    io::{ErrorKind, Read},
    ops::RangeInclusive,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const MAX_BYTES: u64 = 16 * 1024;
const SCHEMA_VERSION: u32 = 1;
/// Host limit on profiles, so the list stays usable.
const MAX_PROFILES: usize = 64;

/// Mouse speeds a file may hold; 1 is the ordinary speed.
const MOUSE_SPEED: RangeInclusive<f64> = 0.01..=100.;

/// Stick look speeds in the original menu's units.
const STICK_SPEED: RangeInclusive<f32> = 0.1..=2.;

/// How a player controls the game. `None` means not chosen, so later changes to
/// the defaults still reach the player.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Settings {
    pub aim_style: Option<AimStyle>,
    pub mouse_speed: Option<f64>,
    pub stick: Option<StickSettings>,
    pub bindings: Option<Bindings>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    /// File name without its extension.
    pub id: String,
    pub name: Name,
    pub settings: Settings,
}

/// Who plays as one local player.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Slot {
    /// The first-time questions have been answered or skipped.
    pub asked: bool,
    /// Profile id; `None` plays as a guest.
    pub profile: Option<String>,
    /// The guest's aiming style.
    pub guest_aim: Option<AimStyle>,
}

pub type Slots = [Slot; 2];

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ProfileDocument {
    schema_version: u32,
    name: String,
    aim_style: Option<AimStyle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mouse_speed: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stick: Option<StickSettings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    bindings: Option<Bindings>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PlayersDocument {
    schema_version: u32,
    players: Slots,
}

pub struct Store {
    root: PathBuf,
    /// `players.json` could not be read, so it must not be replaced.
    players_locked: bool,
}

/// Everything the store held when it opened.
pub struct Loaded {
    pub store: Store,
    pub profiles: Vec<Profile>,
    pub slots: Slots,
    pub problems: Vec<String>,
}

pub fn default_root() -> Result<PathBuf> {
    Ok(
        PathBuf::from(std::env::var_os("LOCALAPPDATA").context("LOCALAPPDATA is unavailable")?)
            .join("GoldenEyeRewrite"),
    )
}

impl Store {
    /// Reads every profile without writing anything. Missing files mean no
    /// profiles and nobody asked yet.
    pub fn open(root: PathBuf) -> Loaded {
        let mut problems = Vec::new();
        let mut store = Self {
            root,
            players_locked: false,
        };
        let mut profiles = Vec::new();
        for path in store.files(&mut problems) {
            match load_profile(&path) {
                Ok(profile) => profiles.push(profile),
                Err(error) => problems.push(format!("{error:#}")),
            }
        }
        sort(&mut profiles);
        let slots = match read::<PlayersDocument>(&store.players_path()) {
            Ok(None) => Slots::default(),
            Ok(Some(document)) if document.schema_version == SCHEMA_VERSION => document.players,
            other => {
                problems.push(match other {
                    Err(error) => format!("{error:#}"),
                    Ok(_) => format!("unsupported schema in {}", store.players_path().display()),
                });
                store.players_locked = true;
                // Asking again would not help: the answers cannot be saved.
                [(); 2].map(|()| Slot {
                    asked: true,
                    ..Slot::default()
                })
            }
        };
        Loaded {
            store,
            profiles,
            slots,
            problems,
        }
    }

    pub fn create(&self, count: usize, name: Name, settings: Settings) -> Result<Profile> {
        ensure!(count < MAX_PROFILES, "there are already {count} profiles");
        let mut stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos() as u64);
        while self.path(&format!("{stamp:016x}")).exists() {
            stamp += 1;
        }
        let profile = Profile {
            id: format!("{stamp:016x}"),
            name,
            settings,
        };
        self.save(&profile)?;
        Ok(profile)
    }

    pub fn save(&self, profile: &Profile) -> Result<()> {
        let settings = profile.settings.clone();
        write(
            &self.path(&profile.id),
            &ProfileDocument {
                schema_version: SCHEMA_VERSION,
                name: profile.name.to_string(),
                aim_style: settings.aim_style,
                mouse_speed: settings.mouse_speed,
                stick: settings.stick,
                bindings: settings.bindings,
            },
        )
    }

    pub fn delete(&self, id: &str) -> Result<()> {
        let path = self.path(id);
        fs::remove_file(&path).with_context(|| format!("deleting {}", path.display()))
    }

    pub fn save_slots(&self, slots: &Slots) -> Result<()> {
        ensure!(
            !self.players_locked,
            "{} is damaged; move it before restarting",
            self.players_path().display()
        );
        write(
            &self.players_path(),
            &PlayersDocument {
                schema_version: SCHEMA_VERSION,
                players: slots.clone(),
            },
        )
    }

    fn players_path(&self) -> PathBuf {
        self.root.join("players.json")
    }

    fn path(&self, id: &str) -> PathBuf {
        self.root.join("profiles").join(format!("{id}.json"))
    }

    fn files(&self, problems: &mut Vec<String>) -> Vec<PathBuf> {
        let directory = self.root.join("profiles");
        let entries = match fs::read_dir(&directory) {
            Ok(entries) => entries,
            Err(error) => {
                if error.kind() != ErrorKind::NotFound {
                    problems.push(format!("reading {}: {error}", directory.display()));
                }
                return Vec::new();
            }
        };
        let mut paths: Vec<PathBuf> = entries
            .filter_map(|entry| Some(entry.ok()?.path()))
            .filter(|path| {
                path.extension()
                    .is_some_and(|extension| extension == "json")
            })
            .collect();
        paths.sort();
        paths
    }
}

/// By name, ignoring case.
pub fn sort(profiles: &mut [Profile]) {
    profiles.sort_by_key(|profile| (profile.name.to_string().to_lowercase(), profile.id.clone()));
}

fn load_profile(path: &Path) -> Result<Profile> {
    let document: ProfileDocument =
        read(path)?.with_context(|| format!("{} disappeared", path.display()))?;
    ensure!(
        document.schema_version == SCHEMA_VERSION,
        "unsupported schema in {}",
        path.display()
    );
    let name = Name::new(&document.name)
        .ok()
        .filter(|name| !name.units().is_empty())
        .with_context(|| format!("invalid name in {}", path.display()))?;
    ensure!(
        document
            .mouse_speed
            .is_none_or(|speed| MOUSE_SPEED.contains(&speed)),
        "mouse speed out of range in {}",
        path.display()
    );
    ensure!(
        document.stick.is_none_or(|stick| {
            let speeds = [stick.hip, stick.aimed];
            speeds
                .iter()
                .flatten()
                .all(|speed| STICK_SPEED.contains(speed))
        }),
        "stick look speed out of range in {}",
        path.display()
    );
    let id = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .with_context(|| format!("unusable file name {}", path.display()))?;
    Ok(Profile {
        id: id.into(),
        name,
        settings: Settings {
            aim_style: document.aim_style,
            mouse_speed: document.mouse_speed,
            stick: document.stick,
            bindings: document.bindings,
        },
    })
}

/// `None` when the file does not exist.
fn read<T: DeserializeOwned>(path: &Path) -> Result<Option<T>> {
    let file = match fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error).with_context(|| format!("reading {}", path.display())),
    };
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 <= MAX_BYTES,
        "{} exceeds {MAX_BYTES} bytes",
        path.display()
    );
    serde_json::from_slice(&bytes)
        .map(Some)
        .with_context(|| format!("invalid file {}", path.display()))
}

fn write(path: &Path, document: &impl Serialize) -> Result<()> {
    let bytes = serde_json::to_vec_pretty(document)?;
    ensure!(
        bytes.len() as u64 <= MAX_BYTES,
        "{} would exceed {MAX_BYTES} bytes",
        path.display()
    );
    write_atomic(path, &bytes).with_context(|| format!("saving {}", path.display()))
}

#[cfg(test)]
#[path = "tests/store.rs"]
mod tests;
