# Local versus match

`ge_core::versus` holds the rules for a small local match: health, death,
respawn, score, a time limit and the end of the match. It is a native stand-in,
so two people can play before the original multiplayer rules are read. It adds
nothing to the parity estimate, and it is not evidence of original behavior.

Everything in `Rules::STAND_IN` is an authored value: 10 kills to win, 10
minutes, a 3 second respawn, 1.5 seconds of protection after a spawn, and health
that returns 5 seconds after the last damage. The spawn choice is authored too.
It picks at random among the third of the spawn points farthest from the living
players.

The caller owns everything outside the rules:

1. Resolve the frame's shots against the living players, then pass all the damage
   to `Match::apply_hits` at once. Two players can kill each other in one frame.
2. After the players have moved, call `Match::step` with the elapsed time and
   each player's position. The first step spawns everyone.
3. Apply the returned events. A spawn places the player and gives a fresh weapon.
4. Ignore a player's actions while `Match::can_act` is false.

A kill counts for the attacker. Killing yourself or dying to the world counts for
nobody. A tie at the end is a draw.
