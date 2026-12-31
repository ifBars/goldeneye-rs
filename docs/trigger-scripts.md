# Trigger scripts

Some mission triggers run a small bytecode program. A trigger whose mask has
bit 26 and a non-negative script index owns one interpreter instance. This
page describes the reconstructed table format and interpreter rules. They come
from static analysis of SJBE52 revision 0 only. The
[trigger adapter](trigger-adapter.md) runs these VMs inside the trigger runtime.
The mission worker runs one of them, the Tutorial StartPoint's creation event in
loader phase 21 (see [player creation](player-creation.md)). No runtime parity
has been measured.

## Script table

`ge_assets::mission::trigger_scripts` reads the table with bounded checks.

- The map body's trigger block holds a script directory at block offset 8.
  Each 8-byte entry stores a self-relative program offset (zero means no
  program) and one raw word. The directory has no count; callers index it
  with the script numbers that trigger rows reference.
- A program starts with a raw word, a 32-byte event-to-state map, an
  instruction count, a raw tag, variable and global counts, a state count and
  version byte 0x38. Fixed 0x14-byte state records follow, then 12-byte
  instructions (`op, b1, b2, b3, w4, w8`). The program counter is an
  instruction index.
- Unknown header and state bytes are kept raw. A truncated program or a
  budget overrun is an error, and an absent entry is `None`.

## Interpreter

`ge_core::mission::trigger_scripts` holds the rules as pure state.

- `Vm` owns the globals, an embedded immediate context and 16 thread slots.
  Variables below the global count are zeroed at construction. Frame
  variables start uninitialized; reading one stops with
  `Missing::Uninitialized`.
- Events map to states through the program's table. Event 0x100 runs on
  creation, subject to a host gate; 0xff follows activation; 0x101 runs on
  suspend; 0x104 delivers a message through variable 7; 0x105 respects a host
  context lock; and 0x106/0x107 resume or pause all threads. Immediate states
  run synchronously, and the others spawn a thread. A state can be limited to
  one instance.
- `Vm::tick` matches the per-trigger scheduler. Each thread advances until it
  yields, waits, halts or spends its five-step budget. Timed waits count down
  in host frame seconds, and frame waits count ticks. A finished thread
  returns its slot and the cursor resumes after it on the next call.
- The base opcodes cover conditionals with AND/OR continuations, WHILE and
  LOOP, SWITCH/CASE, arithmetic, CALL/END with arguments and return values,
  in-script posts, waits and state unblocking.
- Trigger opcodes go through `ScriptHost`, which sits beside
  `trigger_handlers::contract::Host`. A delivery lends the running VM to the
  host, because it can reach the sending trigger again. Implemented: link messages and link
  enable (0x43, 0x40); resource query and notify (0x34, 0x35); objective
  commands through `ObjectiveRegistry` (0xb7 with notices, 0xba silent, 0xb8
  state reads); three player queries and a profile query (0x71, 0x72, 0x7f,
  0xbb); the default-weapon strip effect (0x79); the list of files to load
  ahead (0x60, 0x64, 0x65); and the animation mode, animation bank and path of
  the trigger's character (0x4f, 0x6f, 0x6b with command 1); its move to a smart
  object (0x6d); the notice that
  counts an objective's parts (0xbc); and the difficulty (0xbd). Opcodes the original
  reports as unhandled produce a diagnostic and continue.

Missing host inputs, undecoded opcodes, undecoded custom waits, a restricted
VM flag and stack edges stop with `Pending`. Writes made before the stop are
kept. Limits on synchronous step counts and post nesting are host-chosen,
because the original code has no bound there.

### Still unimplemented

- Base opcodes 08, 09, 0c, 0d, 11, 12, 21, 24–28, 2a–2d and 30–33.
- Trigger opcodes 36–39, 3e, 3f, 41, 42, 47–4b, 50 and 52–54.
- Every opcode in 5e–c1 except 60, 64, 65, 6b, 6d, 6f, 71, 72, 79, 7f, b7, b8 and ba–bd.
- Opcode 6b with any command but 1.
- Custom waits (negative wait values other than the timed form).

The Tutorial's scripts use none of these.

## Tutorial completion (static, unverified at runtime)

The final objective script completes its objective and messages three linked
triggers. A level-exit trigger then fires. Because its level differs from the
current one, it stores a pending level and entrance on the application owner.
The next application update passes that level to the level-change routine.
This path does not use the mission-flow end request and carries no reason
code. The hop from the intermediate Radius03 to the level-exit trigger is a
message command in the Radius03's world sequence; see the
[adapter](trigger-adapter.md).
