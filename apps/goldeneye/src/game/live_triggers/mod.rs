//! Triggers, objectives and trigger scripts running in the live level.
//!
//! The rules are `ge-core`'s trigger runtime. This module owns the runtime for
//! one mission, answers what the host can answer from the live player and the
//! map data, and collects what the HUD and the session have to act on. An input
//! nobody supplies stalls only the trigger that needed it; the evidence counts
//! every stall and every effect that was reached but not performed.
pub(super) mod build;
mod character;
mod cover;
mod door;
mod evidence;
mod host;
pub(super) mod pickup;
mod sequence;
mod target;

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    sync::Arc,
};

use ge_core::{
    collision::OrientedBox,
    combat::Board,
    mission::{
        objectives::ObjectiveRegistry,
        trigger_handlers::LevelChange,
        trigger_scripts::{Program, Vm},
        triggers::{
            TriggerId, TriggerKind,
            runtime::{Graph, HaltPolicy, Kinds, Message, PassReport, Runtime},
        },
    },
};

use super::split::PlayerPose;
use character::Characters;
pub(super) use character::{CharacterOrder, CharacterReport};
pub(super) use cover::Cover;
pub(crate) use door::Offer;
pub use evidence::Evidence;
#[cfg(test)]
pub use evidence::LevelExit;
use evidence::Tally;
pub(super) use evidence::UnreadSequence;
use host::Host;
pub(super) use pickup::Hands;
use pickup::Placed;
use sequence::Playing;
pub(super) use sequence::Sequence;

/// The player as triggers read it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Player {
    pub position: [f32; 3],
    /// Radians about the upright axis.
    pub yaw: f32,
    /// +0x704. The application keeps its old point while this is six.
    pub state_704: u32,
    /// +0x3a8 as f32; the reset stores 100.
    pub word_3a8: f32,
    pub byte_5e4: bool,
    pub byte_c54: bool,
    pub byte_d00: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Frame {
    pub player: Player,
    pub seconds: f32,
    pub time_scale: f32,
}

/// How the player stands, from the live player rather than its reset words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) struct Stance {
    /// +0xc54.
    pub crouched: bool,
    /// +0xd00, aiming down the sights.
    pub aiming: bool,
}

/// The shared resource-state values triggers read and write.
pub(super) trait Resources {
    fn read(&mut self, token: u32) -> Option<u32>;
    fn write(&mut self, token: u32, value: u32) -> bool;
}

/// What one pass wants shown, in the order the triggers issued it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum HudRequest {
    ShowHint(u32),
    HideHint(u32),
    Notice(u32),
    /// A notice followed by "(count/total)".
    Count {
        token: u32,
        count: u32,
        total: u32,
    },
}

/// A sound a trigger started.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct TriggerSound {
    pub resource: u32,
    pub at: Option<[f32; 3]>,
}

#[derive(Debug, Clone)]
pub(super) enum Shape {
    /// The descriptor is not a kind the host can test.
    Unreadable,
    Box(OrientedBox),
}

impl Shape {
    fn contains(&self, point: [f32; 3]) -> Option<bool> {
        match self {
            Self::Unreadable => None,
            Self::Box(placed) => placed.contains(point).ok(),
        }
    }
}

/// The volume of one trigger, as its constructor derived it.
#[derive(Debug, Clone)]
pub(super) struct Volume {
    /// Row number in the source map.
    pub row: u16,
    pub position: [f32; 3],
    /// Radians, about the upright axis.
    pub yaw: f32,
    /// `None` when the constructor's radius is not known.
    pub radius_squared: Option<f32>,
    pub shape: Option<Shape>,
}

type Volumes = HashMap<TriggerId, Volume>;

/// Everything the passes read that does not change during the mission.
pub(super) struct Level {
    pub hash: u32,
    pub difficulty: u8,
    /// The start point New Game asked for.
    pub requested_start: u32,
    pub programs: HashMap<TriggerId, Arc<Program>>,
    /// Triggers whose map script exists but could not be read.
    pub unread_programs: Vec<TriggerId>,
    pub unread_sequences: Vec<UnreadSequence>,
    pub gaps: BTreeMap<String, usize>,
    pub volumes: Volumes,
    pub cover: Cover,
    /// Numeric 0 of every StartPoint.
    pub start_points: HashMap<TriggerId, u32>,
    /// Sequences by the trigger that creates them.
    pub sequences: HashMap<TriggerId, Sequence>,
    /// Guns by the `Range27` that gives them.
    pub guns: HashMap<TriggerId, Placed>,
    /// Doors and covers, by the trigger that owns them.
    pub doors: HashMap<TriggerId, door::Barrier>,
    /// Smart objects by their id, `5270xxxx`.
    pub smart_objects: HashMap<u32, character::SmartObject>,
    /// Inventory keys of the two guns script op 0x7f accepts.
    pub default_guns: Vec<u32>,
}

/// Mutable host state the runtime's queries see.
struct State {
    /// Tree passes begun; stands in for the application's frame counter.
    frame: u64,
    objectives: Option<ObjectiveRegistry>,
    hud: Vec<HudRequest>,
    sounds: Vec<TriggerSound>,
    playing: Vec<Playing>,
    next_instance: u64,
    reference_point: Option<[f32; 3]>,
    prompt_fade: f32,
    targets_shot: u64,
    characters: Characters,
    doors: door::Doors,
    /// Guns now lying in the level, by their trigger.
    lying: Vec<TriggerId>,
    sequence_busy: bool,
    /// Registration-time scripts run before any item is linked to a StartPoint.
    starting: bool,
    tally: Tally,
}

pub(super) struct LiveTriggers {
    runtime: Runtime,
    level: Level,
    state: State,
    passes: u64,
    hud_requests: u64,
    /// The level a trigger sent the player to. This level has ended.
    exit: Option<LevelChange>,
}

impl LiveTriggers {
    /// Each gun a trigger can give, in a steady order.
    pub fn gun_ids(&self) -> Vec<ge_core::combat::GunId> {
        let guns = self.level.guns.values();
        let ids: BTreeSet<_> = guns
            .map(|gun| (gun.inventory_key, gun.attachments))
            .collect();
        ids.into_iter()
            .map(|(inventory_key, attachments)| ge_core::combat::GunId {
                inventory_key,
                attachments,
            })
            .collect()
    }

    pub fn new(graph: Graph, level: Level, objectives: Option<ObjectiveRegistry>) -> Self {
        let mut runtime = Runtime::new(graph, Kinds::tutorial());
        runtime.set_halt_policy(HaltPolicy::Continue);
        Self {
            runtime,
            level,
            state: State {
                frame: 0,
                objectives,
                hud: Vec::new(),
                sounds: Vec::new(),
                playing: Vec::new(),
                next_instance: host::FIRST_INSTANCE,
                reference_point: None,
                prompt_fade: 0.0,
                doors: door::Doors::default(),
                lying: Vec::new(),
                targets_shot: 0,
                characters: Characters::default(),
                sequence_busy: false,
                starting: false,
                tally: Tally::default(),
            },
            passes: 0,
            hud_requests: 0,
            exit: None,
        }
    }

    /// Starts the scripts of triggers that were registered active. The first
    /// player's StartPoint already ran its creation event during loading, so it
    /// keeps that instance.
    pub fn start(
        &mut self,
        frame: &Frame,
        resources: &mut dyn Resources,
        start_point: Option<(TriggerId, Box<Vm>)>,
    ) {
        self.state.starting = true;
        self.drive(frame, resources, None, |runtime, host| {
            let mut reports = Vec::new();
            if let Some((id, script)) = start_point {
                reports.push(runtime.adopt_script(host, id, script));
            }
            reports.push(runtime.start_registered_scripts(host));
            reports
        });
        self.state.starting = false;
    }

    /// One in-mission update: the pending level, the tree pass, then the owned
    /// sequences, which the original updates later in the frame with its items.
    /// Returns what the HUD should show, in order.
    ///
    /// `hands` is what the player carries, `None` when they carry nothing and
    /// cannot take anything.
    pub fn pass(
        &mut self,
        frame: &Frame,
        resources: &mut dyn Resources,
        mut hands: Option<&mut Hands<'_>>,
    ) -> Vec<HudRequest> {
        if self.exit.is_none() {
            self.exit = self.runtime.take_level_change();
        }
        if self.exit.is_some() {
            return Vec::new();
        }
        self.passes += 1;
        self.state.frame = self.passes;
        self.state.prompt_fade = (self.state.prompt_fade - frame.seconds).max(0.0);
        for (trigger, report) in std::mem::take(&mut self.state.characters.reports) {
            self.hear(frame, resources, hands.as_deref_mut(), trigger, report);
        }
        let press = hands.as_deref_mut().and_then(|hands| {
            hands.offer = self.state.doors.offer.take().map(|(_, offer)| offer);
            // What was on offer comes before a gun on the ground.
            hands.offer?;
            Some(std::mem::take(&mut hands.use_pressed))
        });
        self.drive(frame, resources, hands.as_deref_mut(), |runtime, host| {
            vec![runtime.tree_pass(host)]
        });
        self.use_ranges(frame, resources, hands.as_deref_mut(), press == Some(true));
        // An update without its item means the character was lost.
        for (trigger, character) in &self.state.characters.living {
            self.runtime.attach_item(*trigger, character.item);
        }
        self.play_sequences(frame, resources, hands);
        let shown = std::mem::take(&mut self.state.hud);
        self.hud_requests += shown.len() as u64;
        shown
    }

    /// Sounds started since the last call.
    pub fn take_sounds(&mut self) -> Vec<TriggerSound> {
        std::mem::take(&mut self.state.sounds)
    }

    /// Applies one report of a character that still lives.
    fn hear(
        &mut self,
        frame: &Frame,
        resources: &mut dyn Resources,
        hands: Option<&mut Hands<'_>>,
        trigger: TriggerId,
        report: CharacterReport,
    ) {
        let characters = &mut self.state.characters;
        let Some(character) = characters.living.get_mut(&trigger) else {
            return;
        };
        match report {
            CharacterReport::Moved(position) => character.position = position,
            CharacterReport::Gone => {
                let item = character.item;
                characters.living.remove(&trigger);
                self.runtime.item_gone(trigger, item);
            }
            CharacterReport::Event { event, word } => {
                self.drive(frame, resources, hands, |runtime, host| {
                    vec![runtime.script_event(host, trigger, event, word)]
                });
            }
        }
    }

    /// Lets spawners succeed. Call it once if the orders are carried out.
    #[cfg_attr(not(test), expect(dead_code, reason = "The enemies will call it."))]
    pub fn serve_characters(&mut self) {
        self.state.characters.served = true;
    }

    /// What the passes since the last call want done with characters.
    #[cfg_attr(not(test), expect(dead_code, reason = "The enemies will call it."))]
    pub fn take_character_orders(&mut self) -> Vec<CharacterOrder> {
        std::mem::take(&mut self.state.characters.orders)
    }

    /// Every spot and zone the level has. It never changes.
    #[cfg_attr(not(test), expect(dead_code, reason = "The enemies will call it."))]
    pub fn cover(&self) -> &Cover {
        &self.level.cover
    }

    /// Which of them can be used after the last pass.
    #[cfg_attr(not(test), expect(dead_code, reason = "The enemies will call it."))]
    pub fn cover_enabled(&self) -> cover::Enabled {
        self.level.cover.enabled(self.runtime.graph())
    }

    /// Whether a point, such as an enemy's feet, is inside the zone.
    #[cfg_attr(not(test), expect(dead_code, reason = "The enemies will call it."))]
    pub fn zone_contains(&self, zone: usize, point: [f32; 3]) -> bool {
        let level = &self.level;
        level.cover.zone_contains(zone, point, &level.volumes)
    }

    /// Queues what a character did. The next pass hears it first, in order.
    #[cfg_attr(not(test), expect(dead_code, reason = "The enemies will call it."))]
    pub fn report_character(&mut self, trigger: TriggerId, report: CharacterReport) {
        self.state.characters.reports.push((trigger, report));
    }

    fn play_sequences(
        &mut self,
        frame: &Frame,
        resources: &mut dyn Resources,
        mut hands: Option<&mut Hands<'_>>,
    ) {
        let seconds = frame.seconds * frame.time_scale;
        for index in 0..self.state.playing.len() {
            let owner = self.state.playing[index].owner;
            // The sequence is looked up again each time: a delivery can delete it.
            self.state.playing[index].advance(seconds);
            while let Some(due) = {
                let playing = &mut self.state.playing[index];
                let due = playing.next_due(
                    |resource| resources.read(resource).is_some_and(|value| value > 0),
                    self.runtime.messaged(owner),
                );
                if playing.take_forgotten() {
                    self.runtime.clear_messaged(owner);
                }
                due
            } {
                self.drive(frame, resources, hands.as_deref_mut(), |runtime, host| {
                    vec![runtime.sequence_message(
                        host,
                        owner,
                        Message::new(due.message),
                        due.selector,
                    )]
                });
            }
            if self.state.playing[index].ended() {
                let item = self.state.playing[index].item;
                self.drive(frame, resources, hands.as_deref_mut(), |runtime, host| {
                    // The done word is Radius03's; a Generic keeps other data there.
                    let radius03 = runtime
                        .graph()
                        .get(owner)
                        .is_some_and(|node| node.kind() == TriggerKind::Radius03);
                    let report = radius03.then(|| runtime.sequence_finished(host, owner));
                    runtime.item_gone(owner, item);
                    report.into_iter().collect()
                });
            }
        }
        self.state.playing.retain(|playing| !playing.ended());
    }

    fn drive(
        &mut self,
        frame: &Frame,
        resources: &mut dyn Resources,
        hands: Option<&mut Hands<'_>>,
        body: impl FnOnce(&mut Runtime, &mut Host<'_, '_>) -> Vec<PassReport>,
    ) {
        if frame.player.state_704 != 6 {
            self.state.reference_point = Some(frame.player.position);
        }
        let reports = body(
            &mut self.runtime,
            &mut Host {
                level: &self.level,
                state: &mut self.state,
                frame,
                resources,
                hands,
            },
        );
        let records = self.state.objectives.iter().flat_map(|o| o.records());
        self.state.tally.objectives(self.passes, records);
        for report in &reports {
            self.state
                .tally
                .record(self.runtime.graph(), self.passes, report);
        }
    }

    /// Where a trigger of the map stands, by its row. Of several maps the first
    /// one counts.
    pub fn stand(&self, row: u16) -> Option<PlayerPose> {
        let volumes = self.level.volumes.iter();
        let (_, volume) = volumes
            .filter(|(_, volume)| volume.row == row)
            .min_by_key(|(id, _)| id.get())?;
        Some(PlayerPose {
            position: volume.position,
            yaw: volume.yaw,
        })
    }

    /// The boards that wait for a shot, each with the trigger it belongs to.
    pub fn boards(&self) -> Vec<(TriggerId, Board)> {
        let waiting = self.state.playing.iter().filter(|p| p.wants_shot());
        waiting
            .filter_map(|playing| {
                let position = self.level.volumes.get(&playing.owner)?.position;
                let node = self.runtime.graph().get(playing.owner)?;
                Some((playing.owner, target::board(node.word78(), position)))
            })
            .collect()
    }

    /// The frame of the object a trigger placed, or `None` while there is none.
    /// Doors, covers and boards are drawn on their own.
    pub fn object_frame(&self, trigger: TriggerId) -> Option<f32> {
        let node = self.runtime.graph().get(trigger)?;
        if !node.is_active() || self.level.doors.contains_key(&trigger) {
            return None;
        }
        let Some(sequence) = self.level.sequences.get(&trigger) else {
            return Some(0.);
        };
        let playing = self.state.playing.iter().find(|p| p.owner == trigger)?;
        (!sequence.is_target()).then_some(playing.frame())
    }

    /// A player's bullet met the board of this trigger.
    pub fn shot(&mut self, trigger: TriggerId) {
        let playing = self.state.playing.iter_mut();
        for playing in playing.filter(|p| p.owner == trigger && p.wants_shot()) {
            playing.shot();
            self.state.targets_shot += 1;
        }
    }

    /// Where placed guns lie now, for drawing.
    pub fn lying(&self) -> impl Iterator<Item = [f32; 3]> + '_ {
        let volumes = &self.level.volumes;
        let lying = self.state.lying.iter();
        lying.filter_map(|id| Some(volumes.get(id)?.position))
    }

    pub fn evidence(&self) -> Evidence {
        let nodes = self.runtime.graph().nodes();
        let count = |test: fn(&ge_core::mission::triggers::runtime::Node) -> bool| {
            nodes.iter().filter(|node| test(node)).count()
        };
        let mut objectives = BTreeMap::new();
        for record in self.state.objectives.iter().flat_map(|o| o.records()) {
            if record.state != 0 {
                *objectives.entry(record.state).or_default() += 1;
            }
        }
        Evidence {
            passes: self.passes,
            triggers: nodes.len(),
            active_triggers: count(|node| node.is_active()),
            finished_triggers: count(|node| node.is_dead()),
            scripts: count(|node| node.script().is_some()),
            halted_scripts: count(|node| node.script_halted()),
            unread_scripts: self.level.unread_programs.len(),
            unread_sequences: self.level.unread_sequences.clone(),
            gaps: self.level.gaps.clone(),
            objective_rows: self
                .state
                .objectives
                .as_ref()
                .map_or(0, |objectives| objectives.records().len()),
            objectives_by_state: objectives,
            objective_changes: self.state.tally.objective_changes.clone(),
            hud_requests: self.hud_requests,
            placed_guns: self.level.guns.len(),
            doors: self.level.doors.len(),
            doors_open: self.state.doors.open.len(),
            ranges_used: self.state.doors.used,
            targets_shot: self.state.targets_shot,
            characters_spawned: self.state.characters.spawned,
            sequences_playing: self.state.playing.len(),
            sequence_busy: self.state.sequence_busy,
            level_exit: self.exit.map(evidence::LevelExit::from),
            stalls: self.state.tally.stalls.clone(),
            unanswered: self.state.tally.unanswered.clone(),
            omitted: self.state.tally.omitted.clone(),
            timeline: self.state.tally.timeline.clone(),
            timeline_dropped: self.state.tally.timeline_dropped,
            unavailable: None,
            scope: evidence::SCOPE,
        }
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
