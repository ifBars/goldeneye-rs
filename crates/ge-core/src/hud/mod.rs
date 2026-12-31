//! Pure in-mission HUD rules: the Tutorial hint panel, HUD notices, and what each
//! player of a match sees (`player`).
//!
//! These modules hold the native state machines, timing and layout requests.
//! They do not read assets, resolve text, draw or own a clock: the host supplies
//! the frame delta, resolved strings and text measurements, and turns the
//! returned requests into draw layers.
//!
//! Not established here: the single-player health and ammunition display, the
//! sprite textures used by the hint panel elements, the meaning of the native
//! text layout halfwords, or the inputs behind the pause, continue and owner
//! mode gates. Callers pass those as explicit raw inputs.
pub mod hints;
pub mod notices;
pub mod player;
pub mod sprite;
pub mod text_box;

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
