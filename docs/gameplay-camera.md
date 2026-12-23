# Gameplay camera rules

`ge_core::camera` holds pure rules for the in-mission camera item handler,
reconstructed from static SJBE52 revision-zero evidence. In the native New
Game path loader phase 21 creates the camera item, runs the view tail and
runs one camera update. The window draws the Tutorial world from that
update's view. In-mission frames then run the camera pass again while the
loader reaches phase 25. No reference parity has been measured.

The first-person skeleton still holds its constructor pose at that first
update (identity locals), so that eye lands on the player item's position, at
floor height. Every later in-mission frame runs the player item's update before
the camera pass: it poses the skeleton (`0x80306d70`), reruns the eye producer
(`0x800f9610`) over the computed caches and advances the animation clocks. The
view then sits at standing eye height. See
[the per-frame player update](player-update.md).

## Frame order

One scheduled handler update (`update_camera_frame`) runs in source order:

1. Source evaluation copies the player's eye, target and up caches, derives a
   signed roll against the level up vector, applies the handler transition
   blend, and writes the render actor's yaw and pitch and the render camera
   FOV. There is no pitch limit in this path.
2. The periodic shake consumes and clears a one-shot amplitude. It moves roll,
   target height and adds a yaw wobble around the eye, driven by a global frame
   counter.
3. The view up vector rotates +Y about the backward view axis by roll plus an
   extra roll term, unless the handler keeps a fixed up vector.
4. The proximity jitter selects the strongest of ten shake sources and draws
   three values from the shared source RNG owner to perturb the target.
5. Eye, target and up are committed to the view.

`apply_view_bob` models the first-person view adjustment that the player eye
producer applies to its caches before the handler copies them.

## Projection adapter

`column_major_view_projection` keeps the source FOV conversion (degrees to
radians, then back with the source's 3.1459 denominator), the reflected Z
look-at and the initialized clip values 0.02/13000. It emits the native
renderer's right-handed zero-to-one depth matrix, which
`ge_render::GpuScene::update_view_projection` uploads. Aspect and the view
origin are explicit inputs.

The native game window has a camera-gated static-world presentation path.
The worker decodes detached render payloads from the retained registered maps;
the window uploads them to its existing device, owns depth across all map
passes and recreates depth on resize. It draws nothing from that payload until
a typed camera snapshot supplies this projection. In ordinary New Game the
only source is the committed view of the reconstructed camera update.

For bounded graphics checks only, `play --dev-gameplay-camera` accepts an
authored eye, target and FOV and requires both `--frames` and `--mute`. Captures
carry a visible `DEVELOPER WORLD RENDER PROBE - NOT GAMEPLAY` label. This verifies
upload, depth, resize and presentation plumbing; it is not a player camera,
first in-mission frame or gameplay evidence.

`play --dev-gameplay-startpoint-camera` is a second bounded probe. It uses the
retained selected StartPoint position plus the initialized handler height, then
authors a ten-unit forward target from the retained yaw. This keeps the probe
inside the compact static level instead of fitting the placement-inclusive
bounds, which include distant instances and the unresolved large black batch.
The StartPoint-derived view remains host-only inspection state: it does not set
session camera readiness or replace any phase-21 camera producer.

Two hidden probes drive movement. `play --dev-gameplay-input FRAME:down:KeyW`
(also `up` and `cursor:X,Y` in window fractions, repeatable) feeds authored
events through the window's keyboard and mouse mapper, counted in presented
gameplay frames. `play --dev-movement-stick X Y` replaces the translated sample
with one stick pair. Both require `--frames`, `--mute` and `--hidden`.

## Producers and creation

These pure rules exist with synthetic tests. The native path runs
`initialize_handler`, `set_mode`, `produce_eye` and `update_camera_frame`.

- `camera::produce_eye` builds the first-person eye from the camera bone's
  full matrix and the owner item's world matrix. Orientation comes from the
  item's euler order 4, which the caller supplies. `read_view_cache`
  reproduces the lazy +0x5b0 flag. An unresolved or pending bone, or the
  third-person branch, stays explicit.
- `camera::ShakeSourceTable` is the 10-slot table: add, tick, clear and
  proximity intensities. Slot eviction is not reconstructed.
- `camera::update_bob_state` and `view_bob` cover the bob phase and amplitude
  writers. The preset tables are caller-supplied data.
- `camera::initialize_handler` and `set_mode` cover handler construction and
  mode changes at camera creation.
- `mission::session::player_load::phase21::Phase21` is the phase-21 cursor.
  Per user, it binds the player, sets user+34 to the player's own item,
  refreshes the snapshot, links the StartPoint, creates the camera item and
  sets mode 0. The view tail registers the world view and runs each handler's
  update once. Completion returns `QueuePhase22`; the caller then calls
  `PhaseState::apply_case21`. The native run returns from phase 21 (see
  [player creation](player-creation.md)).
- `camera::display` holds the boot video mode (640 x 448) and the viewport
  rectangles. `camera::root_item_matrix` is the owner world matrix for a root
  item.

The frame counter is the app owner's +0xac word. The in-mission update
increments it after the camera pass. Its only reader in this path, the periodic
shake, has zero amplitude, so the value is not observable yet.

## Unresolved

These branches return `CameraUnresolved` and never produce a substitute:
handler mode 10, the player view override, the post-blend hook and a missing
render camera. Callers must supply the inputs whose producers are not
reconstructed yet:

- the third-person eye branch, attached and parented owner items
- aim and look input, which writes the actor yaw and pitch, including
  sensitivity, smoothing, limits and aim assist
- shake-slot eviction, and the remaining writers of the view override
  (+0x724) beyond the identified Tutorial paths
- the 0x8032b450 portal visibility body and the GX view virtual 0x80293e30.
  The host renderer stands in for both and counts them as adaptations
- the network snapshot and join branches of phase 21

Paired-single trigonometry, reciprocal square root estimates and GX depth
are not bit-reproduced.
