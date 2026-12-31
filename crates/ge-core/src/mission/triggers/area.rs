//! Construction of the doorway (subtype 99) between two areas.

/// A doorway's radius comes in tenths. Zero means any distance.
pub fn doorway_radius_squared_bits(raw: u32) -> u32 {
    super::radius1b::State::from_serialized(raw).radius_squared_bits()
}
