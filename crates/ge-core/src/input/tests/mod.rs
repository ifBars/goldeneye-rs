use super::*;

const IDENTITY: [u8; 4] = [0, 1, 2, 3];

fn remote(hold: u32, trigger: u32, release: u32, device: DeviceType) -> RemoteStatus {
    RemoteStatus {
        hold,
        trigger,
        release,
        device,
        extension: RemoteExtension::None,
        pointer: [0.0; 2],
        pointer_valid: 0,
        error: 0,
    }
}

fn updated(home: bool) -> UpdateOutcome {
    UpdateOutcome::Updated {
        home_requested: home,
        classic_home_triggered: false,
    }
}

#[test]
fn core_bits_follow_the_recovered_table() {
    let rows = [
        (0x0001, Buttons::DPAD_LEFT),
        (0x0002, Buttons::DPAD_RIGHT),
        (0x0004, Buttons::DPAD_DOWN),
        (0x0008, Buttons::DPAD_UP),
        (0x0010, Buttons::PLUS),
        (0x0100, Buttons::TWO_Y),
        (0x0200, Buttons::ONE_X),
        (0x0400, Buttons::B),
        (0x0800, Buttons::A),
        (0x1000, Buttons::MINUS),
        (0x2000, Buttons::Z),
        (0x4000, Buttons::C),
    ];
    for (kpad, internal) in rows {
        assert_eq!(core_buttons(kpad), internal, "kpad {kpad:#x}");
    }
    assert_eq!(
        core_buttons(0x8000),
        Buttons::NONE,
        "HOME is not an internal bit"
    );
    assert_eq!(
        core_buttons(0x00e0),
        Buttons::NONE,
        "unused bits stay unused"
    );
}

#[test]
fn classic_and_gamecube_share_the_face_and_shoulder_layout() {
    assert_eq!(classic_buttons(0x0004), Buttons::ZR);
    assert_eq!(classic_buttons(0x0080), Buttons::ZL);
    assert_eq!(classic_buttons(0x2000), Buttons::L);
    assert_eq!(classic_buttons(0x0200), Buttons::R);
    assert_eq!(classic_buttons(0x0010), Buttons::A);
    assert_eq!(classic_buttons(0x0040), Buttons::B);
    assert_eq!(classic_buttons(0x0800), Buttons::NONE);
    assert_eq!(gamecube_buttons(0x0010, [0, 0]), Buttons::ZR);
    assert_eq!(gamecube_buttons(0x0100, [0, 0]), Buttons::A);
    assert_eq!(gamecube_buttons(0x1000, [0, 0]), Buttons::PLUS);
    assert_eq!(gamecube_buttons(0x0040, [0, 0]), Buttons::L);
    assert_eq!(gamecube_buttons(0x0020, [0, 0]), Buttons::R);
}

#[test]
fn gamecube_analog_triggers_are_strictly_above_sixteen() {
    assert_eq!(gamecube_buttons(0, [16, 16]), Buttons::NONE);
    assert_eq!(gamecube_buttons(0, [17, 0]), Buttons::L);
    assert_eq!(gamecube_buttons(0, [0, 255]), Buttons::R);
}

#[test]
fn remote_edges_come_from_kpad_words_not_a_held_diff() {
    let mut channel = ChannelState::new(IDENTITY);
    // KPAD can report a trigger without the bit still being held.
    let sample = remote(0, 0x0800, 0, DeviceType::Core);
    assert_eq!(
        channel.update_remote(Some(&sample), RemoteFrameContext::default()),
        updated(false)
    );
    assert_eq!(channel.held[0], Buttons::NONE);
    assert_eq!(channel.pressed[0], Buttons::A);
}

#[test]
fn nunchuk_stick_sets_direction_bits_past_strict_threshold() {
    let mut channel = ChannelState::new(IDENTITY);
    let mut sample = remote(0, 0, 0, DeviceType::Nunchuk);
    sample.extension = RemoteExtension::Nunchuk { stick: [0.75, 0.8] };
    channel.update_remote(Some(&sample), RemoteFrameContext::default());
    assert_eq!(channel.axes[0], 0.75);
    assert_eq!(channel.axes[1], -0.8);
    assert_eq!(
        channel.held[0],
        Buttons::STICK1_UP,
        "0.75 itself is not past"
    );
    assert_eq!(channel.pressed[0], Buttons::STICK1_UP);
    // Held stick produces no new press on the next frame.
    channel.update_remote(Some(&sample), RemoteFrameContext::default());
    assert_eq!(channel.pressed[0], Buttons::NONE);
    sample.extension = RemoteExtension::Nunchuk { stick: [0.0, 0.0] };
    channel.update_remote(Some(&sample), RemoteFrameContext::default());
    assert_eq!(channel.released[0], Buttons::STICK1_UP);
}

#[test]
fn nunchuk_keeps_second_stick_from_previous_remapped_axes() {
    let mut channel = ChannelState::new([0, 1, 3, 2]);
    channel.axes = [0.0, 0.0, 0.25, -0.5];
    let mut sample = remote(0, 0, 0, DeviceType::Nunchuk);
    sample.extension = RemoteExtension::Nunchuk { stick: [0.1, 0.2] };
    channel.update_remote(Some(&sample), RemoteFrameContext::default());
    assert_eq!(channel.axes, [0.1, -0.2, -0.5, 0.25]);
}

#[test]
fn pointer_is_rescaled_and_only_core_paths_update_it() {
    let mut channel = ChannelState::new(IDENTITY);
    let mut sample = remote(0, 0, 0, DeviceType::Core);
    sample.pointer = [-1.0, 0.5];
    sample.pointer_valid = 1;
    channel.update_remote(Some(&sample), RemoteFrameContext::default());
    assert_eq!(channel.pointer.position, [0.0, 0.75]);
    assert!(channel.pointer.valid);
    let mut classic = remote(0, 0, 0, DeviceType::Classic);
    classic.extension = RemoteExtension::Classic(ClassicStatus::default());
    let context = RemoteFrameContext {
        classic_allowed: true,
        ..Default::default()
    };
    channel.update_remote(Some(&classic), context);
    assert!(!channel.pointer.valid);
    assert_eq!(channel.pointer.position, [0.0, 0.75], "position retained");
}

#[test]
fn classic_needs_the_manager_flag() {
    let mut channel = ChannelState::new(IDENTITY);
    let mut sample = remote(0x0800, 0x0800, 0, DeviceType::Classic);
    sample.extension = RemoteExtension::Classic(ClassicStatus {
        hold: 0x0010,
        trigger: 0x0010,
        left_stick: [-1.0, 0.0],
        ..Default::default()
    });
    channel.update_remote(Some(&sample), RemoteFrameContext::default());
    assert_eq!(channel.held[0], Buttons::A, "read as a bare Remote: core A");
    let context = RemoteFrameContext {
        classic_allowed: true,
        ..Default::default()
    };
    channel.update_remote(Some(&sample), context);
    assert_eq!(channel.held[0], Buttons::A | Buttons::STICK1_LEFT);
    assert_eq!(channel.axes[0], -1.0);
}

#[test]
fn read_errors_and_missing_samples_leave_edges_in_place() {
    let mut channel = ChannelState::new(IDENTITY);
    let press = remote(0x0400, 0x0400, 0, DeviceType::Core);
    channel.update_remote(Some(&press), RemoteFrameContext::default());
    let before = channel;
    let mut broken = press;
    broken.error = -3;
    assert_eq!(
        channel.update_remote(Some(&broken), RemoteFrameContext::default()),
        UpdateOutcome::SkippedReadError(-3)
    );
    assert_eq!(channel, before);
    assert_eq!(
        channel.update_remote(None, RemoteFrameContext::default()),
        UpdateOutcome::SkippedNoSample
    );
    assert_eq!(channel, before);
    broken.error = -8;
    assert_eq!(
        channel.update_remote(Some(&broken), RemoteFrameContext::default()),
        updated(false),
        "only -7..=-1 is treated as a read error"
    );
}

#[test]
fn home_is_requested_or_suppressed_but_never_a_button() {
    let mut channel = ChannelState::new(IDENTITY);
    let home = remote(0x8000, 0x8000, 0, DeviceType::Core);
    assert_eq!(
        channel.update_remote(Some(&home), RemoteFrameContext::default()),
        updated(true)
    );
    let suppressed = RemoteFrameContext {
        home_suppressed: true,
        ..Default::default()
    };
    assert_eq!(
        channel.update_remote(Some(&home), suppressed),
        updated(false)
    );
    assert_eq!(channel.held[0], Buttons::NONE);
}

#[test]
fn unknown_device_types_fold_or_carry_explicitly() {
    let mut channel = ChannelState::new(IDENTITY);
    channel.update_remote(
        Some(&remote(0x0800, 0, 0, DeviceType::from_raw(0xfb))),
        RemoteFrameContext::default(),
    );
    assert_eq!(channel.held[0], Buttons::A);
    channel.update_remote(
        Some(&remote(0x0800, 0, 0, DeviceType::from_raw(0x07))),
        RemoteFrameContext::default(),
    );
    assert_eq!(channel.held[0], Buttons::NONE);
    assert_eq!(DeviceType::from_raw(0x07).raw(), 0x07);
}

#[test]
fn auxiliary_word_diffs_independently() {
    let mut channel = ChannelState::new(IDENTITY);
    let sample = remote(0, 0, 0, DeviceType::Core);
    let context = RemoteFrameContext {
        auxiliary: 0b11,
        ..Default::default()
    };
    channel.update_remote(Some(&sample), context);
    assert_eq!(channel.pressed[1], Buttons(0b11));
    let context = RemoteFrameContext {
        auxiliary: 0b10,
        ..Default::default()
    };
    channel.update_remote(Some(&sample), context);
    assert_eq!(channel.pressed[1], Buttons::NONE);
    assert_eq!(channel.released[1], Buttons(0b01));
}

#[test]
fn gamecube_frame_scales_axes_without_clamping_sticks() {
    let mut channel = ChannelState::new(IDENTITY);
    let pad = GameCubeStatus {
        buttons: 0x0100,
        stick: [112, -33],
        substick: [-44, 32],
        triggers: [200, 55],
    };
    assert_eq!(channel.update_gamecube(Some(&pad)), updated(false));
    assert_eq!(channel.axes, [2.0, 33.0 / 56.0, -1.0, -32.0 / 44.0]);
    assert_eq!(channel.triggers, [1.0, 0.5]);
    assert_eq!(
        channel.held[0],
        Buttons::A
            | Buttons::STICK1_RIGHT
            | Buttons::STICK1_DOWN
            | Buttons::STICK2_LEFT
            | Buttons::L
            | Buttons::R
    );
    assert_eq!(channel.pressed[0], channel.held[0]);
    channel.update_gamecube(Some(&GameCubeStatus::default()));
    assert_eq!(channel.released[0], channel.previous[0]);
    assert_eq!(channel.held[1], Buttons::NONE);
}

#[test]
fn remap_defaults_resolve_to_candidate_indices() {
    let indices = resolve_remap(&DEFAULT_REMAP);
    assert_eq!(indices, [2, 3, 1, 4, 1, 8, 7, 6, 0, 4, 0, 0, 0, 0, 9, 5]);
}

#[test]
fn look_layouts_select_components_in_source_order() {
    let sticks = StickPair::from_axes([0.1, -0.2, 0.3, -0.4]);
    assert_eq!(sticks.first, [0.1, 0.2]);
    assert_eq!(sticks.second, [0.3, 0.4]);
    let cases = [
        (0, [0.3, 0.4]),
        (1, [0.1, 0.2]),
        (2, [0.1, 0.4]),
        (3, [0.3, 0.2]),
        (9, [0.3, 0.4]),
    ];
    for (raw, look) in cases {
        assert_eq!(
            select_look(LookLayout::from_raw(raw), sticks),
            look,
            "{raw}"
        );
    }
}

#[test]
fn host_edges_from_hold_match_a_single_kpad_sample() {
    let sample = RemoteStatus::from_hold(0b0110, 0b0011, DeviceType::Core);
    assert_eq!(sample.trigger, 0b0100);
    assert_eq!(sample.release, 0b0001);
}

mod actions;
mod aim_assist;
mod command;
mod free_aim;
mod identity;
mod look_frame;
mod move_stick;
mod pointer;
mod pointer_turn;
mod presets;
mod turn;
mod turn_settings;

#[test]
fn manager_defaults() {
    assert_eq!(DEFAULT_AXIS_REMAP, [0, 1, 2, 3]);
    let defaults = [CLASSIC_ALLOWED_DEFAULT];
    assert_eq!(defaults, [true]);
}
