use crate::hud::hints::{VariantInputs, select_variant};

fn inputs() -> VariantInputs {
    VariantInputs {
        slot_test: false,
        user_byte_136: 0,
        user_byte_137: 0,
        binding_token: 0,
        controller_kind: 0,
    }
}

#[test]
fn base_variant_follows_slot_and_user_byte() {
    assert_eq!(select_variant(inputs()), 0);
    assert_eq!(
        select_variant(VariantInputs {
            user_byte_136: -1,
            ..inputs()
        }),
        1
    );
    assert_eq!(
        select_variant(VariantInputs {
            slot_test: true,
            ..inputs()
        }),
        2
    );
    assert_eq!(
        select_variant(VariantInputs {
            user_byte_137: 2,
            ..inputs()
        }),
        4
    );
}

#[test]
fn binding_families_refine_the_zero_and_two_variants() {
    let with = |token: u32, byte_137: u8| VariantInputs {
        binding_token: 0x7c30_0000 + token,
        user_byte_137: byte_137,
        ..inputs()
    };
    assert_eq!(select_variant(with(0x23, 0)), 0xc);
    assert_eq!(select_variant(with(0x24, 2)), 0xe);
    assert_eq!(select_variant(with(0x21, 0)), 0xd);
    assert_eq!(select_variant(with(0x08, 2)), 0xf);
    // The 9/10/4/5 family overrides every earlier choice.
    assert_eq!(select_variant(with(0x0a, 0)), 3);
    assert_eq!(
        select_variant(VariantInputs {
            slot_test: true,
            ..with(0x04, 2)
        }),
        0x13
    );
    for (kind, expected) in [(1, 0x10), (2, 0x11), (3, 0x12), (7, 0xb)] {
        let value = VariantInputs {
            slot_test: true,
            binding_token: 0x7c30_003a,
            controller_kind: kind,
            ..inputs()
        };
        assert_eq!(select_variant(value), expected);
    }
}

#[test]
fn controller_kind_remaps_only_variants_one_and_two() {
    for (kind, one, two) in [(1, 5, 8), (2, 6, 9), (3, 7, 0xa), (4, 1, 2)] {
        let first = VariantInputs {
            user_byte_136: 1,
            controller_kind: kind,
            ..inputs()
        };
        let second = VariantInputs {
            slot_test: true,
            controller_kind: kind,
            ..inputs()
        };
        assert_eq!(select_variant(first), one);
        assert_eq!(select_variant(second), two);
    }
    assert_eq!(
        select_variant(VariantInputs {
            controller_kind: 1,
            ..inputs()
        }),
        0
    );
}
