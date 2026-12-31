use super::*;

#[test]
fn walking_movement_queues_the_players_own_footsteps() {
    let mut sounds = Sounds::default();
    for frame in 0..=30 {
        sounds.movement(
            1,
            &Evidence {
                after: Some([frame as f32 * 0.1, 0., 0.]),
                last_contact_word: CONTACT_GROUND,
                ..Evidence::default()
            },
        );
    }
    sounds.movement(200, &Evidence::default());
    let events = sounds.queue.take();
    assert!(!events.is_empty());
    assert!(
        events
            .iter()
            .all(|event| matches!(event.cue, Cue::Footstep { .. }) && event.player == Some(1))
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
