//! The live level's answers to trigger rules. Anything without an owner here
//! stays unavailable, which stalls the trigger that asked.
use std::sync::Arc;

use ge_core::mission::{
    objectives::ObjectiveRegistry,
    trigger_handlers::{
        ItemHandle as HandlerItem, KindEffect, KindReply, Occupant, OccupantQuery, PromptFade,
        Request,
    },
    trigger_scripts::{CreateGate, ScriptEffect, ScriptQuery},
    triggers::{
        AnimatorId, AnimatorRequest, TriggerId,
        runtime::{
            AnimatorStart, Applied, AttachedOp, AttachedOutcome, Effects, Environment, HintOutcome,
            ItemHandle, Message, Services, Work, creation_gate, distance_squared,
        },
    },
};

use super::{CharacterOrder, character::Character};
use super::{
    Frame, Hands, HudRequest, Level, Resources, State, TriggerSound, pickup, sequence::Playing,
};

/// Identities made here start above every item and registration-time animator.
pub(super) const FIRST_INSTANCE: u64 = 1 << 40;
const PLAYER: Occupant = Occupant(1);
/// Occupant query bit under which Radius1b looks for the player.
const PLAYER_BIT: u32 = 1;
/// Resource tokens that name one sound.
const SOUND_CLASS: u32 = 0x2d70;
/// StartPoint checkpoint: shown unless option bit 5 is set.
const CHECKPOINT_NOTICE: u32 = 0x4300_0007;
const CHECKPOINT_SILENT: u32 = 0x20;

pub(super) struct Host<'a, 'h> {
    pub level: &'a Level,
    pub state: &'a mut State,
    pub frame: &'a Frame,
    pub resources: &'a mut dyn Resources,
    /// What the player carries, during a pass.
    pub hands: Option<&'a mut Hands<'h>>,
}

impl Host<'_, '_> {
    fn instance(&mut self) -> u64 {
        let id = self.state.next_instance;
        self.state.next_instance += 1;
        id
    }

    fn delete_sequence(&mut self, item: ItemHandle) -> bool {
        let playing = self.state.playing.iter_mut().find(|p| p.item == item);
        playing.map(|playing| playing.deleted = true).is_some()
    }

    /// Orders a trigger's character, if somebody will carry that out.
    fn spawn(&mut self, trigger: TriggerId) -> bool {
        let Some(volume) = self.level.volumes.get(&trigger) else {
            return false;
        };
        if !self.state.characters.served {
            return false;
        }
        let item = ItemHandle(self.instance());
        let characters = &mut self.state.characters;
        let character = Character {
            item,
            position: volume.position,
            fade: 1.0,
        };
        characters.living.insert(trigger, character);
        characters.spawned += 1;
        characters.orders.push(CharacterOrder::Spawn {
            trigger,
            row: volume.row,
            position: volume.position,
            yaw: volume.yaw,
        });
        true
    }

    /// Passes a trigger's message on to its sequence.
    fn tell(&mut self, item: ItemHandle, message: Message) -> bool {
        let playing = self.state.playing.iter_mut().find(|p| p.item == item);
        playing.map(|playing| playing.message(message)).is_some()
    }

    /// Plays the sequence a trigger owns, if it was read.
    fn start_sequence(&mut self, trigger: TriggerId) -> Option<ItemHandle> {
        let sequence = self.level.sequences.get(&trigger)?.clone();
        let item = ItemHandle(self.instance());
        self.state
            .playing
            .push(Playing::new(trigger, item, sequence));
        Some(item)
    }

    /// Offers the player the gun a trigger holds. `None` when it holds
    /// something the host does not know.
    fn take(&mut self, trigger: TriggerId, effect: KindEffect) -> Option<KindReply> {
        let KindEffect::PickupTake { options, state, .. } = effect else {
            return None;
        };
        let placed = self.level.guns.get(&trigger)?;
        // The original does nothing without a local player either.
        let state = match &mut self.hands {
            Some(hands) => {
                if pickup::unlimited(state) {
                    self.state.tally.omit("unlimited ammunition");
                }
                hands.take(trigger, placed, options, state, self.frame.player.position)
            }
            None => state,
        };
        Some(KindReply::Pickup(state))
    }

    fn player_inside(&mut self, trigger: TriggerId) -> Option<bool> {
        let volume = self.level.volumes.get(&trigger)?;
        let point = self.frame.player.position;
        // NaN is outside.
        if distance_squared(volume.position, point) <= volume.radius_squared? {
            volume
                .shape
                .as_ref()
                .map_or(Some(true), |shape| shape.contains(point))
        } else {
            Some(false)
        }
    }
}

impl Environment for Host<'_, '_> {
    fn reference_point(&mut self) -> Option<[f32; 3]> {
        self.state.reference_point
    }
    /// Host adaptation: every map room is resident and drawn.
    fn room_visible(&mut self, _: TriggerId, _: u16, _: Option<ItemHandle>) -> Option<bool> {
        Some(true)
    }
    fn shape_contains(&mut self, trigger: TriggerId, point: [f32; 3]) -> Option<bool> {
        self.level
            .volumes
            .get(&trigger)?
            .shape
            .as_ref()?
            .contains(point)
    }
    fn flag_writes_muted(&mut self) -> Option<bool> {
        Some(false)
    }
    fn flag_value(&mut self, resource: u32) -> Option<u32> {
        self.resources.read(resource)
    }
}

impl Effects for Host<'_, '_> {
    /// A `Generic`'s resource is a numbered flag, or names a sound.
    fn store_flag(&mut self, trigger: TriggerId, resource: u32, value: i32) -> Applied {
        if resource >> 16 == SOUND_CLASS {
            let at = self.level.volumes.get(&trigger).map(|v| v.position);
            self.state.sounds.push(TriggerSound { resource, at });
        } else if !self.resources.write(resource, value as u32) {
            self.state
                .tally
                .omit(format!("trigger flag {resource:#010x}"));
        }
        Applied::Done
    }
    fn show_tutorial_hint(&mut self, token: u32) -> HintOutcome {
        self.state.hud.push(HudRequest::ShowHint(token));
        HintOutcome::Done
    }
    fn after_tutorial_hint(&mut self) -> Applied {
        self.state.tally.omit("after tutorial hint");
        Applied::Done
    }
    fn hide_tutorial_hint(&mut self, token: u32) -> HintOutcome {
        self.state.hud.push(HudRequest::HideHint(token));
        HintOutcome::Done
    }
    fn start_animator(&mut self, request: AnimatorRequest) -> AnimatorStart {
        if self.level.unread_programs.contains(&request.trigger) {
            return AnimatorStart::Unavailable;
        }
        let Some(program) = self.level.programs.get(&request.trigger).map(Arc::clone) else {
            return AnimatorStart::MapDataMissing;
        };
        let id = AnimatorId::new(self.instance()).expect("nonzero script instance");
        AnimatorStart::Script { id, program }
    }
    fn animator_signal(&mut self, _: AnimatorId, _: u32) -> Applied {
        Applied::Unavailable
    }
    fn animator_message(&mut self, _: AnimatorId, _: u32, _: Message) -> Applied {
        Applied::Unavailable
    }
    /// Releases a registration-time placeholder, which runs nothing.
    fn destroy_animator(&mut self, _: AnimatorId) -> Applied {
        Applied::Done
    }
    fn attached(
        &mut self,
        trigger: TriggerId,
        item: Option<ItemHandle>,
        op: AttachedOp,
    ) -> AttachedOutcome {
        // Some doors and covers belong to a sequence and hear its messages.
        if let AttachedOp::Message(message) = op
            && let Some(door) = self.level.doors.get(&trigger)
        {
            self.state.doors.heard(trigger, door.kind, message);
        }
        match op {
            AttachedOp::Spawn { .. } => {
                if let Some(item) = self.start_sequence(trigger) {
                    return AttachedOutcome::Spawned(item);
                }
                self.state.tally.omit("attached item spawn");
                AttachedOutcome::NotSpawned
            }
            // Sequences have no item lists to leave.
            AttachedOp::Detach => AttachedOutcome::Done,
            AttachedOp::Release if self.state.characters.remove(trigger) => AttachedOutcome::Done,
            AttachedOp::Release => {
                if !item.is_some_and(|item| self.delete_sequence(item)) {
                    self.state.tally.omit("attached item release");
                }
                AttachedOutcome::Done
            }
            AttachedOp::Message(message) if item.is_some_and(|item| self.tell(item, message)) => {
                AttachedOutcome::Done
            }
            AttachedOp::Message(_)
            | AttachedOp::Hide
            | AttachedOp::Wake
            | AttachedOp::Fade { .. } => {
                self.state.tally.omit("attached item update");
                AttachedOutcome::Done
            }
        }
    }
}

impl Services for Host<'_, '_> {
    fn perform(&mut self, trigger: TriggerId, work: Work) -> Applied {
        match work {
            Work::ResourceNotify { token, value, .. } if self.resources.write(token, value) => {}
            Work::Notice(token) => self.state.hud.push(HudRequest::Notice(token)),
            // The maps never move, so a placed shape is already current.
            Work::RefreshShape => {}
            // Nothing takes the lock here.
            Work::ClearContextLock => {}
            Work::Trigger(Request::SequenceBusy(busy)) => self.state.sequence_busy = busy,
            Work::Trigger(Request::PromptFade(fade)) => {
                self.state.prompt_fade = match fade {
                    PromptFade::Begin { seconds_bits, .. } => f32::from_bits(seconds_bits),
                    PromptFade::Reset => 0.0,
                };
            }
            Work::Trigger(Request::ItemDelete(item))
                if self.delete_sequence(ItemHandle(item.0)) => {}
            Work::Kind(KindEffect::Actor12MarkActor) => {
                self.state.characters.remove(trigger);
            }
            Work::Kind(KindEffect::Actor12SetFade { value_bits }) => {
                if let Some(character) = self.state.characters.living.get_mut(&trigger) {
                    character.fade = f32::from_bits(value_bits);
                }
            }
            Work::Kind(KindEffect::Actor12OrderPlayer)
                if self.state.characters.living.contains_key(&trigger) =>
            {
                let order = CharacterOrder::FacePlayer(trigger);
                self.state.characters.orders.push(order);
            }
            Work::Script(ScriptEffect::StripToDefaultWeapon) if self.hands.is_some() => {
                if let Some(hands) = &mut self.hands {
                    hands.guns.keep_only(&self.level.default_guns);
                }
            }
            Work::Script(ScriptEffect::ObjectiveCount { key, count, total }) => {
                let Some(objectives) = &mut self.state.objectives else {
                    return Applied::Unavailable;
                };
                if let Some(record) = objectives.find(key) {
                    self.state.hud.push(HudRequest::Count {
                        token: record.row.title_text_raw,
                        count,
                        total,
                    });
                }
            }
            // Files are read when something asks for them.
            Work::Script(
                ScriptEffect::PreloadClear
                | ScriptEffect::PreloadAdd { .. }
                | ScriptEffect::PreloadSend,
            ) => {}
            Work::Script(effect) if self.state.characters.living.contains_key(&trigger) => {
                let order = match effect {
                    ScriptEffect::CharacterSmartObject(id) => {
                        let Some(place) = self.level.smart_objects.get(&id) else {
                            self.state.tally.omit("smart object that is not there");
                            return Applied::Done;
                        };
                        CharacterOrder::Use(trigger, *place)
                    }
                    ScriptEffect::CharacterMode(mode) => CharacterOrder::Mode(trigger, mode),
                    ScriptEffect::CharacterBank(bank) => CharacterOrder::Bank(trigger, bank),
                    ScriptEffect::CharacterPath { path, from } => CharacterOrder::Path {
                        trigger,
                        path,
                        from,
                    },
                    _ => return Applied::Unavailable,
                };
                self.state.characters.orders.push(order);
            }
            // Only the gun itself is drawn; its item is not built.
            Work::Kind(KindEffect::RangeSpawn) if self.level.guns.contains_key(&trigger) => {
                if !self.state.lying.contains(&trigger) {
                    self.state.lying.push(trigger);
                }
            }
            // Doors stand from the start.
            Work::Kind(KindEffect::RangeSpawn) if self.level.doors.contains_key(&trigger) => {}
            Work::Kind(KindEffect::RangeRefresh) => self.state.doors.ranges.push(trigger),
            Work::Kind(KindEffect::DoorOpen) => {
                self.state.doors.open.insert(trigger);
            }
            Work::Kind(KindEffect::DoorClose) => {
                self.state.doors.open.remove(&trigger);
            }
            Work::Kind(KindEffect::DoorHold) => {
                self.state.doors.held.insert(trigger);
            }
            Work::Kind(KindEffect::PickupUnregister) => {
                self.state.lying.retain(|lying| *lying != trigger);
            }
            Work::Kind(KindEffect::Checkpoint { options, .. }) => {
                if options & CHECKPOINT_SILENT == 0 {
                    self.state.hud.push(HudRequest::Notice(CHECKPOINT_NOTICE));
                }
                // The checkpoint itself is not stored.
                return Applied::Unavailable;
            }
            _ => return Applied::Unavailable,
        }
        Applied::Done
    }
    fn resource_query(&mut self, token: u32) -> Option<u32> {
        self.resources.read(token)
    }
    fn objectives(&mut self) -> Option<&mut ObjectiveRegistry> {
        self.state.objectives.as_mut()
    }
    /// Only the player can occupy a volume: no other character is alive yet.
    fn occupant(&mut self, trigger: TriggerId, query: OccupantQuery) -> Option<Option<Occupant>> {
        let (OccupantQuery::Primary(flags) | OccupantQuery::Alternate(flags)) = query;
        if flags & PLAYER_BIT == 0 {
            return None;
        }
        self.player_inside(trigger)
            .map(|inside| inside.then_some(PLAYER))
    }
    fn kind_query(&mut self, trigger: TriggerId, effect: KindEffect) -> Option<KindReply> {
        match effect {
            // Each spawner looks once every four frames, staggered by row.
            KindEffect::Actor12VariantMatches => {
                let row = self.level.volumes.get(&trigger)?.row;
                let turn = self.state.frame % 4 == u64::from(row % 4);
                return Some(KindReply::Flag(turn));
            }
            // The files are read when something asks for them, so the step's
            // load is always over.
            KindEffect::Radius74Step => return Some(KindReply::Flag(true)),
            KindEffect::DoorwayBehind => {
                let volume = self.level.volumes.get(&trigger)?;
                let behind = ge_core::mission::trigger_handlers::range_use::behind(
                    volume.position,
                    volume.yaw,
                    self.state.reference_point?,
                );
                return Some(KindReply::Flag(behind));
            }
            // Every room is resident.
            KindEffect::Actor12InWindow => {
                return self.player_inside(trigger).map(KindReply::Flag);
            }
            KindEffect::Actor12Spawn if self.spawn(trigger) => {
                return Some(KindReply::Flag(true));
            }
            // A living character is awake, and every room is resident.
            KindEffect::Actor12ActorIdle => return Some(KindReply::Flag(false)),
            KindEffect::Actor12ActorResident => return Some(KindReply::Flag(true)),
            KindEffect::Actor12Fade => {
                let character = self.state.characters.living.get(&trigger)?;
                return Some(KindReply::Value(character.fade.to_bits()));
            }
            KindEffect::PickupTake { .. } => {
                let reply = self.take(trigger, effect);
                if reply.is_none() {
                    self.state.tally.unanswered(effect);
                }
                return reply;
            }
            _ => {}
        }
        let item = match effect {
            KindEffect::Radius03Spawn { .. } => self.start_sequence(trigger),
            _ => None,
        };
        let Some(item) = item else {
            self.state.tally.unanswered(effect);
            return None;
        };
        Some(KindReply::Spawned(Some(HandlerItem(item.0))))
    }
    fn actor_position(&mut self, trigger: TriggerId) -> Option<[f32; 3]> {
        let character = self.state.characters.living.get(&trigger)?;
        Some(character.position)
    }
    fn player_exists(&mut self) -> Option<bool> {
        Some(true)
    }
    fn sequence_blocked_by_player(&mut self) -> Option<bool> {
        Some(self.frame.player.word_3a8 == 0.0 && !self.frame.player.byte_5e4)
    }
    fn prompt_fade_bits(&mut self) -> Option<u32> {
        Some(self.state.prompt_fade.to_bits())
    }
    fn trigger_level(&mut self, _: TriggerId) -> Option<Option<u32>> {
        Some(Some(self.level.hash))
    }
    fn level_resident(&mut self, token: u32) -> Option<bool> {
        Some(token == self.level.hash)
    }
    fn frame_seconds_bits(&mut self) -> Option<u32> {
        Some(self.frame.seconds.to_bits())
    }
    fn time_scale_bits(&mut self) -> Option<u32> {
        Some(self.frame.time_scale.to_bits())
    }
    /// The New Game difficulty; its link to the byte the original compares is
    /// not verified.
    fn active_difficulty(&mut self) -> Option<u8> {
        Some(self.level.difficulty)
    }
    fn script_query(&mut self, _: TriggerId, query: ScriptQuery) -> Option<u32> {
        match query {
            ScriptQuery::PlayerByteC54 => Some(u32::from(self.frame.player.byte_c54)),
            ScriptQuery::PlayerByteD00 => Some(u32::from(self.frame.player.byte_d00)),
            // After the load the original reads a different word. Scripts take
            // it as the checkpoint this attempt began at, which here is always
            // the start point New Game asked for.
            ScriptQuery::ProfileWord => Some(self.level.requested_start),
            ScriptQuery::PlayerHoldsDefaultWeapon => {
                let guns = &self.level.default_guns;
                let holds = self.hands.as_ref().is_some_and(|hands| hands.holds(guns));
                Some(u32::from(holds))
            }
        }
    }
    fn create_gate(&mut self, trigger: TriggerId) -> Option<CreateGate> {
        let identity = self.level.start_points.get(&trigger);
        Some(creation_gate(
            identity.is_some(),
            // Before play no item is linked. Afterwards only the player's own
            // StartPoint passes the identity test.
            !self.state.starting,
            identity.copied().unwrap_or_default(),
            self.level.requested_start,
        ))
    }
    fn context_locked(&mut self) -> Option<bool> {
        Some(false)
    }
    /// The hook's body is not decoded, so its work is an omission.
    fn script_system_tick(&mut self, _: TriggerId) -> Option<()> {
        self.state.tally.omit("script system tick");
        Some(())
    }
}
