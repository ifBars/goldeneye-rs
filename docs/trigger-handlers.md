# Per-kind trigger handlers

`ge-core::mission::trigger_handlers` holds the runtime slot rules for the
Tutorial trigger kinds other than Generic and CommonBe. The shared trigger
runtime owns those two kinds, the scheduler, the default receive slot, the
base message handler and the inside test. The
[trigger adapter](trigger-adapter.md) connects the two. The app runs them
[in the live level](trigger-adapter.md#in-the-live-level).

## Scheduler contract

Each tick, the native scheduler (`8027d880`) skips finished triggers
(flag bit1). Otherwise it calls one slot: the active update (vtable +0x14)
when flag bit0 is set, or the inactive poll (+0x18). The receive slot (+0x1c)
handles messages. Status values are raw:

| raw | `Status` | scheduler effect |
|---|---|---|
| 0 | `Finish` | deactivate if active, then set bit1 |
| 1 | `Deactivate` | from active only: clear bit0, run the deactivate hook |
| 2 | `Activate` | from idle only: set bit0 (and bit2 when header bit1), run the activate hook |
| 3 | `Unchanged` | nothing |

Synchronous delivery (`8027ddd0`) applies only the 2 and 1 transitions.
It skips finished targets.

## Integration

The shared runtime implements `trigger_handlers::Host`:

- Copy the trigger's fields into a `Runtime` before the call and write them
  back afterwards: mask, header, flags, W74, W78, radius squared bits, the
  byte counter, numeric slots, links and the owned item.
- Call `dispatch(kind, slot, &mut runtime, &mut host, msg)`.
- `base_message`, `deliver` and `deactivate_tail` change the trigger, so they
  receive the working copy to write back and reload.
- Apply the returned `Status` with the scheduler rules above.
- Effects run in call order. `deliver` must run the target's receive slot
  synchronously.
- Any query may return `None`. The handler then returns `Pending`, and the
  writes it made before that point stay in the `Runtime`. Do not substitute a
  default answer.
- `kind_effect` names opaque native operations, such as spawns, AI orders,
  HUD markers and global sets. Each reply variant is documented on
  `KindEffect`.

Some slots are not handled here. `dispatch` returns `Pending` with an
`UndecodedPath(entry)` that names the native entry:

- Default receive slot `80023c70`: shared runtime.
- Generic, Object96 (a destructible object) and CommonBe: shared runtime.

SourceNull rows create no runtime object.

## Covered behavior

- A3 watches a typed `5320xxxx` objective. It activates while the state is 1
  and drives a HUD marker. When the marker radius is nonzero and the player is
  inside, it sends itself messages `4108007d` and `410800b1`.
- Radius06 activates on an occupant. Optional checks are line of sight,
  occupant marking and resource notification. It can re-arm its outgoing
  message while occupied.
- Active91 starts active unless disabled. Messages 0x22 and 0x21 toggle it,
  and it relays messages to links 0–6.
- Resource08 counts messages: 0x53 decrements, 0x64 resets, anything else
  increments. Reaching numeric0 while idle activates it and sends its message.
- Switch9a turns on the rows under it, and with them an area. It is on while
  the numbered flag in numeric0 is set and numeric1 is empty or names the
  difficulty being played. Turning off runs the exits of the rows under it.
- Doorway99 notes which side of its normal the player enters from. When they
  leave on the other side it stores the side they came from in the flag in
  numeric1. Being disabled stores nothing.
- SmartObjectA4 is a place where a character does something. It is active, and
  can be used, exactly while it is enabled. Its timer is not built.
- CoverA5, PositionA9 and ZoneB3 are active exactly while they are enabled too.
  The app gathers each zone's spots when it loads the level.
- Common09 sends numeric0 to link 0, numeric1 to link 1 and so on, on message
  0x10.
- AD spawns its actor group once, on message or entry. The spawned and gone
  bits in numeric1 block a second spawn.
- Actor12 releases its hold on messages 0 or 0x22, issues AI orders on 0x9d
  and 0xb0, and gates spawning on variant, resource and window queries. A lost
  actor deactivates it, or finishes it when flag 0x400 is set.
- Radius03 creates a world sequence once it is active and deactivates or
  finishes after that sequence ends.
- Radius1b fires when occupied, on message 0x10 or when an active countdown
  ends. It writes a pending level, or teleports within the level.
- Actor12's distance tail removes a non-resident actor when its controller
  allows, writes off a resident actor that is far from the player while the
  player is near the trigger, and fades one out when both are outside the
  radius. A write-off records the loss and posts animator event 0x103.
- StartPoint turns a numeric1 request into a link send two updates later.
  Message 0xa3 stores a checkpoint unless numeric1 bit 0x20000000 consumes it.
  A typed numeric7 makes the store one-time; its gate read passes 1 to the
  resource provider, not the token, as the original does.
- The sequence rules deliver a sequence's message command to a link or to the
  owner, and mark the owner when the sequence ends.
- Range27 is a pickup. Its poll stays out while the stored resource state is
  nonzero and otherwise spawns the item on entry. While active it calls the
  take routine inside a second radius (numeric2) and 1.5 units of height,
  unless numeric3 bit 0x100 is set. Numeric3 bit31 finishes it on the next
  call.
- Range0c is a button and Range82 a door. `range_use` says when each offers Use
  and what a press sends. Numeric1 holds a button's action, numeric2 the reach,
  numeric3 its switches (0x4 messages, 0x10 event 0x105, 0x100 off, 0x200 the
  player must stand behind it and look along it). A door's numeric6 bit 0x1 is its
  lock.
- Radius88 draws a floor of the map overlay each frame while the player is in
  its radius.
- Range0c/82, Radius74, Shape71, AuxAc and Common8a follow the slot rules in
  the module sources.

Host-side `f32` arithmetic, such as the 0.1 radius scale, is unverified
against PPC execution. None of this is reference parity.
