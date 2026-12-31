use std::collections::BTreeMap;

use ge_core::mission::{
    trigger_handlers::{LevelChange, Request},
    triggers::runtime::{Halt, PassReport, Pending, Work},
};
use serde::Serialize;

/// Distinct names retained per table; later new names share one entry.
const NAME_LIMIT: usize = 64;

pub(super) const SCOPE: &str = "Triggers, scripts and objectives run on the live player. The reference point is the player item, every room counts as visible, box shapes use an undecoded host test, occupants are the player only and sequences play without pictures or sound. Stalls name inputs nobody supplies; omitted names work that was reached and not done. No comparison with the original was made.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct LevelExit {
    pub level: u32,
    pub entrance: u32,
}

impl From<LevelChange> for LevelExit {
    fn from(change: LevelChange) -> Self {
        Self {
            level: change.level,
            entrance: change.entrance,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Evidence {
    pub passes: u64,
    pub triggers: usize,
    pub active_triggers: usize,
    pub finished_triggers: usize,
    pub scripts: usize,
    pub halted_scripts: usize,
    /// Map scripts that exist but could not be read.
    pub unread_scripts: usize,
    pub objective_rows: usize,
    /// Objectives with a nonzero state, counted by that state.
    pub objectives_by_state: BTreeMap<u16, usize>,
    /// Hint shows, hint hides and notices handed to the HUD.
    pub hud_requests: u64,
    pub sequences_playing: usize,
    pub sequence_busy: bool,
    pub level_exit: Option<LevelExit>,
    pub stalls: BTreeMap<String, u64>,
    pub omitted: BTreeMap<String, u64>,
    /// Why no trigger runs in this mission.
    pub unavailable: Option<&'static str>,
    pub scope: &'static str,
}

impl Evidence {
    pub(in crate::game) fn unavailable(reason: &'static str) -> Self {
        Self {
            unavailable: Some(reason),
            scope: SCOPE,
            ..Self::default()
        }
    }
}

#[derive(Default)]
pub(super) struct Tally {
    pub stalls: BTreeMap<String, u64>,
    pub omitted: BTreeMap<String, u64>,
}

fn count(table: &mut BTreeMap<String, u64>, name: String, by: u64) {
    let name = if table.len() < NAME_LIMIT || table.contains_key(&name) {
        name
    } else {
        "other".to_owned()
    };
    let total = table.entry(name).or_default();
    *total = total.saturating_add(by);
}

/// A variant name without the values it carries.
fn variant(value: impl std::fmt::Debug) -> String {
    let text = format!("{value:?}");
    let end = text
        .find(|c: char| !c.is_ascii_alphanumeric())
        .unwrap_or(text.len());
    text[..end].to_owned()
}

fn stall_name(halt: &Halt) -> String {
    match halt.reason {
        Pending::Unavailable(what) | Pending::NotDerived(what) => what.to_owned(),
        Pending::UnsupportedKind(kind) => format!("kind {kind:?}"),
        Pending::Handler(pending) => {
            format!("{:?} {}", pending.slot, variant(pending.missing))
        }
        Pending::Script(missing) => format!("script {}", variant(missing)),
        other => variant(other),
    }
}

impl Tally {
    pub fn omit(&mut self, name: impl Into<String>) {
        count(&mut self.omitted, name.into(), 1);
    }

    pub fn record(&mut self, report: &PassReport) {
        for halt in report.stalls.iter().chain(&report.halted) {
            count(&mut self.stalls, stall_name(halt), 1);
        }
        if report.stalls_dropped != 0 {
            count(
                &mut self.stalls,
                "other".to_owned(),
                report.stalls_dropped as u64,
            );
        }
        for request in &report.requests {
            match request.work {
                // Taken by the next update.
                Work::Trigger(Request::LevelChange(_)) => {}
                Work::Trigger(work) => self.omit(variant(work)),
                Work::Kind(work) => self.omit(variant(work)),
                Work::Script(work) => self.omit(variant(work)),
                work => self.omit(variant(work)),
            }
        }
    }
}
