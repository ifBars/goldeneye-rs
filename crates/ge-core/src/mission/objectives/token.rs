//! Typed hash-token admission shared by native objective and hint consumers.

/// High halfword admitted by native objective consumers.
pub const OBJECTIVE_PREFIX: u16 = 0x5320;
/// High halfword admitted by the native tutorial-hint request path.
pub const HINT_PREFIX: u16 = 0x4700;

/// Native consumers keep a raw token only when its high halfword equals the
/// expected prefix and its low halfword is nonzero; anything else becomes zero
/// before lookup. Zero is then an ordinary (usually missing) key, not `None`.
pub const fn typed_token(raw: u32, prefix: u16) -> u32 {
    if (raw >> 16) as u16 == prefix && raw & 0xffff != 0 {
        raw
    } else {
        0
    }
}
