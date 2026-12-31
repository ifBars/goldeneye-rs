# Tutorial enemies

The Tutorial's enemies appear when their trigger spawns them, notice players,
walk, fight and die, and report back to the scripts that wait for them.

- `ge_core::enemies` holds the rules: sight, mood, shots, damage, and a player's
  health in a mission. It never reads the level.
- `apps/goldeneye/src/game/enemies.rs` runs them in the live level: floor and wall
  lines, detours, shots, noise, silent takedowns and the reports.
- `Controller::enemies()` lists the living and fallen for drawing, and
  `Controller::enemy_parts()` everyone the level can spawn.
- `apps/goldeneye/src/character/enemy.rs` draws them, each as the character its
  definition names, with the gun it carries. One that cannot load is a red box
  figure, and the log says so.

## From static reading of the original

- What the scripts hear: an enemy saw a player, is fighting (after 3.5 seconds of
  combat or its first shot), or died. Only the Tutorial's two guards start calm.
- Sight ranges and angles, and the 0.2 seconds before a first shot.
- A shot is heard 34 m away, and a hit rouses others within 4 m.
- Damage by difficulty in both directions. A head hit within the gun's far
  distance kills.
- A silent takedown needs a calm enemy within 2 m, faced within 70 degrees.

## Inferred or authored

- Closed doors stop sight, shots and walking, as the boxes a player's shots meet.
- The Tutorial's two guards hold their post: in combat without a line of sight
  they stand still.
- Inferred: the wider sight in combat, the time between shots, the lower damage to
  arms and legs, and the order of the difficulty factors.
- Authored: walking and turning speeds, shots per volley, the rest between
  volleys, aiming error, how far they keep away, walking around obstacles by
  feeling along walls, and how long a body stays.
- A player who dies returns to the start of the level after 4.5 seconds. The
  original ends the mission.

## Drawing

The clips for standing guard, walking a path, aiming, shooting and flinching are
the ones the original's list of enemy actions names. Stand-ins: legs in combat,
crouching, reloading and dying use a player's clips, one flinch serves every hit,
and noticing a player has no clip of its own. The original's death clips stop
mid-fall, probably where loose-body physics takes over.

## Not done

- Suspicion, armor, cover, calling out, the limit on attackers and the original's
  paths.
- Grenades, rockets and melee strikes do not hurt enemies; bullets and silent
  takedowns do.
- The room and animation checks of a silent takedown.
- Script orders to play an animation mode, change the animation bank, follow a path
  or use a place. Dam sends them; they are ignored and counted in the run report
  as `orders_ignored`. Its cover spots are loaded and not used either.

Tests use authored positions and a small authored level. The run report's
`frame.enemies` counts spawns, deaths, shots and hits without coordinates. In the
real level, guards spawned, shot, hit and killed the player, and died to shots
and a silent takedown. Enemies walking have not been seen there.
