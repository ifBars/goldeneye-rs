use super::*;

#[test]
fn heading_bands_overlap_and_unordered_keeps_the_stored_direction() {
    for (blend, expected) in [
        (0.0, -1),
        (0.33, -1),
        (0.335, 1),
        (0.5, 1),
        (0.82, 0),
        (0.83, 0),
        (0.9, -1),
        (f32::NAN, 0),
    ] {
        assert_eq!(direction(blend), expected, "{blend}");
    }
}

#[test]
fn standing_action_follows_aim_pair_and_direction() {
    assert_eq!(standing_action(false, false, false), 0x0900_071f);
    assert_eq!(standing_action(true, false, false), 0x0900_071e);
    assert_eq!(standing_action(true, true, false), 0x0900_0721);
    assert_eq!(standing_action(false, true, false), 0x0900_0720);
    assert_eq!(standing_action(true, true, true), 0x0900_0cf7);
    assert_eq!(standing_action(false, true, true), 0x0900_0cf8);
}
