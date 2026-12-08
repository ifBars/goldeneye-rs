//! Windows device mapping for in-mission input.
//!
//! The host produces the device-shaped records `ge_core::input` translates:
//! keyboard and mouse become a Wii Remote with Nunchuk (the mouse cursor is
//! the IR pointer), and an XInput-layout gamepad becomes a Classic
//! Controller. Bindings are Windows defaults chosen for this port, not the
//! original control presets, and are stored with the local settings.
//!
//! Not wired into live gameplay. Gamepad polling needs a backend; this module
//! only maps a polled `XINPUT_GAMEPAD`-shaped state.
#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "Gameplay input mapping is staged until the mission loop consumes it."
    )
)]
pub mod bindings;
pub mod channel;
pub mod gamepad;
pub mod keyboard;
