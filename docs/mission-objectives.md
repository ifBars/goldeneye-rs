# Mission objective registry

The native objective owner loads group zero of sheet `14000030` from resource
`0109002f` and keeps every row, for all levels, in a key-sorted array of
24-byte records. Tutorial subtype-A3 triggers poll this owner through their
`5320xxxx` objective tokens.

`ge-assets::mission::objectives` reads the raw rows in source order. It
preserves duplicate keys, the owning-level token, both text tokens, the linked
hint token, the flag and difficulty bytes and the serialized state word. Text
and hint tokens stay opaque; no string table is read.

`ge-core::mission::objectives` owns the pure rules:

- Insertion uses the binary-search position. A duplicate key keeps the first
  record and records a diagnostic.
- A load into an empty registry inserts the rows, then resets every state to
  zero. A load into a populated registry only resets. A missing resource fails
  without a reset; a missing sheet records a diagnostic and still succeeds.
- Lookup misses record a diagnostic. The state getter then reports zero, and
  the setter reports `Missing`.
- A state write happens only when the row's unsigned difficulty byte does not
  exceed the supplied active byte.
- Objective commands 0–3 set that state, and `7f` resets all. A successful
  activation selects the row's title token when its flag byte is nonzero,
  otherwise a generic notice token. Completion and failure select their own
  notice tokens.
- The A3 poll returns raw status 3 when runtime header bit 0 is set. Otherwise
  it queries the typed token and returns 2 for state 1 and 3 for any other state.

Typed tokens follow the native admission rule. A token survives only when its
high halfword matches the expected prefix and its low halfword is nonzero;
any other token becomes key zero before lookup.

The mission worker runs these rules with its
[live triggers](trigger-adapter.md#in-the-live-level). Several inputs remain
unresolved:

- Which runtime value supplies the active difficulty byte. The native code
  compares against a mission-owner halfword's low byte, and the link to the
  menu difficulty is unverified. The app passes the New Game difficulty.
- The script content that issues objective commands. Commands are opcodes of
  the per-trigger script interpreter. A trigger whose mask has bit 26 and a
  non-negative script index starts that interpreter on activation. Opcode
  0xb7 runs the state command and 0xba the second command family. The
  script table and interpreter are reconstructed and run live; see
  docs/trigger-scripts.md.
- The Tutorial's mission-end trigger. The mission-flow end request takes a
  reason code. Reason 2 changes to the frontend level `01080004`; the others
  are tally continue, restart, checkpoint restart and load-pending-level.
  Static analysis shows only menu callers. On the Tutorial, the pause-menu
  quit action opens a dedicated menu page. Static analysis now traces a
  success path that does not use the end request: a final Tutorial script
  messages a level-exit trigger, which stores a pending level that the app
  update hands to the level change. See docs/trigger-scripts.md and
  docs/trigger-adapter.md. The chain's runtime behavior remains unverified.

Notice tokens are identifiers only. The hint table and the notice list are
described in [tutorial-hud.md](tutorial-hud.md). None of this establishes original-runtime parity.
