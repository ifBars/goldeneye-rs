# Vaulting and climbing

Use (E, or a pad's bottom face button) near a marked edge carries the player
over a barrier or up onto a ledge.

Each room's geometry can hold a list of edge lines in component slot six:
`ge_assets::edge_lines` reads them. A line has a kind and two or more points.
Kind bit `0x01` is a vault (1.10 s), `0x02` a vault over something deeper
(1.37 s), and `0x10` or `0x80` a climb (1.20 s).

`ge_core::movement::vault` holds the rules. The player is on foot, within 1.5
units of the line sideways, with the line 0.5 to 1.5 units above the feet, and
faces across it within 60 degrees. The closest line wins. The first 0.1 seconds
turn the player straight across. These come from a static read of the original.

Authored: the path (up to the edge, across, and down over the fixed time), the
landing 0.6 units past the far edge, and refusing a move when something blocks
the way. The far edge is the obstacle's line on its other side. A landing
without a floor starts a fall. Guns cannot be used on the way.

One press of Use does one thing. `LiveMovement::take_use` hands the press to
the first caller, and the original's order is a takedown, a button or door, a
pickup, then a vault or climb.

Missing: hops down from ledges (kind `0x100`), the flat areas in the same block
that may be ladders, the arm and body animations, and a prompt.
