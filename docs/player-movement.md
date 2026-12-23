# Player movement

`ge_core::movement` holds pure locomotion rules reconstructed from static
SJBE52 revision-zero evidence. It is not wired into the game, and no reference
trajectory has been compared. Builds and unit tests on synthetic fixtures are
the only claims.

## Where on-foot speed comes from

PlayerNew virtual +0x1c8 (`8012a1d0`) runs inside the player seconds stage
after the animation stage. When root motion is enabled (player +0x57c), it
asks the animator component (type 0x1020017) for its root delta (`80307aa0`)
and converts the rotation to Euler order four (`8036da60`). Root motion
conversion (`80101dc0`) divides both by the stage seconds, or multiplies by
zero when the seconds are exactly zero. The channel argument is 4 for three
mode-hash ranges and 3 otherwise.

So walk, run and strafe speeds come from animation data selected by blend
coordinates, not from movement constants in this path. The input-to-animation
selection is not yet traced.

## Commit

`80101ec0` builds the facing frame from player +0x580 when +0x57d is set,
otherwise from the item rotation. It transforms local velocity times seconds
into world space, adds the extra world displacement (+0x590) and forces W to
zero. The result overwrites the physics displacement (+0xbc). Angular velocity
times seconds plus +0x5a0 is added to the item rotation. X, Y and Z are wrapped
with an f64 `fmod` by the f32-rounded 2π, and W is kept. Velocities are then
recomputed from the totals, and local velocity is re-expressed in the new frame
through the rigid inverse shared with `collision::frame` (`802a5220`). The
horizontal distance feeds a global whose consumer is unknown. The stage then
copies local velocity to +0xe68 and adds the displacement to +0xc30.

The Euler order-four builder (`802a5a14`) is Ry·Rx·Rz. It differs from order
six (`docs/placement-transforms.md`). `animation::rotation::euler_order4_matrix`
provides it, and `RootMotionSample::from_root` converts a sampler record. See
`docs/locomotion-root-motion.md`.

## Physics step

`XItemPhysics_Path` vtable+8 (`800eece0`) uses the product of engine globals
806e9e50 and 806e9e64. Their initialized image values are 1/60 and 1. Runtime
writers are not audited, so the product is an input.

- Pending displacement (+0xdc) is added first.
- Without flag 0x1, a grounded body (contact bit 0x1, unless flag 0x2 is set)
  clamps a downward vertical speed to -6 and skips gravity. Otherwise, a body
  that was grounded on the previous frame resets a downward speed to zero.
  Gravity (+0x160, 30 for the player) is then applied.
- Vertical speed times the step is added to displacement Y even with flag 0x1.
- The player sets flag 0x4000, which skips the horizontal clamp. Other bodies
  clamp to 0.8 times an unresolved shape extent.
- Displacement plus correction moves the item. Rotation delta plus correction
  rotates it. Accumulators are cleared, +0x12c takes +0x13c, the contact word is
  copied to +0x1f8, and a moved flag uses a 0.001 threshold. The countdown at
  +0x184 decrements, and a zone probe 0.1 above the frame's vertical travel is
  returned.

## Contact pass tail

`800f12d0` clears the contact word on entry. Its gather, classification and
resolver are in [player contacts](player-contacts.md). Its epilogue applies the
push-out with W cleared and converts latches into ground and touch bits. A
touching body whose height stays within ±0.001 for more than 100 consecutive
passes becomes grounded. With no gathered contacts the depth metric is left
unchanged.

## Airborne update

`80121500` is reached from PlayerNew +0x16c. It moves the player by the air
velocity times seconds and accumulates fall distance as the absolute product of
seconds and vertical speed. On landing, damage of `0.1 × (distance − 2) ×`
player +0x3ac is computed only when both global gates are set. Sounds, the
damage virtual, the probe and mode selection stay with the caller. A distance
above 40 requests `80110170`, whose meaning is unverified.

## Command intake

The controller generator (`801d17a0` → `801ca8b0`) fills a 0x40-byte
`XNetUserCommand`. `80108350(player, command)` copies its pairs to player
+0x500..+0x51c, its step and flag bytes to +0x528..+0x532, and its button
words to +0x534/+0x538. In two network modes (`805a5460`+0x30 is 1 or 2) it
sets player +0x578 from the command (`803ee30c`). Otherwise +0x578 is
`806e9e50 × 806e9e64`. `movement::stick::intake` reconstructs the polar step.
Each pair becomes atan2(x, y) and a length with a 0.25 dead zone, remapped
linearly to 1. The full threshold is 0.7 for pairs A and B when the look
layout is 2 or 3. Pair B (command +0x10, the smoothed stick) is the move
input. `8010c880` approaches +0xc74 toward the clamped +0x564, then writes the
local velocity +0x968 from sin/cos(+0x560 − π/2). The airborne prefix keeps
only that routine's turn rate. The blend weights in `80137070` approach
constants (`806e94f8..806e9508`), not stick values.

## Open

- The remaining `root_motion::script` pause paths documented in
  [locomotion root motion](locomotion-root-motion.md). The fractional-frame
  decoder (`8029ca30`) is reconstructed in pure code but is not wired into a
  live player tick.
- The static-mesh capsule gather binding and the integrator's frame position
  (the capsule refresh kernel itself is reconstructed; see
  [player contacts](player-contacts.md)).
- How the move magnitude reaches the locomotion script's blend coordinate
  (child +0x60 pointee) and the mode hash at player +0x710. Crouch and lean
  selection.
- Broadway `frsqrte` estimate bits; the host seed keeps only the Newton step
  order.
