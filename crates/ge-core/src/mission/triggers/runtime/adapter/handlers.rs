//! The per-kind handler host over the dispatch context.
//!
//! A handler works on a copy of the trigger's fields. The copy is written back
//! and reloaded around every call that can change the trigger, so a nested
//! delivery and the handler see one object. After a halt, queries answer
//! nothing and no further work is issued; writes already made are kept.

use super::Work;
use crate::mission::trigger_handlers::{
    self as handlers, ActorReach, Coverage, InsideQuery, ItemHandle as HandlerItem, KindEffect,
    KindReply, Message as HandlerMessage, Occupant, OccupantQuery, Reach, Request,
    Runtime as Fields, Slot, Status, Target, radius03, range, range27, sequence,
};
use crate::mission::triggers::runtime::{
    AttachedOp, Cx, Event, Halt, Inside, ItemHandle, KindRuntime, Kinds, Message, Pending,
    Response, distance_squared, fade_alpha, flags,
};
use crate::mission::triggers::{TriggerId, TriggerKind};

/// Kinds served by `mission::trigger_handlers`.
const HANDLED: [TriggerKind; 24] = [
    TriggerKind::A3,
    TriggerKind::Active91,
    TriggerKind::Actor12,
    TriggerKind::Ad,
    TriggerKind::AuxAc,
    TriggerKind::Common09,
    TriggerKind::Common8A,
    TriggerKind::CoverA5,
    TriggerKind::Doorway99,
    TriggerKind::PositionA9,
    TriggerKind::Radius03,
    TriggerKind::Radius06,
    TriggerKind::Radius1b,
    TriggerKind::Radius74,
    TriggerKind::Radius88,
    TriggerKind::Range0c,
    TriggerKind::Range27,
    TriggerKind::Range82,
    TriggerKind::Resource08,
    TriggerKind::Shape71,
    TriggerKind::SmartObjectA4,
    TriggerKind::StartPoint,
    TriggerKind::Switch9a,
    TriggerKind::ZoneB3,
];

struct HandlerKind(TriggerKind);

impl Kinds {
    /// Every reconstructed kind: the trigger core's two and the per-kind
    /// handlers. Slots that are still undecoded halt when reached.
    pub fn tutorial() -> Self {
        let mut kinds = Self::reconstructed();
        for kind in HANDLED {
            kinds
                .register(kind, Box::new(HandlerKind(kind)))
                .expect("distinct handler kinds");
        }
        kinds
    }
}

struct Bridge<'b, 'a> {
    cx: &'b mut Cx<'a>,
    id: TriggerId,
    halt: Option<Halt>,
    /// Squared distance of the last successful inside test.
    distance: Option<f32>,
}

impl<'b, 'a> Bridge<'b, 'a> {
    fn new(cx: &'b mut Cx<'a>, id: TriggerId) -> Self {
        Self {
            cx,
            id,
            halt: None,
            distance: None,
        }
    }

    fn load(&self) -> Fields {
        let links = self.cx.script_links(self.id);
        let node = self.cx.graph.node(self.id);
        Fields {
            mask: node.property_mask,
            header: node.header,
            flags: node.state,
            w74: node.word74,
            w78: node.word78,
            // Kinds that read this field are checked before dispatch.
            radius_squared_bits: node.radius_squared_bits.unwrap_or(f32::MAX.to_bits()),
            counter: node.variant_byte,
            numeric: node.numeric,
            links,
            item: node.attached.map(|item| HandlerItem(item.0)),
            shape_attached: node.shape_attached,
        }
    }

    fn store(&mut self, rt: &Fields) {
        let node = self.cx.graph.node_mut(self.id);
        node.header = rt.header;
        node.state = rt.flags;
        node.numeric = rt.numeric;
        node.variant_byte = rt.counter;
        node.attached = rt.item.map(|item| ItemHandle(item.0));
    }

    fn fail(&mut self, halt: Halt) {
        self.halt.get_or_insert(halt);
    }

    /// Runs an operation that may change the trigger.
    fn mutate(
        &mut self,
        rt: &mut Fields,
        body: impl FnOnce(&mut Cx<'a>, TriggerId) -> Result<(), Halt>,
    ) {
        if self.halt.is_some() {
            return;
        }
        self.store(rt);
        if let Err(halt) = body(self.cx, self.id) {
            self.fail(halt);
        }
        *rt = self.load();
    }

    fn issue(&mut self, work: Work) {
        if self.halt.is_none() {
            self.cx.issue(self.id, work);
        }
    }

    fn ask<T>(&mut self, query: impl FnOnce(&mut Cx<'a>, TriggerId) -> Option<T>) -> Option<T> {
        if self.halt.is_some() {
            return None;
        }
        query(self.cx, self.id)
    }

    fn finish(self) -> Result<(), Halt> {
        self.halt.map_or(Ok(()), Err)
    }
}

impl handlers::Host for Bridge<'_, '_> {
    fn base_message(&mut self, rt: &mut Fields, msg: HandlerMessage) -> Option<u8> {
        self.mutate(rt, |cx, id| cx.base_message(id, Message::new(msg.0)));
        // `80023ee0` returns raw zero.
        self.halt.is_none().then_some(0)
    }

    fn deliver(&mut self, rt: &mut Fields, target: Target, msg: HandlerMessage) {
        self.mutate(rt, |cx, id| {
            let link = cx.target_link(id, target);
            cx.deliver(id, link, Message::new(msg.0))
        });
    }

    fn inside(&mut self, _query: InsideQuery) -> Option<bool> {
        if self.halt.is_some() {
            return None;
        }
        match self.cx.inside(self.id) {
            Ok(Inside::Inside { distance_squared }) => {
                self.distance = Some(distance_squared);
                Some(true)
            }
            Ok(Inside::Outside) => Some(false),
            Err(halt) => {
                self.fail(halt);
                None
            }
        }
    }

    fn reach(&mut self) -> Option<Reach> {
        if self.halt.is_some() {
            return None;
        }
        let distance = self.distance?;
        let Some(point) = self.cx.host.reference_point() else {
            self.fail(Halt::unavailable(self.id, "trigger reference point"));
            return None;
        };
        Some(Reach {
            distance_squared_bits: distance.to_bits(),
            point_y_bits: point[1].to_bits(),
            position_y_bits: self.cx.graph.node(self.id).position_bits[1],
        })
    }

    fn actor_reach(&mut self) -> Option<ActorReach> {
        if self.halt.is_some() {
            return None;
        }
        let actor = self.cx.host.actor_position(self.id)?;
        let Some(point) = self.cx.host.reference_point() else {
            self.fail(Halt::unavailable(self.id, "trigger reference point"));
            return None;
        };
        let trigger = self.cx.graph.node(self.id).position();
        Some(ActorReach {
            trigger_squared_bits: distance_squared(trigger, point).to_bits(),
            actor_squared_bits: distance_squared(actor, point).to_bits(),
        })
    }

    fn signal_animator(&mut self, rt: &mut Fields, event: u32) {
        self.mutate(rt, |cx, id| cx.signal_animator(id, event));
    }

    fn refresh_shape(&mut self) {
        self.issue(Work::RefreshShape);
    }

    fn deactivate_tail(&mut self, rt: &mut Fields) {
        self.mutate(rt, |cx, id| cx.common_exit(id));
    }

    /// `80025aa0`: the attached item's distance fade, from the distance the
    /// preceding inside test reported.
    fn update_tail(&mut self) {
        let node = self.cx.graph.node(self.id);
        if self.halt.is_some() || node.attached.is_none() {
            return;
        }
        let (Some(distance), Some(radius)) = (self.distance, node.radius_squared_bits) else {
            return;
        };
        let alpha = fade_alpha(distance, f32::from_bits(radius));
        if let Err(halt) = self.cx.attached_op(self.id, AttachedOp::Fade { alpha }) {
            self.fail(halt);
        }
    }

    fn resource_query(&mut self, token: u32) -> Option<u32> {
        self.ask(|cx, _| cx.host.resource_query(token))
    }

    fn resource_notify(&mut self, token: u32, value: u32, with_sender: bool) {
        // The range exit is the one notify the app byte +0x191 suppresses, and
        // the one that passes the sender.
        let kind = self.cx.graph.node(self.id).kind;
        if with_sender
            && matches!(
                kind,
                TriggerKind::Range0c | TriggerKind::Range27 | TriggerKind::Range82
            )
        {
            match self.ask(|cx, _| cx.host.flag_writes_muted()) {
                Some(false) => {}
                Some(true) => return,
                None => {
                    let id = self.id;
                    self.fail(Halt::unavailable(id, "flag mute byte"));
                    return;
                }
            }
        }
        self.issue(Work::ResourceNotify {
            token,
            value,
            with_sender,
        });
    }

    fn occupant(&mut self, query: OccupantQuery) -> Option<Option<Occupant>> {
        self.ask(|cx, id| cx.host.occupant(id, query))
    }

    fn line_of_sight(&mut self, occupant: Occupant) -> Option<bool> {
        self.ask(|cx, id| cx.host.line_of_sight(id, occupant))
    }

    fn mark_occupant(&mut self, occupant: Occupant) {
        self.issue(Work::MarkOccupant(occupant));
    }

    fn objective(&mut self, key: u32) -> Option<Option<(u16, u8)>> {
        self.ask(|cx, _| {
            let registry = cx.host.objectives()?;
            Some(
                registry
                    .find(key)
                    .map(|record| (record.state, record.row.flag_raw)),
            )
        })
    }

    fn objective_state(&mut self, key: u32) -> Option<u16> {
        self.ask(|cx, _| Some(cx.host.objectives()?.state(key)))
    }

    fn kind_effect(&mut self, effect: KindEffect) -> Option<KindReply> {
        use KindEffect as E;
        match effect {
            E::AdSpawn { .. }
            | E::Actor12Spawn
            | E::Actor12VariantMatches
            | E::Actor12InWindow
            | E::Actor12ActorIdle
            | E::Actor12ActorResident
            | E::Actor12ActorRemovable
            | E::Actor12Fade
            | E::Radius74Step
            | E::DoorwayBehind
            | E::PickupTake { .. }
            | E::Radius03Spawn { .. } => self.ask(|cx, id| cx.host.kind_query(id, effect)),
            E::A3Marker { .. }
            | E::A3PlayerHook
            | E::Actor12OrderPlayer
            | E::Actor12ControllerCommand
            | E::Actor12MarkActor
            | E::Actor12SetFade { .. }
            | E::Checkpoint { .. }
            | E::Radius88Draw
            | E::Shape71Register
            | E::Shape71Unregister
            | E::AuxAcStart
            | E::AuxAcStop
            | E::RangeSpawn
            | E::PickupUnregister
            | E::RangeRefresh
            | E::DoorOpen
            | E::DoorClose
            | E::DoorHold
            | E::RangeItemActivate
            | E::RangeLinkSend
            | E::Common8aPrimary
            | E::Common8aSecondary => {
                if self.halt.is_some() {
                    return None;
                }
                self.issue(Work::Kind(effect));
                Some(KindReply::Done)
            }
        }
    }

    fn request(&mut self, request: Request) {
        if self.halt.is_some() {
            return;
        }
        if let Request::LevelChange(change) = request {
            *self.cx.level_change = Some(change);
        }
        self.issue(Work::Trigger(request));
    }

    fn player_exists(&mut self) -> Option<bool> {
        self.ask(|cx, _| cx.host.player_exists())
    }

    fn sequence_blocked_by_player(&mut self) -> Option<bool> {
        self.ask(|cx, _| cx.host.sequence_blocked_by_player())
    }

    fn item_room_visible(&mut self) -> Option<bool> {
        self.ask(|cx, id| {
            let node = cx.graph.node(id);
            let (room, attached) = (node.room, node.attached);
            cx.host.room_visible(id, room, attached)
        })
    }

    fn prompt_fade_bits(&mut self) -> Option<u32> {
        self.ask(|cx, _| cx.host.prompt_fade_bits())
    }

    fn trigger_level(&mut self) -> Option<Option<u32>> {
        self.ask(|cx, id| cx.host.trigger_level(id))
    }

    fn level_resident(&mut self, token: u32) -> Option<bool> {
        self.ask(|cx, _| cx.host.level_resident(token))
    }

    fn level_change_pending(&mut self) -> Option<bool> {
        self.ask(|cx, _| Some(cx.level_change.is_some()))
    }

    fn frame_seconds_bits(&mut self) -> Option<u32> {
        self.ask(|cx, _| cx.host.frame_seconds_bits())
    }

    fn time_scale_bits(&mut self) -> Option<u32> {
        self.ask(|cx, _| cx.host.time_scale_bits())
    }

    fn active_difficulty(&mut self) -> Option<u8> {
        self.ask(|cx, _| cx.host.active_difficulty())
    }
}

fn response(status: Status) -> Response {
    Response::from_raw(status.raw())
}

impl HandlerKind {
    fn slot(
        &self,
        cx: &mut Cx<'_>,
        id: TriggerId,
        slot: Slot,
        message: Option<HandlerMessage>,
    ) -> Result<Response, Halt> {
        // These slots read radius² straight from the record.
        let reads_radius = matches!(
            self.0,
            TriggerKind::Range0c | TriggerKind::Range27 | TriggerKind::Range82
        ) || (self.0 == TriggerKind::Actor12 && slot == Slot::ActiveUpdate);
        if reads_radius && cx.graph.node(id).radius_squared_bits.is_none() {
            return Err(Halt {
                trigger: id,
                reason: Pending::NotDerived("radius squared"),
            });
        }
        let mut bridge = Bridge::new(cx, id);
        let mut fields = bridge.load();
        let outcome = handlers::dispatch(self.0, slot, &mut fields, &mut bridge, message);
        bridge.store(&fields);
        bridge.finish()?;
        outcome.map(response).map_err(|pending| Halt {
            trigger: id,
            reason: Pending::Handler(pending),
        })
    }
}

impl KindRuntime for HandlerKind {
    fn active_update(&self, cx: &mut Cx<'_>, id: TriggerId) -> Result<Response, Halt> {
        self.slot(cx, id, Slot::ActiveUpdate, None)
    }

    fn inactive_update(&self, cx: &mut Cx<'_>, id: TriggerId) -> Result<Response, Halt> {
        self.slot(cx, id, Slot::InactivePoll, None)
    }

    fn message(&self, cx: &mut Cx<'_>, id: TriggerId, message: Message) -> Result<Response, Halt> {
        if handlers::coverage(self.0)[2] == Coverage::DefaultReceive {
            return cx.default_message(id, message);
        }
        self.slot(
            cx,
            id,
            Slot::ReceiveMessage,
            Some(HandlerMessage(message.raw())),
        )
    }

    /// Vtable +0x20 per kind.
    fn exit(&self, cx: &mut Cx<'_>, id: TriggerId) -> Result<(), Halt> {
        match self.0 {
            // A3 and AD have no-op exits.
            TriggerKind::A3 | TriggerKind::Ad => Ok(()),
            // `80035520` only stops the aux service.
            TriggerKind::AuxAc => {
                cx.issue(id, Work::Kind(KindEffect::AuxAcStop));
                Ok(())
            }
            // `8003f160` detaches and forgets the item without releasing it.
            TriggerKind::StartPoint => {
                cx.exit_children(id)?;
                cx.graph.node_mut(id).attached = None;
                Ok(())
            }
            TriggerKind::Radius03
            | TriggerKind::Range0c
            | TriggerKind::Range27
            | TriggerKind::Range82 => {
                let mut bridge = Bridge::new(cx, id);
                let mut fields = bridge.load();
                match self.0 {
                    TriggerKind::Radius03 => radius03::exit(&mut fields, &mut bridge),
                    TriggerKind::Range27 => range27::exit(&mut fields, &mut bridge),
                    _ => range::exit(&mut fields, &mut bridge),
                }
                bridge.store(&fields);
                bridge.finish()
            }
            _ => cx.common_exit(id),
        }
    }
}

impl Cx<'_> {
    /// Posts `event` to the trigger's animator when property mask bit26 allows.
    fn signal_animator(&mut self, id: TriggerId, event: u32) -> Result<(), Halt> {
        let node = self.graph.node(id);
        if node.property_mask & flags::property::ANIMATOR == 0 {
            Ok(())
        } else if node.script.is_some() {
            self.run_script(id, |vm, host| vm.post(event, host).map(drop))
        } else if let Some(animator) = node.animator {
            self.applied(
                id,
                |host| host.animator_signal(animator, event),
                "animator signal",
            )
        } else {
            Ok(())
        }
    }

    /// Sequence command `8017c510` for the trigger that owns the sequence.
    pub(in crate::mission::triggers::runtime) fn sequence_message(
        &mut self,
        owner: TriggerId,
        message: Message,
        selector: u32,
    ) -> Result<(), Halt> {
        let mut bridge = Bridge::new(self, owner);
        let mut fields = bridge.load();
        let posted = sequence::post(
            &mut fields,
            &mut bridge,
            HandlerMessage(message.raw()),
            selector,
        );
        bridge.store(&fields);
        bridge.finish()?;
        if !posted {
            self.record(Event::SequenceIgnored(owner));
        }
        Ok(())
    }

    /// Sequence end `80019760`.
    pub(in crate::mission::triggers::runtime) fn sequence_finished(
        &mut self,
        owner: TriggerId,
    ) -> Result<(), Halt> {
        let mut bridge = Bridge::new(self, owner);
        let mut fields = bridge.load();
        sequence::finished(&mut fields, &mut bridge);
        bridge.store(&fields);
        bridge.finish()
    }
}
