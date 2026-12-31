# Match display

Each player of a split-screen match has their own display. Its layout, timings
and pictures follow the original's, from static reading only. It has not been
compared with the running original and adds nothing to the parity estimate.

`ge_core::hud::player::Display` holds one player's rules and timers.
`game/match_display.rs` steps it on the mission worker after the frame's shots
and match rules. The frame receipt carries a copy in `PlayerStatus::display`, and
`game/status/versus.rs` draws it. `status::layers` takes one player's status and a
`Scene` (view size, aim point, heading, names), so any view of any shape can show
it.

## What it shows

- **Health:** no number. A red ring closes in from the edges once health is below
  100, and veins appear below 35.
- **Hit direction:** a red arc toward the attacker for 2 seconds, up to four.
- **Reticle:** the arms move apart as `LiveWeapon::accuracy` drops. It turns red
  over an enemy within 25 m with a clear line, and an X marks a hit.
- **Ammunition, clock:** clip and reserve at the lower left; time left at the upper
  left, flashing red in the last 20 seconds.
- **Messages:** the last four eliminations, for 5 seconds each.
- **Death:** a red view with who did it, then a fade to black before the respawn.
- **Scoreboard:** while the button is held: Tab or 2 on the keyboard, Back on a
  generic pad, Minus on a Classic Controller, Z and A on a GameCube pad. A match
  has no permanent score on screen.
- **Match end:** the result for 4 seconds, and from 5 seconds the scoreboard with
  the button to continue. A match with lives adds a column for them.
- **Radar:** every living opponent, turning with the player. An arrowhead means
  another floor, or a player past the disc's reach. `Rules::radar` can also turn it
  off, or show opponents only where they last fired, for 3 seconds. Silenced shots
  do not count.

## From the disc

`hud/match_kit.rs` reads the pictures from resource `01090029`, the fonts from
`o_bondfont.edb` and the words from `o_text.edb` when the game starts. Whatever is
missing is reported and replaced by a plain shape or an English word. Nothing from
the disc is stored in the repository.

## Inferred or authored

- Inferred: straight lines between the ring's health steps, the radar's range,
  and widescreen stretching the ring and veins.
- Inferred: a silencer attachment keeps shots off the radar like the two silenced
  guns do.
- Authored: the strength of the red view, the words around Continue, when each
  ammunition prompt shows, text heights, the scoreboard's backing, the highlight
  on the player's own row, the darkness behind the result and the "eliminated"
  wording, which replaces the original's cause icon.
- A left or right half uses the whole screen's layout. The original's is not known.
- Authored: a phone's positions, clear of its touch buttons.
- The line to an enemy in the reticle is cast ten times a second, not every frame.

## Not done

- The ammunition panel, weapon name, grenade marker and the fixed reticles some
  weapons use.
- The clock's last-seconds sound.

`frame.versus.display` in the run report counts the lines cast at enemies and gives
the slowest one in milliseconds.
