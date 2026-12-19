# B19, B20, B21 and B25 Combat feel

Part of M1 ([prototype.md](prototype.md)), run before M1.9. It rewrites three of the parent's criteria (AC12, AC13 and AC16, below), each in the commit of the item that changes it. Items run on Sonnet, except B20a and B20b (Opus: a motion and a look tuned by eye).

Status: running, started by the user's "Continue docs/plans/combat-feel.md", the prompt that the plan's approval request gave. Baseline before B19: `cargo build`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` and `cargo test` pass (952 tests, 1 ignored measurement), and `cargo audit` reports only B12's warning; B23's crash of `mesh_sheets` did not show. B19, B21 and B25a are done and committed (the suite is now 1006 tests; B23's crash of `mesh_sheets` showed in a few runs, twice in a row once, and a rerun passed each time). Next open item: B25b.

## Goal

The fight feels heavier and fairer. The worm aims, then commits to its strike, so you can dodge it. You hold the attack button to ready the weapon and let go to strike, the strikes are slower and look better, and a hand holds the weapon. A monster that takes a blow shows it.

## Today

- The worm turns toward the player in `Alert` and also while it rears (`src/game/monsters.rs:292-311`), so it follows a player who steps aside. It rears as soon as the player is within 3 m, whichever way it faces. After a strike it recovers for 1.0 s and goes straight back to `Alert` (`:318-322`).
- A press starts a fixed startup (hatchet 0.45 s, maul 1.00 s), then an active part (0.12 s, 0.30 s) that hurts from its first step (`src/game/combat.rs:115-133, 257-280`; `src/game/mod.rs:465-468`). The bar is held still from the press to the active part (`src/game/player.rs:282-286`).
- A monster shows nothing when it takes a blow, except the 0.06 s freeze of the whole game and, from a power of 0.8, the flinch (`src/game/mod.rs:508-528`).
- `ravine-fight` puts the player 3.3 m from the worm, out of the hatchet's reach (1.8 m + 0.6 m), so its swing hits nothing (`src/script.rs:100-123`).

## Acceptance criteria

`prototype.md AC1` (the checks pass) holds after each item.

- AC1 WHEN a worm is up and alert, THE worm SHALL turn toward the player at its turn rate and rear only once the player is within its attack distance and within 10 degrees to either side of where it faces and its cooldown is over; FROM the first step of its windup to the last of its strike it SHALL NOT turn; WHEN its strike begins, it SHALL set a cooldown of 1.0 s that runs down only while it is alert (turning meanwhile), so a recovery, or a flinch that cuts a strike or a recovery, is followed by the whole cooldown; a flinch of an alert or winding worm SHALL set none. Check: unit tests in `src/game/monsters.rs` with fixed steps; in `src/game/mod.rs`, a player who steps back at the back speed during the windup is not hurt and one who stands is.
- AC2 WHEN the attack button goes down with a weapon in hand and no swing in progress, THE weapon SHALL draw back through its startup and, WHILE the button is still down after it, stay readied with no time limit; WHEN the button is up and the startup is over, THE active part SHALL begin in that step (a click, the button up before the startup ends, draws back and then strikes with no wait beyond the startup); a button held through the return SHALL start nothing (a new swing needs a new press), no new swing SHALL start before the return ends, and with no weapon the button SHALL do nothing; the startup, active part and return SHALL be 0.45, 0.25 and 0.40 s (hatchet) and 1.00, 0.36 and 1.00 s (maul), as `gameplay.md` says. Check: unit tests in `src/game/combat.rs`.
- AC3 FROM the press to the start of the active part, THE swing bar SHALL refill at 0.5 of the weapon's rate (not while a run goes on, which costs the bar as always); WHEN the active part begins, THE swing's power SHALL be what the bar holds then, and the bar SHALL fall to 0, hold for the active part and the weapon's delay, then refill at the weapon's rate. Check: unit tests in `src/game/combat.rs` and `src/game/player.rs`.
- AC4 WHEN the active part has run for the weapon's impact time (hatchet 0.08 s, maul 0.15 s), THE weapon SHALL hurt what is within its reach plus the monster's radius and the arc in front, until the active part ends, each monster at most once, with the glancing, flinch and freeze rules of `prototype.md AC13`. Check: unit tests in `src/game/combat.rs`.
- AC5 WHEN the button is released with the weapon readied, THE weapon SHALL be seen moving within two steps and its head SHALL cross the middle of the view at the impact time; the stages (rest, startup, held, active, return) SHALL meet exactly at the same time and bob (the held pose's tremble carries into the first steps of the active part and fades, so the release shows no jump), and the weapon SHALL stay inside the view-model's planes. Check: unit tests in `src/art/items.rs`, a test in `src/actors.rs` that the game's impact time and the art's crossing agree, the swing sheet looked at by the main session, and the user's play.
- AC6 WHEN either weapon is drawn in any stage, a hand SHALL be closed round the haft at the grip with a wrist behind it and no gap, and the arm SHALL leave the picture through its lower edge at 4:3, 16:9 and 21:9, so no end of it shows. Check: unit tests over every stage in `src/art/` (budget, outward faces, the hand's bounds overlap the grip's, the arm's far end below the view's lower edge); the sheet and the `ravine-fight` picture looked at by the main session.
- AC7 WHEN a monster takes a blow (a glancing one, a killing one and one on a sleeper too), THE picture SHALL show it flashing, brighter and redder, strongest at the blow and gone 0.30 s after, and, unless it flinches or dies, jolting back over 0.35 s; both SHALL be stronger for a harder blow; a monster that took no blow SHALL show neither, and both SHALL stand still while the game does. Check: unit tests of the game's views and of the art's pose; a GPU test that the monster's pixels (those that differ from the same frame drawn without it) are brighter and redder at the blow than 0.30 s later; a picture of the blow and one 0.1 s after the hit-stop under `target/shots/`, looked at by the main session.
- AC8 WHEN an item changes what the game does, THE docs its checklist line names and the parent's criteria it rewrites SHALL say the new behaviour in the same commit. Check: the reviewer.

## The parent's criteria

Their new wording, written into `prototype.md` by the item named:

- AC12 (B21): the weapon passes through startup, a held part while the button is down, active part and return, with the times of its row; damage applies only in the active part, from the weapon's impact time on.
- AC13 (B21): the swing's power is the red bar's value when its active part starts; from the press to then the bar refills at half the weapon's rate (not during a run, which costs as always).
- AC16 (B19): the monster follows its row (distances, aim, windup, strike, recovery and cooldown times, reach and arc), turns toward the player only while it is alert, and strikes only after its windup.

## Design

**No canvas of options.** The hand and the hit effect are 3D things in the game, which a canvas cannot show moving. Each item draws its picture in the game and shows it in the report, as M1 does (`prototype.md`, Design); the user's looks come at the gate and at the end.

**The worm** (B19). The Mawworm's row gets `aim_degrees` 10 (to either side of where it faces) and `cooldown` 1.0 s; the turn rate stays 120 degrees a second. `Alert` turns toward the player and rears when the player is in range, within the aim and the cooldown is over; `Windup` no longer turns. The cooldown starts when a strike begins and runs down only in `Alert`, so a flinch that cuts a strike or a recovery leaves the whole of it; `reset` and sinking clear it. By then the worm has turned to face where the player now is, so a player still in front sees a small turn and one who moved a big one. A worm takes about 3 s from one strike to the next (strike 0.2, recovery 1.0, cooldown 1.0, windup 0.8), against 2 s. The rule is generic: the Husk's and the Warden's rows (M1.10) get their own aim and cooldown. With the numbers as they stand (windup 0.8 s, reach 3.35 m, arc 100 degrees) stepping back (2.0 m/s, 1.6 m) dodges from 1.75 m or farther, a sidestep (2.4 m/s, 1.9 m) from about 1.6 m or closer, and a player running (5.0 m/s) round it closer than 2.4 m turns faster than its 120 degrees a second and is never aimed at. The aim is tight so that the strike lands on the player; 50 (the arc's half) makes it rear as soon as the player is in its arc, as the backlog note reads.

```mermaid
stateDiagram-v2
    Alert --> Windup: in range, aimed, cooldown over
    Windup --> Strike: sets the cooldown
    Strike --> Recovery
    Recovery --> Alert: the cooldown runs down in Alert
    Alert --> Flinch: hard hit
    Windup --> Flinch: hard hit
    Strike --> Flinch: hard hit
    Recovery --> Flinch: hard hit
    Flinch --> Alert
```

**Hold to ready** (B21). `SwingPhase` gains `Held`; `Swing::advance` takes whether the button is down.

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Startup: attack pressed
    Startup --> Held: startup over, button down
    Startup --> Active: startup over, button up
    Held --> Active: button up
    Active --> Return: active over
    Return --> Idle: return over
```

- `Held` has no time limit. The power is the bar's value when `Active` begins; the bar then empties and holds as today.
- From the press to the active part (`Startup` and `Held`) the bar refills at `READY_REFILL_SHARE` (0.5) of the weapon's rate, except during a run; a run costs the bar as always, so holding the button is no way to run free. A click's power is then the bar at the end of its startup (up to 0.11 more than at the press for the hatchet, 0.14 for the maul).
- The weapon hurts from `impact` seconds into the active part, so a hit lands when the weapon reaches the monster and not before: the hatchet 0.08 s, the maul 0.15 s after the release (`impact` 0 gives the instant). It is a field of the weapon's row, and the art's curve crosses the middle of the view at the same time.
- Slower strikes (first guesses, tuned at the gate): hatchet startup 0.45, active 0.25, return 0.40; maul 1.00, 0.36, 1.00; the delays and refill rates stay. The active parts stay inside the original's 4 to 22 frames that `gameplay.md` names (0.25 s is 15 frames, 0.36 s is 22). A click takes the startup, then strikes: 1.10 s (hatchet) and 2.36 s (maul) from the click to the end of the return, against 0.82 s and 1.80 s.
- A readied swing whose button is up when the game next steps strikes then (after a pause, a lost focus or the equipment screen): no special case. It spends the bar, which stays empty for the active part and the delay (0.55 s hatchet, 1.96 s maul). A change of weapon or a death ends the swing, as today. `Event::SwingStarted` stays at the press.

**The swing's look** (B20a). `SwingStage::Held` (added here; until then a held swing is drawn as the end of the startup) is the readied pose: steady, with a faint tremble that carries into the first steps of the active part and fades. The rest pose rises so that the hand shows at the lower right at rest (B20b draws it). The hatchet readies at the side of the view; the maul lifts overhead (its head near the top of the view). The strike starts moving at once (no slow start), the head crosses the middle of the view at the impact time, then follows through; the return is slow. Only exactly rounded operations, as the rest of `src/art/`. A swing sheet (a GPU test in `tests/views.rs`, written to `target/shots/`) draws both weapons through the stages for looking at.

**The hand** (B20b). `src/art/hand.rs`: a hand closed round the grip and a wrist, in the weapon's frame, so it moves with the weapon; a forearm tube whose near end is a fixed shoulder point below and right of the view and whose far end is the wrist, stretched each frame, so that the arm always leaves the picture (the backlog asks for a hand and a wrist; the forearm hides the wrist's end). The look (the textures, a wrap or a cuff) is chosen by the item and logged as a `Decided during the run:` line; the weapon's head must stay uncovered. `ViewModelPass` draws the hand and the forearm with the weapon (its capacity grows from 2 to 4).

**The hit indication** (B25). `Monster` keeps the time since its last blow and the blow's strength (0.25 for a glancing blow, otherwise 0.5 + 0.5 x power), which the sweep sets whatever `take_hit` returns (a killing blow flashes too; `reset` clears both); `Monster::step` advances the time, so it stands still in a hit-stop, a conversation and an item cue. `MonsterView` carries both as of the last step and gives the flash and the jolt at `alpha` as `progress` does (frozen: as of the last step). The creature pass draws a flashing monster with a copy of the frame's globals whose ambient light is raised toward a hot red by its flash, as the lying items' copy is (`src/render/creatures.rs`), so the world pass and its shader do not change. A frame's writes all land before its commands, so each flashing monster needs a copy of its own: a pool of four, the strongest flashes first, a fifth not flashed (the level has five monsters in three places). The art's pose adds a jolt, the `Flinch` act's recoil scaled by the strength on a fast-out slow-back curve over 0.35 s, to every act but `Flinch` and `Die`, which move on their own; a sleeper's mound flashes and does not jolt, while the chain of a worm that the blow wakes jolts as it rises. `tuning.rs` holds `HIT_FLASH_TIME` 0.30 s, `HIT_JOLT_TIME` 0.35 s and the strengths; the flash's colour and gain sit in `render/creatures.rs` and in `look.md`. `Event::Hit` is unchanged (the hook for M1.11's sound). `ravine-fight` stays a swing at a worm out of reach. A new scripted moment, `script::blow` (the maul from about 2.8 m, where the worm's head is in the frame: at 2.3 m its body fills the picture; a blow landed), is drawn at the blow and 0.1 s after the hit-stop for the GPU test and for pictures in `target/shots/`; it is no named view.

**Not done.** A spray at the point of impact (add it if the flash and the jolt are not enough). Sound (M1.11). B18's worm half (the damage landing when its head lands) stays in the backlog. The equipment screen shows no weapon times.

## Checklist

Before B19, run the checks and write the failures that already exist in `Status:` (B23's flaky crash of `mesh_sheets` in a debug build: run again). A test that states an old rule is rewritten to the new one; none is skipped or deleted to pass. The order is the run's: B25 comes before B20a so that the user's gate sees everything but the hand.

- [x] **B19 The worm aims, then commits.** `src/game/monsters.rs`: the two row fields, the cooldown on `Monster` (set when a strike begins, run down in `Alert`, cleared by `reset` and sinking), `Alert` and `Windup` as in the design, the module text. Tests: it aims before it rears (a player 90 degrees off: 40 steps, 0.67 s); no turn from the windup's first step to the strike's last (the player circles it); no rear sooner than the cooldown after a recovery (the test that has the worm go again at once becomes this one); a flinch that cuts a strike or a recovery leaves the whole cooldown, one of an alert or winding worm none; a player who steps back at the back speed during the windup is not hurt and one who stands is (`src/game/mod.rs`). Docs: `docs/design/gameplay.md` (the Monsters paragraph on turning, the Mawworm row), `prototype.md AC16`, and `docs/plans/m1-10-forest-guardian-ending.md` (the Husk's and the Warden's rows carry the two fields). Check: AC1, AC8.
  Depends on: nothing.
  Visible after: the first worm turns to face you, rears and strikes without following you, so stepping back during the rear dodges it (a sidestep only from close in), and it waits about 2 s after a strike before it rears again.
  Needs you: fight the first worm with the hatchet (`cargo run --release -- --start ravine --weapon hatchet`, then walk about 50 m up the ravine) and say if its aim, its pause and the chance to dodge feel right (at the end).
- [x] **B21 Hold to ready, release to strike.** `src/game/combat.rs` (`Held`, `advance(held, bar)`, the rows with `impact` and the new times, the hurting window), `src/game/tuning.rs` (`READY_REFILL_SHARE`), `src/game/player.rs` (the bar's refill while readied; the run costs as always), `src/game/mod.rs` (`update` passes `input.held`; `sweep` only from the impact time), `src/actors.rs` (a held swing is drawn as the end of the startup), `src/script.rs` (every scripted moment takes its steps from the weapon's row, so a retune at the gate moves no test; `ravine-fight` presses, lets go and is cut halfway through the active part). Tests: rewrite those that state the old rules (in `combat.rs`, `player.rs`, `mod.rs`, `game/items.rs`, `actors.rs`, `script.rs`) and add: a hold of 2 s then a release strikes in that step; a click strikes after the startup; the bar's slow refill, and a run's cost, while readied; no damage before the impact time; a button held through the return starts nothing. Docs: `docs/design/gameplay.md` (Controls, Fighting, the weapons' rows, the hint at "Hints and prompts"), `prototype.md AC12 and AC13`, `docs/technical/world.md` and `rendering.md` (`ravine-fight`), and the backlog's B18 (its clause on the player's swing is done here). Check: AC2 to AC4, AC8.
  Depends on: nothing (B19 is independent).
  Visible after: holding the button readies the weapon and holds it drawn back, letting go strikes at once, a click readies and strikes, strikes are slower, and the red bar refills slowly while the weapon is readied. The motion is the old one until B20a.
  Needs you: nothing: it is judged with B20a's motion.
  Decided during the run: the hint for the first weapon reads "Hold click or F to ready, let go to strike. A strong blow needs the red bar full." because the new control is the one thing a player cannot guess. "Click or F to swing" stays true for a click but hides the hold. Change it in `docs/design/gameplay.md` (Hints and prompts); M1.9 writes it into `texts.rs`.
  Decided during the run: `ravine-fight` holds the button from the first step until the worm is up, lets go, and is cut halfway through the active part, so the picture is a strike in progress whatever the weapon's times. Pressing so that the startup ends as the worm rises gives the same strike. Change it in `fight` in `src/script.rs`.
- [x] **B25a The monster's jolt.** `src/game/monsters.rs` (the blow's age and strength, advanced in `step` and cleared by `reset`; set through `take_hit` or a setter beside it, since `take_hit` has 18 calls), `src/game/mod.rs` (the sweep sets them; `MonsterView` carries them and gives the flash and the jolt at `alpha`), `src/game/tuning.rs` (`HIT_FLASH_TIME`, `HIT_JOLT_TIME`, the strengths), `src/art/creatures.rs` (the jolt in `Rig::pose`; its callers in `src/render/creatures.rs` and `tests/mesh_sheets.rs` pass it), `src/actors.rs` (`CreatureDraw` carries the flash and the jolt). Tests: the age and strength after glancing, hard, killing and sleeping blows; a hit-stop, a conversation and a cue stand them still; `reset` clears them; the jolt's curve, none for `Flinch` and `Die` and on a sleeper's mound, more strength more jolt. Docs: `docs/design/gameplay.md` (Monsters), `docs/technical/meshes.md` (the pose). Check: AC7 (the jolt), AC8.
  Depends on: nothing (placed after B21, which also changes `src/script.rs` and the sweep).
  Visible after: a monster jolts back each time you hit it, harder for a harder blow.
  Needs you: nothing: B25b's pictures show both.
  Decided during the run: a blow's jolt is the flinch's own recoil and duck times the blow's strength, on the flinch's curve over 0.35 s (its peak 0.07 s in), so a full blow pulls a worm back as far as a flinch does at its peak and a glancing one a quarter as far; the flash falls in a line from the strength to nothing over 0.30 s. That reuses a motion that is already drawn and needs no new shape; the alternatives are a gentler or stronger jolt and a flash that eases out. Change the jolt's size in `Stance::jolted` (`src/art/creatures.rs`), the flash's fall in `MonsterView::flash` (`src/game/mod.rs`) and the strengths in `src/game/tuning.rs`.
- [ ] **B25b The monster's flash.** `src/render/creatures.rs` (the pool of four copies of the globals, each with the ambient raised toward red by one monster's flash; the colour and gain as constants), `src/script.rs` (`blow`), `tests/views.rs` (the GPU test and the pictures). Docs: `docs/design/look.md` (the flash's numbers), `docs/technical/rendering.md` (the pool), `AGENTS.md` (`script.rs` holds a fourth moment, `render/creatures.rs` draws the flash, `tests/views.rs` checks it). Check: AC7, AC8.
  Depends on: B25a.
  Visible after: a monster also flashes red when you hit it.
  Needs you: hit a worm in the window (`cargo run --release -- --start ravine --weapon hatchet`, then walk about 50 m up the ravine) and say if the flash and the jolt are clear enough, or too much (at the end).
- [ ] **B20a The swing's motion.** `src/art/items.rs` (`swing_pose`: `SwingStage::Held`, the new key poses and curves per the design), `src/actors.rs` (the stage for a held swing), `src/script.rs` (`ravine-fight` is cut at the impact time), `tests/views.rs` (the swing sheet; the rest-pose test, whose middle, top and area thresholds the higher rest pose moves); tests for AC5. Docs: `docs/technical/meshes.md` (the stages and poses it describes in numbers), `docs/design/gameplay.md` (the weapons' rows, if the gate changes the times), `AGENTS.md` (the `views.rs` line). Check: AC5, AC8. Model: Opus (motion tuned by eye).
  Depends on: B21.
  Visible after: both weapons ready, strike and return with a better, slower motion.
  Needs you: play both weapons (`--start ravine --weapon hatchet`, then `--weapon maul`) by holding, letting go and clicking, and say what to change in the motion and in the numbers (strike and return times, the slow refill while readied) (stops the run).
- [ ] **B20b The hand.** `src/art/hand.rs` (the hand, the wrist, the forearm), `src/render/viewmodel.rs`, `src/render/mod.rs` if the weapon's draw grows a field; tests for AC6, and the rest-pose test of `tests/views.rs` again (the arm adds pixels); the sheet shows it. Docs: `AGENTS.md` (layout), `docs/technical/meshes.md` and `docs/design/look.md` (the hand). Check: AC6, AC8. Model: Opus (a look chosen by eye).
  Depends on: B20a.
  Visible after: a hand holds each weapon, at rest at the lower right of the view and through the swing.
  Needs you: look at the hand in the pictures of the report and in the window, and say if the look is right (at the end).

When the plan finishes: delete it and the backlog entries B19, B20, B21 and B25, take its pointers out of `roadmap.md` and `prototype.md` (Status and Steps), and move to `docs/decisions.md` the decisions that pass its test (usually none).
