use super::*;

#[test]
fn words_fall_back_to_plain_english_one_by_one() {
    let words = Words::from_disc(|token| match token {
        0x4300_0e3c => Some("RELOAD".to_owned()),
        0x4300_0e39 => Some(" ".to_owned()),
        _ => None,
    });
    assert_eq!(words.reload, "RELOAD");
    assert_eq!(words.no_ammo, "No ammo");
    assert!(words.killed_by.contains("%s"));
}

#[test]
fn only_a_missing_overlay_is_replaced_by_nothing() {
    for art in Art::ALL {
        let solid = art.stand_in().pixels[3] == 255;
        assert_eq!(solid, art != Art::LowHealth);
    }
}
