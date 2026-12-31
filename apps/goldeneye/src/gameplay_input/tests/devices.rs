use super::*;
use crate::gameplay_input::bindings::Bindings;
use ge_core::input::{PresetIndices, select_preset};

fn identity(vendor: u16, product: u16, guid_type_byte: u8) -> Identity {
    Identity {
        vendor: Some(vendor),
        product: Some(product),
        guid_type_byte,
    }
}

#[test]
fn families_follow_sdl_device_identities() {
    let xbox = identity(0x045e, 0x0b12, 0);
    let dualsense = identity(0x054c, 0x0ce6, 0);
    let switch_pro = identity(0x057e, 0x2009, 3);
    assert_eq!(classify(xbox), Some(Family::ClassicLayout));
    assert_eq!(classify(dualsense), Some(Family::ClassicLayout));
    assert_eq!(classify(switch_pro), Some(Family::ClassicLayout));
    assert_eq!(classify(Identity::default()), Some(Family::ClassicLayout));
    assert_eq!(
        classify(identity(0x057e, 0x0337, 0)),
        Some(Family::GameCube)
    );
    assert_eq!(
        classify(identity(0x0079, 0x1844, 0)),
        Some(Family::GameCube)
    );
    let remote = |byte| classify(identity(0x057e, 0x0306, byte));
    assert_eq!(remote(128), Some(Family::WiiRemote(WiiAttachment::None)));
    assert_eq!(remote(129), Some(Family::WiiRemote(WiiAttachment::Nunchuk)));
    assert_eq!(remote(130), Some(Family::WiiRemote(WiiAttachment::Classic)));
    assert_eq!(
        classify(identity(0x057e, 0x0330, 131)),
        Some(Family::ClassicLayout),
        "Wii U Pro"
    );
    assert_eq!(remote(0), None, "unidentified attachment gets no channel");
}

#[test]
fn default_presets_per_family_match_the_reconstructed_keys() {
    let key = |family: Family| {
        select_preset(
            family.control_device(),
            PresetIndices::PROFILE_DEFAULT,
            false,
        )
        .key
    };
    assert_eq!(key(Family::WiiRemote(WiiAttachment::None)), 0x7c30_0002);
    assert_eq!(key(Family::WiiRemote(WiiAttachment::Nunchuk)), 0x7c30_0002);
    assert_eq!(key(Family::WiiRemote(WiiAttachment::Classic)), 0x7c30_0011);
    assert_eq!(key(Family::ClassicLayout), 0x7c30_0011);
    assert_eq!(key(Family::GameCube), 0x7c30_0017);
}

#[test]
fn channels_fill_by_bank_and_free_on_disconnect() {
    let mut table = ChannelTable::default();
    assert_eq!(table.assign(10, Family::ClassicLayout, None), Some(0));
    assert_eq!(
        table.assign(11, Family::WiiRemote(WiiAttachment::None), Some(3)),
        Some(1),
        "Wii channels ignore the SDL player index"
    );
    assert_eq!(table.assign(12, Family::GameCube, Some(2)), Some(6));
    assert_eq!(table.assign(13, Family::GameCube, Some(2)), Some(4));
    assert_eq!(table.assign(12, Family::GameCube, Some(0)), Some(6));
    assert_eq!(table.owner(6), Some(12));

    assert_eq!(table.release(10), Some(0));
    assert_eq!(table.release(10), None);
    assert_eq!(table.assign(14, Family::ClassicLayout, None), Some(0));

    for device in 20..22 {
        table.assign(device, Family::ClassicLayout, None);
    }
    assert_eq!(
        table.assign(30, Family::ClassicLayout, None),
        None,
        "full bank leaves the device without input"
    );
}

#[test]
fn frames_feed_the_original_channel_reader_and_skip_missing_devices() {
    let bindings = Bindings::default().gamepad;
    let mut remote = Mapper::new(Family::WiiRemote(WiiAttachment::None), &bindings);
    let mut cube = Mapper::new(Family::GameCube, &bindings);
    let pressed = PadSnapshot::default().with(&[button::SOUTH]);
    let mut frame = ChannelFrame::default();
    frame.samples[1] = Some(remote.sample(&pressed));
    frame.families[1] = Some(Family::WiiRemote(WiiAttachment::None));
    frame.samples[5] = Some(cube.sample(&pressed));
    frame.families[5] = Some(Family::GameCube);

    let mut channels = [ChannelState::new([0, 1, 2, 3]); 8];
    let outcomes = frame.apply(&mut channels, RemoteFrameContext::default());
    assert_eq!(outcomes[0], UpdateOutcome::SkippedNoSample);
    assert_eq!(outcomes[4], UpdateOutcome::SkippedNoSample);
    assert!(matches!(outcomes[1], UpdateOutcome::Updated { .. }));
    assert!(matches!(outcomes[5], UpdateOutcome::Updated { .. }));
    assert_eq!(channels[1].held[0], ge_core::input::Buttons::B);
    assert_eq!(channels[5].held[0], ge_core::input::Buttons::A);
    assert_eq!(frame.control_device(5), Some(ControlDevice::GameCube));
    assert_eq!(frame.control_device(1), Some(ControlDevice::Remote));
    assert_eq!(frame.control_device(0), None);
}

#[test]
fn snapshot_ignores_out_of_range_buttons() {
    let pad = PadSnapshot::default().with(&[button::COUNT, 31]);
    assert_eq!(pad.buttons, 0);
    assert!(!pad.held(40));
}

#[test]
fn a_neutral_snapshot_releases_held_controls_once() {
    let bindings = Bindings::default().gamepad;
    let held = PadSnapshot {
        left: [AXIS_MAX, 0],
        ..Default::default()
    }
    .with(&[button::SOUTH]);
    let neutral = PadSnapshot::default();

    let mut pad = Mapper::new(Family::ClassicLayout, &bindings);
    pad.sample(&held);
    let ChannelInput::Remote(released) = pad.sample(&neutral) else {
        panic!("classic layout is a remote record");
    };
    let ge_core::input::RemoteExtension::Classic(classic) = released.extension else {
        panic!("expected a classic payload");
    };
    assert_eq!((classic.hold, classic.release), (0, 0x0040));
    assert_eq!(classic.left_stick, [0.0; 2]);

    let mut remote = Mapper::new(Family::WiiRemote(WiiAttachment::None), &bindings);
    remote.sample(&held);
    let ChannelInput::Remote(released) = remote.sample(&neutral) else {
        panic!("a remote is a remote record");
    };
    assert_eq!((released.hold, released.release), (0, 0x0400));
    let ChannelInput::Remote(again) = remote.sample(&neutral) else {
        panic!("a remote is a remote record");
    };
    assert_eq!(again.release, 0, "released once");
}

#[test]
fn mapper_focus_suppresses_zero_threshold_triggers() {
    let mut bindings = Bindings::default().gamepad;
    bindings.trigger_threshold = 0;
    let mut mapper = Mapper::new(Family::ClassicLayout, &bindings);
    let snapshot = PadSnapshot::default();
    mapper.sample(&snapshot);
    mapper.focus(false);
    let ChannelInput::Remote(released) = mapper.sample(&snapshot) else {
        panic!("expected remote record");
    };
    let ge_core::input::RemoteExtension::Classic(classic) = released.extension else {
        panic!("expected classic payload");
    };
    assert_eq!(classic.hold, 0);
    assert_ne!(classic.release, 0);
    mapper.focus(true);
    let ChannelInput::Remote(resumed) = mapper.sample(&snapshot) else {
        panic!("expected remote record");
    };
    let ge_core::input::RemoteExtension::Classic(classic) = resumed.extension else {
        panic!("expected classic payload");
    };
    assert_ne!(classic.trigger, 0);
}

#[test]
fn only_generic_pads_take_new_bindings_while_connected() {
    use crate::gameplay_input::bindings::{Bindings, ClassicButton, PadButton};
    let original = Bindings::default().gamepad;
    let mut swapped = original.clone();
    for (pad, button) in &mut swapped.buttons {
        match pad {
            PadButton::A => *button = ClassicButton::A,
            PadButton::B => *button = ClassicButton::B,
            _ => {}
        }
    }
    let press = PadSnapshot::default().with(&[button::SOUTH]);
    for family in [Family::ClassicLayout, Family::GameCube] {
        let mut mapper = Mapper::new(family, &original);
        let mut rebound = Mapper::new(family, &original);
        rebound.set_bindings(&swapped);
        let same = mapper.sample(&press) == rebound.sample(&press);
        assert_eq!(same, family == Family::GameCube, "{family:?}");
    }
}
