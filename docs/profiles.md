# Player profiles

`ge-core::profile` holds what is known about the original profile record and the
rules of a host Select Profile page. Nothing in the native app uses the page or
stores a profile yet: Select Profile is still unavailable, and New Game keeps
using the [fresh campaign profile name](player-creation.md#fresh-campaign-profile-name).

## Known record

The shared owner has a `0xe8`-byte prefix and four records `0x590` bytes apart,
one for each of the first four local users. `profile::record::Field` names the
fields that a reconstructed reader or the new-profile initializer (`8022c160`)
reaches. Offsets are within one record, in runtime memory:

| Offset | Field | New-profile value |
| --- | --- | --- |
| `+0x04` | 24 control floats | `ProfileControlFloats::PROFILE_DEFAULT` |
| `+0x6d` | Pointer auto-centre | enabled |
| `+0x74` | Aim option | 1 |
| `+0x76`, `+0x77` | Aimed and unaimed turn settings bytes | 4 |
| `+0x7c` | Name, 16 UTF-16 units with terminator | text `430014cb`, or `Player` |
| `+0x298` | Alternate name | empty |

Every other byte is unknown. Four records do not mean four save slots.

## Host page

`profile::menu` lists profiles and creates, selects, renames and deletes them.
Its rows and wording are the port's own, because the original pages are not
reconstructed. Names use the 15-character runtime limit. They can be typed, or
entered on a gamepad by stepping letters. The page asks for storage work through
`Command` and does no file I/O.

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

## Remaining work

- The Windows store described in [the plan](next-work-plan.md), then wiring the
  page into the menu and the selected name into New Game.
- Control bindings per profile. This waits for split screen, which changes how
  devices belong to players.
