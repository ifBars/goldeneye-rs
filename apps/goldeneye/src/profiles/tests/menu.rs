use super::*;

fn name(text: &str) -> Name {
    Name::new(text).unwrap()
}

fn profiles(names: &[&str]) -> Vec<Profile> {
    names
        .iter()
        .map(|text| Profile {
            id: (*text).into(),
            name: name(text),
            aim: Some(AimStyle::Centred),
        })
        .collect()
}

fn labels(menu: &Menu) -> Vec<String> {
    menu.rows().into_iter().map(|row| row.label).collect()
}

fn press(menu: &mut Menu, inputs: &[Input]) -> Outcome {
    let mut last = Outcome::Effect(Effect::None);
    for &input in inputs {
        last = menu.input(input);
    }
    last
}

fn type_text(menu: &mut Menu, text: &str) {
    for character in text.chars() {
        menu.type_char(character);
    }
}

#[test]
fn first_time_questions_take_a_name_then_an_aiming_style() {
    let mut menu = Menu::ask(Vec::new(), [None; 2], 0);
    assert_eq!(menu.title(), "Player 1: Who Is Playing?");
    assert_eq!(labels(&menu), ["New Profile", "Play as Guest"]);
    menu.input(Input::Confirm);
    type_text(&mut menu, "  Ana ");
    assert_eq!(menu.input(Input::Confirm), Outcome::Effect(Effect::Accept));
    assert_eq!(labels(&menu), ["Wii Pointer", "Centred"]);
    // Back keeps the name that was typed.
    menu.input(Input::Back);
    assert_eq!(menu.entry(), Some("Ana"));
    assert_eq!(
        press(&mut menu, &[Input::Confirm, Input::Down, Input::Confirm]),
        Outcome::Command(Command::Create {
            name: name("Ana"),
            aim: AimStyle::Centred,
            player: Some(0),
        })
    );
}

#[test]
fn a_guest_still_chooses_an_aiming_style() {
    let mut menu = Menu::ask(Vec::new(), [None; 2], 1);
    assert_eq!(
        press(&mut menu, &[Input::Down, Input::Confirm, Input::Confirm]),
        Outcome::Command(Command::Assign {
            player: 1,
            profile: None,
            aim: Some(AimStyle::Original),
        })
    );
    menu.input(Input::Back);
    assert_eq!(menu.cursor(), 1);
    assert_eq!(menu.input(Input::Back), Outcome::Leave);
}

#[test]
fn the_second_player_is_not_offered_the_first_players_profile() {
    let mut saved = profiles(&["Ana", "Ben", "Cat"]);
    saved[2].aim = None;
    let mut menu = Menu::ask(saved, [Some(0), None], 1);
    assert_eq!(
        labels(&menu),
        ["Ben", "Cat", "New Profile", "Play as Guest"]
    );
    assert_eq!(
        menu.input(Input::Confirm),
        Outcome::Command(Command::Assign {
            player: 1,
            profile: Some(1),
            aim: None,
        })
    );
    // A profile without a saved style is asked for one.
    press(&mut menu, &[Input::Down, Input::Confirm]);
    menu.input(Input::Back);
    assert_eq!(menu.cursor(), 1);
    assert_eq!(
        press(&mut menu, &[Input::Confirm, Input::Confirm]),
        Outcome::Command(Command::Assign {
            player: 1,
            profile: Some(2),
            aim: Some(AimStyle::Original),
        })
    );
}

#[test]
fn select_profile_marks_players_and_changes_who_plays() {
    let mut menu = Menu::list(profiles(&["Ana", "Ben"]), [None, Some(1)], None);
    let marks: Vec<_> = menu.rows().into_iter().map(|row| row.mark).collect();
    assert_eq!(marks, [None, Some("Player 2".into()), None]);
    assert_eq!(
        press(&mut menu, &[Input::Confirm, Input::Confirm]),
        Outcome::Command(Command::Assign {
            player: 0,
            profile: Some(0),
            aim: None,
        })
    );
    press(&mut menu, &[Input::Back, Input::Down, Input::Confirm]);
    assert_eq!(labels(&menu)[1], "Stop Playing as Player 2");
    assert_eq!(
        press(&mut menu, &[Input::Down, Input::Confirm]),
        Outcome::Command(Command::Assign {
            player: 1,
            profile: None,
            aim: None,
        })
    );
}

#[test]
fn a_saved_aiming_style_can_be_changed_later() {
    let mut menu = Menu::list(profiles(&["Ana"]), [None; 2], Some(0));
    assert_eq!(menu.rows()[2].mark.as_deref(), Some("Centred"));
    press(&mut menu, &[Input::Down, Input::Down, Input::Confirm]);
    assert_eq!(menu.cursor(), 1, "starts on the saved style");
    assert_eq!(
        press(&mut menu, &[Input::Up, Input::Confirm]),
        Outcome::Command(Command::SetAim(0, AimStyle::Original))
    );
}

#[test]
fn rename_starts_from_the_old_name_and_refuses_another_profiles_name() {
    let mut menu = Menu::list(profiles(&["Ana", "Ben"]), [None; 2], Some(0));
    press(
        &mut menu,
        &[Input::Down, Input::Down, Input::Down, Input::Confirm],
    );
    assert_eq!(menu.entry(), Some("Ana"));
    for _ in 0..3 {
        assert!(menu.erase());
    }
    assert!(!menu.erase());
    assert_eq!(menu.input(Input::Confirm), Outcome::Effect(Effect::None));
    assert_eq!(menu.description(), "Enter a name first.");
    type_text(&mut menu, "BEN");
    menu.input(Input::Confirm);
    assert!(menu.description().contains("already a profile"));
    for _ in 0..3 {
        menu.erase();
    }
    // Changing only the case of its own name is allowed.
    type_text(&mut menu, "ANA");
    assert_eq!(
        menu.input(Input::Confirm),
        Outcome::Command(Command::Rename(0, name("ANA")))
    );
}

#[test]
fn delete_asks_first_and_starts_on_keep() {
    let mut menu = Menu::list(profiles(&["Ana"]), [None; 2], Some(0));
    press(&mut menu, &[Input::Up, Input::Confirm]);
    assert_eq!(labels(&menu), ["Keep", "Delete"]);
    assert_eq!(menu.input(Input::Confirm), Outcome::Effect(Effect::Back));
    assert_eq!(menu.cursor(), 4);
    assert_eq!(
        press(&mut menu, &[Input::Confirm, Input::Down, Input::Confirm]),
        Outcome::Command(Command::Delete(0))
    );
}

#[test]
fn a_gamepad_can_enter_a_name() {
    let mut menu = Menu::ask(Vec::new(), [None; 2], 0);
    menu.input(Input::Confirm);
    press(
        &mut menu,
        &[
            Input::Up,
            Input::Up,
            Input::Right,
            Input::Down,
            Input::Right,
        ],
    );
    assert_eq!(menu.entry(), Some("BZa"));
    assert_eq!(menu.input(Input::Left), Outcome::Effect(Effect::Adjust));
    press(&mut menu, &[Input::Left, Input::Left]);
    assert_eq!(menu.input(Input::Left), Outcome::Effect(Effect::None));
    press(&mut menu, &[Input::Up, Input::Down]);
    assert_eq!(menu.entry(), Some(" "));
}

#[test]
fn typing_stops_at_the_name_capacity_and_ignores_control_characters() {
    let mut menu = Menu::ask(Vec::new(), [None; 2], 0);
    assert!(!menu.type_char('x'), "no name page is open");
    menu.input(Input::Confirm);
    type_text(&mut menu, "abcdefghijklmnopq\n");
    assert_eq!(menu.entry(), Some("abcdefghijklmno"));
}

#[test]
fn a_long_list_scrolls_only_when_the_cursor_leaves_the_page() {
    let names: Vec<String> = (0..10).map(|n| format!("P{n}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut menu = Menu::list(profiles(&names), [None; 2], None);
    menu.input(Input::Up);
    assert_eq!((menu.cursor(), menu.first()), (10, 4));
    assert!(menu.select_index(4));
    assert_eq!(menu.first(), 4);
    menu.input(Input::Up);
    assert_eq!((menu.cursor(), menu.first()), (3, 3));
    assert!(!menu.select_index(11));
}
