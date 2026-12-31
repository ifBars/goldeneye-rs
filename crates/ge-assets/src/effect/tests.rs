use super::*;
use crate::frontend_script::read_at;

fn put(data: &mut [u8], at: usize, value: u32) {
    data[at..at + 4].copy_from_slice(&value.to_be_bytes());
}
fn put_float(data: &mut [u8], at: usize, value: f32) {
    put(data, at, value.to_bits());
}
fn point(data: &mut [u8], at: usize, target: usize) {
    put(data, at, (target as i32 - at as i32) as u32);
}

const TRACKS: usize = 0x200;
const BUNDLE: usize = 0x240;
const KEY_DATA: usize = 0x280;

/// A particle, a light, a sound that is skipped, and the end. All use one
/// track that moves them.
fn effect() -> Vec<u8> {
    let mut data = vec![0; 0x300];
    put(&mut data, 0, 0x300);
    put(&mut data, 4, 15);
    put_float(&mut data, 0xc, 30.);
    point(&mut data, 0x34, TRACKS);
    for (at, opcode, length) in [(0x44, PARTICLES, 24), (0x5c, LIGHT, 40), (0x84, 9, 24)] {
        data[at] = opcode;
        data[at + 1] = length;
        data[at + 5] = 1;
        data[at + 7] = 8;
        data[at + 11] = 0xff;
        put(&mut data, at + 16, u32::MAX);
        put(&mut data, at + 20, 0x9100_0013);
    }
    put(&mut data, 0x5c + 0x18, 0x5343_24ff);
    put_float(&mut data, 0x5c + 0x20, 4.);
    data[0x9c] = 0x12;
    point(&mut data, TRACKS, BUNDLE);
    put(&mut data, BUNDLE + 4, TRANSLATION);
    data[BUNDLE + 13] = 1;
    point(&mut data, BUNDLE + 16, KEY_DATA);
    for (i, value) in [0., 1., 2., 3.].into_iter().enumerate() {
        put_float(&mut data, KEY_DATA + i * 4, value);
    }
    data
}

#[test]
fn an_effect_lists_what_it_shows_and_where() {
    let data = effect();
    let script = read(read_at(&data, 0).unwrap()).unwrap();
    assert_eq!((script.frames_per_second, script.frames), (30., 15));
    let kinds: Vec<_> = script.items.iter().map(|item| item.kind).collect();
    assert_eq!(
        kinds,
        [
            EffectKind::Particles(0x9100_0013),
            EffectKind::Light {
                rgba: [0x53, 0x43, 0x24, 0xff],
                radii: [0., 4.],
            }
        ]
    );
    let first = &script.items[0];
    assert_eq!((first.start, first.duration), (1, 8));
    assert_eq!(first.position[0].value, [1., 2., 3.]);
    assert!(first.turn.is_empty() && first.alpha.is_empty());
}

#[test]
fn parts_of_other_files_and_attached_parts_are_errors() {
    for (at, value) in [(0x44 + 16, 1), (0x44 + 11, 0)] {
        let mut data = effect();
        data[at] = value;
        assert!(read(read_at(&data, 0).unwrap()).is_err());
    }
}

const RECORD: usize = 0x20;

fn table() -> Table {
    Table {
        name: "particles",
        count: 1,
        hash_size_raw: 0,
        offset: 0,
    }
}

/// One particle with two textures and two keys.
fn record() -> Vec<u8> {
    let mut data = vec![0; 0x200];
    put(&mut data, 8, RECORD as u32);
    let at = |offset| RECORD + offset;
    put(&mut data, at(4), 1);
    put(&mut data, at(0x30), 0xcb);
    put_float(&mut data, at(0x3c), 1. / 60.);
    put_float(&mut data, at(0x44), 2.);
    put_float(&mut data, at(0x48), -500.);
    put(&mut data, at(0x4c), 0x20);
    for i in 0..3 {
        put_float(&mut data, at(0x68 + i * 4), 0.5);
        put_float(&mut data, at(0x8c + i * 4), 0.9);
    }
    put_float(&mut data, at(0xb4), 3.);
    put_float(&mut data, at(0xb8), 1.);
    put_float(&mut data, at(0xbc), 1.5);
    put_float(&mut data, at(0xc8), 0.3);
    put(&mut data, at(0xcc), 4);
    put(&mut data, at(0xf0), 1);
    put(&mut data, at(0x100), 2);
    point(&mut data, at(0x104), 0x1c0);
    put(&mut data, 0x1c0, 0x35);
    put(&mut data, 0x1c4, 0x36);
    for (i, value) in [0., 204., -3.].into_iter().enumerate() {
        put_float(&mut data, at(0x114 + i * 4), value);
        put_float(&mut data, at(0x124 + i * 4), value);
    }
    put(&mut data, at(0x110), 6);
    put(&mut data, at(0x120), 9);
    put(&mut data, at(0x130), u32::MAX);
    data
}

#[test]
fn a_particle_keeps_its_numbers_and_keys() {
    let particle = particle(&record(), &table(), 0x9100_0000).unwrap().unwrap();
    assert_eq!(
        particle.shape,
        ParticleShape::Sprite {
            textures: vec![0x35, 0x36]
        }
    );
    assert_eq!((particle.flags, particle.turn_flags), (0xcb, 0x20));
    assert_eq!(particle.producing_seconds, [0., 2.]);
    assert_eq!(particle.sort_bias, -500.);
    assert_eq!(particle.size, [[0.5; 3], [0.; 3]]);
    assert_eq!(particle.velocity_multiply, [0.9; 3]);
    assert_eq!(
        (particle.speed, particle.life_seconds),
        ([3., 1.], [1.5, 0.])
    );
    assert_eq!((particle.per_tick, particle.most), (0.3, 4));
    assert!(particle.stays_in_world);
    let key = |channel| ParticleKey {
        channel,
        percent: 0.,
        value: 204.,
        slope: -3.,
    };
    assert_eq!(particle.keys, [key(6), key(9)]);
}

#[test]
fn unknown_and_broken_particles_are_errors() {
    assert!(
        particle(&record(), &table(), 0x9100_0001)
            .unwrap()
            .is_none()
    );
    let broken = |at: usize, value: u32| {
        let mut data = record();
        put(&mut data, RECORD + at, value);
        particle(&data, &table(), 0x9100_0000).is_err()
    };
    assert!(broken(4, 5));
    assert!(broken(0xb4, f32::NAN.to_bits()));
    assert!(broken(0x100, 65));
    // No end to the keys.
    assert!(broken(0x130, 0));
}

#[test]
fn locators_have_a_tag_and_a_position() {
    let mut data = vec![0; 0x80];
    data[1] = 2;
    for (row, tag, first) in [(0x0c, 0x1000_008b, 1.), (0x3c, 0x1000_00b8, 4.)] {
        put(&mut data, row, tag);
        for i in 0..3 {
            put_float(&mut data, row + 0x14 + i * 4, first + i as f32);
        }
    }
    let locator = |tag, position| Locator { tag, position };
    assert_eq!(
        locators(&data, 0).unwrap(),
        [
            locator(0x1000_008b, [1., 2., 3.]),
            locator(0x1000_00b8, [4., 5., 6.])
        ]
    );
}
