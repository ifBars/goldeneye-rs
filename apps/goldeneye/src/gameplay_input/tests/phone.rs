use super::*;
use crate::gameplay_input::devices::ChannelInput;
use ge_core::input::{Buttons, ClassicStatus, RemoteExtension, classic_buttons};

fn phone(id: u32, state: PadState) -> PhonePad {
    PhonePad {
        id,
        connected: true,
        state,
    }
}

fn pressed(buttons: &[Button]) -> PadState {
    PadState {
        buttons: buttons.iter().fold(0, |bits, &b| bits | 1 << b as u8),
        ..PadState::default()
    }
}

fn classic(frame: &ChannelFrame, channel: usize) -> ClassicStatus {
    let Some(ChannelInput::Remote(remote)) = frame.samples[channel] else {
        panic!("a phone is a Remote record");
    };
    let RemoteExtension::Classic(classic) = remote.extension else {
        panic!("with a Classic Controller");
    };
    classic
}

#[test]
fn a_phone_is_one_more_generic_pad() {
    let mut phones = Phones::default();
    let mut frame = ChannelFrame::default();
    let state = PadState {
        stick: [0, -i16::MAX],
        ..pressed(&[Button::South, Button::RightTrigger, Button::DpadRight])
    };
    phones.plug_in(&[phone(9, state)], &mut frame, true);
    assert_eq!(frame.instances[3], Some(9), "real pads fill from channel 0");
    assert_eq!(frame.families[3], Some(Family::ClassicLayout));
    let sample = classic(&frame, 3);
    // b, ZR and right: use, fire and next weapon in the default preset.
    assert_eq!(sample.hold, 0x0040 | 0x0004 | 0x8000);
    assert_eq!(sample.left_stick, [0., 1.]);
    assert_eq!(sample.right_stick, [0.; 2]);
    let mut slight = ChannelFrame::default();
    let state = PadState {
        stick: [1000, 0],
        ..PadState::default()
    };
    phones.plug_in(&[phone(9, state)], &mut slight, true);
    assert!(
        classic(&slight, 3).left_stick[0] > 0.,
        "no second dead zone"
    );
}

#[test]
fn a_gamepad_takes_the_channel_and_the_phone_moves() {
    let mut phones = Phones::default();
    let pads = [phone(1, PadState::default()), phone(2, PadState::default())];
    let mut frame = ChannelFrame::default();
    phones.plug_in(&pads, &mut frame, true);
    assert_eq!(frame.instances[..4], [None, None, Some(2), Some(1)]);
    let mut frame = ChannelFrame::default();
    for channel in [0, 1, 3] {
        frame.samples[channel] = Some(phones.phones[&1].idle());
        frame.instances[channel] = Some(100);
    }
    phones.plug_in(&pads, &mut frame, true);
    assert_eq!(frame.instances[2], Some(1));
    assert!(!frame.instances.contains(&Some(2)), "no channel is left");
}

impl Phone {
    fn idle(&self) -> ChannelInput {
        Mapper::new(Family::ClassicLayout, &Bindings::default().gamepad)
            .sample(&PadSnapshot::default())
    }
}

#[test]
fn an_unfocused_window_ignores_the_phone() {
    let mut phones = Phones::default();
    let turned = |angle: f64| PadState {
        motion: [angle, 0.],
        ..pressed(&[Button::RightTrigger])
    };
    let mut step = |angle, focused| {
        let mut frame = ChannelFrame::default();
        phones.plug_in(&[phone(1, turned(angle))], &mut frame, focused);
        (classic(&frame, 3).hold != 0, frame.motion[3].unwrap()[0])
    };
    assert_eq!(step(5., true), (true, 0.), "the first total is a baseline");
    assert_eq!(step(6., true), (true, 1.));
    assert_eq!(step(8., false), (false, 1.));
    assert_eq!(step(8.5, true), (true, 1.5));
}

/// The page's Fire, Reload and Swap send these three. The live weapon reads
/// them from a Classic Controller as ZR, y and x.
#[test]
fn a_phone_fires_reloads_and_swaps() {
    for (bit, button, expected) in [
        (7, Button::RightTrigger, Buttons::ZR),
        (2, Button::West, Buttons::TWO_Y),
        (3, Button::North, Buttons::ONE_X),
    ] {
        assert_eq!(button as u8, bit, "the page's data-bit");
        let mut frame = ChannelFrame::default();
        let state = pressed(&[button]);
        Phones::default().plug_in(&[phone(9, state)], &mut frame, true);
        assert_eq!(classic_buttons(classic(&frame, 3).hold), expected);
    }
}
