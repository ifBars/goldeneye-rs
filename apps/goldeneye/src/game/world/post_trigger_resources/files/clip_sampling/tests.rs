//! Synthetic bytes only: two retained files, one animation and one skin.
use super::*;
use ge_core::animation::script_child::sample::ClipSource;

const COMPONENT: u32 = 0x0102_00c1;
const SKIN_FILE: u32 = 0x010a_00c2;
const ANIMATION: u32 = 0x8300_0000;
const SKIN: u32 = 0x0d00_00ab;
const PAYLOAD: [u8; 4] = [0x12, 0x34, 0xab, 0xcd];

fn word(data: &mut [u8], at: usize, value: u32) {
    data[at..at + 4].copy_from_slice(&value.to_be_bytes());
}
fn header(data: &mut [u8], hash: u32, base: u32) {
    let total = data.len() as u32;
    for (at, value) in [
        (0, 0x4745_4f4d),
        (4, hash),
        (8, 263),
        (0x14, total),
        (0x18, base),
    ] {
        word(data, at, value);
    }
}
/// Component file: animation directory entry at 0xe0, body 0x180, payload 0x280.
fn component(base: u32, section: u16) -> Vec<u8> {
    let mut data = vec![0; 0x400];
    header(&mut data, COMPONENT, base);
    for (at, value) in [
        (0x58, 0x0001_0001),
        (0x5c, 0xe0 - 0x5c),
        (0xe0, 0x0300_00c1),
        (0xe4, u32::from(section) << 16 | 0x1234),
        (0xe8, 0x180),
        (0xec, 0x7000_0001), // runtime pointer words are never read
        (0xf0, 0x280),
        (0xf4, 0x7000_0002),
        (0xf8, PAYLOAD.len() as u32),
        (0xfc, u32::MAX),
        (0x180, 0x102),
        (0x18c, 0x1e12_0058),
        (0x190, 0),
        (0x194, 0x3005_0000),
        (0x198, 0x0000_0017),
        (0x1a8, u32::MAX),
        (0x1ac, u32::MAX),
        (0x1e0, 0x7),
        (0x1e4, 0xa000),
        (0x20c, 0x3f80_0000),
        (0x210, 0x4000_0000),
        (0x214, 0x4040_0000),
        (0x280, u32::from_be_bytes(PAYLOAD)),
    ] {
        word(&mut data, at, value);
    }
    data
}
/// Skin file: directory entry at 0x100, body 0x130 with two default vectors.
fn skin(base: u32, section: u16) -> Vec<u8> {
    let mut data = vec![0; 0x300];
    header(&mut data, SKIN_FILE, base);
    for (at, value) in [
        (0x60, 0x0001_0001),
        (0x64, 0x100 - 0x64),
        (0x100, SKIN),
        (0x104, u32::from(section) << 16),
        (0x108, 0x130),
        (0x130, 0x200),
        (0x134, 2),
        (0x138, u32::MAX), // topology pointer is never read
        (0x174, 0x1c0 - 0x174),
        (0x18c, u32::MAX), // tag table pointer is never read
        (0x1b0, 0),
        (0x1c0, 0x3f80_0000),
        (0x1c4, 0x8000_0000),
        (0x1c8, 0x7fc0_0123),
        (0x1cc, 1),
        (0x1d0, 0x4000_0000),
        (0x1d4, 0x4040_0000),
        (0x1d8, 0xc080_0000),
        (0x1dc, 0x3f80_0000),
    ] {
        word(&mut data, at, value);
    }
    data
}
struct Fixture {
    component: FileBinding,
    skin: FileBinding,
}
fn fixture(component: Vec<u8>, skin: Vec<u8>) -> Fixture {
    let mut files = BTreeMap::new();
    let component_binding = retain(&mut files, COMPONENT, &mut |_| {
        Edb::parse(component.clone())
    })
    .unwrap();
    let skin_binding = retain(&mut files, SKIN_FILE, &mut |_| Edb::parse(skin.clone())).unwrap();
    Fixture {
        component: component_binding,
        skin: skin_binding,
    }
}
fn normal() -> Fixture {
    fixture(component(0x300, 0), skin(0x200, 0))
}
fn binding(source: &mut TemporarySamplingSource<'_>) -> AnimationBinding {
    ClipSource::resolve(source, COMPONENT, ANIMATION)
        .unwrap()
        .expect("authored animation reference")
}
fn pair(file: u32, reference: u32) -> SkinPair {
    SkinPair { file, reference }
}

#[test]
fn the_normal_entry_point_answers_residency_generation_and_resolution_lazily() {
    let f = normal();
    let mut source = f.component.temporary_sampling_source(&f.skin);
    assert_eq!(
        ClipSource::wrapper(&mut source, COMPONENT).unwrap(),
        Residency::Resident
    );
    // Another file has no retained owner here: unknown, not absent.
    assert_eq!(
        ClipSource::wrapper(&mut source, SKIN_FILE).unwrap(),
        Residency::Pending
    );
    assert_eq!(
        ClipSource::generation(&mut source, COMPONENT).unwrap(),
        Some(0)
    );
    assert_eq!(
        ClipSource::generation(&mut source, SKIN_FILE).unwrap(),
        None
    );
    let binding = binding(&mut source);
    assert_eq!(binding.directory_index, 0);
    let budget = ClipSource::budget(&source);
    assert!(budget.bones >= 48 && budget.keys > 0 && budget.frame.scalar_records > 0);
    assert!(
        ClipSource::resolve(&mut source, COMPONENT, ANIMATION + 1)
            .unwrap()
            .is_none()
    );
    assert_eq!(
        ClipSource::body(&mut source, COMPONENT, binding).unwrap(),
        Body::Resident
    );
}

#[test]
fn facts_and_payload_are_the_resident_animations_checked_raw_words() {
    let f = normal();
    let mut source = f.component.temporary_sampling_source(&f.skin);
    let binding = binding(&mut source);
    let facts = ClipSource::animation(&mut source, COMPONENT, binding).unwrap();
    assert_eq!(facts.frames, 0x58);
    assert_eq!(facts.word10, 0);
    assert_eq!(facts.self_index, 0x17);
    assert_eq!(
        (facts.partner_wrapper, facts.partner_reference),
        (u32::MAX, u32::MAX)
    );
    assert_eq!(facts.skin_reference, u32::MAX);
    assert_eq!(facts.rotation_count, 0x30);
    assert_eq!(facts.translation_mask, [0x7, 0xa000, 0, 0]);
    assert_eq!(facts.auxiliary_count, 0);
    assert_eq!(facts.auxiliary_word, 0);
    assert_eq!(
        facts.root_bias_bits,
        [0x3f80_0000, 0x4000_0000, 0x4040_0000]
    );
    assert_eq!(
        ClipSource::payload(&mut source, COMPONENT, binding).unwrap(),
        &PAYLOAD
    );
}

#[test]
fn another_file_never_answers_for_the_component_wrapper() {
    let f = normal();
    let mut source = f.component.temporary_sampling_source(&f.skin);
    let binding = binding(&mut source);
    assert!(ClipSource::resolve(&mut source, SKIN_FILE, ANIMATION).is_err());
    assert!(ClipSource::body(&mut source, SKIN_FILE, binding).is_err());
    assert!(ClipSource::animation(&mut source, SKIN_FILE, binding).is_err());
    assert!(ClipSource::payload(&mut source, SKIN_FILE, binding).is_err());
    assert!(ClipSource::skin(&mut source, pair(COMPONENT + 7, SKIN)).is_err());
}

#[test]
fn a_nonbase_or_absent_body_is_pending_or_absent_and_never_answers_facts() {
    let f = fixture(component(0x300, 1), skin(0x200, 0));
    let mut source = f.component.temporary_sampling_source(&f.skin);
    let binding = binding(&mut source);
    assert_eq!(
        ClipSource::body(&mut source, COMPONENT, binding).unwrap(),
        Body::Pending
    );
    assert!(ClipSource::animation(&mut source, COMPONENT, binding).is_err());
    assert!(ClipSource::payload(&mut source, COMPONENT, binding).is_err());
    // A resident descriptor whose body address is NULL is a true absence.
    let mut data = component(0x300, 0);
    word(&mut data, 0xe8, 0);
    let f = fixture(data, skin(0x200, 0));
    let mut source = f.component.temporary_sampling_source(&f.skin);
    let binding = self::binding(&mut source);
    assert_eq!(
        ClipSource::body(&mut source, COMPONENT, binding).unwrap(),
        Body::Absent
    );
    assert!(ClipSource::animation(&mut source, COMPONENT, binding).is_err());
}

#[test]
fn cached_tail_bytes_are_never_a_resident_payload() {
    // Body and descriptor stay in the base; the payload sits at its end.
    let f = fixture(component(0x280, 0), skin(0x200, 0));
    let mut source = f.component.temporary_sampling_source(&f.skin);
    let binding = binding(&mut source);
    assert!(ClipSource::animation(&mut source, COMPONENT, binding).is_ok());
    assert!(ClipSource::payload(&mut source, COMPONENT, binding).is_err());
    // A header that ends inside the base is not resident facts either.
    let f = fixture(component(0x190, 0), skin(0x200, 0));
    let mut source = f.component.temporary_sampling_source(&f.skin);
    let binding = self::binding(&mut source);
    assert!(ClipSource::animation(&mut source, COMPONENT, binding).is_err());
}

#[test]
fn the_body_auxiliary_word_is_its_own_raw_fact_not_the_channel_count() {
    // Zero declared auxiliary channels, nonzero +0x80 word (body at 0x180).
    let mut data = component(0x300, 0);
    word(&mut data, 0x200, 0x55);
    let f = fixture(data, skin(0x200, 0));
    let mut source = f.component.temporary_sampling_source(&f.skin);
    let binding = binding(&mut source);
    let facts = ClipSource::animation(&mut source, COMPONENT, binding).unwrap();
    assert_eq!(facts.auxiliary_count, 0);
    assert_eq!(facts.auxiliary_word, 0x55);
    // Nonzero channels with a zero word stay separate too.
    let mut data = component(0x300, 0);
    data[0x196..0x198].copy_from_slice(&3u16.to_be_bytes());
    let f = fixture(data, skin(0x200, 0));
    let mut source = f.component.temporary_sampling_source(&f.skin);
    let binding = self::binding(&mut source);
    let facts = ClipSource::animation(&mut source, COMPONENT, binding).unwrap();
    assert_eq!((facts.auxiliary_count, facts.auxiliary_word), (3, 0));
    // A word beyond the resident base is an error, never the channel count.
    let f = fixture(component(0x200, 0), skin(0x200, 0));
    let mut source = f.component.temporary_sampling_source(&f.skin);
    let binding = self::binding(&mut source);
    assert!(ClipSource::animation(&mut source, COMPONENT, binding).is_err());
}

#[test]
fn inconsistent_channel_data_is_an_error_not_a_default_layout() {
    let mut data = component(0x300, 0);
    word(&mut data, 0x194, 0x3003_0000); // mask names five bones, three declared
    let f = fixture(data, skin(0x200, 0));
    let mut source = f.component.temporary_sampling_source(&f.skin);
    let binding = binding(&mut source);
    assert!(ClipSource::animation(&mut source, COMPONENT, binding).is_err());
}

#[test]
fn skin_vectors_are_the_resident_body_defaults_with_its_stored_key() {
    let f = normal();
    let mut source = f.component.temporary_sampling_source(&f.skin);
    let Read::Known(Some(vectors)) = ClipSource::skin(&mut source, pair(SKIN_FILE, SKIN)).unwrap()
    else {
        panic!("resident skin")
    };
    assert_eq!(
        vectors.key,
        SkinKey {
            file: SKIN_FILE,
            skin: SKIN
        }
    );
    assert_eq!(vectors.auxiliary_count, 0);
    assert_eq!(
        vectors.vectors,
        vec![
            [0x3f80_0000, 0x8000_0000, 0x7fc0_0123, 1],
            [0x4000_0000, 0x4040_0000, 0xc080_0000, 0x3f80_0000]
        ]
    );
}

#[test]
fn skin_nulls_unknowns_and_errors_stay_distinct() {
    let f = normal();
    let mut source = f.component.temporary_sampling_source(&f.skin);
    // No directory entry: the source's NULL descriptor.
    assert!(matches!(
        ClipSource::skin(&mut source, pair(SKIN_FILE, SKIN + 1)).unwrap(),
        Read::Known(None)
    ));
    // Class other than a skin needs the real remapping provider.
    assert!(matches!(
        ClipSource::skin(&mut source, pair(SKIN_FILE, 0x0e00_00ab)).unwrap(),
        Read::Unknown
    ));
    // Non-base publication is unknown.
    let f = fixture(component(0x300, 0), skin(0x200, 1));
    let mut source = f.component.temporary_sampling_source(&f.skin);
    assert!(matches!(
        ClipSource::skin(&mut source, pair(SKIN_FILE, SKIN)).unwrap(),
        Read::Unknown
    ));
    // Default vectors that would reach the cached tail are an error.
    let f = fixture(component(0x300, 0), skin(0x1d0, 0));
    let mut source = f.component.temporary_sampling_source(&f.skin);
    assert!(ClipSource::skin(&mut source, pair(SKIN_FILE, SKIN)).is_err());
    // A NULL pointer with bones is an error, never an empty default array.
    let mut data = skin(0x200, 0);
    word(&mut data, 0x174, 0);
    let f = fixture(component(0x300, 0), data);
    let mut source = f.component.temporary_sampling_source(&f.skin);
    assert!(ClipSource::skin(&mut source, pair(SKIN_FILE, SKIN)).is_err());
}

#[test]
fn a_skin_reference_may_name_the_animation_wrapper_itself() {
    // Descriptor skin references address the animation's own wrapper; its table
    // four is empty here, which is the source NULL descriptor, not an error.
    let f = normal();
    let mut source = f.component.temporary_sampling_source(&f.skin);
    assert!(matches!(
        ClipSource::skin(&mut source, pair(COMPONENT, SKIN)).unwrap(),
        Read::Known(None)
    ));
}

#[test]
fn mandatory_skin_lookup_still_runs_through_the_skin_wrapper() {
    let f = normal();
    let mut source = f.component.temporary_sampling_source(&f.skin);
    let primary = ResourceBinding {
        file: SKIN_FILE,
        reference: SKIN,
    };
    let SkinLookup::Present(descriptor) = SkinSource::lookup(&mut source, primary).unwrap() else {
        panic!("authored descriptor")
    };
    assert_eq!(
        SkinSource::body(&mut source, descriptor).unwrap(),
        SkinBody::Resident
    );
    assert!(
        SkinSource::lookup(
            &mut source,
            ResourceBinding {
                file: COMPONENT,
                reference: SKIN
            }
        )
        .is_err()
    );
}
