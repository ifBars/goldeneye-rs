use super::*;

fn message(buttons: u16, stick: [i16; 2], look: [f32; 2]) -> Vec<u8> {
    let mut bytes = vec![1];
    bytes.extend(buttons.to_le_bytes());
    bytes.extend(stick.iter().flat_map(|axis| axis.to_le_bytes()));
    bytes.extend(look.iter().flat_map(|angle| angle.to_le_bytes()));
    bytes
}

#[test]
fn a_state_message_round_trips() {
    let decoded = StateMessage::decode(&message(0x8081, [-32768, 32767], [0.5, -0.25])).unwrap();
    assert_eq!(
        decoded,
        StateMessage {
            buttons: 0x8081,
            stick: [-32768, 32767],
            look: [0.5, -0.25],
        }
    );
    let state = PadState {
        buttons: decoded.buttons,
        ..Default::default()
    };
    assert!(state.held(Button::South));
    assert!(state.held(Button::RightTrigger));
    assert!(state.held(Button::DpadRight));
    assert!(!state.held(Button::LeftTrigger));
}

#[test]
fn malformed_state_messages_are_rejected() {
    let good = message(0, [0; 2], [0.; 2]);
    assert!(StateMessage::decode(&good).is_some());
    assert!(StateMessage::decode(&good[..14]).is_none());
    assert!(StateMessage::decode(&[good.clone(), vec![0]].concat()).is_none());
    assert!(StateMessage::decode(&[]).is_none());
    let mut other = good;
    other[0] = 2;
    assert!(StateMessage::decode(&other).is_none());
    for angle in [f32::NAN, f32::INFINITY, 4.] {
        assert!(StateMessage::decode(&message(0, [0; 2], [0., angle])).is_none());
    }
}

#[test]
fn server_messages_have_the_shape_the_page_reads() {
    let text = |message: ServerMessage| message.text();
    assert_eq!(
        text(ServerMessage::Joined { token: "ab" }),
        r#"{"type":"joined","token":"ab"}"#
    );
    assert_eq!(
        text(ServerMessage::Refused {
            reason: Refusal::Code
        }),
        r#"{"type":"refused","reason":"code"}"#
    );
    assert_eq!(
        text(ServerMessage::Screen {
            screen: Screen::Mission
        }),
        r#"{"type":"screen","screen":"mission"}"#
    );
}

#[test]
fn picture_requests_are_decoded() {
    let decode = PhoneMessage::decode;
    assert_eq!(decode(&[2]), Some(PhoneMessage::Shown));
    assert_eq!(
        decode(&[3, 0xe4, 0x09, 0x92, 0x04]),
        Some(PhoneMessage::View([2532, 1170]))
    );
    assert!(matches!(
        decode(&message(0, [0; 2], [0.; 2])),
        Some(PhoneMessage::State(_))
    ));
    for bytes in [&[2u8, 0][..], &[3, 1, 2, 3], &[4], &[]] {
        assert_eq!(decode(bytes), None);
    }
}
