# Player actions and look input

This page describes the pure rules in `crates/ge-core/src/input` that turn one
input channel into a player's action words and look vector. None of them is
wired into live play. They take channel state from the input translation
(`ChannelState`) and supply data for the player command. The actor and camera
consume that data.

## Manager defaults

- Axis remap: the input manager constructor writes the identity table
  (`DEFAULT_AXIS_REMAP = [0, 1, 2, 3]`).
- Classic-allowed: KPAD initialisation sets the flag (`CLASSIC_ALLOWED_DEFAULT
  = true`). `RemoteFrameContext::default()` keeps it cleared for tests. A
  caller that models the manager must pass `true` explicitly.

## Device class and the dual-analog flag

The player's dual-analog flag is set on a GameCube channel (4..7). On a Wii
channel it is set when the attached device is a Classic Controller. A change
to the flag requests a smoothing reset (`LookState::reset_smoothing`). Preset
selection and binding tables key on the same order:

1. GameCube channel
2. otherwise the dual-analog flag (Classic)
3. otherwise Remote

Deciding whether a player uses its GameCube channel takes manager and session
checks. Those checks are not modelled, so the caller passes `gamecube_channel`.

## Preset selection

`select_preset(device, indices, restricted)` returns a key `0x7c3000NN` plus
two raw flag bytes. The meaning of those flags is not resolved. The profile
starts with the Classic index at 4 and every other index at 0. The resulting
defaults are:

| Device | Default key |
|---|---|
| Remote | `0x7c300002` |
| Classic | `0x7c300011` (flag A set) |
| GameCube | `0x7c300017` |

`restricted` is a mode predicate whose owner has not been identified. The
caller must supply it.

Preset rows are `0x60` bytes: a key, then 23 binding words. They come from
spreadsheet resource `0x01090001`, sheet `0x1400004d`, group 0. `PresetTable`
sorts rows by key and finds a row by exact key.

## Action words

`map_actions(row, edges, context)` reads channel word 0 (pressed, held,
released) through the preset row:

- **Normal mode:** 18 row slots drive 17 action bits. Offsets `0x1c` and
  `0x24` both drive `0x800`. See `NORMAL_SLOTS`.
- **Restricted mode:** four slots (`RESTRICTED_SLOTS`).

Each binding hash resolves through `resolve_binding(table, hash)`:

- **Button:** the binding names a main mask, a `required` mask and a
  `forbidden` mask. If the held word satisfies both modifier masks, the main
  mask passes the pressed, held and released edges through to the slot's bit.
- **Gesture** (`0x7a000029`, `0x7a00002a`): the binding tests the pressed
  word's high byte with mask `0x06000000` or `0x30000000`. The profile
  handedness byte swaps the two masks. A match sets the bit in both pressed
  and held. The original also sets a player scalar on some matches; that side
  effect is not modelled.
- **Tilt** (`0x7a000031`): the bit is set when either of the manager's two
  motion values exceeds 0.2. If the caller passes no motion values, the bit is
  reported in `unresolved`.
- **Unmapped:** a hash the selected table has no case for contributes nothing.
  It is listed in `unmapped`.

`command_actions` applies the command builder's post-processing:

- If bit `0x8000` or `0x10000` is set, it also sets `0x20000`. This applies to
  pressed and to held.
- Bit `0x40000` comes from an unresolved helper, so it is always listed in
  `unresolved`.

Released actions are not stored in the command.

Gameplay names (fire, aim, reload, …) are not assigned. The actor dispatcher
acts on these bits only when both the pressed and held bits are set:

- `0x8`, `0x80`, `0x100`, `0x200`, `0x400`, `0x800` and `0x4000` each go to a
  distinct actor routine.
- `0x200` and `0x4000` call the same routine with `+1` and `-1`.

Two bits are also read from the held word alone:

- `0x40` is compared with an actor aim byte.
- `0x10` is passed to another actor routine.

These are observations of consumers, not names.

## Look reader (camera contract)

`read_look(inputs, state, tuning)` produces one `LookFrame` per frame, or
`LookOutcome::NoActor` when the player has no actor.

**Inputs**

- `axes`: `GetAxis(0..=3)` in stored form `[s1x, -s1y, s2x, -s2y]`.
- Held word 0, for the R-modifier gate.
- The preset key.
- The flags and bytes described below.
- The layout from `resolve_look_layout`.

**Steps, in source order**

1. Build sticks with y up.
2. With preset `0x7c30001e` and R held, zero stick 2.
3. Keep a raw copy of stick 2. Without dual-analog, zero stick 2 for look.
4. Select look by layout. In pointer aim mode 2, with the player actor aiming,
   use stick 1 instead.
5. Apply invert-Y.
6. For the player actor only, apply a per-axis dead zone to look and to raw
   stick 2:
   `sign(v) * (clamp(|v|, 0.12, 1.0) - 0.12) / 0.88`.
7. Choose the cursor:
   - **Pointer mode:** `read_look` reports the cursor and two command bytes
     as `None`. `read_look_with_pointer` runs the pointer filter instead (see
     `player-command.md`).
   - **Dual-analog with the stick-cursor view byte:** the cursor moves by
     `0.1 * (s2x, -s2y)` and is clamped to `[0, 1]`.
   - **Dual-analog otherwise:** the player cursor resets to `(0.5, 0.5)`. The
     command cursor carries the unsmoothed look vector, and
     `cursor_is_position` is false.
8. In pointer aim mode 2, a position cursor is centred and marked inactive.
9. Smooth when dual-analog is set, the cursor is not a position and no reset
   is pending:
   `look = new + (old - new) * 0.5^(10 * dt * scale * 4.5)`,
   with `dt = 1/60` and `scale = 1`. Otherwise store the new look directly.
   The reset request is cleared either way.

**Output units**

- `LookFrame::look` is the command look vector:
  - x is positive to the right and y is positive up.
  - Each component lies in -1..1 after the dead zone. A non-player actor skips
    the dead zone, so its components are raw stick values.
  - The vector is dimensionless. It is not an angle or a per-frame delta.
- The command stores look at offset `+0x20`, and the actor copies it to
  `+0x518`/`+0x51c`.
- `cursor` is in screen space: 0..1, with y down.

**Turning look into angles**

The actor turns look into angles. `step_pitch` reproduces the pitch arithmetic
of the direct-integration branch:

```
pitch += gate * (actor_scale * (7.5 * (-look_y * rate_y)))
wrap with fmod(., 2pi) when |pitch| >= pi   // 2pi is the widened f32 value
clamp: >= upper -> upper, else <= lower -> lower
```

- A positive look y decreases the stored pitch.
- The actor helpers supply `rate_y`, `actor_scale`, `gate` and both limits,
  and the caller must pass them in. They are not defaulted.

`yaw_input` returns `gate * look_x * 7.5 + actor_bias * 7.5`. The yaw helper
`8010c420` and the rate pair are now reconstructed as `yaw_step` and
`turn_rate` (see `player-command.md`); the result is a yaw rate at actor
`+0x97c`, not an angle. Its integration into the actor yaw is not read.

## Unresolved

`player-command.md` now covers the move reader, the pointer filter, turn
settings, the yaw helper and graded action identities.

- Runtime confirmation of action identities; melee and pause bits.
- The restricted-mode predicate owner.
- The consumers of preset flags A and B.
- The `0x40000` helper.
- The pointer filter's extrapolation helper.
- The pitch limits and the global turn sets.
- The producer of the gesture high byte.
- The host `powf`/`%` versus the original routines: bit parity is unverified.
