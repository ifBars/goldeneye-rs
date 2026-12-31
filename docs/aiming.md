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

While the gun is raised, every style turns slower by the ratio of the narrowed
view to the ordinary one (`AimInput::sights`), so a target crosses the screen at
the same speed. This is a native stand-in: the original has its own set of aimed
turn rates, which is not bound. The original pointer keeps its position; only
the turning it causes is scaled.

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
- Aim assist for sticks. The original rule is in `ge_core::input::assist`.
- A settings-menu entry for mouse speed, and saved or per-device sensitivity.
