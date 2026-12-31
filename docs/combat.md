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
  the original; the switch button (the 1 key, a pad's top face button) is
  authored. Nothing
  places or drops guns in the world yet.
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
5. An orange dot marks each impact for 0.6 seconds, visible through walls.

A match must resolve every player's shot against the same bodies before it
applies damage, so frame order cannot decide a duel.

The Tutorial player starts with item `02000830`, which has no ammunition, so
nothing changes in New Game by default. `play --stand-in-weapon` starts it with
the P99, `--stand-in-weapon=sigmus9`, `=ak47` or `=wolfe44` with another gun, and
`=loadout` with the main gun and sidearm of a new profile's multiplayer loadout
(row `7d09001f` of sheet `14000038` in `0109003c`). Perks and equipment in that
row are not read. Attachments are kept on the gun but change nothing yet.

## Numbers from the disc

`weapon_metadata::find_combat_row` reads a gun's row and `game/original_gun.rs`
turns it into a `WeaponSpec`: starting mode, rate of fire, magazine, reserve and
the multiplayer damage by distance. Damage in the sheet counts against a health
of 100; `ge_core::combat` uses fractions of full health. Range is the bullet's
speed times its life. The original's bullets take time to fly; these land at
once.

## Not done

- Reload times, spread and its change while aiming, recoil, bullet flight, damage zones and sounds.
- Shotguns, whose pellets and single-round loading are not handled, and
  launchers, which are refused.
- Pickups in the world, dropped guns and grenades.
- A model for each gun (every gun looks like the [pistol](split-screen.md#characters)) and muzzle flash.
