//! Turn settings provider cases with synthetic sets.
use crate::input::*;

fn marked(base: f32) -> TurnSettings {
    TurnSettings {
        fields: std::array::from_fn(|i| base + i as f32),
        byte: 7,
    }
}

fn inputs() -> TurnSettingsInputs {
    TurnSettingsInputs {
        aiming: false,
        aim_mode: 0,
        alternate_aim: None,
        player_sets: Some(PlayerTurnSets {
            unaimed: marked(10.0),
            aimed: marked(20.0),
        }),
        alternate_aim_set: None,
        pointer_mode_set: None,
        zoom: None,
        override_blocked: Some(false),
        override_exempt: None,
    }
}

#[test]
fn profile_defaults_match_the_provider_fallbacks_without_dual_analog() {
    let p = ProfileControlFloats::PROFILE_DEFAULT;
    let byte = PROFILE_DEFAULT_SETTINGS_BYTE;
    assert_eq!(p.unaimed(false, byte), TurnSettings::UNAIMED_FALLBACK);
    assert_eq!(p.aimed(false, byte), TurnSettings::AIMED_FALLBACK);
    assert_eq!(p.at(0x144), Some(0.25));
    assert_eq!(p.at(0x14c), None);
    assert_eq!(p.at(0xee), None);
}

#[test]
fn dual_analog_takes_the_alternate_rate_pair() {
    let p = ProfileControlFloats::PROFILE_DEFAULT;
    assert_eq!(p.unaimed(true, 4).rate(), [0.75, 0.3]);
    assert_eq!(p.aimed(true, 4).rate(), [0.525, 0.2]);
    assert_eq!(p.aimed(false, 4).rate(), [0.3, 0.1]);
    assert_eq!(p.unaimed(false, 4).pointer_smoothing(), 0.325);
    assert_eq!(p.aimed(false, 4).pointer_smoothing(), 0.3);
}

#[test]
fn unaimed_player_set_is_used_directly() {
    assert_eq!(turn_settings(inputs()), Ok(marked(10.0)));
}

#[test]
fn missing_player_owner_uses_fallbacks() {
    let mut i = inputs();
    i.player_sets = None;
    assert_eq!(turn_settings(i), Ok(TurnSettings::UNAIMED_FALLBACK));
}

#[test]
fn aimed_set_is_scaled_by_zoom() {
    let mut i = inputs();
    i.aiming = true;
    i.alternate_aim = Some(false);
    assert_eq!(turn_settings(i), Err(TurnSettingsPending::Zoom));
    i.zoom = Some(ZoomScale {
        zoom: 3.0,
        range: [1.0, 5.0],
        scale: [1.0, 0.5],
    });
    let s = turn_settings(i).unwrap();
    assert_eq!(s.fields[6], 26.0 * 0.75);
    assert_eq!(s.fields[7], 27.0 * 0.75);
    assert_eq!(s.fields[8], 28.0);
}

#[test]
fn zoom_clamps_upper_first() {
    let z = |zoom| {
        ZoomScale {
            zoom,
            range: [1.0, 5.0],
            scale: [2.0, 4.0],
        }
        .factor()
    };
    assert_eq!(z(9.0), 4.0);
    assert_eq!(z(-9.0), 2.0);
    assert_eq!(z(2.0), 2.5);
}

#[test]
fn alternate_aim_uses_the_global_set_unscaled() {
    let mut i = inputs();
    i.aiming = true;
    i.alternate_aim = Some(true);
    assert_eq!(turn_settings(i), Err(TurnSettingsPending::AlternateAimSet));
    i.alternate_aim_set = Some(marked(30.0));
    assert_eq!(turn_settings(i), Ok(marked(30.0)));
}

#[test]
fn pointer_mode_two_overrides_four_fields() {
    let mut i = inputs();
    i.aim_mode = 2;
    assert_eq!(turn_settings(i), Err(TurnSettingsPending::PointerModeSet));
    i.pointer_mode_set = Some(marked(40.0));
    assert_eq!(turn_settings(i), Err(TurnSettingsPending::OverrideExempt));
    i.override_exempt = Some(false);
    let s = turn_settings(i).unwrap();
    assert_eq!(s.fields[0], 40.0);
    assert_eq!(s.fields[1], 1.0);
    assert_eq!(s.fields[3], POINTER_OVERRIDE_FIELD3);
    assert_eq!(s.fields[5], 0.0);
    assert_eq!(s.fields[7], 0.0);
    assert_eq!(s.fields[6], 46.0);

    i.override_exempt = Some(true);
    assert_eq!(turn_settings(i), Ok(marked(40.0)));
    i.override_exempt = None;
    i.override_blocked = Some(true);
    assert_eq!(turn_settings(i), Ok(marked(40.0)));
}

#[test]
fn mode_one_overrides_only_while_not_aiming() {
    let mut i = inputs();
    i.aim_mode = 1;
    i.override_exempt = Some(false);
    assert_eq!(turn_settings(i).unwrap().fields[7], 0.0);
    i.aiming = true;
    i.alternate_aim = Some(true);
    i.alternate_aim_set = Some(marked(30.0));
    assert_eq!(turn_settings(i), Ok(marked(30.0)));
}

#[test]
fn turn_rate_scales_or_zeroes() {
    let s = marked(0.0);
    assert_eq!(
        turn_rate(s, false, 0),
        [TURN_RATE_SCALE_X * 6.0, TURN_RATE_SCALE_Y * 7.0]
    );
    assert_eq!(turn_rate(s, true, 0), [0.0, 0.0]);
    assert_eq!(turn_rate(s, true, 2), turn_rate(s, false, 0));
    assert_eq!(TURN_RATE_SCALE_X, ALTERNATE_RATE_SCALE[0]);
    assert_eq!(TURN_RATE_SCALE_Y, ALTERNATE_RATE_SCALE[1]);
}
