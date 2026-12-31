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
  effects. When all are busy, the quietest gives way. Together they are turned
  down smoothly above 70% of full scale, so bursts of gunfire are never cut off.
  That limiter is a host adaptation.

`--mute` never creates an output device, so nothing can be heard. Sounds still load
and are counted: the report's `playback.game_audio` lists under `cues` how often each
event happened and what answered it, and under `sounds` every resource that was asked
for, whether it loaded, why not, how often it was triggered, and how many of its
voices had no volume at all (`inaudible`). If the output device fails during a mission, the game
reopens it up to three times and then plays on without sound.

## Two players, one pair of speakers

As in the source, a positioned sound plays once, at the level the nearest player
hears, and with several players it is centred. Most of the sounds used here are
flat in the source: both players hear them at full volume wherever they happen.

Each sound's own program sets its volume, pitch, delay, chance to play and choice
of layers. A few parts are host stand-ins:

- the bend of the falloff curve is a fit, `x^(e^(-2 × shape))`
- left and right for a single player, and the pan angles of layers, which are unused
- the footstep stride and the random numbers
- crouched players make no footsteps; the source has quieter ones that are not read yet
- a layer that names another sound ignores its own channel volume. The banks store
  zero there every time, which would silence it
- pick mode 6, whose controlling value is unknown, plays its layers at full level

## Source sounds

Read from the supported edition (SJBE52 revision 0). Hashes are `0x2d70` plus the
four digits shown. All sounds of a set play together.

| Event | Sound |
| --- | --- |
| Shot | Guns sheet group 6, `+0x14`, `+0x18` and `+0x1c` together: the split-screen set |
| Empty magazine | Guns sheet group 6, `+0x2c` |
| Reload | Default pistol: `0ae4`, `0ae2`, `0ae5` and `0ae6` at frames 18, 21, 28 and 31 of 30 per second. Others: `+0x58`, which the source uses for enemies |
| Weapon pickup | Guns sheet group 6, `+0x5c` |
| Ammunition pickup | Guns sheet group 6, `+0x60` |
| A player is hit | `0730` with the hurt voice `0701` |
| Footstep | `03f9` left and `03fb` right |
| A wall is hit | `113e` and `113f` |
| Landing | `06fd` after a fall too long to stay on foot; a hard landing adds `15a9` |
| Notice text appearing | The sound the notice rules name, `0909` |
| A trigger | The sound it names, at the trigger. A resource that is not a single sound is counted under the triggers' omissions as `sound list` |
| Match clock | `24d5` once a second in the last 20 seconds, twice a second in the last 5 |
| Weapon switch, a local player's death | Silent, as in the source |

The single-player shot set is in banks that split screen does not load, so one
player also hears the split-screen set for now. A weapon without a row sounds like
the default pistol, as does the stand-in gun, which has no source key.

Banks searched, in order: `0x2d500001`, `0x2d500014`, `0x2d500019`, then the level
row's `+0x50`, `+0x54` and `+0x58`. A gun's sounds are then looked for in the gun's
own bank, the last word of its group 6 row. Shared sounds and those of the starting
guns load while the match loads; the report's `stand_in_times` lists when a made-up
sound still had to answer.

Two kinds of wave are read, and each is checked before it can be heard:

- Codec `0x13` and `0x1b`: compressed. The header's halfword at `+0x2e` must repeat
  the first byte of the data at `+0x40`. The words at `+4` and `+8` are play positions.
- Codec `0x17` and `0x1f`: plain big-endian 16-bit samples, mono only, padded to 32
  bytes. The size must fit, and the samples must be smoother than byte-swapped.

A looping wave plays once. A layer that fails is left out, and the report says why.

Footsteps and wall hits are those of the default surface, which most textures
use. A texture's `game_flags` low five bits can name another surface; choosing by
it is not wired up yet. The timed reload sounds of other weapons are events of
their animation scripts, which are not read for sound yet.

## Music and other streams

Matches have no music: every multiplayer level row in the source leaves it empty.

A mission's background track comes from its start points. Numeric 2 names the track
for starting there, and numeric 5 the one that takes over when the checkpoint is
reached; `0x2d300000` names none. A track already playing goes on undisturbed.

A layer refers to a wave or a stream by an offset. A stream's record is in a table
of its own in the bank, and its hash (`0x2d4…`) names a file of `File_COM.bin`. Such
sounds are read a little at a time by a thread of their own while they play. The
file's header gives the loop start at `+0x64`, in samples; `-1` plays once.

Music follows the music volume and shares the mix with the other in-game sounds.
With `--mute` only the opening of a stream is read, so the report's `streams` can
say whether it was found, how long it is, where it loops and how loud it starts;
`music` lists when each track was asked for.

Not done yet: the fight tracks, the start points' mixing events (numeric 9), and
the delay and pitch of a streamed layer. One track fades out over a second when
another takes over, which is a host stand-in.

Authored noises stand in for respawns and the start and end of a match, and for
any of the sounds above that is not ready or cannot be decoded.
