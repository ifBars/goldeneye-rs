use super::*;
use crate::gameplay_input::bindings::{Input as Binding, PadButton};
use winit::keyboard::KeyCode;

fn name(text: &str) -> Name {
    Name::new(text).unwrap()
}

fn styled(aim: AimStyle) -> Settings {
    Settings {
        aim_style: Some(aim),
        ..Settings::default()
    }
}

fn profiles(names: &[&str]) -> Vec<Profile> {
    names
        .iter()
        .map(|text| Profile {
            id: (*text).into(),
            name: name(text),
            settings: styled(AimStyle::Centred),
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
    saved[2].settings.aim_style = None;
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
    open_controls(&mut menu);
    assert_eq!(menu.rows()[0].mark.as_deref(), Some("Centred"));
    menu.input(Input::Confirm);
    assert_eq!(menu.cursor(), 1, "starts on the saved style");
    press(&mut menu, &[Input::Up, Input::Confirm]);
    assert_eq!(menu.rows()[0].mark.as_deref(), Some("Wii Pointer"));
    assert_eq!(
        menu.input(Input::Back),
        Outcome::Command(Command::SaveSettings(0, styled(AimStyle::Original)))
    );
    assert_eq!(menu.cursor(), 2, "back on the Controls row");
}

/// From a profile's page.
fn open_controls(menu: &mut Menu) {
    press(menu, &[Input::Down, Input::Down, Input::Confirm]);
    assert_eq!(menu.title(), "Controls");
}

#[test]
fn speeds_move_in_steps_and_stop_at_the_ends() {
    let mut saved = profiles(&["Ana"]);
    saved[0].settings.mouse_speed = Some(1.25);
    let mut menu = Menu::list(saved, [None; 2], Some(0));
    open_controls(&mut menu);
    assert_eq!(menu.input(Input::Right), Outcome::Effect(Effect::None));
    let mark = |menu: &Menu| menu.rows()[menu.cursor()].mark.clone().unwrap();
    press(&mut menu, &[Input::Down, Input::Left]);
    assert_eq!(mark(&menu), "120", "an odd saved value joins the steps");
    press(&mut menu, &[Input::Left; 2]);
    assert_eq!(mark(&menu), "100");
    assert_eq!(
        menu.input(Input::Back),
        Outcome::Command(Command::SaveSettings(0, styled(AimStyle::Centred))),
        "normal speed is stored as no choice"
    );
    menu.input(Input::Confirm);
    menu.input(Input::Down);
    press(&mut menu, &[Input::Left; 50]);
    assert_eq!(mark(&menu), "10");
    assert_eq!(menu.input(Input::Left), Outcome::Effect(Effect::None));
    press(&mut menu, &[Input::Right; 60]);
    assert_eq!(mark(&menu), "500");
}

#[test]
fn controller_look_offers_the_originals_speeds_and_switches() {
    let mut menu = Menu::list(profiles(&["Ana"]), [None; 2], Some(0));
    open_controls(&mut menu);
    press(&mut menu, &[Input::Up, Input::Up, Input::Confirm]);
    let marks = |menu: &Menu| -> Vec<String> {
        menu.rows().into_iter().filter_map(|row| row.mark).collect()
    };
    let defaults = ["0.750", "0.300", "0.525", "0.200", "Off", "On"];
    assert_eq!(marks(&menu), defaults);
    press(&mut menu, &[Input::Right, Input::Right, Input::Left]);
    assert_eq!(marks(&menu)[0], "0.775");
    press(&mut menu, &[Input::Left; 40]);
    assert_eq!(marks(&menu)[0], "0.100");
    assert_eq!(menu.input(Input::Left), Outcome::Effect(Effect::None));
    press(&mut menu, &[Input::Right; 90]);
    assert_eq!(marks(&menu)[0], "2.000");
    assert_eq!(menu.input(Input::Confirm), Outcome::Effect(Effect::None));
    press(
        &mut menu,
        &[Input::Up, Input::Confirm, Input::Up, Input::Left],
    );
    assert_eq!(marks(&menu)[4..], ["On", "Off"]);
    menu.input(Input::Back);
    assert_eq!(menu.cursor(), 4);
    let stick = StickSettings {
        hip: [2., 0.3],
        invert: true,
        assist: false,
        ..StickSettings::default()
    };
    assert_eq!(
        menu.input(Input::Back),
        Outcome::Command(Command::SaveSettings(
            0,
            Settings {
                stick: Some(stick),
                ..styled(AimStyle::Centred)
            }
        ))
    );
}

#[test]
fn look_speeds_between_steps_can_still_reach_both_ends() {
    for (hip, input, ends) in [
        ([0.11, 0.3], Input::Left, "0.100"),
        ([1.99, 0.3], Input::Right, "2.000"),
        ([0.76, 0.3], Input::Right, "0.775"),
        ([0.76, 0.3], Input::Left, "0.750"),
    ] {
        let mut saved = profiles(&["Ana"]);
        saved[0].settings.stick = Some(StickSettings {
            hip,
            ..StickSettings::default()
        });
        let mut menu = Menu::list(saved, [None; 2], Some(0));
        open_controls(&mut menu);
        press(&mut menu, &[Input::Up, Input::Up, Input::Confirm, input]);
        assert_eq!(menu.rows()[0].mark.as_deref(), Some(ends));
    }
}

#[test]
fn a_control_waits_for_a_key_and_keeps_it_until_saved() {
    let mut menu = Menu::list(profiles(&["Ana"]), [None; 2], Some(0));
    open_controls(&mut menu);
    press(&mut menu, &[Input::Down, Input::Down, Input::Confirm]);
    assert_eq!(menu.title(), "Keyboard and Mouse");
    assert_eq!(menu.rows().len(), 10);
    let key = |code| Pressed::Key(Binding::from_key(code).unwrap());
    assert!(!menu.bind(key(KeyCode::KeyF)), "not waiting yet");
    press(&mut menu, &[Input::Up, Input::Confirm]);
    assert_eq!(menu.listening(), Some(Device::KeyboardMouse));
    // Menu input other than Back does nothing while waiting.
    assert_eq!(menu.input(Input::Confirm), Outcome::Effect(Effect::None));
    assert!(!menu.bind(Pressed::Pad(PadButton::A)), "wrong device");
    assert!(menu.bind(key(KeyCode::KeyL)));
    assert_eq!(menu.listening(), None);
    assert_eq!(menu.rows()[menu.cursor()].label, "Move Right");
    assert_eq!(menu.rows()[menu.cursor()].mark.as_deref(), Some("L"));
    // Backing out of the wait changes nothing.
    press(&mut menu, &[Input::Confirm, Input::Back]);
    assert_eq!(menu.rows()[9].mark.as_deref(), Some("L"));
    menu.input(Input::Back);
    assert_eq!(menu.cursor(), 2);
    let Outcome::Command(Command::SaveSettings(0, settings)) = menu.input(Input::Back) else {
        panic!("not saved")
    };
    let bindings = settings.bindings.unwrap();
    assert_eq!(Control::Right.bound(&bindings, Device::KeyboardMouse), "L");
}

#[test]
fn reset_controls_keeps_the_aiming_style_and_unchanged_controls_are_not_saved() {
    let mut saved = profiles(&["Ana"]);
    saved[0].settings.mouse_speed = Some(2.);
    saved[0].settings.bindings = Some(Bindings::default());
    let mut menu = Menu::list(saved, [None; 2], Some(0));
    open_controls(&mut menu);
    assert_eq!(menu.input(Input::Back), Outcome::Effect(Effect::Back));
    menu.input(Input::Confirm);
    press(&mut menu, &[Input::Up, Input::Confirm]);
    assert!(menu.description().contains("back to normal"));
    assert_eq!(
        menu.input(Input::Back),
        Outcome::Command(Command::SaveSettings(0, styled(AimStyle::Centred)))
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
