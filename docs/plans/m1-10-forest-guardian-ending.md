# M1.10 The forest, the guardian and the ending

A step of [M1 Playable prototype](prototype.md): its goal, acceptance criteria (`AC<n>`) and design apply to this step, and the checks below name the criteria it answers to.

Status: M1.10a, M1.10b and M1.10c are done; the user's playthrough of the gate and the ending is left.

Depends on: M1.9

## Design

Already built and not to redo: the level places both waystones, the items and the five monster spawns (`src/world/markers.rs`), `--start forest|gate` works, the gate's slab is a mesh of its own (`GateSlab`, `SUNK` is fully down) with a collider that `GateState` switches, and `GateSpawn::trigger` is the box that ends the game.

**Rows** (`src/game/monsters.rs`, written into the Monsters table of `docs/design/gameplay.md`). A row holds one or two attacks, each with its own aim, windup, strike, impact, recovery, cooldown, reach, damage and shape (a lane of a width, or an arc of an angle).

| | Husk | Warden smash | Warden sweep |
| --- | --- | --- | --- |
| Aim (degrees to each side) | 15 | 15 | 45 |
| Windup, strike, impact, recovery (s) | 0.9, 0.25, 0.2, 1.2 | 1.2, 0.3, 0.25, 1.4 | 0.9, 0.3, 0.15, 1.0 |
| Cooldown (s) | 0.8 | 1.0 | 1.0 |
| Reach, shape | 1.8, lane 0.6 | 3.2, lane 1.0 | 3.6, arc 150 |
| Damage | 18 hit | 38 hit | 26 slash |

Husk: walks 1.6 m/s, stops 2.0 m from the player and attacks from up to 2.1 m, notices within 12 m with no rock or trunk between (or when hit), returns when the player is beyond 20 m. The second Husk walks its loop at 0.8 m/s while it has not noticed the player; the first stands. Warden: walks 1.3 m/s, stops at 3.0 m, attacks from up to 3.1 m (smash at 2.4 m and less, sweep beyond), notices within 14 m, returns when the player is beyond 24 m. All turn at 120 degrees a second while alert. Below half health the Warden's windups take 75 % of their time.

**Walkers.** An unaware walker is in the `Sleeping` phase (standing, or walking its loop); once it notices, it plays `Rise` for 0.5 s (it brings its weapon up, not moving) and is then `Alert`; losing the player, `Returning` (a new phase) until it is at its post, facing the post's way, where it plays `Sink` for 0.5 s (it lowers the weapon) and is `Sleeping` again. A returning walker notices the player as a sleeping one does, but its weapon is up, so it goes straight to `Alert`; one that notices during its `Sink` goes to `Rise` at one less the `Sink`'s progress, which is the same pose. A hit on an unaware walker also goes through `Rise`, and a hit on a returning one sends it to `Alert`; losing the player keeps its health and clears its cooldown, as the worm's sinking does. A walker moves only in `Sleeping` (its loop), `Alert` and `Returning`, never in a windup, strike, recovery or flinch, and turns at 120 degrees a second in all three. It moves straight toward where it goes, only once it faces within 90 degrees of it, and slides along the level's solids, the other monsters and the player by the player's own walk rule (slopes, steps, the treads of `Stairs::height`), which takes its own radius. Sight is a segment on the ground plan against the circles, boxes and the shut slab (`Colliders`). A death resets every walker to its post and loop start.

**Figures** (`src/art/walkers.rs`, the sixteen parts of `humanoid` with the clothes and the weapon merged into the parts, as the stranger does). The Husk: gaunt grey-green skin, torn brown rags, bare feet, a wooden club with an iron band, hunched. The Warden: 1.35 times the size, rusted iron plate, a closed helm with a slit, a long iron maul. A pose is a function of the act, its progress, the time, the walk (`stride`, a cycle counted by the metres walked, and `gait`, 0 to 1, how much it walks, eased over 0.2 s), whether the attack is a sweep, and the jolt. Acts are the worm's own (`Sleep` is standing unaware, `Idle` alert with the weapon ready; `Rise` brings the weapon up from the one to the other and `Sink` lowers it). The reaches are constants in `art` (as `MAWWORM_REACH`), which M1.10b holds the rows to: the weapon's head at the impact pose of each attack lies within 0.35 m of its reach, and the sweep passes the head through 75 degrees to each side at that distance.

**The gate and the ending.** When the Warden is gone (its fall over), the slab sinks over 3 s and then the gate is open (`GateState::Open`); it stays open after a death. Behind the doorway a short passage of near-black stone closes the view into the dark. Stepping into the trigger starts the ending: the player's keys are dropped, no monster acts, the view fades to black over 2 s, the HUD goes and the closing screen shows its two lines (`texts.rs`), laid out in `src/ui/ending.rs`. Once the lines show (after the fade), Enter starts a new game from the wake-up whatever `--start` was, without `--weapon`, with every monster, item, flag and hint back; Esc opens the pause menu as in play. `--screenshot --menu ending` draws the screen.

## Items

- [x] **M1.10a The figures**: `src/art/walkers.rs` with both figures and their poses, the two rigs in `src/render/creatures.rs` (`Species::Husk`, `Species::Warden`; `CreatureDraw` gains `stride`, `gait`, `sweep`), a sheet in `tests/mesh_sheets.rs`, their entries in the model viewer with a clip for each act, the walk and, for the Warden, the sweep. Verify: unit tests (budgets, parts joined, deterministic, the acts meet at each boundary, the weapon's reach), `cargo test`, the sheet looked at.
  - Visible after: the two figures in the model viewer (F6).
  - Needs you: nothing.
  - Decided during the run: the maul is 3.25 m long, taller than the Warden, so that its head lands 3.2 m and sweeps at 3.6 m without the Warden lunging further than his stance allows. The alternative is a shorter maul with shorter reaches in the Design's rows; change `MAUL_HEAD` and the reaches in `src/art/walkers.rs`.
  - Decided during the run: unaware, the Husk stands slumped with its club dragging and the Warden with the maul on its shoulder, and each takes 0.5 s, standing still, to bring its weapon up when it notices and to lower it back home, so a player can tell which has seen him and sees it coming. The alternative is one ready stance and no pause; change `unaware` in `src/art/walkers.rs` and the 0.5 s of the Design.
  - Decided during the run: a killed walker falls on its back and sinks into the ground, as the worm does, rather than vanishing from where it lies. The alternative is a body that stays; change the `Die` arm of `Walker::stance`.
- [x] **M1.10b The walkers in the game**: the rows and attacks in `monsters.rs`, noticing (with the 0.5 s `Rise`, a hit on an unaware walker included), walking, sliding, returning (with the 0.5 s `Sink` at the post), the sweep, the Warden's quicker windups; `MonsterView` gives the previous position and yaw so a walker is drawn between the last two steps; `actors.rs` maps them to draws (`Returning` draws as `Alert`, walking; a walker's rising and sinking as `Rise` and `Sink`); the viewer's clips take their times from the rows of their kind; B10 goes back to `docs/backlog.md`; the `forest-gate` view shows the Warden at its post; `gameplay.md` rows and phase diagram. Verify: tests for AC16 (all kinds: the rows, the notice with a trunk between, the rise before it moves and the sink at its post, walking and stopping, both Warden attacks, the sweep's arc, no flinch, the return, noticing and being hit while returning, the death reset, a walker on the doorway's treads), `cargo test`, the `forest-gate` picture looked at.
  - Visible after: the walking dead and the guardian walk and fight in the game.
  - Needs you: nothing.
  - Decided during the run: a hard blow staggers a Husk on its way back to its post as it does an alert one, then leaves it alert, since its weapon is up and `gameplay.md` exempts only a sleeping, rising or lowering monster from a flinch. The alternative is that it turns on the player at once without staggering; drop `MonsterPhase::Returning` from the flinch arm of `Monster::take_hit`.
- [x] **M1.10c The gate and the ending**: the gate opening with the slab's mesh sinking (`render/world.rs`), the dark passage behind the doorway, the ending state and the new game (`game/`, `app.rs`), `ui/ending.rs`, the texts, `--menu ending`; `gameplay.md`, `AGENTS.md` and `roadmap.md` in step. Verify: tests for the gate of AC20 (shut until the Warden is dead), AC21 (the doorway fades and shows the text, Enter resets every monster, item, flag and hint), AC23 over the new strings; pictures of the open gate and the ending looked at; AC1.
  - Visible after: the game can be played from the wake-up to the ending.
  - Needs you: play it through (at the end).
  - Decided during the run: "Press Enter" on the closing screen can also be clicked, and the cursor is shown for it, as on the title, so a player on the mouse is not stuck. The alternative is Enter alone; drop `click_on_ending` in `src/app.rs` and the cursor's release in `Session::show_ending`.
  - Decided during the run: the HUD goes the moment the player steps through, not when the picture is black, so the fade is over a clean view. The alternative is a HUD that stays through the fade; draw it in `ui::overlay` until the lines show.
  - Decided during the run: the slab eases into motion and to rest, and waits while the game is held for an item, a talk or a death. The alternative is an even speed; change `Game::gate_sunk`.

## Notes

A limit to expect, B10: the walking monsters go straight at the player and slide along trunks and rocks, with no path-finding, so one can stall behind a trunk. A search on the walk grid of `src/world/` would fix it; it is outside this step. Monsters throw no shadow in a lamp's light (B34). `tests/mesh_sheets.rs` crashes now and then in debug builds (B23): run it again.
