# Split screen

Two local players share a multiplayer map on one PC. This is a native
stand-in: the original's multiplayer setup, view layout and rules are not
reconstructed.

## Starting it

Main Menu, Multiplayer, Split Screen, then a map. Escape or Start returns to the menu.

The maps are Facility, Railyard, Statue Park and Archives. `--versus-level HASH`
plays any other multiplayer level in place of the chosen one. The session starts through the Tutorial, whose loader is the only one
reconstructed, and the match map replaces the Tutorial's before anyone moves. If
the map cannot load, both players stay in the Tutorial without match rules and
the reason is printed. See `docs/versus-match.md` for the rules.

## Devices

`gameplay_input/local_players.rs` gives each device to one player:

- Keyboard and mouse start with player one. The first gamepad that presses a
  button becomes player two.
- A second gamepad takes player one over from the keyboard.
- A phone that has joined takes a player without a press (`docs/phone-controllers.md`).
- A gamepad that drops out leaves its player standing still until it returns.

Both players start with the chosen aiming style. The window holds the mouse, and
the original style's pointer stays inside its player's half. F6 and F7 change
player one's and player two's style
(`docs/aiming.md`).

## Players

The first player is the reconstructed one and is unchanged. The second is
`game/player/guest.rs`: once the first can move, its item, reset fields and
physics owner are copied, and `LiveMovement` then runs the same movement,
collision and look rules on the copy. It starts by walking about 1.5 m to the
side, so it cannot start inside a wall. Its camera uses the ordinary eye rules on
a copy of the first-person skeleton's idle pose.

The second player is not in the world's item lists. Triggers and actors do not
see it. `game/bodies.rs` keeps two living players one body width apart, before the
walls are resolved: walking into the other stops or slides, bodies that overlap
after a respawn drift apart, and walking away always works. The drift speed is
authored, and the original's own contact between players is not reconstructed.

`LoadedMission` offers each slot's pose, placement and an input freeze for match
rules. Movement, zones and scenes only read the `MissionContext` they are given.

## Shooting

Each spawn hands out full guns: the default multiplayer loadout's main gun and
sidearm, or the ones `--stand-in-weapon` names. After both players have moved, `LoadedMission::weapon_pass` steps both
weapons, tests every shot against the match map and the same two bodies, and
passes the frame's damage to the match at once. A dead player neither shoots nor
gets hit. Its gun falls and either player can
[pick it up](combat.md#pickups). Fire is left mouse or the right trigger; reload is R or the left face
button. `docs/combat.md` says which weapon numbers are original.

`--dev-versus-duel` (with `--hidden --mute --frames`) makes a match play itself:
the second player is put where the first one stands, walks ahead of it and is
shot, again after every spawn. The report's `versus` and `weapons` sections then
count hits, deaths, spawns and scores. With `--dev-duel-collect` as well, the
first player walks to each gun the second one drops, takes it and walks back.
Each player then carries one gun and the second one's changes every spawn, so
`pickups.ammunition` and `pickups.swaps` both grow for the first player.

## Views

`game/split.rs` divides the window into a top and a bottom half with a two-pixel
gap. Each half is magnified 1.5 times, as static reading suggests the original
does for stacked views: 49 degrees top to bottom becomes 33.8. The scale itself is
confirmed there; that it magnifies the picture is inferred. The frame receipt carries one `PlayerView` per player: camera, aim point,
pose, shot marks and what its half shows ([match display](match-display.md)).

## Characters

Each half shows the other player as Davis, one of the multiplayer characters, holding a pistol, posed on the CPU
from decoded clips (`character/player.rs`). The legs step in one of eight
directions, running, walking or crouched, at the speed the player really moves.
The upper body keeps the pistol stance. In a fall the legs play the clips for
leaving the ground, falling and landing. A dead player falls where they last
stood. If the model cannot load, a plain box figure (`ge-render/src/figure.rs`)
stands in.

A living player with a weapon also sees their own arms and pistol
(`character/arms.rs`), in split screen and alone.

The clips, their speeds and the bones each one moves come from the disc's
animation tables. The rest is a stand-in:

- The original chooses and mixes clips through its script and layer system, which
  does not drive drawn characters yet. The speeds that switch between running and
  walking, and the fades, are authored.
- Aiming up or down does not move the other player's arms.
- A player's own arms play one idle clip, fixed to the view. A shot pushes them
  back, aiming slides the top of the gun onto the line of sight, and a reload or
  switch dips them out of sight. These movements are authored; the original plays
  a clip for each. The arms draw over walls.
- Lighting is missing: characters show their own vertex colors only.
- There is no muzzle flash, and every weapon looks like the pistol.

Unit tests cover the menu, device assignment, layout and GPU drawing. The second
player itself needs the disc image to run.
