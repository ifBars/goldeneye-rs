# Trigger adapter

`ge-core/src/mission/triggers/runtime/adapter` joins the
[trigger runtime](trigger-runtime.md), the [per-kind handlers](trigger-handlers.md)
and the [script VM](trigger-scripts.md) into one graph. It is pure; the app
runs it [in the live level](#in-the-live-level). The rules come from static analysis of SJBE52 revision 0, and the tests use authored fixtures.
Nothing here establishes runtime parity.

## What it does

- `Kinds::tutorial()` registers Generic, CommonBe and every per-kind handler.
- A handler works on a copy of the trigger's fields. The copy is written back and
  reloaded around each call that can change the trigger, so a delivery that
  returns to the sender sees one object.
- The instance a trigger owns at +0x84 is its script VM. When the host returns
  `AnimatorStart::Script`, the runtime builds the VM, posts the creation and main
  events, feeds it messages, suspends it on deactivation and ticks it after the
  tree pass.
- A script or handler delivery runs the target synchronously. A script can reach
  its own VM this way. Nesting is bounded by `MAX_DELIVERY_DEPTH` and the script
  limits, which are host choices.
- The first missing input halts the operation. Earlier writes are kept. By
  default nothing later runs. Under `HaltPolicy::Continue`, a host choice, the
  halted trigger is recorded as a stall and the pass goes on to the next one; a
  script that halts is not run again.

## The Tutorial exit path

1. The final objective script completes its objective and sends 0x22 to a
   disabled Radius03.
2. The Radius03 is enabled and activates. Its active update creates a world
   sequence from definition `0x84000007`.
3. At frame 108 of that sequence, command `0x16000060` posts `0x41080022` with
   selector `0x49010000` (`8017c510`). That enables the linked Radius1b.
4. When the player occupies the Radius1b, it fires (`800420d0`): it latches, and
   writes a pending level and entrance on the application owner.
5. The application's next update consumes the pending level (`800092f0`).

The sequence itself is not reconstructed. The host must play it, call
`Runtime::sequence_message` when it reaches the command, then
`sequence_finished` and `item_gone` when it ends.

The walkthrough test
`walkthrough_from_entry_through_objectives_to_the_level_change` drives steps 1
to 5 with authored identities, positions, keys and programs.

## What the app must do

### Calls into the runtime

| When | Call |
| --- | --- |
| Once, after map registration | Build `Graph` from `NodeSeed::from_trigger`, then `start_registered_scripts` |
| Each `WorldTreePass` | `tree_pass` |
| A sequence reaches command `0x16000060` | `sequence_message(owner, message, selector)` |
| A sequence ends or is destroyed | `sequence_finished(owner)`, then `item_gone` |
| The host creates an item for a `RangeSpawn` request | `attach_item` |
| Use is pressed at a button, or a character reports an event | `script_event` |
| Each application update | `take_level_change`, then run the level change |

Sequence commands are not issued once the owning item is marked for deletion.
The host applies that test. Where the original clears a trigger's item pointer
after a sequence ends has not been located.

`PassReport::requests` lists work the host did not perform, in order, including
work issued before a halt. None of it has happened.

### `Environment`

`reference_point`, `room_visible`, `shape_contains`, `flag_writes_muted` and
`flag_value`.

### `Effects`

`store_flag`, `show_tutorial_hint`, `after_tutorial_hint`,
`hide_tutorial_hint` and `attached`.

`start_animator` must look up the script program for the request and return
`Script` with a fresh instance id, or `MapDataMissing`. The app has to convert
`ge-assets::mission::trigger_scripts` programs into
`ge-core::mission::trigger_scripts::Program`; no conversion exists yet.
`destroy_animator` is also used to release the placeholder that registration
created. `animator_signal` and `animator_message` apply only to instances the
host runs itself.

### `Services`

Every method defaults to unavailable.

| Method | Needed for |
| --- | --- |
| `perform` | Optional. Performs work in place, at the point the original does |
| `objectives` | Script objective commands and A3 |
| `active_difficulty` | Script objective state writes |
| `create_gate` | Every script's creation event |
| `script_system_tick`, `frame_seconds_bits` | Ticking script threads |
| `context_locked` | Script event 0x105 |
| `script_query` | Script player and profile opcodes |
| `resource_query` | Resource-gated kinds, Range27's poll, the StartPoint checkpoint and script op 0x34 |
| `occupant`, `line_of_sight` | Radius06 and Radius1b |
| `actor_position` | The Actor12 distance tail |
| `player_exists` | Radius1b |
| `trigger_level`, `level_resident` | Radius1b firing |
| `time_scale_bits` | An active Radius1b countdown |
| `sequence_blocked_by_player` | Radius03 creating its sequence |
| `prompt_fade_bits` | Radius03 with numeric1 bit 0x2 |
| `kind_query` | AD, Actor12 and Radius03 spawns; Actor12 gates, actor tests and fade read; Radius74 step; Range27 take |

A host that answers `resource_query` should perform `ResourceNotify` in
`perform`. Otherwise a later query in the same pass does not see the write.

### Work

`Work` is what `perform` receives:

| Variant | Meaning |
| --- | --- |
| `Trigger(Request)` | Player hold, sequence busy byte, prompt fade, item delete and skip, level bookkeeping, teleport, level change |
| `Kind(KindEffect)` | HUD marker, AI orders, range spawn and refresh, door moves, pickup list removal, actor mark and fade write, checkpoint store, shape set, aux and Common8a actions |
| `RefreshShape` | Shape payload refresh |
| `ResourceNotify` | Resource-state write |
| `MarkOccupant` | Occupant flag 0x10 |
| `Notice` | Objective text token |
| `Script(ScriptEffect)` | Strip to the default weapon |
| `ClearContextLock` | Script context lock |

The runtime keeps a level change itself and always reports it. It is never
offered to `perform`.

## In the live level

`game::live_triggers` builds the graph once the player has its camera, starts
the scripts of the triggers registered active and runs one tree pass per
in-mission frame in the `WorldTreePass` slot, before the player moves. If the
graph cannot be built, the mission runs without triggers and the session
evidence says why.

The opening objectives hang on a sequence. The StartPoint's script enables a
Generic without a radius, which activates at once and creates the sequence its
`+0x78` names. That sequence messages the Generic back, and the Generic's script
sets the first objective and, some seconds later, the second. The host plays such
sequences. In hidden runs of the real Tutorial at `cd5f891` the Generic activated
on the first pass and received both messages, at passes 1 and 366. Sequences did
not wait yet at that commit, so the range targets also reported hits that never
happened. The second objective
waits for the P99 of a `Range27`. The host gives such guns by the rules in
[combat](combat.md#pickups), and a script asking for the default weapon gets yes
while it is in hand and up. Opcode 0x79 takes every other gun away. Unlimited rounds are cut to a full gun.

A sequence waits at its wait records: for a resource, a message, a time, a shot or
forever. Messages 3 to 12 jump to its segments. The order of commands within a
frame is the stored one.

An `Actor12` spawner orders its character (`live_triggers/character.rs`) and
hears back where it is, its script events and its end. Until something calls
`serve_characters`, no spawn succeeds and the spawner is listed as unanswered.
A state change (event 0x10c) puts the state in script variable 4; a death (0x103)
carries nothing.

A shooting-range target is an upright box with the original board's size
(`live_triggers/target.rs`). It is there, and drawn, only while its sequence waits
for a shot; the original swings the model up and down on a hinge. A player's
bullet that meets it before the level or a body opens the wait. Scripts read
crouching and aiming down the sights from the live player.

Buttons and doors work by Use (`live_triggers/door.rs`). `Range0c` and `Range82`
triggers refresh each frame while active; the nearest one that offers Use puts a
prompt on the first player's half, and a fresh press then goes to it before any gun
on the ground, vault or climb. The press sends the trigger its side message and 0x10, posts event
0x105 to its script, or both, as numeric 3 says. A door answers 0x10 (open), 0x11
(close), 0xa5 (unlock), 0xa9 (both) and 0xa6 (no more Use). It closes once the
player is as far away as numeric 5 says, and some doors open for a living enemy in
reach instead of a press. The Tutorial's exit doors belong to a `Generic`'s
sequence and follow the same 0x10 and 0x11. So do the two covers of its vent, which
come off for good near the end of the sequence their button starts, and leave the
player crouched. The original crouches at frame 50 of the first sequence and shows
the player pulling the cover away.

A closed door is an upright box of the original doors' size that stops both
players (`ge_core::movement::barrier`) and shots, and is drawn as a plain board.
It goes at once; the original's two panels slide apart for 21 frames. Grenades and
rockets do not meet closed doors yet.

Hidden runs can visit the level: `play --dev-visit FRAME:ROW` (repeatable) stands
the first player just before the trigger of that map row, looking along it,
`--dev-aim-targets` shoots the range targets in turn while they are up, and
`--dev-gameplay-input` presses the keys. `triggers.ranges_used`, `doors_open` and
`targets_shot`, and `door_stopped_frames` in the movement evidence, show what
happened.

`--dev-level 0181013f` starts one-player games at Dam, and `--dev-level
0181013f:ENTRANCE` at another of its start points. A level other than the
Tutorial runs although some of its rows are of kinds that are not reconstructed.
Those rows have no trigger, a message to one is reported as a stall, and
`triggers.gaps` counts them by native type or kind. In the Tutorial such a row
still stops the load. The wait for input that ends the original's loading
screen is not reconstructed: evidence keeps naming it for Dam, while play goes on.

For the enemies, `LiveTriggers::cover()` gives the cover, open positions and combat
zones of the level, and what each character's row links to; `cover_enabled()` says
which count after a pass, and `zone_contains` where an enemy stands. While
it is enabled, a zone that characters link to is only theirs; the others use the
zone they are in. The original finds the two ends of a cover on the level's edge lines
near the row; both have the row's own position here.

A Generic or Object96 row can place an object, which `game/objects.rs` draws. The
row's `+0x78` names a model, or a sequence whose opcode-3 commands each show a model
between two frames; it stands at the row's position and rotation, and is there
while the trigger is active and its sequence plays. Header bit 0x20 makes it stop
the players, with the models' own collision. Loading prints how many models were
read and what was left out, by reason. Not built: models that move or swing (each
keeps the pose it first appears in), sequences inside a sequence, and damage, so a
destructible object stays as it is at frame 0. They stop bullets and count as a
ceiling when a player stands up, by the line test the level uses, which
passes a model without a shape for lines. Kind 34 places some too, and is not built. A
match has none of them.

Most levels, Dam among them, start the player with a silenced P99 and 192 spare
rounds, as their loadout code says. The live weapon holds it. The reconstructed
inventory still holds only the unarmed entry, and the first-person scripts chosen at creation are
those of an unarmed player; `publication_reset.host_gun` in the evidence says so.

The session evidence's `triggers` table shows where a chain stops. `stalls` names
the kind, slot and missing input, `unanswered` the question behind it,
`unread_sequences` each sequence with its reason, `objective_changes` every
objective's state changes, and `timeline` the pass at
which each trigger first activated, received a message, finished or stalled.

On a [split screen](split-screen.md) the triggers see the first player only.
Either player's A or B continues past a blocking hint, which holds them both.
None of them runs while a match map replaces the Tutorial.

Hints and notices go to the [text HUD](tutorial-hud.md). A level change ends the
mission: no more frames run and the screen says the next mission is not
available.

These answers are host choices or inferences, not reconstructed behaviour:

- The reference point is the player item's position, and every room counts as
  visible.
- A box volume's descriptor words are read as half extents, and the point test
  against it is the host's.
- The player is the only occupant, and only when the query has bit 0 set.
- The difficulty is the one New Game asked for.
- A sequence plays its clock and its messages, without sound. Only
  a record with exactly one message and one selector is accepted.
- Command `0x16000054` holds a sequence's clock while its resource is zero.
- Only a Radius03 records that its sequence ended; a Generic just lets go of it.
- A sequence file the level did not retain is read once at load.
- Actor12's frame test counts tree passes, and its room test always passes.
- A Generic that names a numbered flag (numeric1) keeps its state there: tens 10
  for enabled and 20 for disabled, and a ones digit. It is restored when the
  level is built. The byte that stops the write on exit is always clear here.
- A Generic whose sequence cannot be read goes on without it.
- Scripts are told that the attempt began at New Game's start point, because no
  checkpoint is stored.
- Message 0xa6 is read as "held shut", and which side of a door sends 0x03 is not
  known; it only chooses the panels' motion.
- The prompts for Use are authored, not the trigger's own text.

Sounds, item spawns, HUD markers, the map overlay and checkpoint stores are reached and counted
as omitted. Enemies and line of sight have no provider yet, so triggers that need
them stall, and the evidence names the missing input.

## Still pending

Every slot of the Tutorial kinds now has a rule. Halts come from providers the
host has not supplied.

Range27's three slots are reconstructed. Its item spawn (`800c7d20`) and take
routine (`800c8270`) are host operations. A host that has not provided the take
routine halts only when the player is inside the pickup's second radius. The
later weapon swap (vtable +0x34, `800c8550`) also marks a pickup taken and has
no runtime entry.

Also not reconstructed: sequence playback and its command `0x16000110`, the
script system tick body, and the world countdown timer. The creation gate
`801755a0` is `creation_gate`; `post_creation_event` posts event 0x100 to one
trigger's script outside the world pass.
