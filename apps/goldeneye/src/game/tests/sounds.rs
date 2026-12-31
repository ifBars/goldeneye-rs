use super::*;

#[test]
fn walking_movement_queues_the_players_own_footsteps() {
    let mut sounds = Sounds::default();
    for frame in 0..=30 {
        sounds.movement(
            1,
            Feet {
                at: Some([frame as f32 * 0.1, 0., 0.]),
                grounded: true,
                ..Feet::default()
            },
        );
    }
    sounds.movement(200, Feet::default());
    let events = sounds.queue.take();
    assert!(!events.is_empty());
    assert!(
        events
            .iter()
            .all(|event| matches!(event.cue, Cue::Footstep { .. }) && event.player == Some(1))
    );
}

#[test]
fn landings_are_heard_and_crouched_steps_are_not() {
    let mut sounds = Sounds::default();
    for frame in 0..=30 {
        sounds.movement(
            0,
            Feet {
                at: Some([frame as f32 * 0.1, 0., 0.]),
                grounded: true,
                crouched: true,
                landing: (frame == 0).then_some(Landing { hard: true }),
            },
        );
    }
    assert_eq!(cues(&mut sounds), [Cue::Land { hard: true }]);
}

#[test]
fn taking_a_gun_and_taking_its_rounds_sound_different() {
    let gun = ge_core::combat::GunId {
        inventory_key: 7,
        attachments: 0,
    };
    let mut sounds = Sounds::default();
    for taken in [
        Taken::Nothing,
        Taken::Prompt(gun),
        Taken::Ammunition(gun),
        Taken::Added(gun),
        Taken::Swapped(gun),
    ] {
        sounds.pickup(0, [0.; 3], taken);
    }
    assert_eq!(
        cues(&mut sounds),
        [
            Cue::PickupAmmunition { item: 7 },
            Cue::Pickup { item: 7 },
            Cue::Pickup { item: 7 },
        ]
    );
}

#[test]
fn triggers_and_notices_name_their_own_sounds() {
    use ge_core::hud::notices::SoundEvent as Change;
    let mut sounds = Sounds::default();
    sounds.triggers(vec![TriggerSound {
        resource: 5,
        at: Some([1.; 3]),
    }]);
    sounds.hud(vec![Change::Start(6), Change::Stop(6)]);
    assert_eq!(
        sounds.queue.take(),
        [
            SoundEvent::at(Cue::Resource { sound: 5 }, [1.; 3]),
            SoundEvent::everywhere(Cue::Resource { sound: 6 }),
            SoundEvent::everywhere(Cue::StopResource { sound: 6 }),
        ]
    );
}

#[test]
fn the_listener_faces_with_the_view() {
    let view = |target| CameraView {
        eye: [1., 2., 3.],
        target,
        up: [0., 1., 0.],
        fov_degrees: 55.,
    };
    // The projection draws +X on the right when looking along +Z.
    let ears = listener(0, &view([1., 2., 9.])).unwrap();
    assert_eq!((ears.position, ears.right), ([1., 2., 3.], [1., 0., 0.]));
    assert!(listener(0, &view([1., 2., 3.])).is_none());
}

#[test]
fn pending_events_stay_bounded() {
    let mut pending = Pending::default();
    for _ in 0..3 {
        pending.receive(vec![SoundEvent::everywhere(Cue::WorldHit); 40]);
    }
    assert_eq!(pending.events.len(), MAX_FRAME_EVENTS);
}

fn cues(sounds: &mut Sounds) -> Vec<Cue> {
    sounds.queue.take().iter().map(|event| event.cue).collect()
}

#[test]
fn guns_and_their_shots_are_heard_where_they_happen() {
    let mut sounds = Sounds::default();
    let did = StepEvents {
        fired: true,
        reload_started: true,
        ..StepEvents::default()
    };
    sounds.weapon(1, [1., 0., 0.], Some(7), did);
    sounds.weapon(1, [1., 0., 0.], Some(7), StepEvents::default());
    sounds.weapon(0, [0.; 3], None, StepEvents::default());
    sounds.impact(&ShotEnd::World {
        point: [4., 0., 0.],
        distance: 3.,
    });
    sounds.impact(&ShotEnd::Miss);
    let events = sounds.queue.take();
    assert_eq!(
        events
            .iter()
            .map(|event| (event.cue, event.player))
            .collect::<Vec<_>>(),
        [
            (Cue::WeaponSwitch { weapon: 7 }, Some(1)),
            (Cue::Shot { weapon: 7 }, Some(1)),
            (Cue::Reload { weapon: 7 }, Some(1)),
            (Cue::WorldHit, None),
        ]
    );
}

#[test]
fn a_match_starts_once_and_can_start_again() {
    let pose = ge_core::versus::Pose {
        position: [0.; 3],
        yaw: 0.,
    };
    let spawned = |slot| Event::Spawned { slot, pose };
    let died = Event::Died {
        slot: 0,
        killer: Some(1),
    };
    let ended = Event::Ended { winner: Some(1) };
    let mut sounds = Sounds::default();
    let mut step = |events: &[Event]| {
        sounds.versus(events, [[0.; 3]; MAX_PLAYERS]);
        cues(&mut sounds)
    };
    let both = [spawned(0), spawned(1)];
    assert_eq!(step(&both), [Cue::MatchStart]);
    assert_eq!(step(&[died]), [Cue::PlayerDeath]);
    assert_eq!(step(&[spawned(0)]), [Cue::Respawn]);
    assert_eq!(step(&[died, ended]), [Cue::PlayerDeath, Cue::MatchEnd]);
    assert_eq!(step(&both), [Cue::MatchStart]);
}

#[test]
fn the_clock_beeps_through_the_last_twenty_seconds() {
    let status = |remaining, result| {
        Some(VersusStatus {
            score: 0,
            opponent_score: 0,
            target_score: 10,
            remaining_seconds: Some(remaining),
            respawn_seconds: None,
            result,
        })
    };
    let mut sounds = Sounds::default();
    let mut beeps = |from: u32, to: u32| {
        // Sixteen frames a second, counting down.
        for frame in (to + 1..=from).rev() {
            sounds.clock(status(frame as f32 / 16., None));
        }
        cues(&mut sounds).len()
    };
    assert_eq!(beeps(25 * 16, 20 * 16), 0);
    assert_eq!(beeps(20 * 16, 5 * 16), 15);
    assert_eq!(beeps(5 * 16, 0), 10);
    sounds.clock(status(3., Some(ge_core::versus::MatchResult::Won)));
    sounds.clock(None);
    assert!(sounds.queue.take().is_empty());
}
