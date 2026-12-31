# Local versus match

`ge_core::versus` holds the rules for a small local match: health, death,
respawn, score, a time limit and the end of the match. It lets two people play
before the original's multiplayer flow is reconstructed. It adds nothing to the
parity estimate.

These follow the original's default mode, from static reading only: 10 points or
10 minutes, a score of kills minus suicides, the 4.5 second respawn, health
that returns at 18% a second from 4 seconds after the last damage, and the
free-for-all spawn choice in `versus/spawn.rs`. These are authored: a tie is a
draw, and 1.5 seconds of protection after a spawn.

`Rules::lives` plays You Only Live Twice: every death costs a life, a player
without lives stays out, and the last one left wins. When time runs out the
player with more lives wins, which is authored; the original's tie-break is not
known. `versus/setup.rs` turns the menu's choices into these rules.

The caller owns everything outside the rules:

1. Resolve the frame's shots against the living players, then pass all the damage
   to `Match::apply_hits` at once. Two players can kill each other in one frame.
2. After the players have moved, call `Match::step` with the elapsed time and
   each player's pose. The first step spawns everyone.
3. Apply the returned events. A spawn places the player and gives a fresh weapon.
4. Ignore a player's actions while `Match::can_act` is false.

A kill gives the attacker a point. Killing yourself or dying to the world costs
one.

## Maps

Multiplayer levels are ordinary mission resources: a small mode file linked to
the map's geometry. Their level rows name no character, so the campaign loader
refuses them. `MissionContext::load_maps` loads only the maps, and
`mission::arena` reads the spawn points. SpawnPoint is native trigger type 53,
packed like a StartPoint; property 0 is zero for a normal respawn point and one
for an opening point in team modes. No trigger or script of the level runs.

Check levels against your own game image without starting the game:

```powershell
.\target\release\goldeneye.exe versus-maps '.\GoldenEye 007 (USA) (En,Fr).rvz' --level 01a2000d
```

The report holds counts and load errors, never coordinates. Facility's
free-for-all level is `01a2000d`.

## In the game

`game/versus.rs` holds the map and the match for a split-screen session.
`LoadedMission` puts the first player on a spawn point before the first movement
step, then runs the rules at the end of each frame. A player who falls 30 m below
the lowest spawn dies and loses a point. The result stays up for 10 seconds, and
then a new match starts. [Match display](match-display.md) covers what each player sees. Both numbers are authored. The run report's
`frame.versus` counts spawns, deaths and finished matches.
