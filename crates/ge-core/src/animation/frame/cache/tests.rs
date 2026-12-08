use super::super::fixtures::{budget, constant_payload, layout};
use super::*;

fn key(generation: u32) -> Key {
    Key {
        owner: 3,
        file: 0x0102_00aa,
        animation: 0x8300_0001,
        directory_index: 7,
        generation,
    }
}

#[test]
fn exact_request_hits_return_the_identical_raw_decode() {
    let layout = layout(2, [1, 0, 0, 0]);
    let payload = constant_payload(layout, 0.25);
    let mut cache = Cache::from_constructor(3, 2).unwrap();
    let mask = [3, 0, 0, 0];
    let (first, hit) = cache
        .frame(key(0), layout, 0, mask, &payload, budget())
        .unwrap();
    assert!(!hit);
    // A hit never re-reads the payload: an empty slice proves it.
    let (second, hit) = cache.frame(key(0), layout, 0, mask, &[], budget()).unwrap();
    assert!(hit);
    assert_eq!(first, second);
    assert_eq!((cache.hits(), cache.decodes()), (1, 1));
}

#[test]
fn different_generation_mask_frame_or_owner_is_not_a_hit() {
    let layout = layout(2, [1, 0, 0, 0]);
    let payload = constant_payload(layout, 0.25);
    let mut cache = Cache::from_constructor(3, 8).unwrap();
    cache
        .frame(key(0), layout, 0, [3, 0, 0, 0], &payload, budget())
        .unwrap();
    assert!(
        !cache
            .frame(key(1), layout, 0, [3, 0, 0, 0], &payload, budget())
            .unwrap()
            .1
    );
    assert!(
        !cache
            .frame(key(0), layout, 0, [1, 0, 0, 0], &payload, budget())
            .unwrap()
            .1
    );
    assert!(
        !cache
            .frame(key(0), layout, 1, [3, 0, 0, 0], &payload, budget())
            .unwrap()
            .1
    );
    let mut foreign = key(0);
    foreign.owner = 4;
    assert!(
        cache
            .frame(foreign, layout, 0, [3, 0, 0, 0], &payload, budget())
            .is_err()
    );
    assert_eq!(cache.decodes(), 4);
    assert!(Cache::from_constructor(0, 1).is_err());
}

#[test]
fn bounded_capacity_evicts_oldest_and_decode_errors_insert_nothing() {
    let layout = layout(1, [0; 4]);
    let payload = constant_payload(layout, 0.0);
    let mut cache = Cache::from_constructor(3, 1).unwrap();
    cache
        .frame(key(0), layout, 0, [1, 0, 0, 0], &payload, budget())
        .unwrap();
    cache
        .frame(key(0), layout, 1, [1, 0, 0, 0], &payload, budget())
        .unwrap();
    assert_eq!(cache.len(), 1);
    assert!(
        !cache
            .frame(key(0), layout, 0, [1, 0, 0, 0], &payload, budget())
            .unwrap()
            .1
    );
    assert!(
        cache
            .frame(key(0), layout, 9, [1, 0, 0, 0], &payload, budget())
            .is_err()
    );
    assert_eq!(cache.len(), 1);
}

#[test]
fn identical_request_with_a_changed_layout_is_rejected_not_served() {
    let first = layout(2, [1, 0, 0, 0]);
    let payload = constant_payload(first, 0.25);
    let mut cache = Cache::from_constructor(3, 2).unwrap();
    cache
        .frame(key(0), first, 0, [3, 0, 0, 0], &payload, budget())
        .unwrap();
    let changed = layout(2, [3, 0, 0, 0]);
    assert!(
        cache
            .frame(key(0), changed, 0, [3, 0, 0, 0], &payload, budget())
            .is_err()
    );
    assert_eq!((cache.hits(), cache.decodes()), (0, 1));
}
