use super::*;

fn word(data: &mut [u8], at: usize, value: u32) {
    data[at..at + 4].copy_from_slice(&value.to_be_bytes());
}
fn point(data: &mut [u8], at: usize, value: [f32; 3]) {
    for (axis, value) in value.into_iter().enumerate() {
        word(data, at + axis * 4, value.to_bits());
    }
}
/// A room with components zero and six; its block is at 0xa0.
fn fixture() -> Vec<u8> {
    let mut data = vec![0; 0x140];
    word(&mut data, 0, 0x603);
    word(&mut data, 0x40, (0x20 << 8) | 0x41);
    word(&mut data, 0x64, (0x3c << 8) | 0xa3);
    word(&mut data, 0xa0, 2);
    word(&mut data, 0xa4, 0x1c);
    word(&mut data, 0xc0, 0x0203_0005);
    point(&mut data, 0xc4, [1., 2., 3.]);
    word(&mut data, 0xd0, u32::MAX);
    point(&mut data, 0xd4, [4., 5., 6.]);
    point(&mut data, 0xe4, [7., 8., 9.]);
    word(&mut data, 0xf0, 0x0100_0010);
    point(&mut data, 0xf4, [-1., 0., 0.]);
    point(&mut data, 0x104, [-2., 0., 0.]);
    data
}

#[test]
fn lines_follow_each_other_by_their_point_counts() {
    let lines = read(&fixture(), 0).unwrap();
    assert_eq!(
        lines,
        [
            EdgeLine {
                flags_raw: 3,
                kind_raw: 5,
                points: vec![[1., 2., 3.], [4., 5., 6.], [7., 8., 9.]],
            },
            EdgeLine {
                flags_raw: 0,
                kind_raw: 0x10,
                points: vec![[-1., 0., 0.], [-2., 0., 0.]],
            },
        ]
    );
}

#[test]
fn rooms_without_lines_are_empty_and_damage_is_an_error() {
    let mut data = fixture();
    word(&mut data, 0x40, (0x20 << 8) | 0x01);
    assert!(read(&data, 0).unwrap().is_empty());
    let mut data = fixture();
    word(&mut data, 0xa0, 0);
    word(&mut data, 0xa4, u32::MAX);
    assert!(read(&data, 0).unwrap().is_empty());
    let mut data = fixture();
    word(&mut data, 0xd4, f32::NAN.to_bits());
    assert!(read(&data, 0).is_err());
    assert!(read(&fixture()[..0x108], 0).is_err());
    let mut data = fixture();
    word(&mut data, 0xa0, u32::MAX);
    assert!(read(&data, 0).is_err());
}
