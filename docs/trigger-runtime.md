# Trigger runtime core

`ge-core/src/mission/triggers/runtime` reconstructs how constructed triggers
behave after map registration. It holds pure rules only; the app runs them
[in the live level](trigger-adapter.md#in-the-live-level). The static evidence is private and local; this page records
the contract. The [trigger adapter](trigger-adapter.md) joins it to the other
kinds and to trigger scripts.

## Graph

`NodeSeed::from_trigger` builds a seed from a registered trigger with fixed
references. `Graph::new` keeps the seeds in registration order and appends each
parented trigger to its parent's child list in the same order. Reference slots
0 to 6 become links. Slot 7 stays the parent. A reference to an unsupported row
stays `Blocked`; it is not treated as null.

A seed carries only derived values. Generic seeds include radius², the sound
resource and the mode bytes. Other kinds leave radius² unset until their
constructors are reconstructed.

## Tree pass

`Runtime::tree_pass` is the trigger part of the world tree pass, which is the
scheduler's `WorldTreePass` slot. It visits every unparented trigger in
registration order:

1. A dead trigger is skipped together with its children.
2. An active trigger runs its active update. An inactive trigger runs its
   inactive update.
3. If a send is pending, the trigger's message (numeric slot 15) goes to each
   link in slot order. Null links and dead targets are skipped. The exact word
   `0x41080000` sends nothing. Either way, the pending bit is cleared.
4. The update result is applied. 2 activates the trigger if it is neither
   active nor dead. When header bit 2 is set, activation also schedules a send
   for the next visit. 1 deactivates an active trigger. 0 deactivates the
   trigger and marks it dead. 3 and any other value change nothing.
5. If the trigger is now active, its children are visited.

A delivered message's result is applied to its target by the same activation
rules. A message result cannot kill. Activation starts the trigger's animator,
and deactivation stops it. `post_message`, `send_links`, `force_activate` and
`force_deactivate` match the original world entry points.

The trailing service call ticks the script VM of each active trigger that has a
live thread. The world tree pass also has a countdown timer, which is not a
trigger rule and is not performed here.

## Base message rules

The handler compares only the low halfword of a message:

| Code | Effect |
| --- | --- |
| `0x00` | If the trigger is inactive and header bit 2 is set, a send becomes pending |
| `0x03`–`0x0c` | Variant byte = code − 3 |
| `0x10` / `0x11` | Set state bit `0x10` / `0x20` |
| `0x21` | Set header bit 1 (disable) |
| `0x22` | Clear header bit 1 (enable) |
| `0x9a` / `0x9b` | Set or clear header bit `0x400` |

Any nonzero code also sets state bit `0x40`. The animator and the attached item
receive messages through `Host` first. The default message slot activates on
code 0 and returns 3 for everything else.

## Inside test

The trigger's xyz position is compared against the host reference point. The
squared distance is computed as `dz*dz + (dx*dx + dy*dy)` and must be less than
or equal to radius². A NaN distance is outside. Unless header bit `0x200` is
set, the room gate runs next. The shape gate runs last when the property mask
has a shape selector. Whether the original add is fused is unverified.

## Generic

- **Inactive update.** A disabled trigger, or a reference point outside the
  volume, returns 3. Otherwise the variant byte is read from the sound
  provider. The trigger then spawns an attached item from its model token, if
  it has one. A spawned item fades when the radius is nonzero. The update
  returns 2.
- **Active update.** When the trigger is disabled or the point is outside, it
  exits and returns 1. Otherwise its attached item gets the hide and wake
  operations its header bits request, followed by the distance fade. The update
  returns 3.
- **Messages.** Code 0 returns 2. Enable and disable set the mode byte to 10
  and 20 and play the matching sound offset. Every other code returns 3.
- **Exit.** The mode sound plays unless the application mute byte is set. The
  common exit follows: it detaches the item, exits any active children
  (without a deactivation hook) and releases the item.

## CommonBe

CommonBe is not a volume and never activates itself. Enable (`0x22`) shows the
hint token in numeric slot 0 through the local user, then makes an unresolved
follow-up call. Disable (`0x21`) hides the hint. An active CommonBe deactivates
once it is disabled. In the Tutorial data, every CommonBe starts disabled and
has no links. Other triggers send it the enable message.

## Host boundary

`Environment` answers queries: the reference point, the room and shape gates,
the mute byte and the sound variant. `Effects` performs actions: sounds,
tutorial hints, script instances and attached items. `Services` holds what the
other kinds and scripts need; see the [adapter](trigger-adapter.md). When a query
returns
`None` or an effect reports `Unavailable`, the operation halts with a `Halt`
that names the trigger. State changes made before the halt are kept. A kind
without a registered `KindRuntime` halts with `UnsupportedKind`. Other lanes add
kinds through `Kinds::register`.

## Unknowns

- Which code writes the reference point.
- What the mute byte means.
- How the room and shape gates are computed.
- The internals of animators and attached items.
- The tutorial-hint follow-up call.
- Where a trigger's item pointer is cleared after its sequence ends.

None of this establishes runtime parity with the original game.
