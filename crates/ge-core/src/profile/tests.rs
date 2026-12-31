use super::{
    Name, NameError,
    menu::{Command, Menu, Outcome},
    record::{Field, OWNER_PREFIX},
};
use crate::{
    frontend::{Effect, Input},
    input::ProfileControlFloats,
};

fn name(text: &str) -> Name {
    Name::new(text).unwrap()
}

fn menu(names: &[&str], selected: Option<usize>) -> Menu {
    let mut menu = Menu::default();
    menu.set_profiles(names.iter().map(|text| name(text)).collect(), selected);
    menu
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
fn name_leaves_room_for_the_terminator_in_code_units() {
    assert_eq!(name("").units(), &[] as &[u16]);
    assert!(Name::new("abcdefghijklm😀").is_ok());
    assert_eq!(Name::new("abcdefghijklmn😀"), Err(NameError::TooLong));
    assert_eq!(Name::new("a\0b"), Err(NameError::EmbeddedTerminator));
    assert_eq!(name("Zoë").to_string(), "Zoë");
}

#[test]
fn record_offsets_agree_with_the_owner_offsets_the_readers_use() {
    assert_eq!(
        Field::ControlFloats.owner_offset(0),
        Some(ProfileControlFloats::BASE as u32)
    );
    assert_eq!(Field::AutoCentre.owner_offset(0), Some(0x155));
    assert_eq!(Field::AimOption.owner_offset(0), Some(0x15c));
    assert_eq!(Field::AimedByte.owner_offset(0), Some(0x15e));
    assert_eq!(Field::UnaimedByte.owner_offset(0), Some(0x15f));
    assert_eq!(
        Field::Name.owner_offset(3),
        Some(OWNER_PREFIX + 3 * 0x590 + 0x7c)
    );
    for field in Field::ALL {
        assert_eq!(field.owner_offset(4), None);
    }
}

#[test]
fn an_empty_store_offers_only_a_new_profile() {
    let mut menu = menu(&[], None);
    assert_eq!(labels(&menu), ["New Profile"]);
    assert_eq!(menu.input(Input::Down), Outcome::Effect(Effect::None));
    assert_eq!(menu.input(Input::Back), Outcome::Leave);
    menu.input(Input::Confirm);
    type_text(&mut menu, "  Ana ");
    assert_eq!(
        menu.input(Input::Confirm),
        Outcome::Command(Command::Create(name("Ana")))
    );
}

#[test]
fn list_marks_the_selected_profile_and_can_leave_it() {
    let mut menu = menu(&["Ana", "Ben"], Some(1));
    assert_eq!(menu.cursor(), 1);
    assert_eq!(menu.selected_name(), Some(&name("Ben")));
    assert_eq!(
        menu.rows().iter().map(|row| row.active).collect::<Vec<_>>(),
        [false, true, false, false]
    );
    assert_eq!(
        press(&mut menu, &[Input::Up, Input::Confirm, Input::Confirm]),
        Outcome::Command(Command::Select(Some(0)))
    );
    menu.input(Input::Back);
    assert_eq!(
        press(&mut menu, &[Input::Up, Input::Confirm]),
        Outcome::Command(Command::Select(None))
    );
}

#[test]
fn rename_starts_from_the_old_name_and_refuses_another_profiles_name() {
    let mut menu = menu(&["Ana", "Ben"], None);
    press(&mut menu, &[Input::Confirm, Input::Down, Input::Confirm]);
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
    let mut menu = menu(&["Ana"], None);
    press(&mut menu, &[Input::Confirm, Input::Up, Input::Confirm]);
    assert_eq!(labels(&menu), ["Keep", "Delete"]);
    assert_eq!(menu.input(Input::Confirm), Outcome::Effect(Effect::Back));
    assert_eq!(
        press(&mut menu, &[Input::Confirm, Input::Down, Input::Confirm]),
        Outcome::Command(Command::Delete(0))
    );
}

#[test]
fn a_gamepad_can_enter_a_name() {
    let mut menu = menu(&[], None);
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
    let mut menu = menu(&[], None);
    assert!(!menu.type_char('x'), "no name page is open");
    menu.input(Input::Confirm);
    type_text(&mut menu, "abcdefghijklmnopq\n");
    assert_eq!(menu.entry(), Some("abcdefghijklmno"));
}

#[test]
fn back_returns_to_the_row_that_opened_the_page() {
    let mut menu = menu(&["Ana", "Ben"], None);
    press(&mut menu, &[Input::Down, Input::Down, Input::Confirm]);
    assert_eq!(menu.input(Input::Back), Outcome::Effect(Effect::Back));
    assert_eq!(menu.cursor(), 2);
    assert!(menu.select_index(1));
    assert!(!menu.select_index(3));
    press(&mut menu, &[Input::Confirm, Input::Down, Input::Confirm]);
    menu.input(Input::Back);
    assert_eq!(menu.cursor(), 1);
    menu.input(Input::Back);
    assert_eq!(menu.cursor(), 1);
}
