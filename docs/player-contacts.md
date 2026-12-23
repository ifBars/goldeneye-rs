# Player contacts and the physics manager step

`ge_core::movement::contact` reconstructs the `XItemPhysics_Path` contact pass
and the physics manager's pass order from static SJBE52 revision-zero
evidence. It is pure and not wired into the game. Builds and unit tests on
synthetic geometry are the only claims; no reference trajectory has been
compared.

The source kernel dispatch now includes sphere/triangle (`802dc330`) and
capsule/triangle (`802d90c0`) distance. The capsule rule checks a bounded
segment against the triangle plane, then visits the three triangle edges and
the two capsule-segment endpoints in source order. Candidate replacement is
strict, so the first equal-distance edge remains selected. Collapsed edges,
duplicate vertices and zero-length capsule segments stay bounded and produce
finite closest points. Static mesh traversal now binds those operations through
the shape/triangle dispatcher `802ccdd0`, so an admitted initialized mesh record
can append sphere or capsule contacts as well as the existing kind-three box
contacts. Host square root and reciprocal behavior remain provisional relative
to Broadway estimates and floating-point state.

## Contact pass

Physics virtual +0x60 (`800f12d0`) runs these steps in order:

1. It clears the contact word.
2. It builds the query frame from the item's Euler order byte and rotation.
   Column 3 takes the item position, with W forced to 1.
3. The request carries one shape (physics +0x18c), record capacity 64 and
   contact capacity 512. Its bounding sphere comes from `802cda90`.
4. Body flags 0x100 and 0x200 set resolver flags 0x2000 (skip floors) and
   0x1000 (skip walls). Flag 0x2000 skips the actor pass.
5. Portal expansion (request bit 2) is forced when body flag 0x8000 is set, or
   when an engine list holds an entry whose object is the item. That list's
   identity is unresolved, so callers supply the scan result.
6. Collection runs the world pass, then the optional actor pass, then the
   record consumer. `PassEnvironment::collect` owns all three.
7. The pass clears the push-out and classifies the contacts (`802cef90`).
8. Unless the item's component is of class `80539ce0`, records on triangles
   with flag 0x2 are disabled and excluded.
9. When at least one contact was gathered, the resolver (`802cf760`) runs two
   iterations, and the epilogue then uses the depth list. With no contacts the
   depth metric is left unchanged.

### Classification

Each record's flags are reset. The direction from witness A to witness B
(W cleared, normalized above 1e-7) is tested against the stored normal. The
normal is negated when byte +0x4d is set. For a near-vertical normal
(|y| ≥ 0.8) the test uses only Y. Otherwise it drops Y.

A non-negative product marks a back face. A back face is dropped unless the
triangle has flag 0x100, which flips the normal instead.

The floor threshold is 0.8, or 0.5 when the triangle's 0x78 bits are all set.
A floor re-reads the current triangle and tests witness A against its XZ
projection (`802ac4b0`) to set the inside-column bit 0x40. Floors are marked
3, ceilings (y < -0.8) 0x11 and walls 1.

### Resolution

For each enabled, eligible record and iteration, the resolver re-reads the
current triangle and moves the shape by the push accumulated so far. Shape
kinds 0 and 1 are then re-evaluated by the reconstructed source kernel. Kind 2
reaches its still-pending `802db040` kernel and fails explicitly. Other kinds
keep their gathered depth and witnesses, because the source returns before
writing. Box contacts therefore push again in the second iteration.

The kernel writes depth before witnesses: a negative sphere/capsule depth is a
normal separated result and leaves the record's gathered witnesses intact.
Nonnegative depth reconstructs shape witness A and triangle witness B with W
cleared. Capsule and sphere kernels use the same point/triangle helper; the
capsule also uses the reconstructed bounded segment/segment helper for edge
candidates.

On the first iteration a record must align with its triangle normal above
0.99999, unless it is a floor. Floors need 0.9999 unless the inside-column bit
is set. Floors set ground (0x1) and push only vertically. Walls set touch
(0x2). Ceilings set 0x8. A wall's upward correction is dropped when the body
was already grounded before that record. The per-record callback (`800f0e00`)
runs once. Excluded records restore the contact word and skip the push.

## Shape extent and zone

`802cd5d0` returns the radius of kinds 0 and 1, the first extent of kind 2,
the smallest half extent of kind 3 (strict `<` from f32::MAX), and zero
otherwise.

`8032ac70` selects a loaded world with the existing rule, resolves its map,
and descends the BSP. It returns `(world+0x348 & 0xff) << 24 | (zone & 0xff)
<< 16`, or `0xffff0000` when no world or map resolves. The step stores the
upper half at item+0x164.

## Physics manager

`80364b20` is called from the `PhysicsScaled` slot (`8027ea48`) with
`seconds × timescale`. It is called again from `PhysicsSecondary` (`8032ddd4`)
with unscaled seconds, unless manager flag 0x1 is set.

The manager halves the step while it exceeds manager +0x54, doubling the
substep count. Each substep runs these passes over the body array:

1. Clear +0x5f, then virtual +0x5c.
2. Virtual +0x68.
3. The contact pass (+0x60). Bodies with flag 0x8 skip it.
4. A service call.
5. When manager flag 0x2 is set, the solver block.
6. The integration call (`803646a0`).
7. Virtual +0x6c for bodies with +0x5e set.
8. A second solver call.
9. Virtual +0x70 for bodies whose +0x5f equals 1.

After all substeps, virtual +0x64 runs. Every body pass requires +0x5d and no
flag 0x20.

The per-body integrator `800eece0` (`PathBody::step`) is physics virtual +8.
Its only static caller found is item virtual +0x40 (`8027e840`), which also
walks the item's children. The frame position of that item virtual is
unresolved.

## Integration points

- Contact pass: call `pass::run` from the `PhysicsScaled` slot's manager pass
  (manager pass 3). Supply `PhysicsShape::from_physics_owner(owner, 0x18c)`,
  the item's Euler builder output, a `TriangleSource` over collected mesh
  records, and a `PassEnvironment` whose `collect` wraps the initialized world
  request adapter (`collision-world-box` path) with the request's origin,
  radius and flags. Build each mesh request with
  `MeshRequest::for_physics_shapes`, retaining the contact request's shape
  order, query frame and capacities, then map each `BoundContact` with
  `ContactRecord::from_bound`.
  `pass::run` dispatches sphere/capsule refresh through `kernel::SourceKernel`;
  focused tests can use `pass::run_with_kernel` to inject another provider.
- Physics step: `PathBody::step` is the integrator. Its zone probe point goes
  to `zone::zone_word`.
- Manager order: implement `manager::ManagerHooks` over the world's body array.

## Blockers and unknowns

- Capsule (`802d90c0`) and sphere (`802dc330`) gather/refresh are reconstructed
  and used by the contact pass. Authored fixtures now carry a capsule through
  initialized static record and batch traversal, contact binding,
  classification and two-iteration resolution: gravity settles it on a floor
  and horizontal movement stops at a wall. This is synthetic `ge-core`
  evidence; no app or live world-manager environment is wired.
- The kind-two kernel (`802db040`) and kind-2/3 resolver transforms are not
  reconstructed.
- Not yet resolved:
  - the app/live `PassEnvironment`, actor collector `8027f410` and the world
    collector's live membership;
  - the engine list scan, the component class and world +0x348;
  - virtual +0x64 (`800f1810`) and the manager's solver services;
  - the caller of item virtual +0x40;
  - the Broadway `frsqrte` estimate bits.
- The fixture kernel in the tests is analytic capsule-plane geometry. It
  demonstrates the orchestration, not original numeric behavior.
