# Per-frame player update

The player item's part of one ordinary item pass, reconstructed from static
SJBE52 revision-zero evidence. It runs in the native New Game path once phase 21
has created the camera item, inside the frame scheduler's `ItemHandlerPasses`
slot and before the camera pass. No reference parity has been measured.

The entry point is `Owned::item_update` in
`apps/goldeneye/src/game/player/update.rs`.

## Order

The world item update (`0x80280300`) runs the player handler first and the
item's components second.

1. Handler update (`0x801312c0` to `0x801314b0`):
   - the first-person animator's speed is set to one;
   - mode word `+0x70c` `0x0900071e..=0x09000721` or `0x09000cf7..=0x09000cf8`
     writes `+0x99c` through the second slot's newest script and sets that
     slot's weight to one;
   - mode word `+0x710` `0x09000765` or `0x090007a7` writes `+0x9a0`, bounded by
     `1 - 0.5 * +0xec4`, through the first slot's newest script;
   - the pose evaluator (`0x80306d70`) commits the first-person skeleton;
   - the eye producer (`0x800f9610`, virtual `+0x178`) rewrites the view caches
     even though they are already computed.
2. Component update (`0x80302a90`, animator virtual `+0x18` `0x80306c80`): for
   each active slot, list maintenance (`0x80320d60`), then per node the
   transition scalar (`0x80320f30`) and the node's virtual `+0x28`
   (`0x803256c0`, then the phase advance `0x803269d0`), then the pose evaluator
   again.

The camera pass then copies the refreshed view cache.

The source runs the handler's pose and eye block only while `0x801065a0` returns
true and word `0x805d5470` is zero. Both read a view manager that is not
reconstructed, so the host assumes the ordinary in-mission values and always
runs the block.

## Pose evaluation

`ge_core::animation::live::compose` walks each slot with a weight of at least
`0.001` from its oldest node to its newest. The first nonempty slot fills the
accumulated locals. A later slot fills its own layer and is blended in by the
slot weight (`0x80306f20`), over only the bones it wrote when slot flag bit 1 is
set. A node after the first fades over the earlier ones by its transition scalar
through the script's curve word. Adjacent frames are interpolated by the clip
request's fraction. The skeleton is committed only when a script node wrote.

## Observed in the Tutorial

The fresh player has two idle movement scripts in slot zero, mid transition, and
one root script in slot one. After six ticks the transition completes and the
older script is destroyed. The eye sits about 1.52 units above the player item.
The idle clip animates other first-person bones, but the camera bone and its
parents stay still, so an idle view does not visibly move. The first-person arms
and weapon are not rendered.

## Unreconstructed

A reached branch without a producer latches: the skeleton keeps its last
committed pose, animation stops, the eye producer keeps running and the frame
evidence names the branch. These include:

- a two-clip movement blend (a nonzero speed coordinate);
- script event scans, play-command changes, timing curves and clip root motion;
- auxiliary channels, partner animations, alternate consumers, LOD bone masks
  and retargeting between skins;
- playing snapshot controls and linked animator children.

Also not run: the third-person pose and its parameter writes (`0x80132340`), the
two bone transform cache selections before the pose (the host reads the camera
bone through a fresh cache), the weapon and attachment helpers `0x80150920`,
`0x800f99b0`, `0x800fec70`, `0x80154fc0` and `0x80136210`, the view-bob state
writers, and the rest of the handler update `0x801312c0`, including physics and
sound. Movement belongs at the start of `item_update`, before the pose and the
eye read the player item's position.

Pose math uses host square roots for some decoded rotations, and paired-single
results are not bit-reproduced.
