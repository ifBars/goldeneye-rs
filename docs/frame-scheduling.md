# In-mission frame scheduling

`ge-core/src/frame` holds pure rules for the paced outer loop, the step
globals, the ordered frame slots and the world item-handler passes. It reads no
clock; the app's mission worker supplies it. Static evidence is private and
local; this page records the reconstructed contract and what remains unknown.

## Timestep model

The original is variable-step and paced against a 64-bit tick source:

- A frame runs only when the first tick read is strictly past the deadline.
  One call runs at most one game frame. There is no fixed-step accumulator and
  no catch-up multi-stepping.
- If the pacer is more than three periods behind, it moves the deadline to
  `now + period`, resets the rate to the minimum and runs the rate setter. That
  call then runs no frame.
- After a due frame, a second tick read adapts the rate. Past
  `deadline + period` lowers it by 1 Hz (not below 30). Otherwise it rises by
  1 Hz (not above 60). The deadline then advances by the old period, and the
  new period is the tick rate divided by the new rate.
- The rate setter stores `seconds_step = 1 / rate` and the baseline ratios. At
  60 Hz the animation step is 1.0 and the seconds step is single-rounded 1/60.
  The timescale setter recomputes only the timescale-dependent words.
- A suspend predicate skips the frame body but still adapts the rate. Its
  identity is unverified and stays an explicit `Gate`.

The initial data supplies rate 60, limits 30..60 and baselines 60/60. The
console tick frequency and the initial deadline/period words are not recovered.
The host therefore declares its own tick unit.

## Frame order

`schedule::Slot` lists every slot in source order. The outer frame runs two
services, the frame counter, the suspend gate, the game frame, a post-game
service, render submission, the application post-frame and present.

The game frame runs two literal no-ops and the update-enable rule (mode 2
enables every twelfth frame). Then come the input prelude, audio service, work
pump and view update. The application state dispatch runs only when updates
are enabled. Then come the post-frame call and the frame flag. A disabled frame
then runs its alternate tail.

The gameplay application state (`app_mode == 0`) runs the in-mission update
in this order:

1. session trigger managers and the residency flag;
2. a countdown timer and the world tree pass;
3. item pre-update (handler virtual +34);
4. the world component pass, then the physics manager with
   `seconds_step * timescale`, then a mode-gated second physics call with the
   unscaled step and the physics-component pass;
5. three services, then the world step;
6. deferred deletion, six services and the engine clocks.

The world step updates eight world managers, including navigation, the
session/level owner and the world-clock owner. Then it makes four item passes.
`item_passes::plan` reproduces those passes:

1. Action-scene items move to the list head.
2. Cut-scene handlers update.
3. Ordinary items update.
4. Camera handlers update last.

Masked and detached items are skipped. Unresolved classes are reported, not
guessed.

Visiting an unbound slot records `Pending`. A frame is complete only when no
slot was pending, stopped or unknown. Hook errors stop the frame and keep the
partial trace.

## Host driver seam

`driver::Driver` combines the pacer, rate setter and scheduler. The native
window now submits at most one nonblocking frame request to the worker-owned
session at a time. The worker owns `driver::Driver`, its monotonic epoch and
`Scheduler`; the second tick read happens there after the frame body. Receipts
return typed scheduling evidence, the latest committed camera view and late
loader progress.

`ItemHandlerPasses` has a partial binding: its hook runs the player item's
[first-person update](player-update.md), then the camera item pass, and the slot
still records `Pending` for the third-person pose, player movement and other
item updates. `WorldTreePass` has one too: it runs the
[live triggers](trigger-adapter.md#in-the-live-level) and stays `Pending` for
the countdown timer and the trigger inputs nobody supplies. A hook failure fails
the session. Every other non-owned slot uses its default
`Pending` binding with `PendingPolicy::Continue`. The host declares the absent
system suspend menu open, selects the retained single-player mission
application mode and closes both physics gates because no live manager
predicate is bound. A frame that reaches the engine clocks is handed to the
late loader as its in-mission update, so phases 22 to 26 advance on partial
updates. This claims no physics or completed gameplay frame.

Further integration should:

1. Keep the existing `Pacer` with `ticks_per_second = 1_000_000_000` and its
   worker-owned monotonic `Instant` epoch outside `ge-core`.
2. Bind reconstructed slots on the worker-owned scheduler. On `NotDue`,
   simulate nothing and present the last frame.
3. Replace the current application-mode and closed-physics host adaptations
   with `FrameInput` from retained owners. Use `Gate::Unknown` for a reached
   predicate whose value is unavailable. The native host has no system suspend
   menu; passing `Gate::Open` there remains a labeled host adaptation.
4. Bind slots only for systems that are actually implemented. Keep the engine
   clock words (`EngineClocks`) as the single owner, replacing the separate
   world-hook `Clock` once the scheduler is live.

The seam itself is live host plumbing, not live gameplay: a receipt with
pending visits is deliberately incomplete.

On a host that keeps up, the rate settles at 60 and every frame advances 1/60
s. That is a consequence of the source rule, not an invented fixed step.

`source_map::IN_MISSION_UPDATE` records each call and source-owned write inside
`800082a0` against its scheduler slot. The loader first reaches this entry when
wait phase 28 promotes phase 22; phase 22's own body runs on a later dispatch.
See [phase 22 and the first frame](phase22-first-frame.md) for the app contract.

## Integration slots

| Lane | Slot | Notes |
| --- | --- | --- |
| Input | `InputPrelude` | Controller poll and channel connection checks, before any world work |
| Player | `ItemPreUpdate`, `ItemHandlerPasses` (ordinary pass) | The player step's first external caller is unresolved |
| Movement/physics | `PhysicsScaled`, `PhysicsSecondary`, `PhysicsComponents` | Physics precedes handler updates in the same frame. Both physics slots run `movement::contact::manager::step` (see [player contacts](player-contacts.md)) |
| Camera | `ItemHandlerPasses` (camera pass) | Strictly after every non-camera item |
| Animation | handler/component hooks | Use `StepGlobals::seconds_step` / `animation_scaled_step` |
| World hooks | `WorldClockOwner`, `SessionLevelManager`, `NavigationManager` | Existing retained owners |
| Triggers | `WorldTreePass` | `triggers::runtime::Runtime::tree_pass`; see `docs/trigger-runtime.md` |
| Rendering | `RenderSubmit`, `Present` | After the whole game frame |

## Unknowns

These remain unknown:

- the suspend predicate and the second-deadline tail;
- the meaning of the update-enable bytes;
- whether the two physics-manager calls are distinct modes;
- the identities of several services and managers;
- the player step's first caller;
- native FPSCR and tick precision.
