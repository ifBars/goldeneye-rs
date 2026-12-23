use super::*;

const WEAPON: u32 = 0x0200_0830;
const GADGET: u32 = 0x0200_0551;

fn metadata() -> Metadata {
    Metadata {
        inventory_key: WEAPON,
        primary_key: 0x4b00_00a1,
        type_key: 0x4b20_0000,
        category_key: 0x4b10_0001,
        byte_8_raw: 0,
        byte_9_raw: 0,
        ammunition_raw: [0; 2],
        source_index: 9,
        native_sorted_index: 5,
        normal_values_bits: [0; 10],
        modifier_bits: [1f32.to_bits(); 4],
    }
}
fn inputs() -> PoseInputs {
    PoseInputs {
        blend_bits: 0,
        c54_raw: Some(0),
        player_flags_raw: 0,
        flag_5ee_raw: 0,
        flag_95c_raw: 0,
        multiplayer_raw: 0,
    }
}
fn budget() -> Budget {
    Budget {
        records: 32,
        order_words: 16,
    }
}
fn granted() -> Inventory {
    let mut inventory = Inventory::from_constructor();
    assert_eq!(inventory.grant_single_weapon(WEAPON, budget()).unwrap(), 0);
    assert_eq!(
        inventory
            .store_item(GADGET, 1, 1, 0, 0xff, budget())
            .unwrap(),
        1
    );
    inventory
}

#[test]
fn grants_append_two_records_with_no_ordinal() {
    let inventory = granted();
    let records = inventory.records();
    assert_eq!(inventory.capacity(), 16);
    assert_eq!(records.len(), 2);
    for (record, key) in records.iter().zip([WEAPON, GADGET]) {
        assert_eq!(
            (record.key, record.count, record.limit, record.ordinal),
            (key, 1, 1, 0xff)
        );
    }
}

#[test]
fn a_repeated_item_store_reuses_its_record() {
    let mut inventory = granted();
    assert_eq!(
        inventory.store_item(GADGET, 3, 9, 4, 2, budget()).unwrap(),
        1
    );
    assert_eq!(inventory.records().len(), 2);
    assert_eq!(inventory.records()[1].count, 3);
    assert_eq!(inventory.records()[1].limit, 9);
}

#[test]
fn reselection_skips_keys_outside_both_orders() {
    let mut inventory = granted();
    let selected = inventory
        .reselect(&[7, WEAPON], &[8], &metadata(), inputs(), budget())
        .unwrap();
    assert_eq!(selected.primary_record, 0);
    assert_eq!(selected.primary_order_index, 1);
    assert_eq!(selected.secondary_record, None);
    let slots = inventory.slots();
    assert_eq!(
        (slots.c96, slots.c97, slots.c98, slots.c99, slots.c55),
        (Some(0), Some(0), Some(5), Some(0xff), Some(0xff))
    );
}

#[test]
fn reselection_takes_the_first_ordered_held_record() {
    let mut inventory = granted();
    let selected = inventory.reselect(
        &[GADGET, WEAPON],
        &[GADGET],
        &metadata(),
        inputs(),
        budget(),
    );
    // The gadget leads the order, so the default row no longer describes c96.
    assert!(selected.is_err());
    assert_eq!(inventory.slots().c96, Some(1));
    assert_eq!(inventory.slots().c99, Some(1));
    assert_eq!(inventory.selection(), None);
}

#[test]
fn an_empty_record_is_not_selected() {
    let mut inventory = granted();
    inventory
        .store_item(WEAPON, 0, 1, 0, 0xff, budget())
        .unwrap();
    assert!(
        inventory
            .reselect(&[WEAPON], &[], &metadata(), inputs(), budget())
            .is_err()
    );
}
