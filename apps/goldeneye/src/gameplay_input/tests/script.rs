use super::*;
use crate::gameplay_input::bindings::Bindings;
use ge_core::input::RemoteExtension;

#[test]
fn events_apply_in_frame_order_through_the_window_mapper() {
    let texts = ["2:up:KeyW", "0:down:KeyW", "0:cursor:1,0.5"].map(str::to_owned);
    let mut script = Script::parse(&texts).unwrap();
    let mut mapper = KeyboardMouse::new(Bindings::default().keyboard);
    script.apply(0, [100, 50], &mut mapper);
    let first = mapper.sample();
    assert_eq!(
        first.extension,
        RemoteExtension::Nunchuk { stick: [0.0, 1.0] }
    );
    assert_eq!(first.pointer_valid, 1);
    assert!((first.pointer[0] - 0.98).abs() < 1e-6);
    script.apply(2, [100, 50], &mut mapper);
    assert_eq!(
        mapper.sample().extension,
        RemoteExtension::Nunchuk { stick: [0.0, 0.0] }
    );
}

#[test]
fn malformed_events_are_rejected() {
    for text in [
        "down:KeyW",
        "1:down:NoSuchKey",
        "1:cursor:2,0",
        "1:jump:KeyW",
    ] {
        assert!(Script::parse(&[text.to_owned()]).is_err(), "{text}");
    }
}
