//! Static map from the in-mission update at 0x800082a0 to scheduler slots.
//!
//! Multiple source calls can intentionally map to one slot when the scheduler
//! exposes one host binding for an ordered subsystem group. Conditions remain
//! explicit; this table does not make an unavailable call runnable.
use super::schedule::Slot;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceCall {
    pub ordinal: usize,
    pub anchor: &'static str,
    pub slot: Slot,
    pub condition: &'static str,
    pub operation: &'static str,
}

macro_rules! call {
    ($ordinal:expr, $anchor:literal, $slot:ident, $condition:literal, $operation:literal) => {
        SourceCall {
            ordinal: $ordinal,
            anchor: $anchor,
            slot: Slot::$slot,
            condition: $condition,
            operation: $operation,
        }
    };
}

/// Calls and source-owned writes in exact order inside 0x800082a0. The two
/// gameplay-music calls happen in the caller immediately before this entry and
/// therefore remain the separate `GameplayMusic` scheduler slot.
pub const IN_MISSION_UPDATE: &[SourceCall] = &[
    call!(
        0,
        "800082cc",
        SessionTriggers,
        "session present",
        "800cf5a0 first trigger manager"
    ),
    call!(
        1,
        "800082d8",
        SessionTriggers,
        "session present",
        "800cf5a0 second trigger manager"
    ),
    call!(
        2,
        "800082f4",
        SessionTriggers,
        "session byte +0x645 nonzero",
        "800c6f80 counter manager, then clear +0x645"
    ),
    call!(
        3,
        "80008304",
        ResidencyFlag,
        "8027bf00 and 8027c020 non-NULL",
        "store one at player owner +0x10d8"
    ),
    call!(4, "8000832c", MissionNoopA, "always", "literal no-op"),
    call!(
        5,
        "80008330",
        CountdownTimer,
        "timer above source floor",
        "subtract seconds_step"
    ),
    call!(6, "80008354", MissionNoopB, "always", "literal no-op"),
    call!(
        7,
        "80008358",
        WorldTreePass,
        "always",
        "8027d7f0 recursive world tree pass"
    ),
    call!(
        8,
        "80008364",
        ItemPreUpdate,
        "eligible world +0xa0 items",
        "8027e340 handler virtual +0x34"
    ),
    call!(
        9,
        "80008370",
        WorldComponentPass,
        "always",
        "8027f230 world +0xa4 pass"
    ),
    call!(
        10,
        "8027ea48",
        PhysicsScaled,
        "physics manager present",
        "80364b20 with seconds_step times timescale"
    ),
    call!(
        11,
        "8032ddd4",
        PhysicsSecondary,
        "physics manager present and mode bit clear",
        "80364b20 with unscaled seconds_step"
    ),
    call!(
        12,
        "8032ddd8",
        PhysicsComponents,
        "eligible world +0xa4 components",
        "component virtual +0x18"
    ),
    call!(13, "80008374", MissionServiceA, "always", "800b7910"),
    call!(14, "80008380", MissionServiceB, "always", "801ad880"),
    call!(15, "8000838c", MissionServiceC, "always", "80271ec0"),
    call!(
        16,
        "80187b90",
        NavigationManager,
        "app mode zero",
        "80187b90"
    ),
    call!(17, "8009d150", WorldManagerA, "app mode zero", "8009d150"),
    call!(18, "8009e480", WorldManagerB, "app mode zero", "8009e480"),
    call!(
        19,
        "8005a340",
        SessionLevelManager,
        "app mode zero",
        "8005a340"
    ),
    call!(20, "8004d340", WorldClockOwner, "app mode zero", "8004d340"),
    call!(
        21,
        "8027e0a0",
        WorldManagerNoop,
        "app mode zero",
        "literal no-op"
    ),
    call!(22, "8009e630", WorldManagerC, "app mode zero", "8009e630"),
    call!(23, "8009e890", WorldManagerD, "app mode zero", "8009e890"),
    call!(
        24,
        "8027e0bc",
        ItemHandlerPasses,
        "app mode zero",
        "move action-scene items to list head"
    ),
    call!(
        25,
        "8027e0bc",
        ItemHandlerPasses,
        "app mode zero",
        "update cut-scene handlers"
    ),
    call!(
        26,
        "8027e0bc",
        ItemHandlerPasses,
        "app mode zero",
        "update ordinary handlers"
    ),
    call!(
        27,
        "8027e0bc",
        ItemHandlerPasses,
        "app mode zero",
        "update camera handlers last"
    ),
    call!(
        28,
        "800083b0",
        DeferredDelete,
        "pending-delete items",
        "8032dd00"
    ),
    call!(29, "800083b4", MissionServiceD, "always", "800f6120"),
    call!(30, "800083c0", MissionServiceE, "always", "800d4660"),
    call!(31, "800083cc", SoundGroup, "always", "800d0c50"),
    call!(32, "800083d4", WorldPostService, "always", "80280c50"),
    call!(33, "800083e0", MissionServiceF, "always", "80226bc0"),
    call!(34, "800083ec", MissionServiceG, "always", "8022a3b0"),
    call!(
        35,
        "800083f0",
        EngineClocks,
        "always",
        "advance two unscaled clocks"
    ),
    call!(
        36,
        "80008424",
        EngineClocks,
        "always",
        "advance scaled clock"
    ),
    call!(
        37,
        "80008440",
        EngineClocks,
        "always",
        "increment app frame and elapsed seconds"
    ),
];

/// The scheduler slots represented by the map, deduplicated in first-visit
/// order. This is useful to compare app bindings with the source entry without
/// pretending repeated source calls are one native call.
pub fn mapped_slots() -> Vec<Slot> {
    let mut slots = Vec::new();
    for call in IN_MISSION_UPDATE {
        if !slots.contains(&call.slot) {
            slots.push(call.slot);
        }
    }
    slots
}
