# Gameplay camera rules

`ge_core::camera` holds pure rules for the in-mission camera item handler,
reconstructed from static SJBE52 revision-zero evidence. They are not wired
into the live mission. No player, pose, camera or gameplay readiness follows
from them, and no reference parity has been measured.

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

## Unresolved

These branches return `CameraUnresolved` and never produce a substitute:
handler mode 10, the player view override, the post-blend hook and a missing
render camera. Callers must supply the inputs whose producers are not
reconstructed yet:

- the player eye producer: camera bone pose and owner transform
- aim and look input, which writes the actor yaw and pitch, including
  sensitivity, smoothing, limits and aim assist
- the shake amplitude writer, the frame counter and the shake-source
  intensities
- the bob phase and amplitude writers

Paired-single trigonometry, reciprocal square root estimates and GX depth
are not bit-reproduced.
