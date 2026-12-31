# Stand-in combat

`ge_core::combat` lets players shoot each other before the original weapon code
is reconstructed. It is a [native extension](native-extensions.md), not evidence
of parity. The original fire (`8014ce10`) and reload (`8014dae0`) routines have
not been bound, and the body size is authored. A gun's numbers come from the
disc's guns sheet and arm animations. The fire and reload buttons follow the original's default presets (see
[player command](player-command.md)). The shape of the damage falloff and the
head (2.1), torso (1.0) and limb (0.9) multipliers follow its fire routine, but
the heights that divide the body are authored.

## Rules

- `Weapon` is one player's weapon: magazine, reserve, time between shots and
  reload. Its rounds arrive partway through the reload. An empty magazine
  reloads by itself after the last shot, and firing never interrupts a reload. A burst finishes by
  itself. `STAND_IN_PISTOL` is an authored weapon for tests and for use without
  the sheet.
- `Arsenal` is what one player carries: up to three guns, each with its own
  ammunition, and one in hand. Walking over a carried gun takes its rounds, a
  new gun is taken while there is room, and with three it is swapped for the one
  in hand. A switch lowers one gun and then raises the other; pressing again
  while the first goes down only changes which one follows. Reloads and
  switches take as long as each gun's own arm animations: the times are the
  events in their scripts (`weapon_static::arm_times`). If those cannot be read,
  the game says so and uses authored times. These rules follow
  the original. Next gun is D-pad right on a pad, as in the original's presets,
  and also the top face button; on the keyboard it is the 1 key. Nothing places
  or drops guns in the world yet.
- `Grenades` is the throwing hand and `Frag` a grenade in the world. A spawn
  brings two. The grenade button (G, or a pad's right shoulder) puts the gun
  away; the pin comes out after 0.3 seconds and starts a 3 second fuse, letting
  go throws from 0.6 seconds on, and the gun comes back. Holding on too long
  bursts it in the hand, and a dying player drops one whose pin is out. It flies
  as a small sphere at 19 units a second, or 10 at a target nearer than 4.5, and
  keeps 35% of its speed into a surface and half of its speed along it. A blast
  does 1.5 times full health within 3 units of a player's feet and nothing at 6,
  to its thrower too. One line, from just above the blast to a metre above the
  feet, decides cover. These numbers are the original's. Its spin, and starting
  the flight at the hand instead of the eye, are missing.
- `Sights` raises the gun while aim is held: 0.24 seconds in and 0.2 out, as in
  the original. The view narrows from 49 degrees to the gun's own angle, which
  comes from its row. The easing between them is authored. Reloading, switching
  and falling lower the gun.
- `Accuracy` runs from 0 to 1 and opens or closes the reticle. Running, falling
  and each shot lower it, and standing still brings it back, by the original's
  formula and with the gun's own numbers. Aiming and crouching raise it. A shot
  leaves up to 15.5 degrees x (1 - accuracy) off the aim line, bunched toward
  it. A gun that has rested for its settle time shoots straight even while the
  reticle is still open. The random draws are the host's own, and whether a
  shot's own kick widens it is not known; here it does not.
- `Melee` is a swing with the gun (F, or a pad's left shoulder). It lands between
  0.2 and 0.43 seconds after the press and kills, as in the original. It cancels
  a reload, and a wall stops it. The reach of 1.5 units, the 45 degree angle and
  the 0.7 seconds until the gun fires again are authored.
- `resolve_shot` tests one straight ray against the distance to the level and a
  slice of player bodies (upright capsules). The level wins a tie, so nobody is
  hit through a wall. It reports a `Hit` and never changes health.

## Pickups

`Ground` holds the dropped guns, which every player shares. The rules come from a static reading of the original's pickup
routines.

- A dropped gun is in reach below 1.5 units of distance and of height; the
  one dropped last wins. If the player owns that gun, its rounds go to their reserve up to
  the limit, and it disappears if the attachments match too. Otherwise Use swaps
  it for the gun in hand, which drops with its exact contents.
- A gun placed in a level is granted without a button while fewer than three
  guns are carried. With three, Use swaps. An owned gun gives its rounds once and
  is used up only if its attachments match.
- A death drops only the gun in hand; the others are lost. At most 16 dropped
  guns lie around: another one removes the oldest, and nothing else does.
- Nothing is picked up during a switch. The original also refuses while a
  grenade or gadget is in hand; neither exists here yet.
- `random_fill` gives the ammunition of placed guns that ask for a random fill.

Chosen here, not read: Use needs a fresh press; an owned dropped gun that has
nothing to give stays; a dropped gun is granted to an unarmed player on Use; a
placed copy with other attachments is granted whole while there is room;
and launcher rounds do not exist yet.

In a split-screen match `game/pickups.rs` runs them for both players after the
frame's deaths and spawns. A killed player's gun falls at their feet, drawn as a
small box in both views, and stays until it is taken or the match ends. The
prompt, the notes and the box are authored. Use is E, a pad's bottom face button
or the GameCube's A. Both players spawn with the same two guns, so a
swap is offered only to a player who has already swapped one away. In the Tutorial the
same code offers the guns that `Range27` triggers hold to the first player, and a
[button or door](trigger-adapter.md#in-the-live-level) in reach has Use first.

## In the mission

`apps/goldeneye/src/game/live_weapon.rs` keeps one `LiveWeapon` per player and
steps it after that player's camera is committed:

1. Fire and reload edges come from the held buttons of frames that ran, so a
   skipped frame loses no press. Buttons already down at the start, or after a
   frame without input, do not count as pressed.
2. The shot leaves the eye through the player's `AimPoint`, so it follows every
   aiming style. `AimInput::aspect` is the shape of that player's view. With the
   pointer off the screen, nothing fires.
3. The level distance is the [static line query](world-line-queries.md) over the
   maps of the mission context it is handed, with the grenade line's component
   filter. Characters, moving objects and glass are not tested. If the query
   fails, the shot passes through walls; the frame evidence counts such failures
   and the first one is printed.
4. Aim is the right mouse button or the left trigger. `LiveWeapon::raised` hands
   the zoom to the player's camera and to the next frame's movement, which walks
   at the aiming speed. See [aiming](aiming.md) for how it slows turning.
5. `live_grenades.rs` steps every grenade against the same level lines and gives
   its damage to the match with the frame's shots. Grenades and blasts are drawn
   as plain cubes, which are stand-ins.
6. An orange dot marks each impact for 0.6 seconds, visible through walls.

A match must resolve every player's shot against the same bodies before it
applies damage, so frame order cannot decide a duel.

The Tutorial player starts with item `02000830`, which has no ammunition, so
nothing changes in New Game by default. `play --stand-in-weapon` starts it with
the P99, `--stand-in-weapon=sigmus9`, `=ak47` or `=wolfe44` with another gun, and
`=loadout` with the main gun and sidearm of a new profile's multiplayer loadout
(row `7d09001f` of sheet `14000038` in `0109003c`). Its perks are read (see below); its
equipment is not.

## Numbers from the disc

`weapon_metadata::find_combat_row` reads a gun's row and `game/original_gun.rs`
turns it into a `WeaponSpec`: starting mode, rate of fire, magazine, reserve and
the multiplayer damage by distance. Damage in the sheet counts against a health
of 100; `ge_core::combat` uses fractions of full health. Range is the bullet's
speed times its life. The original's bullets take time to fly; these land at
once.

A shotgun's shell is five bullets that each do the gun's whole damage. One
leaves in each frame, up to the row's `+0x3c` times 0.225 degrees from the
shot's own line, and each turns 45 to 90 degrees further around it. These are
the original's rules; `Pellets` and `Spray` hold them. Which rows are shotguns
is a list, because the mark in the row is not known.

A row with `+0x0f` above zero loads one round at a time. Its reload has a start,
a part for each round and a finish, timed by three arm animations. Once a round
is in, pulling the trigger goes straight to the finish without firing.

A Reflex Sight narrows the aimed view to 0.9 of its angle and an ACOG Scope to
0.78. Both raise accuracy and lower the loss per shot by 3%. A silencer takes
the gun's separate, weaker row. The two sniper rifles and the Thermal Scope show
a scope picture once fully aimed: `LiveWeapon::scoped`.

The MJR-409's rounds fly: `Rocket` moves one straight ahead at the row's speed
and it goes off on the first thing it touches, or vanishes at the end of its
life. A direct hit does the row's damage and the blast adds to it. The blast is
the frag grenade's, but whole only within 2 units.

The fire-mode button (V, or D-pad up) goes through a row's modes. The Grenade
Launcher attachment adds a last one, which fires and reloads by the numbers of
the launcher's own row, from its own rounds. Its grenades fall as they fly and
burst like the rocket.

## Perks

`Perks` holds the loadout perks that change one number, with the original's
factors:

| Perk | Change |
| --- | --- |
| Hi Cap Magazine | Magazine x 1.25, rounded |
| Speed Loader | Reload 1.25 times faster |
| Snap Shot | Both accuracies x 1.1, aimed too |
| Heavy Hitter | Bullet damage dealt x 1.15 |
| Reactive Armor | Bullet and explosion damage taken x 0.85 |
| Bio Booster | All damage taken x 0.9 |
| Light Foot | Every walking speed x 1.1 |

They belong to the player, so a gun picked up gets them and a dropped one loses
them. A death ends them until the next spawn's loadout. All damage of a frame
passes `settle` in `game/loading.rs`, with what caused it, before the match
takes it. Whether a rocket's direct hit counts as a bullet is not known; here it
is an explosion. The row's words that hold perks are found by the prefix of the
perk keys. Mines, flash and smoke grenades, Mine Sweeper and Polarized Contact
Lenses do nothing yet.

## Not done

- Recoil and bullet flight.
- Muzzle flash, and sounds for grenades, melee and fire modes.
- The other firing modes of a gun placed in a level: it keeps its first one.
