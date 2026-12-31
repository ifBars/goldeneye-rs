# Phones as controllers

`play --phones` lets up to two phones on the home network join as touch
controllers and shows each one its own player's view. A phone opens a page in its browser; there is nothing to install.
This is a [native extension](native-extensions.md): off by default, unrelated
to the original, and not evidence of parity.

**Status:** the server, the page, the pad mapping and the picture readback pass
synthetic tests, and the page has been driven with two touches in an emulated
iPhone. No real phone has been tried, and the view has not been streamed from a
mission, so Safari's own behaviour and the real delay are unconfirmed.

## Joining

1. Start the game with `play --phones`. The PC and the phone must be on the
   same network.
2. The first time, Windows may ask whether to allow the game through the
   firewall. Allow it on private networks. The game never changes firewall
   settings itself, and phones cannot connect while it is blocked. Windows also
   treats a network marked as public separately; a home network should be
   private.
3. The main menu shows a QR code. Scan it with the phone's camera and open the
   link, or type the address and the six digits. The panel closes when a
   phone joins; F8 opens it for the next one.

The phone then behaves like one more Xbox controller. In a two-player match it
takes a free player at once, without a button press, and a second phone takes
over from a keyboard nobody has used yet. With one player it shows the view at
once and takes the controls when it is first touched. A phone that drops keeps its place for 30
seconds and gets the same player back when it returns.

If the computer has several networks, such as a VPN, the detected address can
be the wrong one. `--phone-address 192.168.1.5` chooses another.

## Controls

| Control | Gamepad button |
| --- | --- |
| Left side: drag to walk | Left stick |
| Right side: drag to turn and look | None; the drag turns the view directly |
| Fire, Aim | Right trigger, left trigger |
| Use, Crouch, Reload | A, B, X |
| Throw, Melee, Swap | Right shoulder, left shoulder, Y |
| Item, Detonate, Mode (fire mode) | D-pad left, down, up |
| Scores, held | Back |
| Hold to leave | Start |

A drag that begins on a button still turns the view, so one thumb can fire and
aim. Buttons without a reconstructed action do nothing yet. Turning uses the
`centred` [aiming style](aiming.md) whatever style the player chose, because a
drag is a distance, like mouse motion. In the menus the page shows a D-pad with
Select and Back.

When a match is over the page keeps the view and hides these buttons, so that
they do not cover the scores.

The button names follow the default Classic Controller preset. Rebinding a
gamepad does not move them.

## The player's own view

In a mission the phone shows its player's view behind the controls, at the
phone's shape and with the full-screen field of view. The PC keeps showing the
split screen. **Show my view on this phone** in the page's settings turns the
picture off, which saves the PC and the Wi-Fi the work.

Each picture is a separate JPEG, at most 1280 pixels on its longest side. The
page confirms every picture it has shown, and the game keeps at most two on the
way. Slow Wi-Fi therefore lowers the picture rate instead of building up delay.
A test picture reached 100 pictures a second between a release build and an
emulated phone on one machine; that says nothing about Wi-Fi. Detailed views
need roughly 45 to 65 Mbit/s per phone at 60 pictures a second, so use a 5 GHz
network.

That picture carries the player's own crosshair, health, armor and ammunition,
and in a match everything the [match display](match-display.md) shows. The phone
has its own positions for these, clear of the page's buttons and resting stick;
a test compares the two, so move them together. Mission messages show only on the PC.

Sound stays on the PC. Menus are not streamed.

## Who can connect

- Nothing listens without `--phones`. The repository's own probes never pass it.
- The server binds one private IPv4 address, not every interface, and refuses
  peers outside private ranges.
- Joining needs the code on the screen, new for each run. Five wrong codes lock
  an address out for a minute. A joined phone keeps a random token so it can
  return without the code.
- Requests must name the server's own address, and the controller socket must
  come from its own page. Another website cannot reach it through a browser.
- A phone can send only fixed-size controller states and the picture size it
  wants. Anything else closes the connection. The page is authored for this project and holds no
  game files. The pictures are rendered output, sent only to joined phones.
- Traffic is not encrypted, because a phone would reject a home-made
  certificate. Someone already on the network could watch or alter it. Do not
  forward the port to the internet.

## How it works

`crates/ge-phone` owns the socket and the page. A blocking listener starts one reader and one
writer thread per connection, with limits on count, size and time. Messages are 15
bytes: buttons, move stick and look drag. The page sends on change and at least
three times a second; a phone silent for a second is read as neutral.

`gameplay_input/phone.rs` adds each phone to the pumped `ChannelFrame` as a
generic pad, on the last free Wii channel, with an instance id from
`0x80000000`. `ChannelFrame::motion` carries the drag total, and
`LocalPlayers` hands it to that phone's player as `AimInput::motion` with
`drag` set.

`phone_view.rs` draws a phone player's view offscreen after the window's own
frame, and `ge_render::stream::ViewStream` reads it back without waiting for the
GPU. The phone's writer thread compresses and sends it.

A hidden check can use a browser on the same computer as the phone, which also
avoids the firewall: add `--phones --phone-address 127.0.0.1` to a `--hidden
--frames N` run. The address and code are printed at start.

To work on the page without the game, with a moving test picture as the view:

```powershell
cargo run -p ge-phone --example serve -- 127.0.0.1
```

## Limits from plain HTTP

Safari gives pages without HTTPS no motion sensors, no screen wake lock and no
WebCodecs. The page needs none of them. Without a wake lock a phone that is not
touched can dim and lock; it rejoins when unlocked. iPhones have no full-screen
mode for pages, but **Add to Home Screen** opens the page without Safari's bars.
