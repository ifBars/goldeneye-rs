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
- A gamepad that drops out leaves its player standing still until it returns.

Both players start with centred aim, because one mouse cursor cannot point
inside half of a window. F6 and F7 change player one's and player two's style
(`docs/aiming.md`).

## Players

The first player is the reconstructed one and is unchanged. The second is
`game/player/guest.rs`: once the first can move, its item, reset fields and
physics owner are copied, and `LiveMovement` then runs the same movement,
collision and look rules on the copy. It starts by walking about 1.5 m to the
side, so it cannot start inside a wall. Its camera uses the ordinary eye rules on
a copy of the first-person skeleton's idle pose.

The second player is not in the world's item lists. Triggers and actors do not
see it, and the two players pass through each other.

`LoadedMission` offers each slot's pose, placement and an input freeze for match
rules. Movement, zones and scenes only read the `MissionContext` they are given.

## Shooting

Each spawn hands out a full gun: the Sigmus 9, or the one `--stand-in-weapon`
names. After both players have moved, `LoadedMission::weapon_pass` steps both
weapons, tests every shot against the match map and the same two bodies, and
passes the frame's damage to the match at once. A dead player neither shoots nor
gets hit. Fire is left mouse or the right trigger; reload is R or the left face
button. `docs/combat.md` says which weapon numbers are original.

`--dev-versus-duel` (with `--hidden --mute --frames`) makes a match play itself:
the second player is put where the first one stands, walks ahead of it and is
shot, again after every spawn. The report's `versus` and `weapons` sections then
count hits, deaths, spawns and scores.

## Views

`game/split.rs` divides the window into a top and a bottom half with a two-pixel
gap. The vertical field of view narrows and the horizontal one widens by the same
factor. The frame receipt carries one `PlayerView` per player: camera, aim point,
pose, shot marks and the health, ammunition and score its half shows.

## Characters

Each half shows the other player as James Bond holding a pistol, posed on the CPU
from decoded clips (`character.rs`). They stand, crouch, run at the speed they
really move, step backwards when they back away, and fall where they died. If the
model cannot load, a plain box figure (`ge-render/src/figure.rs`) stands in.

Several choices here are stand-ins:

- The clips were picked by looking at them. The original chooses them through its
  script and layer system, which does not drive drawn characters yet.
- The forward run was made for a rifle, so the upper body holds the pistol stance.
  Sideways movement also uses the run.
- Aiming up or down does not move the arms.
- Lighting is missing. Vertex colors are doubled instead.
- The pistol has no muzzle flash, and every weapon looks like it.

Unit tests cover the menu, device assignment, layout and GPU drawing. The second
player itself needs the disc image to run.
