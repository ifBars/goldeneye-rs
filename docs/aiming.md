# Aiming with a mouse or gamepad

The original aims with a Wii Remote pointer. A mouse and a stick have no
position on the screen, so the native host offers three aiming styles. The
default, `original`, is the reconstructed behaviour. The other two are
[native extensions](native-extensions.md): off by default and not evidence of
parity.

| Style | Mouse | Gamepad |
| --- | --- | --- |
| `original` | The cursor stands for the pointer; its distance from the centre sets the turn speed | Original dual-analog look, aim point centred |
| `centred` | Ordinary mouse-look, aim point centred | Same as `original` |
| `free` | The aim point moves inside a zone and the view turns at its edge | The aim point leads the turn slightly and the view catches up |

Choose one with `play --aim-style free`, or press F6 in a mission to switch (F7 for player 2).
`--mouse-sensitivity` scales the mouse for `centred` and `free`; at 1 a count
is 0.04 degrees. The choice is saved with the
player's [profile](profiles.md).

## The free-aim rule

`ge_core::input::free_aim` holds the whole rule. Input moves the aim point by an
angle. Whatever leaves the zone turns the view instead, and recentring moves
offset into the view. View plus offset always moves by exactly the input, so
neither the zone nor recentring moves a shot. A zone of zero is `centred`.

| | Zone (half-extents) | Recentring | Input |
| --- | --- | --- | --- |
| Mouse | 8 x 5 degrees | None: the view holds still while the hand does | Raw motion, a distance |
| Stick | 4 x 2.5 degrees | 8 per second | The original smoothed look pair and turn rates, a speed |

These sizes are authored starting points, not original values. They have not
been tuned by hand in the game. For comparison, the original pointer turns the
view only beyond 40% of the half-width and 50% of the half-height
(`TurnSettings` fields 0 and 1).

The original pitch limit stays. At the limit the aim point can still cross its
zone.

## Host details

- `centred` and `free` hold and hide the cursor while a mission is on screen.
  Leaving the mission or the window releases it. Hidden and bounded probes never
  hold it.
- Mouse motion crosses to the mission worker as a running total, so skipped
  frame requests lose nothing.
- The gait and view bob see at most the original top turn rate; a mouse can turn
  faster.
- `frame::Receipt::aim` carries the aim point beside the camera. `AimPoint` is a
  screen fraction (the original pointer) or yaw and pitch from the camera.
  `AimPoint::on_screen` projects it for the window. A plain dot marks it in
  `centred` and `free` until the original reticle is drawn.

## Two players

`gameplay_input::local_players` gives each local player a device, an aiming style
and a mouse sensitivity. One player follows the last device used. With two, a
device stays with its player:

- Player 1 starts on the keyboard and mouse. The first pad used becomes player 2.
- A second pad takes player 1 over from the keyboard.
- An unplugged pad leaves its player without input until a free device is used.

The mouse aims for one player only, and the original pointer is measured inside
that player's view. F6 changes player 1's style and F7 player 2's. The window
still asks for one player until split screen is connected.

## Not done

- Firing, and holding aim. When aim is bound, the intended behaviour is to
  shrink the zone to zero, so aimed shots are centred.
- Turning the first-person weapon towards the aim point.
- Aim assist for sticks. The original rule is in `ge_core::input::assist`.
- A settings-menu entry for mouse speed, and saved or per-device sensitivity.
