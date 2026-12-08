use crate::hud::{
    hints::{ElementUpdate, PanelElement, Visibility},
    sprite::*,
};

fn sprite() -> SpriteState {
    SpriteState {
        flags: 0x8000_0082,
        color: [1, 2, 3, 4],
        position: [0.25, 0.75],
    }
}

#[test]
fn layout_updates_preserve_unknown_flags_and_unchanged_visibility() {
    let mut state = sprite();
    state.apply_panel_update(&ElementUpdate {
        element: PanelElement::Picture,
        visibility: Visibility::Unchanged,
        alpha: Some(128),
        flags_or: 0x101,
        position: Some([0.65, 0.3]),
    });
    assert_eq!(state.flags, 0x8000_0187);
    assert_eq!(state.color, [255, 255, 255, 128]);
    assert_eq!(state.position, [0.65, 0.3]);
    state.set_visible(false);
    assert_eq!(state.flags, 0x8000_0185);
    assert!(!state.visible());
    state.set_visible(true);
    assert!(state.visible());
}

#[test]
fn null_and_unknown_bindings_neither_seek_nor_mutate() {
    for (binding, expected) in [
        (AnimationBinding::Unknown, SeekOutcome::PendingBinding),
        (AnimationBinding::NoObject, SeekOutcome::SkippedNoObject),
        (
            AnimationBinding::NoAnimation,
            SeekOutcome::SkippedNoAnimation,
        ),
    ] {
        let mut state = sprite();
        let result = state.select::<()>(binding, 7, 0, 0, |_| panic!("unreached seek"));
        assert_eq!(result, Ok(expected));
        assert_eq!(state, sprite());
    }
}

#[test]
fn seek_dispatch_and_flags_follow_successful_callback() {
    let mut state = sprite();
    let result = state.select(
        AnimationBinding::Bound { divisor: 30.0 },
        45,
        0,
        0,
        |request| {
            assert_eq!(
                request,
                SeekRequest {
                    position: 1.5,
                    method: SeekMethod::Slot28
                }
            );
            Ok::<_, ()>(())
        },
    );
    assert_eq!(result, Ok(SeekOutcome::Applied));
    assert_eq!(state.flags, sprite().flags | 1);
    let before = state;
    let result = state.select(
        AnimationBinding::Bound { divisor: 30.0 },
        45,
        0xff,
        0x80,
        |request| {
            assert_eq!(request.method, SeekMethod::Slot2c);
            Err("pending")
        },
    );
    assert_eq!(result, Err("pending"));
    assert_eq!(state, before);
    state
        .select(
            AnimationBinding::Bound { divisor: 30.0 },
            45,
            0xff,
            0x80,
            |_| Ok::<_, ()>(()),
        )
        .unwrap();
    assert_eq!(state.flags, sprite().flags);
}

#[test]
fn zero_selector_skips_division_and_nonzero_preserves_ieee_result() {
    let mut state = sprite();
    for divisor in [0.0, f32::NAN] {
        state
            .select(AnimationBinding::Bound { divisor }, 0, 0, 0, |request| {
                assert_eq!(request.position.to_bits(), 0);
                Ok::<_, ()>(())
            })
            .unwrap();
    }
    state
        .select(
            AnimationBinding::Bound { divisor: 0.0 },
            u32::MAX,
            0,
            0,
            |request| {
                assert_eq!(request.position, f32::INFINITY);
                Ok::<_, ()>(())
            },
        )
        .unwrap();
}
