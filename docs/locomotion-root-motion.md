# Locomotion root motion

`ge_core::animation::rotation` and `ge_core::animation::root_motion` hold the
rotation helpers and the root-motion sampler that the player locomotion commit
(`docs/player-movement.md`) consumes. Both are pure and unwired. Evidence is
static SJBE52 revision-zero disassembly; synthetic unit tests are the only
claims. No reference trajectory or runtime capture has been compared.

## Rotation helpers

| Source | Rust | Notes |
|---|---|---|
| `80299050` scalar sine/cosine | `rotation::sin_cos` | Same constants and sign logic as the lane form in `802a54d0`. Quadrants above 2^22 and nonfinite angles are explicit errors. |
| `802a54d0` order 4 (`802a5a14`) | `rotation::euler_order4_matrix` | Column-major Ry·Rx·Rz. Lane w is not read. Exact-zero lanes keep the source construction. |
| `802a9ef0` order 4 | `rotation::euler_order4_quaternion` | Half-angle sine/cosine, then qy·qx·qz with unfused products. |
| `8036da60` | `rotation::quaternion_euler_order4` | Its own quaternion matrix (not `802a5360`), then `80341460` case 4: x = asin(−m9) clamped to ±π/2, y = atan2(m8, m10), z = atan2(m1, m5). The gimbal branches at m9 ≥ 1 (or NaN) and m9 ≤ −1 set z to zero. |
| `802aa430` | `rotation::interpolate` | Linear weights when 1 − abs(dot) ≤ 1e-7, otherwise a polynomial arc cosine and sine with one refined reciprocal square root. Only the first weight takes the dot sign. |
| `80340800` | `navigation::angle_difference` (shared) | Already reconstructed for actor targeting. |

Host `asin`/`atan2` and the host reciprocal-square-root seed are provisional
below the last few ulps.

## Sampler `80307aa0`

Channels 0–2 request one selector (2, 1 or 3) with flag 0x80. They return the
slot-blend record directly. Channel 3 requests selectors (2, 3). Channels 4 and
5 request (1, 2), and channel 5 adds flag 0x40. Other channels return the
identity record and result 8.

For the paired channels:

1. Translation is the second record minus the first, in four lanes.
2. When every rotation lane differs by less than 0.001, the rotation is the
   identity. Otherwise, with flag 1, both rotations go to Euler order four. The
   per-axis angle differences (z, then y, then x) are rebuilt as an order-four
   quaternion. Without flag 1, the result is second ⊗ conj(first).
3. Flag 4 and animator byte +0x8c bit 2 scale the translation by +0xe8.
4. Flag 2 rotates the translation by the inverse of the reference record. The
   reference is the first record for channel 3 and the second for channels 4
   and 5. This is skipped when the reference is within 0.001 of the identity.
   The matrix is `802a5360`, followed by the column product.

The locomotion caller `80101dc0` passes flags 3, so it uses Euler differences
and local-frame translation.

## Slot blend `80307790`

Every requested record starts as zero translation and identity rotation. Active
physical slots (animator +0x130) are visited in order. A slot is skipped when
its weight is below 0.001, its first bone-mask word lacks bit 0, or its head is
NULL. The first visited slot's head writes the records directly. A result of 8
leaves the next slot to act as first. Each later slot samples into a temporary,
and unless it returns 8, each record is blended with that slot's weight: a
fused translation lerp, then `802aa430`. The return value is the last
first-writer byte, or 8.

## Not reconstructed

Node virtual +0x30 is behind `root_motion::NodeSampler`. The base node
(`800eb1a0`) returns 8. The script node (`80322e70`) is not reconstructed.
Static reading shows the following:

- It resolves the clip through the record cache (`802ecd80`). With no clip it
  returns 4, and with no resolved body it returns 8.
- Selector 2 reads the current frame position. Selector 3 reads current plus
  a step, and selector 1 reads current minus a step. Selector 1 yields the
  identity when that position is negative.
- The step is animator +0x108 times the clip's frame-rate byte (+0xc), divided
  by an integer global. Unless flag 0x80 is set, it is also scaled by a float
  global. Both global runtime values are unaudited.
- A looping child with flag 0x40 advances the selector by one.
- The frame decode and interpolation calls (`802e1260`, `802e0730`,
  `802e15e0`, `802e0fd0`, `802aa430`) are not tied to the existing frame
  module.

These step semantics are unverified until the full routine is reconstructed.
Walk and run speeds remain clip data advanced at that step, not code constants.
