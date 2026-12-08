<h1 align="center">GoldenEye Rust</h1>

<p align="center">
  <b>An independent native rewrite of GoldenEye 007 for Wii (2010), written in Rust for Windows.</b><br>
  No emulator, no original executable. The game logic is reconstructed in Rust and reads assets from your own disc image.
</p>

<p align="center">
  <a href="https://github.com/ifBars/goldeneye-rs/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/ifBars/goldeneye-rs/actions/workflows/ci.yml/badge.svg?branch=main"></a>
  <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-blue.svg"></a>
  <img alt="Language: Rust" src="https://img.shields.io/badge/language-Rust-orange.svg">
  <img alt="Platform: Windows" src="https://img.shields.io/badge/platform-Windows-0078d6.svg">
  <img alt="Target: SJBE52 rev 0" src="https://img.shields.io/badge/target-SJBE52%20rev%200-555.svg">
</p>

<p align="center">
  <a href="#status">Status</a> ·
  <a href="#compatibility">Compatibility</a> ·
  <a href="#getting-started">Getting started</a> ·
  <a href="#controls">Controls</a> ·
  <a href="#development">Development</a> ·
  <a href="#legal">Legal</a>
</p>

## About

GoldenEye Rust aims to reproduce the original Wii game's behavior as a native
Windows program. Each subsystem is reconstructed in Rust: asset formats, menus,
world loading, animation, collision, AI navigation and, eventually, gameplay.
The program reads assets and selected static metadata from your local disc image.
It does **not** run the original executable, and it is not an emulator or a port
of the N64 game.

> [!IMPORTANT]
> **Not playable yet.** The current build runs the startup sequence, menus,
> settings and Extras. **New Game** loads the Tutorial world and stops at
> *Preparing player*, where it waits for the player's profile name.
> Movement and combat are not available.

## Status

<p align="center">
  <a href="docs/progress.md"><img src="docs/assets/progress.svg" alt="GoldenEye Rust progress map: roadmap progress by domain and milestones to a playable Tutorial" width="900"></a>
</p>

Each cell in the map is one tracked acceptance criterion from the
[roadmap](progress/roadmap.json). Hover over a cell on GitHub to see its name.
The headline percentage counts an implemented criterion as 1 and an in-progress
one as 0.5, divided by all tracked criteria. The roadmap is still an incomplete
scope inventory, so this is **not** a whole-game completion figure or a
verified-parity claim. See [what the numbers mean](docs/progress.md).

| Part of the game | State |
| --- | --- |
| Startup and title screen | ✅ **Working**: startup screens, logo movies, title animation |
| Main menu | ✅ **Working**: navigation and menu audio |
| Settings and Extras | ✅ Sound/screen settings and Extras navigation |
| New Game / Tutorial loading | 🟨 **Partial**: world data loads; player initialization unfinished |
| Player, camera, movement and controls | 🟨 **Rules only**: camera, movement, input, frame timing and Tutorial triggers are reconstructed and tested but not wired into the game |
| Combat | ⬜ Not started |
| Profiles and gamepads | ⬜ Planned: see the [next work plan](docs/next-work-plan.md) |
| Campaign missions | ⬜ Unavailable |
| Multiplayer | ⬜ Unavailable ([networking foundation](docs/networking-crate-plan.md) in progress) |

### Road to the first playable Tutorial

- [x] Open the game and use startup, menus and settings.
- [x] Load Tutorial world data through New Game.
- [ ] Finish player initialization and pose setup. **← current work**
- [ ] Enable the gameplay camera and player controls.
- [ ] Play and complete the Tutorial.

These are checkpoints, not equal shares of the remaining effort. The
[next work plan](docs/next-work-plan.md) sets out the route, including profiles
and the gamepad backend.

**Latest checkpoint:** New Game now finishes animation preload. All 34
temporary animation setups complete, two of them sampling real animation frames,
and the preload flag clears through its actual path. The initializer suffix
then returns: its 14 geo-file releases find no loaded player file, and its five
random selections are recorded with the manager. The constructor then applies
the StartPoint pose and zone and waits at the local user's name string, whose
profile source is not reconstructed. Player publication, the gameplay camera and
controls are unfinished.
Details: [animation preload](docs/animation-preload.md) ·
[player creation](docs/player-creation.md).

## Compatibility

| Edition | Region | Revision | Formats | Status |
| --- | --- | --- | --- | --- |
| GoldenEye 007 (Wii) `SJBE52` | USA | 0 | RVZ, ISO | Supported target: menus run, gameplay in progress |
| Other regions and revisions | — | — | — | Not supported |
| GoldenEye 007 (N64), Reloaded (PS3/360) | — | — | — | Out of scope |

Passing asset intake does not mean a mission is playable. The dashboard tracks
asset compatibility, rendering and [original-game reference comparisons](docs/reference-parity.md)
separately.

## Getting started

### Bring your own game

You need your own legally obtained copy of the USA Wii release, **SJBE52
revision 0**, as an RVZ or ISO image. This repository contains no game image,
extracted assets or original executable code, and does not link to any.

### Build and run

Install Rust through [rustup](https://rustup.rs/). On Windows, use the MSVC
toolchain with Visual Studio's C++ build tools. From the repository root:

```powershell
cargo build --release --locked -p goldeneye
.\target\release\goldeneye.exe play 'D:\Games\GoldenEye.rvz'
```

| Option | Effect |
| --- | --- |
| `--skip-startup` | Opens the main menu directly |
| `--mute` | Disables audio |
| `--help` | Lists every command |

Settings are saved under `%LOCALAPPDATA%\GoldenEyeRewrite`, separate from Wii
saves. See the [developer guide](docs/development.md) for other commands.

## Controls

| Action | Keyboard / mouse |
| --- | --- |
| Navigate menus | Up / Down, or point with the mouse |
| Select | Enter, or click |
| Back | Esc |

Gameplay controls will be documented once the player is playable. Keyboard and
mouse act as a Wii Remote and Nunchuk. An SDL3 [gamepad backend](docs/gamepad-backend.md)
maps Xbox, PlayStation, Switch Pro, GameCube adapter and Wii Remote devices.
Gameplay does not use it yet, and no device has been tested on real hardware.

## Development

The workspace contains the native app plus asset inspection, rendering and
validation tools.

| Path | Responsibility |
| --- | --- |
| `crates/ge-assets` | Checked, bounded readers for disc, archive and resource formats |
| `crates/ge-core` | Pure runtime rules: animation, collision, navigation, missions, triggers, movement, camera, input, frame timing, HUD, frontend |
| `crates/ge-render` | GPU rendering, upload, presentation and readback |
| `crates/ge-net`, `crates/ge-net-transport` | Networking session core and QUIC transport (not yet wired into the game) |
| `apps/goldeneye` | Native lifecycle, workers, settings, menus and game bindings |
| `xtask` | Validation, receipts, dashboard and packaging |

```powershell
cargo xtask check     # build, tests, format and lint; no game image needed
cargo xtask report    # writes the local dashboard to progress/index.html
python tools/progress-graphic.py   # regenerates the README progress map
```

Builds, unit tests, asset compatibility, native presentation and reference
parity are separate claims; a passing build doesn't mean the game is playable.
Test coverage measures tested code, not playable content. CI results are on the
[Actions page](https://github.com/ifBars/goldeneye-rs/actions/workflows/ci.yml).

Start with [CONTRIBUTING.md](CONTRIBUTING.md) and the
[architecture](docs/architecture.md). Ideas beyond the original game, such as
online play, bots and replays, live in [native extensions](docs/native-extensions.md)
and are not part of the parity roadmap.

## Legal

This is an unaffiliated fan project. GoldenEye 007 names, characters and
branding remain the property of their owners. Keep game images, extracted files
and captures out of commits and pull requests. The project's license does not
grant any rights to the original game or its assets; see
[asset and licensing boundaries](docs/legal.md).

## License

The rewrite is [MIT licensed](LICENSE). Dependencies keep their own licenses;
see [third-party credits](docs/third-party.md).
