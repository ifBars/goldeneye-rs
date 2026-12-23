use super::*;

#[test]
fn only_the_four_predicate_sets_keep_the_reset_action() {
    for secondary in [
        0x0900_0a17,
        0x0900_0a18,
        0x0900_05db,
        0x0900_0c3d,
        0x0900_07b0,
        0x0900_07b1,
        0x0900_0769,
        0x0900_076d,
        0x0900_0c1a,
        0x0900_0b7b,
        0x0900_0c16,
        0x0900_0c18,
        0x0900_0a8b,
        0x0900_0a8c,
    ] {
        assert!(keeps_reset_action(secondary, 1), "{secondary:08x}");
    }
    for secondary in [0, 0x0900_0765, 0x0900_07a7, 0x0900_0a19, 0x0900_0c19] {
        assert!(!keeps_reset_action(secondary, 0), "{secondary:08x}");
    }
    assert!(keeps_reset_action(0x0900_0b7a, 0));
    assert!(!keeps_reset_action(0x0900_0b7a, 1));
}
