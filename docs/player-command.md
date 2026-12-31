# Player command, pointer and turn rules

This page covers the rules in `crates/ge-core/src/input` that complete the
per-frame player command and the actor's turn inputs. It continues
`player-actions.md`. Nothing here is wired into live play, and nothing is
runtime-verified: every claim below comes from static reading of the SJBE52
revision 0 image and synthetic tests.

## The command record

The controller generator `801ca8b0` fills one 0x40-byte command per player per
frame. `PlayerCommand::build` assembles the same fields from the readers:

| Offset | Field | Source |
|---|---|---|
| `+0x08` | raw move | `read_move` |
| `+0x10` | smoothed move | `read_move` |
| `+0x18` | cursor | `read_look` / `read_look_with_pointer` |
| `+0x20` | look | `read_look` |
| `+0x28` | scalar | `801ca110`, not reconstructed |
| `+0x2c` | step | actor definition `+0xdc`, caller supplies |
| `+0x30` | cursor active | look reader or pointer filter |
| `+0x31` | cursor is a position | look reader |
| `+0x32` | pointer auto-centred | pointer filter |
| `+0x34`, `+0x38` | pressed, held actions | `command_actions` |
| `+0x3c` | word | `801ca550`, not reconstructed |

Unknown fields stay `None`. `intake_command()` returns the
`movement::stick::Command` record only when every field is known, and
otherwise lists the missing fields. Action bit `0x40000` is always unresolved,
so today it always fails. `stick_pairs()` returns the four stick pairs, which
are the only fields the actor's polar intake reads. It fails only while the
cursor is pending.

## Move reader (`801c8940`)

`read_move` mirrors the look reader:

1. Build both sticks with y up.
2. With preset `0x7c30001e` and R held, zero stick 2. Without dual-analog,
   zero stick 2.
3. Select the move pair by layout. It takes the stick that look does not
   use: layout 0 moves with stick 1, layout 1 with stick 2, layout 2 with
   `(s2x, s1y)` and layout 3 with `(s1x, s2y)`.
4. In pointer aim mode 2 with the player actor aiming, the move pair is zero.
5. On dual-analog play with the player actor, apply the per-axis dead zone
   with bounds `(0.15, 1.0)`. The look dead zone is `(0.12, 1.0)`.
6. Smooth into player `+0x40/+0x44`:
   `new + (old - new) * 0.25^(10 * dt * scale)`. Unlike look, there is no
   reset request.

The raw pair is the command's `+0x08` and the smoothed pair is `+0x10`.

## Pointer filter (`801c9a90`)

On the pointer path (dual-analog clear) the look reader calls the filter.
`read_look_with_pointer` runs `filter_pointer` there. The filter needs the
player's current cursor, so it does not run when `LookState::cursor` is
`None`.

1. Take the manager pointer when its valid byte is set. Otherwise take the
   last pointer (`+0x58`).
2. Clamp each axis to `[0, 1]`, testing the upper bound first.
3. Smooth toward it from the cursor using field 8 of the actor's turn
   settings: `cursor + s * (p - cursor)`.
4. Compute the step `dt * scale`. When the scale lies strictly between 0
   and 1, divide it back out.
5. Idle timer `+0x7c`: without a pointer and with auto-centre enabled, add
   the step. Reaching the profile limit (default 0.25 s) clamps the timer and
   sets the auto-centred byte. Otherwise the timer resets to 0.
6. Gesture timer `+0x80`: count down to 0.
7. With a valid pointer, store the smoothed pointer and shift the previous
   one. Otherwise, when the idle timer is not positive, the original calls
   an extrapolation helper (`80190da0`). That helper is not reconstructed,
   and the caller reports its result as `Extrapolation`. `Pending` stops the
   filter after the timer writes.
8. Blend:
   - **Auto-centred:** the weight `+0x110` falls over 2 s. The cursor is
     `0.5 + (1 - sqrt(1 - w)) * (target - 0.5)`.
   - **Gesture timer running:** the weight falls over 0.3 s, using a linear
     ease.
   - **Otherwise:** the weight rises over 0.3 s, and the cursor moves from
     the held cursor toward the smoothed pointer.

The return value becomes command `+0x30` and the out byte becomes `+0x32`.
In pointer aim mode 2 the look reader then centres the cursor and clears
`+0x30`.

The action mapper's gesture binding can set the gesture timer to 1.0. That
side effect is still not modelled, so callers set `PointerState::gesture_hold`
themselves.

## Turn settings (`8012a570`, actor virtual `+0x1d4`)

The record holds nine floats and a byte. Fields 6 and 7 are the turn rate
pair, and field 8 is the pointer smoothing. `turn_settings` selects in source
order:

- **Aiming (`+0xd00`):**
  - If `8014c220` holds, use a global set.
  - Otherwise use the player's aimed set, or the aimed fallback constants.
    Fields 6 and 7 are then scaled by the zoom mapping of actor `+0x71c`
    through global ranges.
- **Not aiming, pointer aim mode 2:** use a second global set.
- **Not aiming, otherwise:** use the player's unaimed set, or the unaimed
  fallback.
- **Override:** unless actor virtual `+0x144` holds, pointer mode 1 (not
  aiming) or mode 2 rewrites fields 1, 3, 5 and 7. `80107b00` exempts the
  actor from this rewrite.

`ProfileControlFloats` keeps profile floats `0xec..=0x148`. The unaimed and
aimed sets copy their documented offsets. Dual-analog play takes rate pair
`0x104/0x108` (unaimed) or `0x12c/0x130` (aimed). New-profile values equal
the fallback constants when dual-analog is off.

Several inputs come from routines or globals that are not reconstructed. The
global sets, the zoom ranges and the predicates `8014c220`, `+0x144` and
`80107b00` are all caller-supplied `Option`s. The provider returns
`TurnSettingsPending` only when its rule reaches a missing one.

## Yaw rate (`8010c420` inside `8010c880`)

`turn_rate` scales fields 6 and 7 by `(0.4125, 0.5225)` when look-lock
`+0xf58` is clear or the pointer aim mode is 2. Otherwise both rates are
zero.

`yaw_step(yaw_input, rate, weight, inputs)` runs the helper:

- **Gates:** two actor predicates must hold; when either fails, nothing is
  touched.
- **Target band:** with a target (`+0xd80`, `+0xd84`), take the horizontal
  distance. The target is in band at 5.5 to 25 units.
- **Assist:** while in band, aiming and with strength `+0x564` positive, the
  helper steers yaw toward the target. The turn limit runs from 20 degrees
  (near) to 1 degree (far), is multiplied by `+0x578 * +0x564`, is capped at
  the remaining angle and is divided by `+0x578`.
- **Weight:** `+0xef4` approaches 1 while in band and 0 otherwise, at
  8 per second. Both rates are scaled by `1 + w * (f - 1)`, with
  `f = 0.65` aiming and `0.4` otherwise.

The turn update then drops an assist whose sign opposes a non-negligible
yaw input, and in that case uses the unscaled rate. It stores
`yaw_rate = yaw_input * rate_x + assist` at `+0x97c`. Pitch uses the
helper's scaled `rate_y`, and its `actor_scale` is the same `+0x578`.

The distance uses the host square root, while the original uses a
reciprocal-root estimate plus one Newton step. Angles use host `atan2` and
`fmod`. Bit parity is unverified for both.

## Action identities

`ACTION_IDENTITIES` names action bits by what their consumers do. Each
identity carries an evidence grade, and the grade never claims more than the
evidence supports:

| Action | Bit | Evidence | Basis |
|---|---|---|---|
| Fire | `0x10` | candidate (see below) | held bit drives `8014ce10(actor, 0x10)`, which also calls the `0x800` routine |
| Aim | `0x40` | consumer | held bit compared with aim byte `+0xd00`, which selects aimed turn settings |
| Crouch | `0x20` | candidate | `8010ff60` toggles stance byte `+0xc54` (turn gain, camera bob) |
| Reload | `0x800` | candidate | `8014dae0`, reached from this bit and from the fire routine |
| Use | `0x4` | candidate | held bit tested by many distinct object routines |
| Next weapon | `0x200` | consumer | `8014f490(+1)` writes requested slot `+0xc97` |
| Previous weapon | `0x4000` | consumer | `8014f490(-1)` writes requested slot `+0xc97` |
| Melee | none | unresolved | no consumer found |
| Pause | none | unresolved | no action bit found; HOME is handled by the input manager |

A later static read of the executable and the preset sheet confirmed fire,
crouch, reload and use. Fire and use read the held word; reload and crouch need
pressed and held together. `0x8` switches to the item in slot `+0xc99` and
`0x400` picks the next stocked item for that slot. The default presets bind:

| Action | Remote `7c300002` | Classic `7c300011` | GameCube `7c300017` |
|---|---|---|---|
| Fire | B | ZR | R |
| Aim | Z | ZL | L |
| Use | A | B | A |
| Crouch | C | A | X |
| Reload | Minus | Y | B |
| Throw grenade (`0x8`) | Plus | R | Y |
| Next weapon | D-pad down | D-pad right | D-pad right |
| Change fire mode (`0x80`) | D-pad up | D-pad up | D-pad up |
| Melee (`0x1000`) | second gesture | L | Z+B |

The GameCube face buttons count only while Z is up. `ACTION_IDENTITIES` keeps its
old grades until the presets drive live actions.

`ActionIdentity::read` reports `Pending` for a bit the command lists as
unresolved and `Unassigned` for an action without a bit.

## Control layouts for host backends

`ControlLayout` (`RemoteNunchuk`, `Classic`, `GameCube`) is host-agnostic.
For each layout it gives:

- the preset device;
- the dual-analog and GameCube-channel flags;
- the binding table;
- the new-profile default preset: `0x7c300002`, `0x7c300011` and
  `0x7c300017`;
- `physical_buttons()`: each button's raw bit in the device record (KPAD
  core, KPAD Classic or PAD) and the internal button the reader produces.

A host backend fills `RemoteStatus`, `ClassicStatus` or `GameCubeStatus` with
those raw bits and stick values, then runs the existing channel reader.

`slot_bindings` and `action_bindings` show which binding drives each action
slot of a preset row, for prompts or configuration screens.

## Still unresolved

- `801ca110` (`+0x28`) and `801ca550` (`+0x3c`).
- The `0x40000` helper `801c8760`.
- The extrapolation helper `80190da0`.
- The gesture-timer side effect in the action mapper.
- The global turn sets, the zoom ranges and their writers.
- The aim-assist gates `80107960` and `8014c010`.
- Actor `+0x578` (treated as a frame step) and `+0x564`.
- Integration of `+0x97c` into the actor yaw.
- Melee and pause identities.
- Runtime confirmation of any identity.
