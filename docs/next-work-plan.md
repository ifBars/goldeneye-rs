# Next work plan

This plan covers the route from the current New Game boundary to a playable
Tutorial. It also covers two host features: a multi-device gamepad backend and
a local profile system. Planning is not progress. Roadmap states change only
when code and receipts land.

## Where things stand

New Game creates the player and camera, runs in-mission
frames and draws the Tutorial from the player's eyes. Keyboard and mouse walk,
turn and pitch, with static floor and wall contact. Hidden probes cover this;
it has not been played by hand or compared with the original. Gamepads drive the
same path, covered only by synthetic tests. See
[player update](player-update.md) and [player creation](player-creation.md).

Resume here, roughly in this order:

1. Play New Game by hand and record what feels or looks wrong.
2. Run the Tutorial's triggers, objectives and hints against the real level.
   They are bound to the live world, but no objective starts there yet. Read the
   session evidence for stalls, then supply the
   [inputs still missing](trigger-adapter.md#in-the-live-level) for the level
   change.
3. Draw the Tutorial's characters, then make the first-person arms fire, reload
   and aim. Split screen already draws the other player from
   [skinned meshes](asset-formats.md#skinned-meshes-observed-wii-v263). Hint and
   notice text draws when a trigger requests it.
4. Add actions (`8010a260`): aim, crouch, fire, reload and use. Then ground
   probes and falling (`8010dbe0`), the walking animation action (`80132e00`)
   and the third-person pose (`80132340`).

The table lists `ge-core` rule modules. Movement, camera, input, frame pacing and
contacts now run in part of the live path, and so do the text HUD, triggers and
objectives.
The track sections below predate that wiring:

| System | Module | Doc |
| --- | --- | --- |
| Frame pacing and slot order | `frame` | [frame-scheduling.md](frame-scheduling.md) |
| Controller translation, presets, look input | `input`, app `gameplay_input` | [player-actions.md](player-actions.md) |
| Locomotion commit, path physics, falls | `movement` | [player-movement.md](player-movement.md) |
| Contact pass and physics manager order | `movement::contact` | [player-contacts.md](player-contacts.md) |
| Root motion and order-four rotations | `animation::root_motion`, `animation::rotation` | [locomotion-root-motion.md](locomotion-root-motion.md) |
| Gameplay camera, eye, shake, bob | `camera` | [gameplay-camera.md](gameplay-camera.md) |
| Post-preload cursors, publication, phase 21 | `mission::player::constructor`, `mission::session::player_load` | [player-creation.md](player-creation.md) |
| Trigger runtime, per-kind handlers, scripts | `mission::triggers::runtime`, `mission::trigger_handlers`, `mission::trigger_scripts` | [trigger-runtime.md](trigger-runtime.md), [trigger-handlers.md](trigger-handlers.md), [trigger-scripts.md](trigger-scripts.md), [trigger-adapter.md](trigger-adapter.md) |
| Objectives, hint panel, notices | `mission::objectives`, `hud` | [mission-objectives.md](mission-objectives.md), [tutorial-hud.md](tutorial-hud.md) |

## Track 1: profiles (unblocks the critical path)

The original main menu has a Select Profile entry, and the player constructor
reads the profile name. Profiles are therefore part of the reconstruction, not
only a host feature. They also unblock the critical path.

**Status:** profiles with a name and an aiming style are saved on Windows, chosen
in Select Profile and asked for on the first launch. See
[player profiles](profiles.md), which lists what still needs analysis.

### 1a. Reconstruct the original profile model

- Reconstruct the local-user factory `801d04b0` and its callers (`80007e5c`,
  `801b0ba8`). The callers choose the name, and the factory retains it. Both
  use a `0x590` stride for the first four records; their name fields are at
  `+0x7c` and `+0x298` after the shared owner’s `+0xe8` prefix, respectively.
  The fields are null-terminated 16-bit strings in runtime memory, not proven
  save-file offsets. A reached empty record still overrides the caller default.
  The live campaign path supplies the fresh first field from startup; the
  alternate name field and saved-profile providers are not bound.
- Decode the profile record layout, slot count, name length and character set,
  and how the original creates, selects, renames and deletes profiles,
  including the Select Profile page tree and its text IDs.
- Record which fields belong to the Wii save (NAND) and which are session state.
  Unknown fields stay raw.
- Place the pure rules in `ge-core` (for example `profile/`) and any save-record
  reader in `ge-assets`. Use synthetic fixtures.

### 1b. Windows profile store

- Store profiles in `%LOCALAPPDATA%\GoldenEyeRewrite\profiles\`, one versioned
  file per profile, written through the shared `menu::preferences::write_atomic`.
  A missing directory means no profiles. A malformed file is reported and left
  untouched, never silently replaced.
- Each profile holds the reconstructed record fields, its control bindings
  (moving `gameplay-input.json` to per-profile storage with a one-time
  migration), and later its campaign progress. Sound and screen settings stay
  global unless the reconstructed record says they are per profile.
- Remember the last selected profile per Windows user account.

### 1c. Shared-machine features (native extensions)

The user wants several named profiles on one machine. Anything the original
does not allow is an opt-in [native extension](native-extensions.md) that keeps
the original behavior when switched off:

- More profiles than the original slot count, if that count is smaller.
- Typed names from a physical keyboard, in addition to the reconstructed
  on-screen entry. Name rules follow the original length and character set by
  default.
- A profile picker at launch when more than one profile exists.

### 1d. Critical-path continuation

With a real profile name supplied, continue native New Game:

1. Done: a native New Game probe applies the fresh profile name, returns from
   the constructor and runs publication through both user `+38` stores.
2. Done: the post-publication reset `80139d90` returns, including its action
   replays, `8010d4f0` and `801536c0`, and the caller sets the created byte.
3. Partly done: the native path runs the phase-21 cursor through the user
   binding, the five snapshot refreshes, the StartPoint attach and its script,
   and camera item creation. It stops in the view tail at `80009a40`, which
   needs the game display viewport. Next are that owner, the render views
   (`80170c90`), world-view registration (`0x8032b450`), view configuration
   (`0x802cbbf0`) and the first camera update.
4. Phases 22 to 26 are reconstructed as a cursor; supply its providers and reach
   the first in-mission frame (see
   [phase 22 and the first frame](phase22-first-frame.md)).

Native evidence keeps using the hidden, muted New Game probes and exact gates.

## Track 2: gamepad backend

**Status:** the backend, mapping and synthetic tests are in place, and gamepads
navigate the menus and walk and look in the Tutorial; see
[gamepad backend](gamepad-backend.md). Player actions are not bound for any
device, bindings are not per profile, and no family has been tested on real
hardware.

### Backend choice

Use SDL3's gamepad and joystick subsystems through the `sdl3` crate, built from
source and linked statically. Only the input subsystems are initialized; winit
keeps the window and keyboard/mouse. SDL3's HIDAPI drivers cover the requested
families:

| Device family | SDL3 path | Maps to Wii device record |
| --- | --- | --- |
| Xbox (360, One, Series) | XInput / HIDAPI Xbox driver | Classic Controller layout |
| PlayStation (DualShock 4, DualSense) | HIDAPI PS4/PS5 drivers | Classic Controller layout |
| Switch Pro and other SDL-mapped pads | HIDAPI / SDL mapping database | Classic Controller layout |
| GameCube controllers via the USB adapter | HIDAPI GameCube driver | GameCube channel (4–7), raw sticks and triggers |
| Wii Remote (+ Nunchuk / Classic) over Bluetooth | HIDAPI Wii driver, enabled by hint | Remote (+ extension) record |

Known risks to verify on real hardware before claiming support:

- SDL disables the Wii HIDAPI driver by default because it does not work with
  the DolphinBar. The host enables `SDL_HINT_JOYSTICK_HIDAPI_WII` explicitly, and
  DolphinBar users may need its HID mode.
- Wii Remote IR pointer data may not be exposed through SDL's gamepad API.
  Until a pointer source is proven, Remote aiming falls back to stick look-turn
  or the mouse. Missing pointer data stays absent and is never synthesized.
- The GameCube adapter on Windows may need a WinUSB driver (for example via
  Zadig) for HIDAPI access. This is documented for users, not automated.
- SDL3 is zlib-licensed. Add it to the third-party notices that package
  generation produces.

### Design

- `apps/goldeneye/src/gameplay_input/sdl.rs` owns the SDL context on the main
  thread and pumps it from the winit loop (`about_to_wait`). Hot-plug events
  assign devices to player channels, so a disconnect releases all held inputs.
- Each device family produces the record that `ge-core::input` already
  translates (`RemoteStatus`, Classic or GameCube samples). No family bypasses
  the original translation rules. The existing `XInputGamepad` shape is
  replaced by an SDL-backed sample.
- Bindings and dead zones live in the active profile (Track 1b). Defaults follow
  the reconstructed presets: Remote `0x7c300002`, Classic `0x7c300011`,
  GameCube `0x7c300017`.
- Rumble and motion sensors are later work, gated on the reconstructed
  rumble and gesture rules.

### Validation

- Synthetic unit tests for each family's mapping into the Wii records.
- A manual device matrix (connect, hot-plug, disconnect, each button and axis)
  per family the user has hardware for. Device support is claimed only for
  families tested on real hardware.

## Track 3: remaining reconstruction gaps

These run in parallel with Tracks 1 and 2 and are ordered by how much they
block play:

1. The capsule/triangle kernel `802d90c0` is reconstructed. Bind the static-mesh
   capsule gather `802ccdd0` so level geometry reaches it; the kind-2 kernel
   `802db040` and transforms follow.
2. The fractional frame decoder and the walk-speed binding are reconstructed.
   Supply their live owners: the `8010c290` speed factors, action history at
   `player+0x710`, animator slot heads and the player tick.
3. The trigger runtime, handlers and scripts are connected, including `Range27`,
   the Actor12 tail and the checkpoint message. Pickup spawn and take
   (`800c7d20`, `800c8270`) and the other host operations are still needed.
4. Action identities (fire, aim, crouch, reload, use, switch, melee, pause), the
   yaw-rate helper and the Wii Remote pointer filter (`801c9a90`).
5. Gameplay HUD: reticle, ammo and health from the HUD constructor (`8018b8d0`).
6. The source of the active difficulty byte and the integrator's frame position.

## Track 4: first playable integration

Once phase 22 returns:

1. Drive the `frame` scheduler from the host loop, binding each implemented slot
   and leaving the rest Pending.
2. Bind input → command intake → movement → contacts → camera, and present the
   gameplay view through `GpuScene::update_view_projection`.
3. Seed the trigger runtime, load objectives and hints, and bind the HUD.
4. Play the Tutorial to its exit trigger and level change.

Each step reports build, unit-test, native-runtime and parity evidence
separately.

## Order and delivery

- Tracks 1a, 2 and 3 can proceed in parallel. 1b depends on 1a's record layout,
  1d depends on 1a and 1b, and Track 4 depends on 1d and the first three Track 3
  items.
- Cargo stays serial at 9 of 12 build jobs. Native probes run hidden and muted.
- Each slice lands on `main` with its doc, its tests and an updated status
  paragraph.
