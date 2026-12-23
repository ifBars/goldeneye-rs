# Phase 22 and the first in-mission frame

The pure late-loader cursor is `mission::loader::phase22::Cursor`. It starts
from phase 21's retained `(current = 28, pending = 22)` state and preserves the
source rule that wait promotion returns without dispatching the promoted body.

The source sequence is:

1. Promote 28 to 22. The outer loader caller runs `800082a0`, so this is the
   first in-mission update even though phase 22's body has not run yet.
2. Phase 22 audits the last map's portal owner. Each portal is tested at
   `(100, 100, 100, 0)` and, only after an exact zero result, at
   `(-123, -456, 789, 0)`. Two exact zeros produce the diagnostic. It then
   queues phase 23 through wait phase 28.
3. Promote 28 to 23. The caller runs `800082a0` and then `800cb010`.
4. Phase 23 queues phase 24 through wait phase 28. Promoting 24 has no frame
   side effect.
5. Phase 24 touches the current player when present, then reads loader byte
   `+0x66a`. Any value except one reaches terminal phase 25. One enters phase
   26, which repeats its two byte stores and input gate until the gate succeeds,
   then reaches phase 25.

Phase 25 has no inner-loader body: its jump-table entry is the source trap. The
outer loader must consume the returned 25 and finish its presentation handoff
before setting its application state to normal gameplay (`app_mode = 0`). The
core cursor reports `MissionReady`; it does not claim that the app performed
that handoff.

## Host wiring

When phase 21 queues phase 22, the loader applies `apply_case21`, polls the wait
barrier with its real resource providers and stops at the promotion with
`loader_phase22_in_mission_update_800082a0`. The worker's next scheduler frame
is that update; the cursor then runs the phase body and continues. The native
New Game run reaches phase 25 this way. The update it consumes is partial (see
[frame scheduling](frame-scheduling.md)), the phase-22 probe distance is a host
computation and the phase-23 `800cb010` record is skipped.

## What a complete first frame needs

The phase bodies use these owners and calls. The scheduler slots listed last are
still mostly unbound:

- the same `AttemptId`, `PhaseState` and `WorkOwner` retained from phase 21;
- the actual resource-owner poll for wait phase 28;
- the phase-22 last-map lookup, portal-owner lookup, portal count, ordered
  `802f3c80` probes and diagnostic callback;
- the phase-24 player lookup/touch and raw loader bytes `+0x66a` and `+0x669`;
- when phase 26 is selected, the small-data gate byte and the real
  `8023d200` input result;
- on `Promoted { phase: 22, frame: InMissionUpdate }`, a `frame::Scheduler`
  dispatch with the retained `StepGlobals`, `app_mode = Some(0)`, the actual
  suspend/physics gates and world mask;
- host bindings for each implemented scheduler slot. Unimplemented services
  remain `Pending`; a trace containing one is not a completed first frame.

The exact calls inside `800082a0` and their scheduler slots are published as
`frame::source_map::IN_MISSION_UPDATE`. Physics runs before item-handler
updates, the ordinary player pass precedes the camera pass, and camera runs
before the engine clocks advance. Rendering and presentation remain outer
frame slots after the in-mission update.

Reaching phase 25 or recording a scheduler trace does not prove a playable
Tutorial. The app still owns the outer state-15/17/19/18 handoff, live slot
bindings, rendering and input.
