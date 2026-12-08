use super::*;

/// Synthetic presets; the real table is supplied data.
const PRESETS: BobPresets = BobPresets {
    standing: [0.5, 0.25, 1.0],
    c54: [0.125, 0.0625, 1.0],
    d00: [0.0, 0.0, 2.0],
    c54_d00: [0.0, 0.0, 3.0],
    e59: [1.0, 0.5, 4.0],
};

fn posture() -> BobPosture {
    BobPosture {
        e59: false,
        c54: false,
        d00: false,
        speed_scale: 1.0,
        state_704: 0,
        step: 0.25,
    }
}

#[test]
fn globals_hold_initialized_small_data_values() {
    let globals = BobGlobals::initial();
    assert!(globals.enabled);
    assert_eq!(globals.rate_divisor, 4.2);
    assert_eq!(globals.d00_rate, 2.6);
    assert_eq!(globals.c54_rate, 2.2);
    assert_eq!(globals.c54_d00_rate, 1.9);
    assert_eq!(globals.dip_rise, 0.15);
    assert_eq!(globals.dip_fall, 0.25);
}

#[test]
fn constructor_starts_on_standing_preset_with_unit_gain_scale() {
    let state = initial_bob_state(&PRESETS);
    assert_eq!(
        (state.horizontal, state.vertical, state.gain),
        (0.5, 0.25, 1.0)
    );
    assert_eq!(
        (state.phase, state.gain_scale, state.gain_scale_initial),
        (0.0, 1.0, 1.0)
    );
    assert!(!state.dip_active);
    assert_eq!((state.dip_phase, state.dip_rising), (0.0, 1.0));
}

#[test]
fn amplitudes_approach_the_posture_preset_linearly() {
    let state = initial_bob_state(&PRESETS);
    let crouch = BobPosture {
        c54: true,
        ..posture()
    };
    let next = update_bob_state(&state, &crouch, &PRESETS, &BobGlobals::initial());
    // Step 0.5 * 0.25 = 0.125 per update.
    assert_eq!(next.horizontal, 0.375);
    assert_eq!(next.vertical, 0.125);
    assert_eq!(next.gain, 1.0, "a zero gap lands on the target");
    let landed = update_bob_state(&next, &crouch, &PRESETS, &BobGlobals::initial());
    assert_eq!(
        landed.vertical, 0.0625,
        "step covers the gap: lands on target"
    );
    let rising = update_bob_state(
        &state,
        &BobPosture {
            e59: true,
            c54: true,
            ..posture()
        },
        &PRESETS,
        &BobGlobals::initial(),
    );
    assert_eq!(rising.horizontal, 0.625, "e59 preset wins over c54");
    assert_eq!(rising.gain, 1.125);
}

#[test]
fn phase_advances_by_posture_rate_and_wraps() {
    let globals = BobGlobals::initial();
    let mut state = initial_bob_state(&PRESETS);
    state = update_bob_state(&state, &posture(), &PRESETS, &globals);
    assert_eq!(state.phase, 0.25 * 1.5);
    state.phase = 0.875;
    let wrapped = update_bob_state(&state, &posture(), &PRESETS, &globals);
    assert_eq!(wrapped.phase, 0.25);
    let sprint = BobPosture {
        e59: true,
        ..posture()
    };
    let fast = update_bob_state(&initial_bob_state(&PRESETS), &sprint, &PRESETS, &globals);
    assert_eq!(fast.phase, 0.5);
    let both = BobPosture {
        c54: true,
        d00: true,
        ..posture()
    };
    let slow = update_bob_state(&initial_bob_state(&PRESETS), &both, &PRESETS, &globals);
    let rate = globals.c54_d00_rate / globals.rate_divisor;
    assert_eq!(slow.phase, 0.25 * (rate * 1.0 * 1.5));
    let zero_divisor = BobGlobals {
        rate_divisor: 0.0,
        ..globals
    };
    let still = update_bob_state(&initial_bob_state(&PRESETS), &both, &PRESETS, &zero_divisor);
    assert_eq!(still.phase, 0.0);
}

#[test]
fn gain_scale_tracks_state_704() {
    let globals = BobGlobals::initial();
    let state = initial_bob_state(&PRESETS);
    let idle = update_bob_state(&state, &posture(), &PRESETS, &globals);
    assert_eq!(idle.gain_scale, 1.0 - 1.5 * 0.25);
    for raw in [2, 3] {
        let held = update_bob_state(
            &idle,
            &BobPosture {
                state_704: raw,
                ..posture()
            },
            &PRESETS,
            &globals,
        );
        assert_eq!(held.gain_scale, 1.0);
    }
}

#[test]
fn dip_rises_then_falls_and_ends() {
    let globals = BobGlobals::initial();
    let mut state = initial_bob_state(&PRESETS);
    state.dip_active = true;
    let step = BobPosture {
        step: 0.1,
        ..posture()
    };
    state = update_bob_state(&state, &step, &PRESETS, &globals);
    assert_eq!(state.dip_phase, 0.1 / 0.15);
    state = update_bob_state(&state, &step, &PRESETS, &globals);
    assert_eq!((state.dip_phase, state.dip_rising), (1.0, 0.0));
    let mut updates = 0;
    while state.dip_active {
        state = update_bob_state(&state, &step, &PRESETS, &globals);
        updates += 1;
        assert!(updates < 10);
    }
    assert_eq!(updates, 3);
    assert_eq!((state.dip_phase, state.dip_rising), (0.0, 1.0));
}

#[test]
fn disabled_global_only_runs_the_dip() {
    let globals = BobGlobals {
        enabled: false,
        ..BobGlobals::initial()
    };
    let mut state = initial_bob_state(&PRESETS);
    state.dip_active = true;
    let next = update_bob_state(&state, &posture(), &PRESETS, &globals);
    assert_eq!(
        (next.horizontal, next.phase, next.gain_scale),
        (0.5, 0.0, 1.0)
    );
    assert!(next.dip_phase > 0.0);
    let bob = view_bob(&next, &posture(), &globals, 0.1);
    assert!(!bob.enabled && bob.dip_active);
}
