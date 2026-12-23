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

## Input and animator parameters

`movement::locomotion` reconstructs the pure parameter path feeding this
sampler. Move amount +0x99c does not have one universal child-coordinate
binding: `801314b0` writes it to FP slot one, while `80132340` uses it as the TP
slot-two/three weights. TP script child coordinates receive direction +0x9a4.
Secondary action history +0x710 independently gates lateral coordinate +0x9a0
on slots zero and one. Root-motion channel selection reads primary mode +0x70c,
not +0x710. See [player movement](player-movement.md) for the equations and
mode pairs.

## Slot blend `80307790`

Every requested record starts as zero translation and identity rotation. Active
physical slots (animator +0x130) are visited in order. A slot is skipped when
its weight is below 0.001, its first bone-mask word lacks bit 0, or its head is
NULL. The first visited slot's head writes the records directly. A result of 8
leaves the next slot to act as first. Each later slot samples into a temporary,
and unless it returns 8, each record is blended with that slot's weight: a
fused translation lerp, then `802aa430`. The return value is the last
first-writer byte, or 8.

## Script node `80322e70`

`root_motion::script` reconstructs node virtual +0x30 for the script vtables
(`80591d40`, `80591d7c`). `script::Sampler` adapts it to `NodeSampler`: base
nodes (`800eb1a0`) return 8, and any other class (`80591e00` → `80329230`)
pauses. Every requested record starts as the identity, before any gate.

- A NULL child descriptor (+0x0c → +0x24) returns 4 with identity records.
- Clip selection is `clip::select_lazy` (`80322d00`). It reads the child +0x60
  pointee and the request byte (animator +0x135, bit 4). A fraction above
  0.001 samples two clips and blends them: a fused translation lerp, then
  `802aa430`. A NULL clip body returns 8.
- Format: request flags & 0x7f00 when 0x8000 is set, else child +0x72 (with
  child flag 0x100), else body +0x10. A zero format writes identity records.
- Span: record +0x1a − +0x18, or the body frame count when they are equal.
  Current = clamp(child +0x28, 0, 1) × span, snapped to the half-frame grid
  when `fmod(current, 0.5)` is below 0.01 or above 0.49.
- Step = animator +0x108 × (body frame-rate byte ÷ `806e9e38`). The divisor is
  60 and nothing stores it. Unless flag 0x80 is set, the step is also scaled by
  `806e9e74`. `802cada0(rate)` stores 60 ÷ rate × time scale there, and
  `802cae70` rescales it. During the player update, `80104810` overrides it
  with `player+0x578 × 60`, and `80104860` restores it. The non-looping limit
  is last − unscaled step. Selector 3 resets that limit to last.
- Selector 3 samples current + step and selector 1 samples current − step,
  clamped at zero. Selector 2 samples current. A looping child (+0x20 bit 0)
  with flag 0x40 shifts each selector up by one. A non-looping child clamps
  the position to the last frame or the limit.
- Frames up to the last frame use `802e1260`. Integer frames use `802e0fd0`,
  which is `frame::decode` restricted to bone 0, plus the root bias. A body
  +0x38 bit 0 makes frame zero use stored component 0. Fractional frames lerp
  frames i and i+1 when the host reports the cached chunk pair. When the host
  reports that pair absent, `frame::decode_fractional` reconstructs the separate
  `8029ca30` path: one ordered scalar-stream traversal evaluates both adjacent
  frames, translation uses an unfused lerp, both endpoint quaternions are built,
  and `802aa430` interpolates them before the caller adds root bias.
- Looping positions in (last, end) lerp the stored end record (`802e0730`)
  toward the last frame by end − position. At or beyond the end, the position
  wraps by `fmod` and gains the delta between the end record and frame 0. The
  delta is applied max(1, trunc(f − trunc f)) times, which is once for every
  finite position.
- `802e15e0` keeps or clears translation lanes (0x100/0x200/0x400) and Euler
  order-four axes (0x800/0x1000/0x2000). The order comes from the table at
  `806e9e90`, and orders other than four pause. Bit 0x4000 pauses unless body
  component 1 is known absent (`802e0820` is not read).
- The tail clears translation w. Child flag 0x1000 negates translation x and
  rotation y and z.

These paths pause explicitly: negative `start + position` (the `80323950`
path), unknown chunk state, an unknown tick scale or child format, a root bone
without a translation channel, and frame indices outside the body. A pause
makes `sample_root_motion` return an error and records the boundary in
`Sampler::pending`. No partial root motion is returned. The direct decoder,
input binding and root-motion use remain pure and unwired. One authored fixture
now composes them through locomotion commit, but no live walk-speed or reference
trajectory claim follows from that synthetic result.
