# M1.10 The forest, the guardian and the ending

A step of [M1 Playable prototype](prototype.md): its goal, acceptance criteria (`AC<n>`) and design apply to this step, and the checks below name the criteria it answers to.

Status: open.

Depends on: M1.9

- [ ] The walking undead and the guardian (their rows of the Monsters table, which each carry `aim_degrees` and `cooldown` as the Mawworm's does: the angle within which the monster rears, and the wait after a strike, which runs down only while it is alert; this step chooses their values and writes them into the table; the humanoid rig with gear), the remaining monsters and pickups placed as `docs/design/gameplay.md` lays out, the second waystone, the stone gate that opens when the guardian dies, the end trigger, the closing screen and its text, the new game reset, `--start forest|gate`.
- [ ] Tests for AC16 (all kinds), the gate of AC20 and AC21; the `forest-gate` picture.
- [ ] Check: AC1, AC16, AC20, AC21.

A walking monster stands on the ground the player stands on, the treads of the ravine's doorway included (`Stairs::height` in `src/world/stairs.rs`), not on the terrain alone, or it sinks into the steps when it follows the player there.

A limit to expect, B10: the walking monsters go straight at the player and slide along trunks and rocks, with no path-finding (the Design of [the M1 plan](prototype.md)), so one can stall behind a trunk. A search on the walk grid of `src/world/` would fix it; it is outside this step. When the step finishes, B10 goes back to `docs/backlog.md` if a monster stalls in play.

Visible after: the game can be played from the wake-up to the ending.
Needs you: nothing.
