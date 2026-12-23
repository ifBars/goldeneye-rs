use crate::frame::{
    schedule::Slot,
    source_map::{IN_MISSION_UPDATE, mapped_slots},
};

#[test]
fn source_call_ordinals_are_contiguous_and_camera_is_the_last_item_pass() {
    assert!(
        IN_MISSION_UPDATE
            .iter()
            .enumerate()
            .all(|(ordinal, call)| call.ordinal == ordinal)
    );
    let item_calls: Vec<_> = IN_MISSION_UPDATE
        .iter()
        .filter(|call| call.slot == Slot::ItemHandlerPasses)
        .map(|call| call.operation)
        .collect();
    assert_eq!(
        item_calls,
        [
            "move action-scene items to list head",
            "update cut-scene handlers",
            "update ordinary handlers",
            "update camera handlers last",
        ]
    );
}

#[test]
fn mapped_slots_match_the_scheduler_mission_entry_order() {
    assert_eq!(
        mapped_slots(),
        vec![
            Slot::SessionTriggers,
            Slot::ResidencyFlag,
            Slot::MissionNoopA,
            Slot::CountdownTimer,
            Slot::MissionNoopB,
            Slot::WorldTreePass,
            Slot::ItemPreUpdate,
            Slot::WorldComponentPass,
            Slot::PhysicsScaled,
            Slot::PhysicsSecondary,
            Slot::PhysicsComponents,
            Slot::MissionServiceA,
            Slot::MissionServiceB,
            Slot::MissionServiceC,
            Slot::NavigationManager,
            Slot::WorldManagerA,
            Slot::WorldManagerB,
            Slot::SessionLevelManager,
            Slot::WorldClockOwner,
            Slot::WorldManagerNoop,
            Slot::WorldManagerC,
            Slot::WorldManagerD,
            Slot::ItemHandlerPasses,
            Slot::DeferredDelete,
            Slot::MissionServiceD,
            Slot::MissionServiceE,
            Slot::SoundGroup,
            Slot::WorldPostService,
            Slot::MissionServiceF,
            Slot::MissionServiceG,
            Slot::EngineClocks,
        ]
    );
}

#[test]
fn physics_precedes_handlers_and_camera_precedes_clock_commit() {
    let ordinal = |slot| {
        IN_MISSION_UPDATE
            .iter()
            .position(|call| call.slot == slot)
            .unwrap()
    };
    assert!(ordinal(Slot::PhysicsScaled) < ordinal(Slot::ItemHandlerPasses));
    assert!(ordinal(Slot::ItemHandlerPasses) < ordinal(Slot::EngineClocks));
}
