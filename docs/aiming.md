# Aiming with a mouse or gamepad

The original aims with a Wii Remote pointer. A mouse and a stick have no
position on the screen, so the native host offers two aiming styles. The
default, `original`, is the reconstructed behaviour. `centred` is a
[native extension](native-extensions.md): off by default and not evidence of
parity.

| Style | Mouse | Gamepad |
| --- | --- | --- |
| `original` | The cursor stands for the pointer; its distance from the centre sets the turn speed | Original dual-analog look, aim point centred |
| `centred` | Ordinary mouse-look, aim point centred | Same as `original` |

Choose one with `play --aim-style centred`, or press F6 in a mission to switch (F7 for player 2).
`--mouse-sensitivity` scales the mouse for `centred`; at 1 a count
is 0.04 degrees. The choice is saved with the
player's [profile](profiles.md).
The two styles behave the same on a gamepad.

`centred` turns the view by exactly the mouse motion and keeps the original
pitch limit. A third style, where the aim point moved before the view did, was
tried and removed: the maintainer did not like how it felt.

## Host details

- `centred` holds and hides the cursor while a mission is on screen.
  Leaving the mission or the window releases it. Hidden and bounded probes never
  hold it.
- Mouse motion crosses to the mission worker as a running total, so skipped
  frame requests lose nothing.
- The gait and view bob see at most the original top turn rate; a mouse can turn
  faster.
- `frame::Receipt::aim` carries the aim point beside the camera. `AimPoint` is a
  screen fraction (the original pointer) or yaw and pitch from the camera.
  `AimPoint::on_screen` projects it for the window. A native
  [reticle](tutorial-hud.md#reticle-ammunition-and-health) marks it in every
  style; it is not the original art.

## Aiming down the sights

While the gun is raised, a mouse and the original pointer turn slower by the
ratio of the narrowed view to the ordinary one (`AimInput::sights`), so a target
crosses the screen at the same speed. This is a native stand-in. The original
pointer keeps its position; only the turning it causes is scaled. A stick has
the original's own aimed speeds instead.

## Gamepad sticks

`game/stick_aim.rs` turns the view with the original rules, in both styles:

- The look stick has a dead zone of 0.12 on each axis and no response curve.
  The remaining difference halves about every 22 ms.
- `StickSettings` holds each player's speeds, sideways then up and down: 0.75
  and 0.3 from the hip, 0.525 and 0.2 aimed. At full stick that is 133 and 67
  degrees per second. The aimed speeds are also multiplied by 0.78 at a view of
  38 degrees or wider, falling evenly to 0.35 at 15, so they are at most 73 and
  35 degrees per second. It also holds invert and the aim
  assist switch, which starts on.
- **Aim assist slows turning** to 40% from the hip and 65% aimed, fading over
  0.125 s, while the aim is on an enemy 5.5 to 25 units away along the ground.
- **It pulls the view sideways** towards that enemy only while the player aims
  down the sights and pushes the move stick: 20 degrees per second at 5.5 units
  down to 1 at 25, times the push. Turning against the pull stops it, and the
  sideways slowdown, for that frame.

`ge_core::combat::assist_target` picks the enemy: the nearest living one the
level does not hide whose body the aim line meets, or misses by at most 0.0028 of
the distance (3 cm at 10 units). It needs a gun in hand that is not reloading or
being switched. The numbers are the original's; the body is the stand-in capsule
that shots use.

## Hidden checks

These need `--hidden --mute --frames`, and split screen chosen with
`--menu-inputs`:

- `--dev-versus-duel --dev-duel-pad on` gives the first player a gamepad that
  aims, fires and sidesteps across the target without touching the look stick,
  about 8 units away. The movement report counts `assist_slow_frames` and
  `assist_pull_frames`, and `assist_checks` counts what each frame's check met
  first: no gun, aim off the body, hidden, out of range, or all met. With `off`
  all stay zero and the view never turns.
- `--dev-gameplay-input 60:mouse:9000,9000` with the original style pushes the
  held pointer to the bottom right corner of its half. In the movement report
  `last_cursor` ends near `[1, 1]`, the corner of that half, `turn_frames` rises
  and `pitch` is positive (down).

## Two players

`gameplay_input::local_players` gives each local player a device, an aiming style
and a mouse sensitivity. One player follows the last device used. With two, a
device stays with its player:

- Player 1 starts on the keyboard and mouse. The first pad used becomes player 2.
- A second pad takes player 1 over from the keyboard.
- An unplugged pad leaves its player without input until a free device is used.

The mouse aims for one player only, and the original pointer is measured inside
that player's view. With two players the window holds the mouse in both styles.
In `original` the mouse then moves a pointer that stops at the edges of its
player's half, marked by the reticle. `--mouse-sensitivity`
scales it; at 1 a count is one pixel. If the system refuses to hold the mouse,
the ordinary cursor is used. F6 changes player 1's style and F7 player 2's.

## Not done

- Turning the first-person weapon towards the aim point.
- A settings-menu entry for mouse speed, and saved or per-device sensitivity.
