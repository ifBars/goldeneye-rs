/// Raw inputs read by the native body-text variant selector. Their sources
/// (controller slot test, user bytes, binding token and controller kind) are
/// owned by the input path and stay opaque here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VariantInputs {
    /// Result of the native controller-slot test (slot index at least four).
    pub slot_test: bool,
    /// Signed user byte at `+0x136`.
    pub user_byte_136: i8,
    /// User byte at `+0x137`.
    pub user_byte_137: u8,
    /// Binding token (`0x7c30xxxx` family) produced for the user.
    pub binding_token: u32,
    /// Raw controller-kind result; 1, 2 and 3 are distinguished.
    pub controller_kind: u32,
}

const BINDING_BASE: u32 = 0x7c30_0000;

/// Select the body token index, 0 through 19, exactly as the native branch
/// order does. The native code queries the controller kind twice; both reads
/// are taken from the single supplied value.
pub fn select_variant(inputs: VariantInputs) -> u8 {
    let binding = inputs.binding_token.wrapping_sub(BINDING_BASE);
    let mut variant: u8 = if inputs.slot_test {
        2
    } else {
        u8::from(inputs.user_byte_136 != 0)
    };
    if variant == 0 {
        if inputs.user_byte_137 == 2 {
            variant = 4;
        }
        if binding.wrapping_sub(0x23) <= 1 {
            variant = if variant == 4 { 0xe } else { 0xc };
        } else if matches!(binding, 0x25 | 0x21 | 0x08) {
            variant = if variant == 4 { 0xf } else { 0xd };
        }
    }
    if variant == 2 && matches!(binding, 0x1e | 0x3a) {
        variant = match inputs.controller_kind {
            1 => 0x10,
            2 => 0x11,
            3 => 0x12,
            _ => 0xb,
        };
    }
    if binding.wrapping_sub(9) <= 1 || binding.wrapping_sub(4) <= 1 {
        variant = if inputs.user_byte_137 == 2 { 0x13 } else { 3 };
    }
    match (inputs.controller_kind, variant) {
        (1, 1) => 5,
        (1, 2) => 8,
        (2, 1) => 6,
        (2, 2) => 9,
        (3, 1) => 7,
        (3, 2) => 0xa,
        _ => variant,
    }
}
