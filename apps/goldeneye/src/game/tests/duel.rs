use super::*;

fn pose(z: f32) -> Option<PlayerPose> {
    Some(PlayerPose {
        position: [0., 0., z],
        yaw: 0.,
    })
}

#[test]
fn the_target_walks_ahead_and_stops() {
    assert_eq!(Duel::sticks([pose(0.), pose(0.)]), [[0., 0.], [0., 1.]]);
    assert_eq!(Duel::sticks([pose(0.), pose(3.)]), [[0.; 2]; 2]);
    assert_eq!(Duel::sticks([pose(0.), None]), [[0.; 2]; 2]);
}

#[test]
fn only_the_first_player_pulls_the_trigger_and_lets_go_between_pulls() {
    let mut duel = Duel::default();
    let mut pulls = 0;
    let mut before = false;
    for _ in 0..3 * TRIGGER_PERIOD {
        let [first, second] = duel.trigger();
        assert!(second.is_none());
        let pulled = first.is_some_and(|(_, buttons)| buttons.contains(Buttons::B));
        pulls += u32::from(pulled && !before);
        before = pulled;
    }
    assert!((3..=4).contains(&pulls));
}
