//! Windows device mapping for in-mission input.
//!
//! The host produces the device-shaped records `ge_core::input` translates:
//! keyboard and mouse become a Wii Remote with Nunchuk (the mouse cursor is
//! the IR pointer). Gamepads arrive through SDL3 (`sdl`): generic pads become
//! Classic Controllers through port bindings, while Wii Remotes and GameCube
//! adapters map one to one onto their original records (`wii`). `devices`
//! holds the host-neutral snapshot, family and channel rules. Keyboard and
//! generic-pad bindings are Windows defaults chosen for this port, not the
//! original control presets, and are stored with the local settings.
//!
//! The native window pumps the SDL backend. `player` picks the device that
//! drives the local player and turns gamepad presses into menu input.
#![cfg_attr(
    not(test),
    allow(
        dead_code,
        reason = "Bindings storage and the eight-channel reader are staged, and only Windows builds the SDL backend."
    )
)]
pub mod aim;
pub mod bindings;
pub mod channel;
pub mod controls;
pub mod devices;
pub mod gamepad;
pub mod keyboard;
pub mod local_players;
pub mod phone;
pub mod player;
pub mod script;
#[cfg(windows)]
pub mod sdl;
pub mod wii;
