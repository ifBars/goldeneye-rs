use super::*;
use crate::gameplay_input::{
    bindings::Bindings,
    devices::{Family, Mapper, PadSnapshot, WiiAttachment, button},
};
use ge_core::input::DeviceType;

const LEFT_RIGHT: [ViewArea; 2] = [[0., 0., 0.5, 1.], [0.5, 0., 0.5, 1.]];

/// `(channel, instance, pressed)` for generic pads.
fn pump(pads: &[(usize, u32, bool)]) -> ChannelFrame {
    let mut frame = ChannelFrame::default();
    for &(channel, instance, pressed) in pads {
        plug(
            &mut frame,
            channel,
            instance,
            pressed,
            Family::ClassicLayout,
        );
    }
    frame
}

fn plug(frame: &mut ChannelFrame, channel: usize, instance: u32, pressed: bool, family: Family) {
    let mut snapshot = PadSnapshot::default();
    if pressed {
        snapshot = snapshot.with(&[button::SOUTH]);
    }
    let mut mapper = Mapper::new(family, &Bindings::default().gamepad);
    frame.samples[channel] = Some(mapper.sample(&snapshot));
    frame.families[channel] = Some(family);
    frame.instances[channel] = Some(instance);
    frame.snapshots[channel] = Some(snapshot);
}

fn mouse(pointer: [f32; 2]) -> RemoteStatus {
    let mut sample = RemoteStatus::from_hold(0, 0, DeviceType::Nunchuk);
    sample.pointer = pointer;
    sample.pointer_valid = 1;
    sample
}

fn players(count: usize) -> LocalPlayers {
    LocalPlayers::new(count, 0, AimStyle::Centred, 1.)
}

fn sources(players: &mut LocalPlayers, pads: &ChannelFrame) -> [Option<Source>; 2] {
    players
        .inputs(pads, mouse([0.; 2]), [0.; 2], LEFT_RIGHT)
        .map(|input| input.map(|input| input.input.source))
}

const KEYS: Option<Source> = Some(Source::KeyboardMouse);
const PAD0: Option<Source> = Some(Source::Pad(0));
const PAD1: Option<Source> = Some(Source::Pad(1));

#[test]
fn one_player_follows_the_last_device() {
    let mut local = players(1);
    let none = ChannelFrame::default();
    local.update(&none, Activity::None);
    assert_eq!(sources(&mut local, &none), [KEYS, None]);
    let pad = pump(&[(0, 1, true)]);
    local.update(&pad, Activity::None);
    assert_eq!(sources(&mut local, &pad), [PAD0, None]);
}

#[test]
fn one_pad_joins_as_the_second_player_and_stays_there() {
    let mut local = players(2);
    let idle = pump(&[(0, 1, false)]);
    local.update(&idle, Activity::None);
    assert_eq!(
        sources(&mut local, &idle),
        [KEYS, None],
        "connecting is not use"
    );
    let pressed = pump(&[(0, 1, true)]);
    local.update(&pressed, Activity::None);
    assert_eq!(sources(&mut local, &pressed), [KEYS, PAD0]);
    // Using one device never takes the other player's.
    local.update(&idle, Activity::Press);
    local.update(&pressed, Activity::Cursor);
    assert_eq!(sources(&mut local, &pressed), [KEYS, PAD0]);
}

#[test]
fn a_second_pad_takes_over_from_the_keyboard() {
    let mut local = players(2);
    local.update(&pump(&[(0, 1, true)]), Activity::None);
    let both = pump(&[(0, 1, false), (1, 2, true)]);
    local.update(&both, Activity::None);
    assert_eq!(sources(&mut local, &both), [PAD1, PAD0]);
    // Both players have a pad, so a key press changes nothing.
    local.update(&both, Activity::Press);
    assert_eq!(sources(&mut local, &both), [PAD1, PAD0]);
}

#[test]
fn an_unplugged_pad_leaves_its_player_free() {
    let mut local = players(2);
    let pads = pump(&[(0, 1, true), (1, 2, true)]);
    local.update(&pads, Activity::None);
    assert_eq!(sources(&mut local, &pads), [PAD1, PAD0]);
    let left = pump(&[(0, 1, false)]);
    local.update(&left, Activity::None);
    assert_eq!(sources(&mut local, &left), [None, PAD0]);
    // A different pad on the same channel is not the old one.
    let swapped = pump(&[(0, 9, false)]);
    local.update(&swapped, Activity::None);
    assert_eq!(sources(&mut local, &swapped), [None, None]);
    local.update(&swapped, Activity::Press);
    assert_eq!(sources(&mut local, &swapped), [KEYS, None]);
}

#[test]
fn a_returning_device_gets_its_own_player_back() {
    let mut local = players(2);
    // Player 2 joins on instance 1, then player 1 on instance 2.
    local.update(&pump(&[(0, 1, true)]), Activity::None);
    local.update(&pump(&[(0, 1, false), (1, 2, true)]), Activity::None);
    local.update(&ChannelFrame::default(), Activity::None);
    // Instance 1 returns first, on another channel.
    let back = pump(&[(3, 1, true)]);
    local.update(&back, Activity::None);
    assert_eq!(sources(&mut local, &back), [None, Some(Source::Pad(3))]);
}

#[test]
fn changing_the_player_count_hands_devices_out_again() {
    let mut local = players(2);
    local.update(&pump(&[(0, 1, true)]), Activity::None);
    local.set_count(1);
    local.set_count(2);
    let idle = pump(&[(0, 1, false)]);
    assert_eq!(local.count(), 2);
    assert_eq!(sources(&mut local, &idle), [KEYS, None]);
}

#[test]
fn mouse_motion_reaches_only_the_keyboard_player() {
    let mut local = players(2);
    let pad = pump(&[(0, 1, true)]);
    local.update(&pad, Activity::None);
    let still = mouse([0.; 2]);
    local.inputs(&pad, still, [500., 500.], LEFT_RIGHT);
    let [one, two] = local.inputs(&pad, still, [600., 450.], LEFT_RIGHT);
    let motion = one.unwrap().aim.motion;
    assert!((motion[0] - 100. * RADIANS_PER_COUNT).abs() < 1e-12);
    assert!((motion[1] - 50. * RADIANS_PER_COUNT).abs() < 1e-12);
    assert_eq!(two.unwrap().aim.motion, [0.; 2]);
}

#[test]
fn each_player_has_their_own_style() {
    let mut local = players(2);
    local.set_style(1, AimStyle::Original);
    let pad = pump(&[(0, 1, true)]);
    local.update(&pad, Activity::None);
    let inputs = local.inputs(&pad, mouse([0.; 2]), [0.; 2], LEFT_RIGHT);
    let styles = inputs.map(|input| input.unwrap().aim.style);
    assert_eq!(styles, [AimStyle::Centred, AimStyle::Original]);
}

#[test]
fn the_pointer_is_measured_in_the_players_own_view() {
    let mut local = players(2);
    let none = ChannelFrame::default();
    let mut pointer = |at| {
        let [one, _] = local.inputs(&none, mouse(at), [0.; 2], LEFT_RIGHT);
        let crate::gameplay_input::devices::ChannelInput::Remote(sample) =
            one.unwrap().input.sample
        else {
            panic!("keyboard sample")
        };
        sample.pointer
    };
    // The middle of the left half, then a point in the other player's half.
    assert_eq!(pointer([-0.5, 0.]), [0., 0.]);
    assert_eq!(pointer([0.5, 0.5]), [1., 0.5]);
}

#[test]
fn the_mouse_aims_for_one_wii_remote_at_most() {
    let mut local = players(2);
    let nunchuk = Family::WiiRemote(WiiAttachment::Nunchuk);
    let mut pads = ChannelFrame::default();
    plug(&mut pads, 0, 1, true, nunchuk);
    plug(&mut pads, 1, 2, true, nunchuk);
    local.update(&pads, Activity::None);
    assert_eq!(local.mouse_player(&pads), Some(0));
    let valid = local
        .inputs(&pads, mouse([0.; 2]), [0.; 2], LEFT_RIGHT)
        .map(|input| match input.unwrap().input.sample {
            crate::gameplay_input::devices::ChannelInput::Remote(sample) => sample.pointer_valid,
            other => panic!("{other:?}"),
        });
    assert_eq!(valid, [1, 0]);
}

fn dragged(total: f64, pressed: bool) -> ChannelFrame {
    let mut frame = pump(&[(3, 0x8000_0000, pressed)]);
    frame.motion[3] = Some([total, 0.]);
    frame
}

#[test]
fn a_dragged_touch_controller_turns_its_own_player() {
    let mut local = LocalPlayers::new(2, 0, AimStyle::Original, 1.);
    let start = dragged(4., true);
    local.update(&start, Activity::None);
    let mut aims = |frame: &ChannelFrame| {
        local
            .inputs(frame, mouse([0.; 2]), [0.; 2], LEFT_RIGHT)
            .map(|input| input.unwrap().aim)
    };
    let [keyboard, phone] = aims(&start);
    assert!(!keyboard.drag && phone.drag);
    assert_eq!(phone.motion, [0.; 2], "the first total is a baseline");
    assert_eq!(
        phone.style,
        AimStyle::Centred,
        "original cannot follow a drag"
    );
    assert_eq!(aims(&dragged(4.5, false))[1].motion, [0.5, 0.]);
    let [keyboard, phone] = aims(&dragged(4.25, false));
    assert_eq!(phone.motion, [0.25, 0.]);
    assert_eq!(keyboard.motion, [0.; 2]);
    assert_eq!(local.style(1), AimStyle::Original, "their choice stays");
}

#[test]
fn a_replaced_touch_controller_does_not_jump_the_view() {
    let mut local = players(1);
    let start = dragged(4., true);
    local.update(&start, Activity::None);
    local.inputs(&start, mouse([0.; 2]), [0.; 2], LEFT_RIGHT);
    let mut other = dragged(90., true);
    other.instances[3] = Some(0x8000_0001);
    local.update(&other, Activity::None);
    let [input, _] = local.inputs(&other, mouse([0.; 2]), [0.; 2], LEFT_RIGHT);
    assert_eq!(input.unwrap().aim.motion, [0.; 2]);
}

#[test]
fn mouse_speed_belongs_to_one_player() {
    let mut local = players(2);
    local.set_mouse_speed(0, 2.);
    let pads = pump(&[(0, 1, true)]);
    local.update(&pads, Activity::None);
    assert_eq!([local.source(0), local.source(1)], [KEYS, PAD0]);
    local.inputs(&pads, mouse([0.; 2]), [0.; 2], LEFT_RIGHT);
    let [first, second] = local
        .inputs(&pads, mouse([0.; 2]), [10., 0.], LEFT_RIGHT)
        .map(|input| input.unwrap().aim);
    assert_eq!(first.motion[0], 20. * RADIANS_PER_COUNT);
    assert_eq!(second.motion, [0.; 2]);
}

#[test]
fn one_player_reports_the_device_in_use() {
    let mut local = players(1);
    assert_eq!([local.source(0), local.source(1)], [KEYS, None]);
    local.update(&pump(&[(1, 1, true)]), Activity::None);
    assert_eq!(local.source(0), PAD1);
}

#[test]
fn a_joined_phone_plays_without_a_press() {
    let mut local = players(1);
    let phone = dragged(0., false);
    local.update(&phone, Activity::None);
    assert_eq!(local.source(0), KEYS, "one player keeps their device");
    assert_eq!(local.phone_views(&phone), [(0x8000_0000, 0)]);
    let turned = dragged(0.5, false);
    local.update(&turned, Activity::None);
    assert_eq!(local.source(0), Some(Source::Pad(3)), "until it is dragged");

    local.set_count(2);
    local.update(&phone, Activity::None);
    assert_eq!(
        [local.source(0), local.source(1)],
        [KEYS, Some(Source::Pad(3))]
    );
    assert_eq!(local.phone_views(&phone), [(0x8000_0000, 1)]);
}

#[test]
fn a_second_phone_replaces_only_an_unused_keyboard() {
    let mut two = dragged(0., false);
    plug(&mut two, 2, 0x8000_0001, false, Family::ClassicLayout);
    two.motion[2] = Some([0.; 2]);
    for (keyboard, first) in [
        (Activity::None, Some(Source::Pad(3))),
        (Activity::Press, KEYS),
    ] {
        let mut local = players(2);
        local.update(&two, keyboard);
        assert_eq!(
            [local.source(0), local.source(1)],
            [first, Some(Source::Pad(2))]
        );
    }
}
