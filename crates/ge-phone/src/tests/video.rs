use super::*;

#[test]
fn a_phone_screen_is_fitted_into_the_limit() {
    assert_eq!(fit([2532, 1170]), Some([1280, 590]));
    assert_eq!(fit([1170, 2532]), Some([590, 1280]));
    assert_eq!(fit([667, 331]), Some([666, 330]), "even, never enlarged");
    assert_eq!(fit([0, 0]), None);
    assert_eq!(fit([65535, 1]), None);
    assert_eq!(fit([20, 20]), None);
}

#[test]
fn a_picture_becomes_a_jpeg() {
    let mut frame = Frame {
        size: [64, 66],
        pixels: vec![200; 64 * 66 * 4],
        bgra: true,
    };
    let jpeg = encode(&frame).unwrap();
    assert!(jpeg.starts_with(&[0xff, 0xd8]) && jpeg.ends_with(&[0xff, 0xd9]));
    frame.pixels.pop();
    assert!(encode(&frame).is_err());
}

#[test]
fn message_heads_use_the_shortest_length() {
    assert_eq!(message_head(125), [0x82, 125]);
    assert_eq!(message_head(126), [0x82, 126, 0, 126]);
    assert_eq!(message_head(0xffff), [0x82, 126, 0xff, 0xff]);
    assert_eq!(message_head(0x10000), [0x82, 127, 0, 0, 0, 0, 0, 1, 0, 0]);
}
