# Gamepad backend

The native host reads gamepads through SDL3. The `sdl3` crate builds SDL
3.4.20 from source and links it statically (Windows only). Only the gamepad
subsystem and the joystick and event subsystems it needs are initialised.
The source build also disables SDL's audio, video, GPU, render, camera, dialog
and tray parts. winit keeps the window, keyboard and mouse.

Code lives in `apps/goldeneye/src/gameplay_input`:

| File | Role |
| --- | --- |
| `sdl.rs` | SDL context, hot-plug and polling (Windows, main thread) |
| `devices.rs` | Host-neutral snapshot, family classification, channel table, frame |
| `wii.rs` | Wii Remote, Nunchuk, Classic Controller and GameCube records |
| `gamepad.rs` | Generic pads as a Classic Controller through port bindings |
| `player.rs` | Which device drives the player, and gamepads in the host menus |

**Status:** the native menu window pumps the backend from `about_to_wait`.
Its frames navigate the menus and drive walking and looking in the Tutorial.
Player actions are not bound for any device. Build and synthetic mapping tests
pass. No device family has been tested on real hardware, so none is claimed
as supported.

## Device families

| Device | SDL path | Record | Channel | Default preset |
| --- | --- | --- | --- | --- |
| Xbox, PlayStation, Switch Pro, Wii U Pro and other SDL-mapped pads | XInput, HIDAPI and the SDL mapping database | Classic Controller (`DeviceType::Classic`) | First free Wii channel, 0–3 | `0x7c300011` |
| GameCube controller via the Nintendo adapter (`057e:0337`) or a DragonRise adapter (`0079:1843/1844/1846`) | HIDAPI GameCube driver | `GameCubeStatus` | Adapter port + 4 if free, else first free 4–7 | `0x7c300017` |
| Wii Remote (`057e:0306`, `057e:0330`) | HIDAPI Wii driver, enabled by the host | Remote record with its attachment | First free Wii channel, 0–3 | `0x7c300002`; with a Classic Controller attached, `0x7c300011` |

The default presets are the keys `ge_core::input::select_preset` returns for
new-profile indices. They are not new values. The family decides the
`ControlDevice`: a GameCube channel, otherwise a Classic record (dual-analog),
otherwise a Remote.

SDL identifies the Wii Remote's attachment through GUID byte 15. If SDL cannot
identify the attachment, the Remote gets no channel. Other GameCube-style pads
on SDL's list, such as PowerA and PDP, use different button mappings. They are
read as generic pads.

The host sets `SDL_JOYSTICK_HIDAPI_WII=1` before SDL starts. SDL leaves that
driver off by default because it does not work with the DolphinBar.

## Mapping

Positions come from SDL 3.4.20's own drivers. They describe how SDL presents
the hardware. Original translation rules stay in `ge_core::input`; no family
bypasses them.

- **Wii Remote:** A east, B south, 1 west, 2 north, − back, + start, HOME
  guide. The D-pad keeps the vertical-grip orientation, as KPAD reports it.
- **Nunchuk:** C on the left shoulder, Z on the left trigger (digital, held
  when past half travel), stick on the left axes.
- **Classic Controller on a Remote:** a east, b south, x north, y west, L and R
  on the shoulders, ZL and ZR as digital triggers, HOME guide. SDL does not
  expose the Remote's own buttons while a Classic is attached, so the core word
  is zero.
- **GameCube adapter:** A south, B west, X east, Y north, Z right shoulder,
  START start, digital L and R on misc3 and misc4, analog L and R on the
  triggers.
- **Generic pads:** the existing port bindings (`gameplay-input.json`, schema
  1). Button names keep the Xbox labels for each position, so `A` is the
  bottom face button. `Guide` is a new optional name. Files saved before SDL
  load unchanged.

The Wii hardware buttons map one to one and cannot be rebound. Rebinding for
generic pads stays with the port bindings until profiles own them (Track 1b).

## Sticks, triggers and dead zones

| Family | Host conversion | Dead zone |
| --- | --- | --- |
| Generic pads | Radial, rescaled to unit travel | Port defaults 7849 / 8689 on SDL's ±32767 scale. Triggers count as pressed at 30/255. These are XInput's documented constants, not original values. |
| Nunchuk, Classic | SDL value / 32767, y up | None in the host. The original KPAD stick parameters (`80504260(ch, 0.05, 1.0)`) are not identified. |
| GameCube | SDL value × 88 / 32767, rounded and clamped to ±88. Triggers × 176 / 32767. | None in the host. The original reader applies its own ±32 direction threshold, divisors 56 and 44, and trigger clamp 110. |

The GameCube spans come from SDL's driver. It starts each stick's
calibration at 128 ± 88 raw counts and each trigger's at 40..216, then widens
the span when a stick goes further. Mapping back is therefore an
approximation of origin-relative PAD values. It is unverified against PAD
origin data.

## Hot-plug, focus and missing devices

- SDL's `GamepadAdded` opens and classifies a device, then assigns a channel.
  Devices present at start-up are enumerated once, and duplicate add events are
  ignored.
- `GamepadRemoved` drops the device and its edge state and frees the channel.
  A reconnect starts with nothing held, so it reports a fresh press.
- A full bank, an unsupported device, or no device at all means that channel
  has no sample. No placeholder or neutral device is created. The frame records
  each case as `Hotplug::Unassigned` or `Hotplug::Unsupported`.
- While the window is unfocused, connected devices are read as a neutral
  snapshot. Held controls produce one release edge. SDL still delivers
  background input because it has no window of its own to track focus.
- Hidden and bounded (`--frames`) runs never start SDL, so probes do not depend
  on host devices.
- A malformed bindings file is reported and left untouched. The backend then
  stays off.

## Active device and menus

There is one local player, and the last device used drives it. This is host
policy; the original assigns controllers before a mission.

- A gamepad takes over on a fresh button press or a stick push past the
  original direction threshold, so stick drift does not count.
- The keyboard and mouse take over on a new key or button press, or when the
  cursor has moved 5% of the window. They also take over when the active pad
  disconnects.
- SDL has no Wii Remote pointer, so the mouse cursor stands in for it while a
  Remote (without a Classic Controller) is active. Moving the mouse then does
  not take the player away from the Remote.
- Switching devices releases the old channel and requests the look reader's
  smoothing reset when the dual-analog flag changes.

In the menus every connected pad navigates with the D-pad or left stick, with a
400 ms delay and then a 120 ms repeat. Generic pads confirm with the bottom face
button and go back with the right one. GameCube pads and Wii Remotes use their
printed A and B. Start continues the title. In a mission Start returns to the
menu, like Esc, until the pause menu exists.

## Dual-analog movement and look

`apps/goldeneye/src/game/live_input.rs` runs the reconstructed readers for the
active device. A Classic or GameCube record sets the player's dual-analog flag:

- the fresh profile's layout moves with stick 1 and looks with stick 2;
- the look pair is the look reader's smoothed output, with no pointer filter or
  four-second turn ramp;
- turn rates come from profile floats `0x104/0x108`.

Two points are inferred, not read from the original:

- The intake (`80108350`) is assumed to use the command's look pair unchanged
  when the command cursor is not a screen position.
- The pointer aim option is assumed to be zero for a dual-analog player, as both
  readers gate it that way. `--aim-mode 1` therefore has no effect on a pad.

The optional [aiming styles](aiming.md) reuse this look pair and its rates.

## Integration seam

`SdlInput::pump(focused)` returns a `ChannelFrame` with eight optional
samples, the family on each channel and the hot-plug list.
`ChannelFrame::apply` feeds `ChannelState::update_remote` (channels 0–3) and
`update_gamecube` (channels 4–7). `ChannelFrame::control_device` gives the
preset device class. Host-agnostic action types should consume the resulting
`ChannelState`, never SDL types.

The reader's skip on a missing sample is original behaviour. Releasing held
state on disconnect or focus loss is host policy and belongs to the channel
owner, not to the backend.

## Not yet covered

- Wii Remote IR pointer: SDL's gamepad API does not expose it, so Remote
  records carry `pointer_valid = 0`. Remote aiming falls back to stick look or
  the mouse. The pointer is never synthesised.
- Rumble, accelerometers and gestures (the auxiliary word) wait for the
  reconstructed rumble and gesture rules.
- Per-profile bindings and dead zones (Track 1b).

## Building

The source build needs CMake and the MSVC C toolchain. Hosted Windows runners
include both. Locally, if `cmake` is not on `PATH`, point `CMAKE` at a CMake
executable. Visual Studio's bundled copy works. If that CMake predates the
newest installed Visual Studio, also set `CMAKE_GENERATOR`, for example to
`Visual Studio 17 2022`. Dev builds compile `sdl3-sys` at `opt-level = 1`, so
CMake uses `RelWithDebInfo` and the release C runtime that Rust links.

## Manual device matrix

Fill one row per device tested on real hardware. Run the native menu without
`--hidden` and with `--mute`. Record the SDL name and the vendor and product
IDs. A family is claimed as supported only after every column passes for at
least one device.

| Family | Device / connection | Detected family and channel | Hot-plug in | Disconnect frees channel | Reconnect fresh press | Every button | Sticks / triggers | Unfocused neutral | Result |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Xbox | | | | | | | | | not tested |
| PlayStation | | | | | | | | | not tested |
| Switch Pro | | | | | | | | | not tested |
| GameCube adapter (WinUSB driver, for example installed with Zadig) | | | | | | | | | not tested |
| Wii Remote (Bluetooth) | | | | | | | | | not tested |
| Wii Remote + Nunchuk | | | | | | | | | not tested |
| Wii Remote + Classic | | | | | | | | | not tested |
| Wii Remote via DolphinBar (HID mode) | | | | | | | | | not tested |

Sticks and triggers can be checked in the Tutorial and the menus. Gameplay does
not act on the other buttons yet; check those against `ChannelFrame` in a
debugger or a local diagnostic build.
