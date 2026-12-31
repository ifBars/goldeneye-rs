# In-game sound

Gameplay says what happened; the host decides what that sounds like. No sound can
stop or delay play: an unknown, missing or undecodable one is silent and counted.

- `ge_core::sound` owns the events (`Cue`, `SoundEvent`, `SoundQueue`), the rule
  for hearing them and footstep timing.
- The mission worker collects events in `game/sounds.rs` and hands them over with
  each frame's receipt.
- `goldeneye::game_audio` turns events into voices. Its worker reads and decodes
  sounds from the supplied image into memory.
- `frontend_audio` mixes up to 32 in-game voices beside the music and the menu
  effects. When all are busy, the quietest gives way.

`--mute` never creates `game_audio` or an output device, so nothing is decoded and
nothing can be heard. If the output device fails during a mission, the game
reopens it up to three times and then plays on without sound.

## Two players, one pair of speakers

Each sound plays once, as the player who hears it loudest hears it. A sound a
local player makes is centred at full level. With two players, left and right are
kept narrow, because one player's left can be the other's right. This rule, the
linear falloff and the footstep stride are host stand-ins.

## Source sounds

Read from the supported edition (SJBE52 revision 0). Hashes are `0x2d70` plus the
four digits shown.

| Event | Sound |
| --- | --- |
| Shot | Guns sheet group 6, `+0x14`, `+0x18` and `+0x1c` together: the split-screen set |
| Empty magazine | Guns sheet group 6, `+0x2c` |
| Reload | Default pistol: `0ae4`, `0ae2`, `0ae5` and `0ae6` at frames 18, 21, 28 and 31 of 30 per second. Others: `+0x58`, which the source uses for enemies |
| Weapon pickup | Guns sheet group 6, `+0x5c` |
| A player is hit | `0730` with the hurt voice `0701` |
| Landing | `06fd`; a hard landing is `15a9` |
| Weapon switch, a local player's death | Silent, as in the source |

The single-player shot set is in banks that split screen does not load, so one
player also hears the split-screen set for now. A weapon without a row sounds like
the default pistol.

Banks searched, in order: `0x2d500001`, `0x2d500014`, `0x2d500019`, then the level
row's `+0x50`, `+0x54` and `+0x58`.

Authored noises stand in for footsteps, wall hits, respawns and the start and end
of a match, and for any source sound that is not ready or cannot be decoded.
Composite (multi-layer) sounds are not decoded yet. There is no mission or match
music yet.
