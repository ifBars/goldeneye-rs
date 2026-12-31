//! The contract between per-kind handlers and the shared trigger runtime.
//!
//! The scheduler calls exactly one of three slots per trigger per tick:
//! [`Slot::ActiveUpdate`] while runtime flag bit0 is set, otherwise
//! [`Slot::InactivePoll`]. Messages arrive through [`Slot::ReceiveMessage`],
//! either from the scheduler's link send or from a synchronous delivery. The
//! returned [`Status`] is interpreted by the scheduler, not by the handler.

/// Raw status returned by every handler slot. The scheduler applies it:
/// `Activate` sets flag bit0 (and bit2 when header bit1 is set) only from an
/// idle trigger, `Deactivate` clears bit0 only from an active one, `Finish`
/// deactivates and then sets bit1, `Unchanged` does nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Finish,
    Deactivate,
    Activate,
    Unchanged,
}

impl Status {
    pub fn raw(self) -> u32 {
        match self {
            Self::Finish => 0,
            Self::Deactivate => 1,
            Self::Activate => 2,
            Self::Unchanged => 3,
        }
    }

    pub fn from_raw(raw: u32) -> Option<Self> {
        Some(match raw {
            0 => Self::Finish,
            1 => Self::Deactivate,
            2 => Self::Activate,
            3 => Self::Unchanged,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    /// Vtable +0x14, called while runtime flag bit0 is set.
    ActiveUpdate,
    /// Vtable +0x18, called while runtime flag bit0 is clear.
    InactivePoll,
    /// Vtable +0x1c.
    ReceiveMessage,
}

/// A raw message token. Handlers compare only the low halfword.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Message(pub u32);

impl Message {
    pub fn low(self) -> u16 {
        self.0 as u16
    }
}

/// Opaque identity of an item or actor the trigger owns (native +0x0c).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ItemHandle(pub u64);

/// Opaque identity of a volume occupant returned by an occupant query.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Occupant(pub u64);

/// One outgoing link: serialized ordinal (native +0xd8, `-1` when absent)
/// plus whether the bound pointer (native +0xf8) is non-null.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Link {
    pub ordinal: i32,
    pub bound: bool,
}

impl Link {
    pub const ABSENT: Self = Self {
        ordinal: -1,
        bound: false,
    };
}

/// Runtime header bit0. Handlers treat it as "disabled".
pub const HEADER_DISABLED: u32 = 1;
/// Runtime flag bits owned by the scheduler and read by handlers.
pub const FLAG_ACTIVE: u32 = 1;
pub const FLAG_FINISHED: u32 = 2;
pub const FLAG_SEND_PENDING: u32 = 4;

/// The mutable per-trigger fields handlers read and write. Values are raw;
/// float fields keep their bit patterns. The host copies these to and from
/// its own trigger object around each call.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Runtime {
    /// Serialized mask (native +0x64).
    pub mask: u32,
    /// Serialized header word (native +0x68).
    pub header: u32,
    /// Scheduler flags (native +0x6c).
    pub flags: u32,
    /// Extra word w74 (native +0x74).
    pub w74: u32,
    /// Extra word w78 (native +0x78).
    pub w78: u32,
    /// Radius squared bits (native +0x7c); `f32::MAX` means unbounded.
    pub radius_squared_bits: u32,
    /// Byte counter (native +0x8f).
    pub counter: u8,
    /// Numeric slots (native +0x98 + 4k), after kind initialization.
    pub numeric: [u32; 16],
    pub links: [Link; 8],
    /// Owned item or actor (native +0x0c).
    pub item: Option<ItemHandle>,
    /// Whether a shape with a live payload is attached (native +0x88/+0x0c).
    pub shape_attached: bool,
}

impl Runtime {
    pub fn new(mask: u32, header: u32, numeric: [u32; 16]) -> Self {
        Self {
            mask,
            header,
            flags: 0,
            w74: 0,
            w78: 0,
            radius_squared_bits: f32::MAX.to_bits(),
            counter: 0,
            numeric,
            links: [Link::ABSENT; 8],
            item: None,
            shape_attached: false,
        }
    }

    pub fn disabled(&self) -> bool {
        self.header & HEADER_DISABLED != 0
    }

    pub fn active(&self) -> bool {
        self.flags & FLAG_ACTIVE != 0
    }

    /// Link indices native relay loops visit. The loops run to eight but the
    /// index guard admits only 0..7; a link needs a bound pointer and an
    /// ordinal other than -1.
    pub fn relay_links(&self) -> impl Iterator<Item = usize> + '_ {
        (0..7).filter(|&i| self.links[i].bound && self.links[i].ordinal != -1)
    }
}

/// Recipient of a synchronous message delivery (native `8027ddd0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    SelfTrigger,
    Link(usize),
}

/// Inside-test variants (native `80024250`). The native caller passes either
/// null or a pointer to an f32 seeded with 0.0; the written value is not read
/// by any handler in this module.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InsideQuery {
    Plain,
    WithDepth,
}

/// Occupant queries (native `80024e80` and `800250a0`). Both take the flags
/// word the caller passes; which one runs depends on the caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OccupantQuery {
    /// `80024e80(trigger, flags)`.
    Primary(u32),
    /// `800250a0(trigger, flags)`.
    Alternate(u32),
}

/// A host input the handler needed but the host did not provide. The handler
/// stops at that point; any writes it made before the query are retained.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Missing {
    ResourceProvider(u32),
    ObjectiveRegistry,
    Occupants,
    LineOfSight,
    InsideTest,
    Spawn,
    KindStep,
    ActorWindow,
    VariantSelector,
    /// Room visibility of the owned item.
    RoomVisibility,
    /// Local player state.
    Player,
    PromptFade,
    /// Level identity or application-owner level state.
    Level,
    FrameTime,
    Difficulty,
    /// The native path continues into code this lane has not decoded.
    UndecodedPath(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pending {
    pub slot: Slot,
    pub missing: Missing,
}

/// A level change written to the application owner (`80009a20`). The next
/// application update (`800092f0`) consumes it; no mission-end reason code is
/// involved on this path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LevelChange {
    /// Typed `01xxxxxx` level resource hash, zero when numeric1 is untyped.
    pub level: u32,
    /// Entrance number (numeric2).
    pub entrance: u32,
    /// Numeric3 bit 0x10 also copies level and entrance into the owner's
    /// stored pair and passes numeric4 as `extra`.
    pub stored: bool,
    /// Last `80009a20` argument: numeric4 on the stored path, otherwise zero.
    pub extra: u32,
}

/// The `80188f10` fade begun by a Radius03 prompt, and its `80188f80` reset.
/// Argument meanings are unverified.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptFade {
    Begin { seconds_bits: u32, mode: u8 },
    Reset,
}

/// Trigger words the Range27 take routine `800c8270` can change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PickupState {
    /// Numeric3 (+0xa4). Bit31 marks the pickup taken.
    pub flags: u32,
    /// Numeric6..=8 (+0xb0..+0xb8), the ammunition words.
    pub stock: [u32; 3],
}

/// Inputs of Range27's second, tighter test, as f32 bits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reach {
    /// The squared distance the preceding inside test reported.
    pub distance_squared_bits: u32,
    /// Reference point y (`805c958c`).
    pub point_y_bits: u32,
    /// Trigger position y (+0x14).
    pub position_y_bits: u32,
}

/// Squared distances from the reference point, as f32 bits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActorReach {
    /// To the trigger position (+0x10).
    pub trigger_squared_bits: u32,
    /// To the owned actor's position (+0xf8).
    pub actor_squared_bits: u32,
}

/// A native write or call with no result that the handler cannot perform
/// itself. The host must apply these in the order they are issued.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    /// Local player +0x1004 becomes at least this f32.
    HoldPlayer {
        at_least_bits: u32,
    },
    /// Byte `806eb6c8`, written while a Radius03 sequence is up.
    SequenceBusy(bool),
    PromptFade(PromptFade),
    /// Radius03 message 0x21: set the item's deferred-delete flag 0x10.
    ItemDelete(ItemHandle),
    /// Radius03 message 0x9c: set the item's component skip bytes.
    ItemSkip(ItemHandle),
    /// Application owner +0x364 receives the trigger map's level hash.
    RecordCurrentLevel(u32),
    /// `805c94a8+0x150` receives the typed level token (numeric3 bit 0x10).
    RecordLevelToken(u32),
    /// `805c94a8+0x12c` and `+0x12d` are set for an unusual entrance number.
    EntranceFlags,
    /// Byte `805e0590+0x19` (numeric3 bit 0x100).
    FlowFlag19,
    /// `800c0850(805d1804)` (numeric3 bit 0x8), undecoded.
    Radius1bService,
    LevelChange(LevelChange),
    /// Same-level exit: find the start point for this entrance (`8003f0a0`)
    /// and, if present, move the player there (`801061f0`).
    Teleport {
        entrance: u32,
    },
}

pub type Outcome = Result<Status, Pending>;

/// Services provided by the shared trigger runtime (lane H) and the world.
///
/// Every query returns `None` when the provider is not available; handlers
/// turn that into [`Pending`] rather than assuming an answer. Effects are
/// fire-and-forget and must be applied in call order.
pub trait Host {
    /// Base message handler `80023ee0(trigger, msg)`. Returns its raw byte
    /// result; AD and Range kinds spawn when it is nonzero. The handler's
    /// working copy is passed so the host can write it back and reload it
    /// around this call, which changes the trigger.
    fn base_message(&mut self, rt: &mut Runtime, msg: Message) -> Option<u8>;
    /// Synchronous delivery `8027ddd0(manager, target, msg)`: the target's
    /// receive slot runs immediately and status 2/1 transitions apply. A
    /// delivery can reach this trigger again, so the working copy is passed.
    fn deliver(&mut self, rt: &mut Runtime, target: Target, msg: Message);
    /// Inside test `80024250`.
    fn inside(&mut self, query: InsideQuery) -> Option<bool>;
    /// Read after a successful [`InsideQuery::WithDepth`] test.
    fn reach(&mut self) -> Option<Reach>;
    /// Actor12's two distances.
    fn actor_reach(&mut self) -> Option<ActorReach>;
    /// Posts an event to the trigger's animator (+0x84), when it has one and
    /// property mask bit26 is set. A script can change the trigger, so the
    /// working copy is passed.
    fn signal_animator(&mut self, rt: &mut Runtime, event: u32);
    /// Shape refresh `800273f0`, called only when a shape payload exists.
    fn refresh_shape(&mut self);
    /// Base deactivation tail `80025900`. It releases the owned item.
    fn deactivate_tail(&mut self, rt: &mut Runtime);
    /// Base active update tail `80025aa0`.
    fn update_tail(&mut self);
    /// Resource/sound provider query `800c6d10(805d1958, token, 0)`.
    fn resource_query(&mut self, token: u32) -> Option<u32>;
    /// Resource/sound provider notify `800c6f00(805d1958, token, value, sender)`.
    fn resource_notify(&mut self, token: u32, value: u32, with_sender: bool);
    fn occupant(&mut self, query: OccupantQuery) -> Option<Option<Occupant>>;
    /// Line-of-sight test `800256e0(trigger, occupant, 1)`.
    fn line_of_sight(&mut self, occupant: Occupant) -> Option<bool>;
    /// Sets occupant flag 0x10 (native occupant +0x0c halfword).
    fn mark_occupant(&mut self, occupant: Occupant);
    /// Objective record lookup (`800c5d10`): returns (state, flag byte).
    fn objective(&mut self, key: u32) -> Option<Option<(u16, u8)>>;
    /// Objective state getter (`800c5ed0`); a miss reports zero.
    fn objective_state(&mut self, key: u32) -> Option<u16>;
    /// Kind-specific effect or query that this lane names but does not model.
    fn kind_effect(&mut self, effect: KindEffect) -> Option<KindReply>;
    /// Ordered write or call with no result.
    fn request(&mut self, request: Request);
    /// Whether a local player exists (`8027bf00` and `8027c020`).
    fn player_exists(&mut self) -> Option<bool>;
    /// Radius03's player gate: the local player passes the `80541b30` class
    /// test with +0x3a8 equal to zero and byte +0x5e4 zero. False without a
    /// player.
    fn sequence_blocked_by_player(&mut self) -> Option<bool>;
    /// Room visibility of the owned item or the trigger (`80024d70` without
    /// its header bit 0x200 shortcut).
    fn item_room_visible(&mut self) -> Option<bool>;
    /// Remaining prompt fade (`80188f90`), as f32 bits.
    fn prompt_fade_bits(&mut self) -> Option<u32>;
    /// Level hash of the map that owns the trigger; `Some(None)` when the map
    /// record is absent.
    fn trigger_level(&mut self) -> Option<Option<u32>>;
    /// `802ec760(token)`.
    fn level_resident(&mut self, token: u32) -> Option<bool>;
    /// Whether the application owner already holds a level (+0x35c != 0).
    fn level_change_pending(&mut self) -> Option<bool>;
    /// Frame step `r13-0x7130`, as f32 bits.
    fn frame_seconds_bits(&mut self) -> Option<u32>;
    /// Time scale `r13-0x711c`, as f32 bits.
    fn time_scale_bits(&mut self) -> Option<u32>;
    /// The mission's difficulty, 0 to 3 (halfword `805de6cc`).
    fn active_difficulty(&mut self) -> Option<u8>;
}

/// Kind-specific operations with opaque native bodies. Each names its native
/// entry so an implementation can be audited against it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KindEffect {
    /// A3 HUD marker refresh `801a02a0` then `801a03a0` with the marker token
    /// (numeric2) and 0.1 * numeric0.
    A3Marker { token: u32, scaled_bits: u32 },
    /// A3 unflagged branch: local player `8027c140`, gate `801047f0`, then
    /// `8019a710(player, trigger)`. Meaning unverified.
    A3PlayerHook,
    /// AD spawn body `8002e520`. Reply: [`KindReply::Spawned`].
    AdSpawn {
        definition: u32,
        resource: Option<u32>,
    },
    /// Actor12 spawn body vt+0x28 `80036110`. Reply: [`KindReply::Flag`].
    Actor12Spawn,
    /// Actor12 variant gate: (+0x8c & 3) == (app +0xac & 3). The words are the
    /// trigger's row and a frame counter, so each spawner looks every fourth
    /// frame. Reply: Flag.
    Actor12VariantMatches,
    /// Actor12 window: the trigger's room is resident (`8032b2e0`) and the
    /// player is inside the radius. Reply: Flag.
    Actor12InWindow,
    /// Actor12 message 0x9d: order 0x52100000 toward the player (`8005c3d0`).
    Actor12OrderPlayer,
    /// Actor12 message 0xb0: controller vt+0x128.
    Actor12ControllerCommand,
    /// Sets actor flag 0x10 (native actor +0x0c halfword) when clear.
    Actor12MarkActor,
    /// Actor12 active guard: actor +0x108 zero or actor flag 0x1000. Reply: Flag.
    Actor12ActorIdle,
    /// Room residency (`8032b2e0`) of the actor's room (+0x164). Reply: Flag.
    Actor12ActorResident,
    /// Whether a non-resident actor may be removed: false only for an NPC
    /// controller with `80068140` nonzero and +0x5c8 zero. Reply: Flag.
    Actor12ActorRemovable,
    /// Reads the actor controller's f32 at +0x90. Reply: [`KindReply::Value`].
    Actor12Fade,
    /// Writes the actor controller's f32 at +0x90.
    Actor12SetFade { value_bits: u32 },
    /// StartPoint checkpoint store (`8003f664..`). `entrance` is numeric0,
    /// written to `806eb694+0x338` after clearing +0x35c, and passed with
    /// `record` to `800cb010`. `options` is numeric1: without bit5 it shows
    /// notice 0x43000007 and plays sound 0x2d700421, and bit6 is the
    /// `80227170(805de4bc)` argument. `level` is numeric8 before the native
    /// clamp into `805de4c8`. `sound` and `stream` are played.
    Checkpoint {
        entrance: u32,
        options: u32,
        record: u32,
        sound: u32,
        level: u32,
        stream: u32,
    },
    /// Radius74 step `80032a30`. Reply: Flag (true keeps the trigger active).
    Radius74Step,
    /// Whether the player is behind a doorway or on its plane, by the row's
    /// yaw and without height. Reply: Flag.
    DoorwayBehind,
    /// Radius88: draw this floor of the map overlay for one frame.
    Radius88Draw,
    /// Shape71 global set `805cdaa4`: append when absent.
    Shape71Register,
    /// Shape71 global set: ordered removal.
    Shape71Unregister,
    /// AuxAc vt+0x28 `800d6300(805d3194, trigger)`.
    AuxAcStart,
    /// AuxAc vt+0x20 `800d6710(805d3194, trigger)`.
    AuxAcStop,
    /// Range spawn vt+0x28 (`80031c50` Range0c, `80032180` Range82,
    /// `800c7d20` Range27). Range27's body also appends the trigger to the
    /// pickup list (`805d19a8`), and may rewrite its w78.
    RangeSpawn,
    /// Range27 exit: ordered removal from the pickup list, when present.
    PickupUnregister,
    /// Range27 vt+0x2c `800c8270(trigger, distance)`: take or prompt for the
    /// pickup. It does nothing without a suitable local player. `definition`
    /// is w78, `options` numeric5 and `reserve` numeric9. Reply:
    /// [`KindReply::Pickup`] with the trigger words as the routine left them.
    PickupTake {
        definition: u32,
        options: u32,
        reserve: u32,
        distance_squared_bits: u32,
        state: PickupState,
    },
    /// Range vt+0x2c (`80031730` Range0c, `800324c0` Range82).
    RangeRefresh,
    /// Range82 messages 0x10 and 0xa9 (`80032220`): open the door.
    DoorOpen,
    /// Range82 message 0x11: close it.
    DoorClose,
    /// Range82 message 0xa6: Use is no longer offered. The door's first
    /// segment plays, which is taken to mean that it is held shut.
    DoorHold,
    /// Range item activation `80286b50` when header bit5 and the item
    /// controller's +0x7d byte is zero.
    RangeItemActivate,
    /// Range link send `80025310(trigger, 0)` when header bit6.
    RangeLinkSend,
    /// Common8a vt+0x28 `80229370`.
    Common8aPrimary,
    /// Common8a vt+0x2c `802295b0`.
    Common8aSecondary,
    /// Radius03 enter slot `8003c3f0`: create the owned item from a
    /// `04xxxxxx` definition (w78) and start its sequence. `token` is w74.
    /// Reply: [`KindReply::Spawned`], with `None` when nothing was kept.
    Radius03Spawn { token: u32, definition: u32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KindReply {
    Done,
    Flag(bool),
    /// AD and Radius03 spawns: the new item when creation succeeded.
    Spawned(Option<ItemHandle>),
    /// [`KindEffect::PickupTake`].
    Pickup(PickupState),
    /// A raw word, for [`KindEffect::Actor12Fade`].
    Value(u32),
}

pub(super) fn pending(slot: Slot, missing: Missing) -> Pending {
    Pending { slot, missing }
}

pub(super) fn effect<H: Host + ?Sized>(
    host: &mut H,
    slot: Slot,
    effect: KindEffect,
) -> Result<KindReply, Pending> {
    host.kind_effect(effect)
        .ok_or(pending(slot, Missing::KindStep))
}

pub(super) fn flag<H: Host + ?Sized>(
    host: &mut H,
    slot: Slot,
    request: KindEffect,
) -> Result<bool, Pending> {
    match effect(host, slot, request)? {
        KindReply::Flag(value) => Ok(value),
        _ => Err(pending(slot, Missing::KindStep)),
    }
}

pub(super) fn inside<H: Host + ?Sized>(
    host: &mut H,
    slot: Slot,
    query: InsideQuery,
) -> Result<bool, Pending> {
    host.inside(query).ok_or(pending(slot, Missing::InsideTest))
}

pub(super) fn base_message<H: Host + ?Sized>(
    host: &mut H,
    rt: &mut Runtime,
    msg: Message,
) -> Result<u8, Pending> {
    host.base_message(rt, msg).ok_or(pending(
        Slot::ReceiveMessage,
        Missing::UndecodedPath(0x8002_3ee0),
    ))
}

pub(super) fn resource<H: Host + ?Sized>(
    host: &mut H,
    slot: Slot,
    token: u32,
) -> Result<u32, Pending> {
    host.resource_query(token)
        .ok_or(pending(slot, Missing::ResourceProvider(token)))
}

/// Shared shape refresh guard used at the top of several update slots.
pub(super) fn refresh_shape<H: Host + ?Sized>(rt: &Runtime, host: &mut H) {
    if rt.shape_attached {
        host.refresh_shape();
    }
}

/// Native scaled radius: 0.1 * (signed numeric word), as f32.
pub(super) fn tenths(raw: u32) -> f32 {
    f32::from_bits(0x3dcc_cccd) * ((raw as i32) as f32)
}
