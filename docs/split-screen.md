# Split screen

Two local players share a multiplayer map on one PC. This is a native
stand-in: the original's multiplayer setup, view layout and rules are not
reconstructed.

## Starting it

Main Menu, Multiplayer, Split Screen, then Start Match. Escape or Start leaves
the match and returns to this page.

| Row | Choices | Starts on |
|---|---|---|
| Map | the original's ten split-screen maps, in its order | Facility |
| Game Mode | Conflict, You Only Live Twice | Conflict |
| Score Limit | 2 to 20, then 25 to 100 in fives | 10 |
| Lives (You Only Live Twice) | 1 to 10 | 2 |
| Time Limit | 5, 10, 15, 20, 25, 30, 45 or 60 minutes, or unlimited | 10 minutes |
| Screen Split | top and bottom, or left and right | top and bottom |
| Radar | shows the other player always, only after they fire, or never | always |

Left and right change a row, Enter or a click moves it on, and R restores the
defaults. The choices and defaults follow the original's menu for two players,
from static reading, except that its map list starts on Archives. Golden Gun
and the modifiers are not offered yet.

A Players row opens a page where each player picks a loadout and a character. Each
row shows only when it has something to choose. `original_gun::choices` reads the
original's 15 split-screen loadouts and offers those whose guns
`original_gun::plays_right` names; a run prints any of the 15 it cannot read.
Characters are not offered until matches can draw them. `actor_definitions::playable` reads the original's 52
characters from the disc. Two players cannot pick the same one.

Conflict on Archives loads the original's own two-player version of that map.

The setup is kept in `frontend-settings.split-screen.json` beside the frontend
settings. Hidden and bounded runs start from the defaults and save nothing,
unless `--settings-file` names a file: `a/settings.json` keeps the setup in
`a/settings.split-screen.json`.

`--versus-level HASH` plays any other multiplayer level in place of the chosen
map. The session starts through the Tutorial, whose loader is the only one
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

Each spawn hands out full guns: the main gun and sidearm of the player's chosen
loadout, or the ones `--stand-in-weapon` names. After both players have moved, `LoadedMission::weapon_pass` steps both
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

`game/split.rs` divides the window into two equal halves with a two-pixel gap.
Each stacked half is magnified 1.5 times, as static reading suggests the original
does: 49 degrees top to bottom becomes 33.8. The scale itself is confirmed there;
that it magnifies the picture is inferred. Halves side by side see more height and
less width instead, by an authored factor. The frame receipt carries one
`PlayerView` per player: camera, aim point, pose, shot marks and what its half
shows ([match display](match-display.md)).

## Characters

The first player is Davis and the second Jones, two of the original's
multiplayer characters; a match can be given any others (`CharacterSource`): a
body of one or more skins with replacement textures, and arms. Alone, the player
has James Bond's arms from the Tutorial. A replacement goes on its skin's
largest part; that rule comes from renders, not the original's code. Each half
shows the other one, posed on the CPU from decoded clips
(`character/player.rs`). The legs step in one of eight directions, running,
walking or crouched, at the speed the player really moves, and play their own
clips for falling and landing. The upper body holds, fires and reloads the gun
in hand. A dead player falls where they last stood. If a character cannot load,
plain box figures (`ge-render/src/figure.rs`) stand in.

A living player with a weapon also sees their own arms and gun
(`character/arms.rs`), in split screen and alone. The arms stand, walk, run, aim,
fire, reload, and put guns away and draw them.

`character/guns.rs` finds what a gun needs on the disc. The weapon tables turn
each general action into the gun's own mode, whose script names the clips
(`weapon_static::action_clips`). Other tables name the scripts that build the gun
from rigid parts while it idles, fires or reloads (`weapon_static::parts`), so
slides and magazines move. `character/gun_model.rs` places those parts and leaves
out the ones for attachments the gun does not have. If the parts cannot be read, a
gun is drawn as its single plain mesh; if the clips cannot, it looks like the P99.
The log says so either way.

The rest is a stand-in:

- The original mixes clips through its script and layer system, which does not
  drive drawn characters yet. The speeds that switch between clips, and the
  fades, are authored. That a clip's key means speed is inferred.
- Aiming does not move the other player's arms, and a switch of guns is instant
  on them.
- A player's own arms are fixed to the view, so clips do not shake it, and they
  draw over walls.
- Lighting is missing: characters show their own vertex colors only.
- There is no muzzle flash.

Unit tests cover the menu, device assignment, layout and GPU drawing. The second
player itself needs the disc image to run.
