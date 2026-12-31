use std::collections::{BTreeMap, HashSet};

use ge_core::mission::{
    objectives::ObjectiveRecord,
    trigger_handlers::{LevelChange, Request},
    triggers::{
        TriggerId, Unsupported,
        runtime::{Event, Graph, Halt, PassReport, Pending, Work},
    },
};
use serde::Serialize;

/// Distinct names retained per table; later new names share one entry.
const NAME_LIMIT: usize = 64;
/// First occurrences retained in the timeline; later ones are counted only.
const TIMELINE_LIMIT: usize = 256;

pub(super) const SCOPE: &str = "Triggers, scripts and objectives run on the live player. The reference point is the player item, every room counts as visible, box shapes use an undecoded host test, occupants are the player only and sequences play without pictures or sound. Stalls name inputs nobody supplies, unanswered names the questions behind them and omitted names work that was reached and not done. The timeline holds only the first time each thing happened to a trigger. No comparison with the original was made.";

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

/// A trigger as its source names it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub struct Source {
    pub map_selector: i8,
    pub ordinal: u16,
    pub kind: String,
}

/// The first time one thing happened to one trigger.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Moment {
    pub pass: u64,
    pub trigger: Source,
    pub what: String,
}

/// An objective whose state changed during a pass.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ObjectiveChange {
    pub pass: u64,
    pub objective: String,
    pub state: u16,
}

/// A sequence that will stall its trigger, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UnreadSequence {
    pub map_selector: i8,
    pub ordinal: u16,
    pub resource: u32,
    pub definition: u32,
    pub reason: &'static str,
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
    pub unread_sequences: Vec<UnreadSequence>,
    /// Rows without a trigger because their kind, shape or provider is not
    /// reconstructed, counted by which one.
    pub gaps: BTreeMap<String, usize>,
    pub objective_rows: usize,
    /// Objectives with a nonzero state, counted by that state.
    pub objectives_by_state: BTreeMap<u16, usize>,
    /// Every state change of an objective, in order.
    pub objective_changes: Vec<ObjectiveChange>,
    /// Hint shows, hint hides and notices handed to the HUD.
    pub hud_requests: u64,
    /// Guns placed in the level whose numbers are known.
    pub placed_guns: usize,
    /// Shots that met a waiting target.
    pub targets_shot: u64,
    pub doors: usize,
    pub doors_open: usize,
    /// Presses of Use that worked a button or a door.
    pub ranges_used: u64,
    pub characters_spawned: u64,
    pub sequences_playing: usize,
    pub sequence_busy: bool,
    pub level_exit: Option<LevelExit>,
    pub stalls: BTreeMap<String, u64>,
    /// Kind-specific questions the host has no answer for.
    pub unanswered: BTreeMap<String, u64>,
    pub omitted: BTreeMap<String, u64>,
    pub timeline: Vec<Moment>,
    /// Later moments, repeats included.
    pub timeline_dropped: u64,
    /// Why no trigger runs in this mission.
    pub unavailable: Option<&'static str>,
    pub scope: &'static str,
}

/// What a gap in the level is counted under.
pub(super) fn gap(reason: Unsupported) -> String {
    match reason {
        Unsupported::Unclassified { native_type_index } => format!("type {native_type_index}"),
        Unsupported::Factory { subtype, .. } => format!("kind {:02x}", subtype & 0xffff),
        Unsupported::Shape { .. } => "shape".to_owned(),
        other => {
            let name = format!("{other:?}");
            let end = name.find(' ').unwrap_or(name.len());
            name[..end].to_owned()
        }
    }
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
    pub unanswered: BTreeMap<String, u64>,
    pub omitted: BTreeMap<String, u64>,
    pub timeline: Vec<Moment>,
    pub timeline_dropped: u64,
    pub objective_changes: Vec<ObjectiveChange>,
    states: BTreeMap<u32, u16>,
    seen: HashSet<(TriggerId, String)>,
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

impl Tally {
    /// Notes the objectives whose state differs from the last call's.
    pub fn objectives<'a>(
        &mut self,
        pass: u64,
        records: impl Iterator<Item = &'a ObjectiveRecord>,
    ) {
        for record in records {
            let (key, state) = (record.row.key, record.state);
            if self.states.insert(key, state).unwrap_or(0) == state {
                continue;
            }
            if self.objective_changes.len() < TIMELINE_LIMIT {
                self.objective_changes.push(ObjectiveChange {
                    pass,
                    objective: format!("{key:08x}"),
                    state,
                });
            }
        }
    }
}

/// A variant name without the values it carries.
fn variant(value: impl std::fmt::Debug) -> String {
    let text = format!("{value:?}");
    let end = text
        .find(|c: char| !c.is_ascii_alphanumeric())
        .unwrap_or(text.len());
    text[..end].to_owned()
}

fn source(graph: &Graph, id: TriggerId) -> Option<Source> {
    let node = graph.get(id)?;
    Some(Source {
        map_selector: node.map().map_selector,
        ordinal: node.ordinal(),
        kind: format!("{:?}", node.kind()),
    })
}

fn stall_name(graph: &Graph, halt: &Halt) -> String {
    let kind = |name: String| match graph.get(halt.trigger) {
        Some(node) => format!("{:?} {name}", node.kind()),
        None => name,
    };
    match halt.reason {
        Pending::Unavailable(what) | Pending::NotDerived(what) => what.to_owned(),
        Pending::UnsupportedKind(kind) => format!("kind {kind:?}"),
        Pending::Handler(pending) => {
            kind(format!("{:?} {}", pending.slot, variant(pending.missing)))
        }
        Pending::Script(missing) => format!("script {}", variant(missing)),
        other => variant(other),
    }
}

impl Tally {
    pub fn omit(&mut self, name: impl Into<String>) {
        count(&mut self.omitted, name.into(), 1);
    }

    pub fn unanswered(&mut self, question: impl std::fmt::Debug) {
        count(&mut self.unanswered, variant(question), 1);
    }

    fn moment(&mut self, graph: &Graph, pass: u64, id: TriggerId, what: String) {
        if self.timeline.len() == TIMELINE_LIMIT {
            if !self.seen.contains(&(id, what)) {
                self.timeline_dropped += 1;
            }
            return;
        }
        if self.seen.insert((id, what.clone()))
            && let Some(trigger) = source(graph, id)
        {
            self.timeline.push(Moment {
                pass,
                trigger,
                what,
            });
        }
    }

    pub fn record(&mut self, graph: &Graph, pass: u64, report: &PassReport) {
        for event in &report.events {
            let (id, what) = match *event {
                Event::Activated(id) => (id, "activated".to_owned()),
                Event::Deactivated(id) => (id, "deactivated".to_owned()),
                Event::Killed(id) => (id, "finished".to_owned()),
                Event::ScriptRejected { trigger, .. } => (trigger, "script rejected".to_owned()),
                Event::SequenceIgnored(id) => (id, "sequence message ignored".to_owned()),
                Event::Delivered {
                    from, to, message, ..
                } => {
                    let sender = source(graph, from).map_or(0, |sender| sender.ordinal);
                    (to, format!("message {:08x} from {sender}", message.raw()))
                }
                Event::Updated { .. } | Event::ScriptDiagnostic { .. } => continue,
            };
            self.moment(graph, pass, id, what);
        }
        for halt in report.stalls.iter().chain(&report.halted) {
            let name = stall_name(graph, halt);
            self.moment(graph, pass, halt.trigger, format!("stalled: {name}"));
            count(&mut self.stalls, name, 1);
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
