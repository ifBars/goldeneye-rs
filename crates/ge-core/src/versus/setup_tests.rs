use super::*;

fn values(choice: Choice) -> Vec<String> {
    let mut setup = MatchSetup::default();
    while setup.adjust(choice, false, false) {}
    let mut values = vec![setup.value(choice)];
    while setup.adjust(choice, true, false) {
        values.push(setup.value(choice));
    }
    values
}

#[test]
fn numbers_cover_the_original_choices_and_stop_at_their_ends() {
    let scores = values(Choice::ScoreLimit);
    assert_eq!(scores.len(), 35);
    assert_eq!([&scores[0], &scores[18], &scores[19]], ["2", "20", "25"]);
    assert_eq!(scores[34], "100");
    assert_eq!(values(Choice::Lives).len(), 10);
    let times = values(Choice::TimeLimit);
    assert_eq!([&times[0], &times[7]], ["5 minutes", "60 minutes"]);
    assert_eq!(times[8], "Unlimited");
}

#[test]
fn maps_go_round_and_numbers_wrap_only_when_asked() {
    let mut setup = MatchSetup::default();
    let mut maps = Vec::new();
    for _ in 0..10 {
        maps.push(setup.map.level());
        assert!(setup.adjust(Choice::Map, true, false));
    }
    assert_eq!(setup.map, VersusMap::Facility);
    maps.sort_unstable();
    maps.dedup();
    assert_eq!(maps.len(), 10);
    setup.lives = 10;
    assert!(!setup.adjust(Choice::Lives, true, false));
    assert!(setup.adjust(Choice::Lives, true, true));
    assert_eq!(setup.lives, 1);
}

#[test]
fn the_default_setup_plays_the_default_rules() {
    let mut setup = MatchSetup::default();
    assert_eq!(setup.rules(), Rules::DEFAULT);
    setup.mode = Mode::YouOnlyLiveTwice;
    setup.time_limit_minutes = None;
    assert!(setup.adjust(Choice::Radar, false, false));
    let rules = setup.rules();
    assert_eq!((rules.lives, rules.time_limit_seconds), (Some(2), None));
    assert_eq!(rules.radar, Radar::Off);
}

#[test]
fn numbers_the_menu_does_not_offer_become_defaults() {
    let setup = MatchSetup {
        map: VersusMap::Sewer,
        score_limit: 21,
        lives: 0,
        time_limit_minutes: Some(7),
        ..MatchSetup::default()
    };
    let expected = MatchSetup {
        map: VersusMap::Sewer,
        ..MatchSetup::default()
    };
    assert_eq!(setup.repaired(), expected);
}

#[test]
fn only_conflict_on_archives_loads_the_two_player_level() {
    let mut setup = MatchSetup::default();
    assert_eq!(setup.level(), VersusMap::Facility.level());
    setup.map = VersusMap::Archives;
    assert_eq!(setup.level(), 0x01a2_0023);
    setup.mode = Mode::YouOnlyLiveTwice;
    assert_eq!(setup.level(), 0x01a2_0009);
}

#[test]
fn golden_gun_has_its_own_levels_and_waits_for_its_rules() {
    let mut setup = MatchSetup {
        mode: Mode::GoldenGun,
        ..MatchSetup::default()
    };
    assert_eq!(setup.rules().mode, Mode::GoldenGun);
    for map in VersusMap::ALL {
        setup.map = map;
        assert_ne!(setup.level(), map.level());
    }
    assert_eq!(setup.repaired().mode, Mode::Conflict);
}
