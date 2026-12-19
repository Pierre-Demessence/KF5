# B14 The ravine's doorway cut into the cliff

Status: approved. B14.1's pictures are drawn; waiting for the user's choice of A or B. Next: write the choice under B14.1 and remove the scratch worktree `S:/Dev/Rust/Games/KF5-b14-scratch` (branch `b14-scratch`; its build picks the form with `KF5_B14=a|b`), then B14.2.

## Goal

The stone doorway at the foot of the ravine's west cliff reads as part of the cliff: a doorway at the back of a recess in the rock, its torches inside the recess, instead of a block of masonry standing on the floor in front of the wall.

## Acceptance criteria

- AC1 WHEN the user has seen the B14.1 pictures, THE doorway SHALL be built in the form the user chose there, and B14.2's criteria SHALL name the chosen pictures. Check: the user's choice, written under B14.1.
- AC2 WHEN the level is built, THE doorway's two torches SHALL stand inside the recess, behind the mouth's line, one each side of the door. Check: unit test in `src/world/props.rs`.
- AC3 WHEN the meshes are built, THE doorway SHALL meet the rock with no gap: no masonry face stands in front of the rock beside it by more than 5 cm, and nothing of the terrain shows inside the recess. Check: a test in `src/world/objects.rs` against the real terrain, and the pictures.
- AC4 WHEN the `ravine-start` view is drawn, THE door and both torch flames SHALL be in sight from its eye (no terrain or mesh between). Check: a sight-line test in `src/world/` (or `tests/views.rs`) and the flame tests of `tests/views.rs` passing as they are.
- AC5 WHEN the player walks on the ravine's floor, THE player SHALL stop at the recess's mouth and not climb the cliff beside it. Check: the doorway test of `src/game/player.rs` with the new collider, and the wall tests of `src/world/terrain.rs` (the band over 55 degrees, the climber, the wall under 85 degrees) passing unchanged.
- AC6 WHEN the level is built for any seed, THE rest of the level SHALL be as before: every place reachable, the fog check, the scatter's keep-outs, the `ravine-start` picture's brightness, colour and patches within their limits. Check: `cargo test`.
- AC7 WHEN the user looks at the `ravine-start` picture and walks to the doorway in the window, THE doorway SHALL read as cut into the cliff. Check: the user's look at the end of B14.2.

## Design

**Why it looks free-standing now.** The cliff's foot is a gentle ramp (`height_at` in `src/world/terrain.rs`: the bank rises about 0.6 m in its first metre and 5 m only 3 m in, over a run of 10.8 m in the ravine). The doorway's box (5.8 x 3.8 m, 5 m high) has its back 0.8 m into that ramp, so three metres of it stand on the floor in front of the rock, and its torches stand in front of it.

**Two ways to cut it, drawn before either is built** (B14.1). The ground is a height grid of 1 m cells, which cannot hold a roof or a sheer face; the wall tests also hold every wall under 85 degrees (`terrain.rs`, the wall test at s 25). So the two forms look different, and the user chooses from pictures:

- **A, a notch in the cliff.** The floor reaches into the cliff (one more rectangle in `Walkable::sd`, in a frame `Walkable::doorway()` like the gate's), its walls steepened round it (a local bank run of about 3.5 m, the steepest that stays under 85 degrees: the rock is about 5 m high 1.5 m from the edge). Masonry lines the notch's walls and holds the door at its back; above the lintel the notch is open to the sky, as the gate's slot is (`docs/plans/m1-03-level-shape.md`, part b2). Changes the level's shape: the floor-width test at s 24 gets the recess as an exemption, as the worms' pockets are; the 1 m grid ramps up at the notch's edges, so the walkable rectangle is 1 m larger than the lining's inner faces on every side and the lining is 1 m thick, hiding the ramp; the wander is calmed only within 6 m of the doorway, so the stranger's rock and campfire do not move.
- **B, an outcrop of the cliff.** The terrain stays as it is. The prop becomes a mass of the cliff's own rock (`RavineCliffRock`, as the rocks and campfire already paint) jutting from the cliff's foot, its back and top sunk into the bank, with the doorway carved into its front: a recess with a rock roof, the masonry frame and door at its back, the torches inside. The risk is the seam where the model's rock meets the terrain's (their light is baked by different code); the pictures show it.

In both, the mouth splays toward the path so that the `ravine-start` eye sees the door and both flames (AC4; today's flame tests pick the nearest flame and need it lit in the picture), the player stops at the mouth (the collider is the recess, as the box is now; the torches inside are out of reach and keep none), and the doorway stays at s 25 on the left (`docs/technical/world.md`, the places table).

**B14.1, the pictures.** A throwaway build of each form, rough in its masonry, in a scratch worktree that is never merged: `ravine-start` and a picture from 6 m in front of the mouth, for each, beside today's and `02-ravine-torches.png` (for the feel, not a match: D4). Its numbers are rough; B14.2 sets them.

**B14.2, the chosen form.** Written into this plan once the user has chosen, from the B14.1 build: the recess's size, the lining's (or the outcrop's) dimensions, the torch offsets and the step width adding up (today's steps are 3.8 m wide and a torch's ground circle 0.7 m), the triangle budget (`DOORWAY_BUDGET`, 600 now), and how placement finds the doorway (A: from `Walkable::doorway()`, not `Walkable::edge`, which would then return the recess's back at s 25).

**Docs B14.2 updates.** `docs/technical/world.md` (the places table's doorway row, the props table's doorway and torch rows, and for A the walkable shape and the terrain section); `docs/technical/meshes.md` (the `ravine_doorway` row, the budget table and the doorway's triangle count in the prose under it); the module texts of `src/art/props.rs` (its table row) and, for A, of `src/world/terrain.rs` (the bank and its ratio); "The wake-up" row of `docs/design/gameplay.md`; `docs/design/look.md` if a `ravine-start` patch's measure moves. The plan is deleted and B14 removed from `docs/backlog.md` in B14.2's commit.

## Checklist

### B14.1 The two forms, drawn

- [x] A scratch worktree off `main`; form A and form B each built roughly enough to draw (no tests, no docs).
- [x] For each: `--screenshot --view ravine-start` and a picture from 6 m in front of the mouth (a `doorway-close` view added only in the scratch build), saved under `target/shots/b14/`, with today's pictures beside them: `target/shots/b14/sheet.png` holds all six and the reference.
- [ ] The user's choice written under this item; the worktree removed.

What the build showed, for B14.2: both forms turn the doorway 20 degrees toward the wake-up so the `ravine-start` eye sees the door and both flames (30 degrees in a first try). Form B then has to slide the outcrop along its axis until no ground stands above the steps, because the cliff's foot meets the turned recess at an angle (the scratch build does it by search in `src/world/props.rs`). In form A the notch's rock rises 4 m within 0.7 m of the lining's outer face, so the lining's walls are 5 m high nearly everywhere; they stand free on the floor only for the first metre or so.

Visible after: nothing in the game: the pictures are files to look at.
Needs you: look at the pictures and choose A or B (stops the run).

### B14.2 The chosen form

- [ ] Its design written above from the B14.1 build, then built: `src/art/props.rs` (`ravine_doorway`), `src/world/props.rs` (place, torches, `DOORWAY_HALF`), and for A `src/world/layout.rs` and `src/world/terrain.rs`; their tests, and the tests of AC2 to AC5.
- [ ] `cargo build`, `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `cargo audit` pass.
- [ ] The two pictures of B14.1 drawn again from the real build, beside the chosen ones; the docs listed above.

Visible after: the doorway is cut into the cliff with its torches inside, in the opening view and when you walk 25 m north from the wake-up.
Needs you: look at the doorway in the `ravine-start` picture and in the window (at the end).
