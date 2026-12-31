# Player profiles

Profiles save a name, an [aiming style](aiming.md), look speeds and controls per
player on this PC.
The pages and storage are a [native extension](native-extensions.md): the
original's profile pages and Wii save are not reconstructed.

## First-time questions

The first time the game reaches the main menu it asks player 1 to make a profile
or play as a guest, and which aiming style to use. The first Split Screen game
asks player 2 the same. Keyboard, mouse and gamepads all work; a gamepad steps
through letters to enter a name.

- Backing out of player 1's questions plays as a guest, and they are not asked
  again. Backing out of player 2's cancels the split screen and asks next time.
- Hidden and bounded runs (`--hidden`, `--frames`) never ask, and neither read
  nor save profiles unless `--profiles-dir` names a folder.
- `play --first-time-questions` asks again, in any run.

## Changing it later

Select Profile creates, renames and deletes profiles, changes a profile's
[controls](#controls), and chooses who plays as player 1 and player 2. A profile belongs to one
player at a time. F6 and F7 change a player's style in a mission and save it, for
guests too. `--aim-style` overrides the saved styles until then.

Player 1's name replaces the
[fresh campaign profile name](player-creation.md#fresh-campaign-profile-name) in
New Game. Names use the 15-character runtime limit and the characters the menu
font has.

## Controls

Controls on a profile's page changes, for that player only:

- **Aiming Style.**
- **Mouse Speed**, 10 to 500; 100 is normal. Left and Right move it by 10. Mouse Speed does nothing while one player uses
  the original pointer. `--mouse-sensitivity` replaces the saved mouse speeds for
  one run.
- **Keyboard and Mouse** and **Controller Buttons.** Select a control, then press
  its new key or button. If another listed control used it, the two swap. Esc
  cancels, and so does Start on a controller. Neither can be bound here, nor can
  function keys.
- **Controller Look** holds the original's own [stick settings](aiming.md#gamepad-sticks):
  turn speeds, sideways and up and down, from the hip and while aiming; inverted
  up and down; and aim assist. Speeds run from 0.1 to 2 in steps of 0.025.
- **Reset Controls** restores the speeds, keys and buttons.

Changes are saved on leaving Controls. Each device follows the controls of the
player who uses it. Wii Remotes and GameCube controllers keep their fixed buttons.

Guests, and profiles whose keys were never changed, use `gameplay-input.json`, or
the port defaults without that file. Nothing in the game writes that file.

## Files

Under `%LOCALAPPDATA%\GoldenEyeRewrite`, or the `--profiles-dir` folder:

| File | Contents |
| --- | --- |
| `profiles\<id>.json` | One profile: name, aiming style, and any changed look settings and bindings |
| `gameplay-input.json` | Optional [bindings](gamepad-backend.md) shared by everyone without their own |
| `players.json` | For each player: whether they were asked, their profile and the guest's aiming style |

Writes replace a file only once complete. A damaged file is reported on the
console and left unchanged; its profile is skipped. While `players.json` is
damaged both players are guests and nothing is asked.

## Known original record

The shared owner has a `0xe8`-byte prefix and four records `0x590` bytes apart,
one for each of the first four local users. `ge_core::profile::record::Field`
names the fields that a reconstructed reader or the new-profile initializer
(`8022c160`) reaches. Offsets are within one record, in runtime memory:

| Offset | Field | New-profile value |
| --- | --- | --- |
| `+0x04` | 24 control floats | `ProfileControlFloats::PROFILE_DEFAULT` |
| `+0x6d` | Pointer auto-centre | enabled |
| `+0x74` | Aim option | 1 |
| `+0x76`, `+0x77` | Aimed and unaimed turn settings bytes | 4 |
| `+0x7c` | Name, 16 UTF-16 units with terminator | text `430014cb`, or `Player` |
| `+0x298` | Alternate name | empty |

Every other byte is unknown. Four records do not mean four save slots.

## Needs analysis

These need the supplied image or the original program:

1. The Select Profile page tree: menu IDs, rows, text IDs and actions under main
   menu `0x7d000009`.
2. The number of save slots, and how create, select, rename and delete work.
3. The name entry page: its character set, and whether it allows fewer than 15
   characters.
4. The Wii save file: its layout, checksum, and which record fields it keeps.
5. The capacity and purpose of the alternate name at `+0x298`, and who writes it.
6. The rest of the `0x590`-byte record, including the preset index bytes, and
   where campaign progress is stored.
7. Whether sound and screen settings belong to a profile.

## Not done

- Campaign progress per profile.
- Look settings and controls for guests, and a page for stick dead zones, which are
  stored with the bindings.
- Player 2's name in the game.
