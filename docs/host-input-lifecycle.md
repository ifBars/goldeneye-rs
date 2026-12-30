# Host input focus and disconnection

`apps/goldeneye/src/gameplay_input/channel.rs` owns a translated channel. The
live player input and the active-device choice each keep their own. This is
Windows lifecycle policy, separate from the reconstructed Wii reader.

Call `HostChannel::frame` (or `frame_device` for either channel bank) once per simulation input frame with connection state,
the optional device sample and the actual `RemoteFrameContext`. A connected
device with no fresh sample takes the original reader's skip path, retaining
its state. A confirmed disconnect instead releases both held words, clears
pressed words, axes, analog triggers and the pointer, and preserves the axis
remap. The next disconnected frame has no repeated release edge.

Forward focus changes to both the channel and its physical mapper. While
unfocused the channel releases input even if the backend continues polling.
The keyboard mapper clears held keys and ignores background cursor events.
The gamepad mapper preserves connection but returns neutral input, emitting
one release edge. On refocus, a physically held pad button becomes a fresh
press; keyboard keys require new events. A trigger threshold of zero cannot
produce background trigger presses.

Backend polling, action mappings and frame scheduling remain the integrating
caller's responsibility. [Device selection](gamepad-backend.md#active-device-and-menus)
lives in `gameplay_input/player.rs`. A switch to another physical device
must release the old channel and reset mapper history; this module does not
infer device identity from a sample. Auxiliary action inputs remain explicit
and are never treated as resolved by this adapter.

Synthetic tests exercise disconnect/reconnect, focus loss/refocus, pointer
invalidation, neutral sticks and one-shot releases through the real core
translator. They do not establish hardware behavior.
