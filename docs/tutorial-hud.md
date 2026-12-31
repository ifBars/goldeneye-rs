# Tutorial hint panel and HUD notices

This page covers the in-mission text HUD the Tutorial needs: the hint panel
opened by hint triggers, and the notice list that objective announcements feed.
The mission worker owns and draws it, and the live triggers request its hints
and notices. A probe has shown its hints in the
real Tutorial, where no trigger asks for one yet. None of it establishes
parity with the original runtime.

## Hint table

The native catalog loader reads group zero of sheet `1400004e` from resource
`01090054` (`o_tutorial.edb`). It runs once per level start, just before the
objective loader. Rows are 0x68 bytes:

| Offset | Field |
|---|---|
| `+0x00` | key (`47xxxxxx`), unsigned binary-search key |
| `+0x04` | title text token (full panel only) |
| `+0x08` | twenty body text tokens, indexed by the selected variant |
| `+0x58` | picture selector applied once per show |
| `+0x5c` | button token, admitted only with high halfword `7c10` and a nonzero index |
| `+0x60` | follow-up hint token |
| `+0x64` | flags: bit 0 marks the non-blocking compact form; bit 1 goes to the button highlight |

The table loads only while it is empty. A duplicate key keeps the first row.
A missing sheet records a diagnostic and still succeeds. A missing resource
fails. There is no per-row state.

`ge-assets::mission::tutorial_hints` reads the rows in source order.
`ge-core::hud::hints` owns the table, the variant selector and the panel.

## Panel rules

- A show request finds the row and selects a body token by variant. If that
  token is an admitted `43xxxxxx` text token and the owner admits the request,
  the panel resets its shown-time, prompt and work flags. Alpha is not reset.
  Blocking rows also request a pause. If the token is not admitted, the request
  walks the follow-up chain. The native code has no cycle guard, so the host
  passes a step budget.
- A hide request clears the panel only when the raw token equals the current
  row key. It always releases the pause owner.
- Each update, a visible blocking panel does three things. It applies the row's
  picture once. It records and hides two HUD elements (player `+0xb98` and
  `+0x264`). It requests a button highlight when the row has a button token.
  After more than one second shown, a continue input restores those elements
  and walks the follow-up chain. If nothing is shown, the panel closes and the
  pause is released. Owner mode 5 cancels the panel. An active panel suppresses
  the notice list.
- Each drawn frame, alpha moves by `2 * dt` toward 1 while active and toward 0
  otherwise. Shown-time adds `dt`, and after 0.75 s the prompt ramp adds `2 * dt`.
- The compact form draws one body line. The full form draws a title, a body and
  the prompt token `43001643`. Text alpha is `trunc(128 * alpha)` and sprite
  alpha is `trunc(255 * alpha)`. Normalized rectangles, font IDs and the raw
  layout halfwords are kept exactly.

## Notices

The notice sink appends one item per token. Font `0700002e` holds for 5 s,
and a reduced-scale HUD word changes that item's text scale to 0.5. Each updated
frame reveals one UTF-16 unit; a literal backslash-`n` pair counts as one step.
Spaces and line breaks start the reveal sound and other units stop it. After the
reveal, the hold time counts down and the item fades over its last second, then
expires. The list stacks completed items using the host's measured heights and
halves its scroll offset each frame. It does not update while a hint panel is
visible.

## Host adapter

The app's `hud` module resolves tokens through the same `o_text` lookup the
menus use and draws `o_bondfont` glyphs as frontend quads on the 640x480
reference canvas. The meaning of the native alignment halfwords, the wrap rules
and the measurement are not decoded. The adapter therefore uses its own
left-aligned placement with word wrapping. Panel sprite elements are counted
but not drawn, because their textures are not located yet. The native hint text
is half transparent, so a plain dark panel stands in for the missing backdrop.

## In the mission

`game::live_hud::LiveHud` loads the hint table, text and fonts on the mission
worker. A load failure is reported and the mission runs without a HUD.
`live_hud::stage` hands over the [trigger pass's](trigger-adapter.md#in-the-live-level)
requests in order. `advance` runs once per in-mission frame after the player's
update, and its layers reach the window in the frame receipt.

The pause owner and the continue input are not reconstructed. As a host rule, a
blocking hint stops the trigger pass, the player and the camera until a fresh
press of the A or B button once the panel's one-second wait is over: E or the
left mouse button, or the bottom or right face button of an Xbox-layout pad.

The owner mode is player `+0x704`. The body variant uses user bytes `+0x136` and
`+0x137` and the default preset of the device in use, so its text names the
original controller's buttons even on a keyboard. The controller kind has no
producer and is passed as 0. Reveal sounds go to the mission sound queue.

A bounded probe shows the text without triggers. Rows index the sorted table:

```powershell
goldeneye play game.rvz --skip-startup --mute --frames 600 --menu-inputs confirm,down,confirm,confirm --dev-hud 5:hint:0 --capture hud.png
```

`--dev-hud FRAME:notice:TOKEN` takes a hexadecimal text token.

## Reticle, ammunition and health

`game::status` draws a reticle at the player's aim point, health and armor bars
at the lower left and ammunition at the lower right. In a versus match it adds
both scores, the clock, a respawn countdown and the result. This look is authored for
the native host. The original HUD's art and draw rules are not reconstructed, so
none of it is evidence of parity.

The mission worker publishes `PlayerStatus` in the frame receipt. Each value is
optional and only drawn when a system supplies it. Ammunition comes
from the [stand-in weapon](combat.md); the Tutorial player starts unarmed. No
system supplies health, armor or match values yet. The reticle appears
in every aiming style.

`status::layers` takes the pixel size of one player's view, and
`Frontend::encode_view_layers` draws inside that rectangle, so each half of a
split screen can have its own. The mission still has one full-window view.

## Open inputs

### Retained sprite mutations

`ge-core::hud::sprite` now covers the reached sprite position and visibility
writes and the animation selector used by the hint picture. It accepts supplied
owner fields rather than constructing an unverified HUD. Panel updates preserve
unrelated flags; setting position also sets bit 2 (`801a3ff0`).

The picture selector (`801a4380`) is an animation seek, not a texture index.
It checks the sprite object and its animation separately. Unknown bindings stay
pending. A zero selector seeks zero without reading the divisor; otherwise the
unsigned selector is converted to single precision and divided by sprite `+0x10`.
The final argument selects virtual slot `+0x28` or `+0x2c`. Only after that call
returns does the helper set or clear flag bit 0 according to the playback byte.
The host callback may fail without committing that flag write. Null bindings
skip both the callback and flag write. Zero divisors are not silently repaired.

Synthetic tests cover those branches and retained fields. This does not load
sprite assets, evaluate their animations, produce quads or connect a live HUD.
The full constructor and render path remain separate work.

### Remaining providers

- Sprite textures and sizes for the panel elements, and the meaning of the
  picture selector.
- The original pause owner and continue input, and the post-layout gate byte.
- The controller kind behind the body variant.
- The original gameplay HUD: its reticle, ammunition and health art and draw
  rules. The player HUD constructor (`8018b8d0`) is located but not
  reconstructed.
