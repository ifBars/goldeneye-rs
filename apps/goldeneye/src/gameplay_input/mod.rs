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
//! The SDL backend is pumped by the native window, but its frames are not
//! consumed by live gameplay yet; `devices::ChannelFrame::apply` is the seam.
#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "Gameplay input mapping is staged until the mission loop consumes it."
    )
)]
pub mod bindings;
pub mod channel;
pub mod devices;
pub mod gamepad;
pub mod keyboard;
pub mod script;
#[cfg(windows)]
pub mod sdl;
pub mod wii;
