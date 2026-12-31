//! The last split-screen setup, kept in a file of its own beside the frontend
//! settings. Older builds refuse settings files with fields they do not know.
use super::preferences::{self, write_atomic};
use anyhow::{Result, ensure};
use ge_core::versus::MatchSetup;
use std::path::{Path, PathBuf};

const MAX_BYTES: u64 = 4096;

pub struct SavedSetup {
    /// `None` keeps the setup for this run only.
    path: Option<PathBuf>,
    saved: MatchSetup,
    failed: bool,
}

/// Where the setup is kept. Hidden and bounded runs neither read nor change
/// the player's own unless a settings file is named.
pub fn path(settings_file: Option<&Path>, interactive: bool) -> Option<PathBuf> {
    let settings = match settings_file {
        Some(path) => path.to_owned(),
        None if interactive => preferences::default_path()
            .inspect_err(|error| eprintln!("the match setup will not be saved: {error:#}"))
            .ok()?,
        None => return None,
    };
    Some(settings.with_extension("split-screen.json"))
}

impl SavedSetup {
    /// A file that cannot be read is reported and left alone.
    pub fn open(path: Option<PathBuf>) -> Self {
        let read = path.as_deref().map(read).transpose();
        match read {
            Ok(saved) => Self {
                path,
                saved: saved.flatten().unwrap_or_default(),
                failed: false,
            },
            Err(error) => {
                eprintln!("match setup file left unchanged: {error:#}");
                Self {
                    path: None,
                    saved: MatchSetup::default(),
                    failed: false,
                }
            }
        }
    }

    pub fn setup(&self) -> MatchSetup {
        self.saved
    }

    /// Whether the latest write failed, so that it is worth another try.
    pub fn failed(&self) -> bool {
        self.failed
    }

    /// Writes a changed setup. A failed write is reported; the setup still
    /// applies for this run.
    pub fn save(&mut self, setup: MatchSetup) {
        if setup == self.saved {
            self.failed = false;
            return;
        }
        let Some(path) = &self.path else {
            self.saved = setup;
            return;
        };
        let result = serde_json::to_vec_pretty(&setup)
            .map_err(Into::into)
            .and_then(|bytes| write_atomic(path, &bytes));
        self.failed = result.is_err();
        match result {
            Ok(()) => self.saved = setup,
            Err(error) => eprintln!("cannot save the match setup: {error:#}"),
        }
    }
}

fn read(path: &Path) -> Result<Option<MatchSetup>> {
    let bytes = match std::fs::metadata(path) {
        Ok(data) => {
            ensure!(data.len() <= MAX_BYTES, "{} is too large", path.display());
            std::fs::read(path)?
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    Ok(Some(
        serde_json::from_slice::<MatchSetup>(&bytes)?.repaired(),
    ))
}

#[cfg(test)]
#[path = "tests/match_setup.rs"]
mod tests;
