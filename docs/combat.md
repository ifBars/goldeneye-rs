# Stand-in combat

`ge_core::combat` lets players shoot each other before the original weapon code
is reconstructed. It is a [native extension](native-extensions.md), not evidence
of parity. The original fire (`8014ce10`) and reload (`8014dae0`) routines have
not been bound, so the pistol's numbers, the reload timing and the body size are
authored. The fire and reload buttons follow the original's default presets (see
[player command](player-command.md)). The shape of the damage falloff and the
head (2.1), torso (1.0) and limb (0.9) multipliers follow its fire routine, but
the heights that divide the body are authored.

## Rules

- `Weapon` is one player's weapon: magazine, reserve, time between shots and
  reload. An empty magazine reloads on the next trigger pull, and firing never
  interrupts a reload. `STAND_IN_PISTOL` is the only weapon.
- `resolve_shot` tests one straight ray against the distance to the level and a
  slice of player bodies (upright capsules). The level wins a tie, so nobody is
  hit through a wall. It reports a `Hit` and never changes health.

## Pickups

`Loadout` is what one player carries, and `Ground` holds the dropped guns every
player shares. The rules come from a static reading of the original's pickup
routines and are not connected to the mission yet.

- A dropped gun is in reach below 1.5 units of distance and of height; the
  nearest wins. If the player owns that gun, its rounds go to their reserve up to
  the limit, and it disappears if the attachments match too. Otherwise Use swaps
  it for the gun in hand, which drops with its exact contents.
- A gun placed in a level is granted without a button while fewer than three
  guns are carried. With three, Use swaps. An owned gun gives its rounds once and
  is used up only if its attachments match.
- With a gadget in hand, the next real gun is the one given up. Gadgets and
  grenades do not count towards the three.
- `random_fill` gives the ammunition of placed guns that ask for a random fill.

Chosen here, not read: Use needs a fresh press; an owned dropped gun that has
nothing to give stays; a dropped gun is granted to an unarmed player on Use; a
placed copy with other attachments is granted whole while a slot is free;
launcher rounds are never pooled; and at most 32 guns lie on the ground.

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
4. An orange dot marks each impact for 0.6 seconds, visible through walls.

A match must resolve every player's shot against the same bodies before it
applies damage, so frame order cannot decide a duel.

The Tutorial player starts with item `02000830`, which has no ammunition, so
nothing changes in New Game by default. `play --stand-in-weapon` starts it with
the pistol.

## Not done

- The original weapon rows, spread, recoil, damage zones and sounds.
- Weapon switching and grenades. Pickups have rules but no live connection.
- A weapon model, muzzle flash and the ammunition display.
