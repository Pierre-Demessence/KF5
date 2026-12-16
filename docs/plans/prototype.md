# M1 Playable prototype

Status: approved with the ten recommendations applied as written; running. M1.1 and M1.2 done and committed. Next open item: M1.3. The run stops after M1.5 and after M1.6 for the user's look and feel.

`S:/Dev/Rust/Games/Dungeon` and `S:/Dev/Rust/Games/Voxels` (read-only from here) are the models for the stack, the command line and the checks; their `AGENTS.md` files say where each part lives. Ported from `Dungeon` as they are: `src/render/gpu.rs` (with its leaked device), `surface.rs`, the readback of `offscreen.rs`, the held-key and physical-key parts of `src/input.rs`, the shape of `src/headless.rs` and `src/main.rs` (usage text, exit codes 0, 1 and 2), `PlayClock` and `title()` of `src/app.rs`, `tests/assets.rs` and the helpers of `tests/gpu.rs`. Adapted, keeping their module boundaries, since they assume hard integer blocks, a 180-line overlay and a 40 m far plane: `present.rs` and its shader, `targets.rs`, `overlay.rs`, `pixels.rs`, `camera.rs`. `src/menu/` is the pattern for the pause menu. The rules and numbers are `docs/design/gameplay.md`, the look is `docs/design/references/target-look.md`, and the facts about the original, each marked confirmed, reported or unknown, are `docs/design/references/king-s-field-iv.md`.

## Goal

A first-person game of 5 to 10 minutes in the style of King's Field IV, made entirely by code: you wake in a dark ravine, a stranger tells you where an old weapon lies, and you ready it and fight through the ravine and a misty forest, with slow, heavy swings, to beat the guardian of a stone gate. It looks and feels like the references (dark, muted, foggy, slow, heavy), and no texture, model, font or sound is downloaded, copied or stored as a file.

## Acceptance criteria

Numbers that a stop tunes are named by their rule here; their starting values are in `docs/design/gameplay.md` and their constants in `src/game/tuning.rs`, which the tests read.

- AC1 WHEN `cargo build`, `cargo test`, `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check` run after any item, THEY SHALL pass, and `cargo audit` SHALL report no advisory against a crate the item added or upgraded (an older one is reported, not fixed). Check: the commands, through mise.
- AC2 WHEN `cargo test` runs, NO image, model, font or sound file SHALL exist under `src/` or `assets/`, and the scan SHALL recognise one planted in a temporary folder. Check: `tests/assets.rs`.
- AC3 WHEN the textures, the terrain, the props and the creature and item meshes are generated twice from the same seed, THEIR bytes SHALL be equal; a texture SHALL tile (its first and last columns differ no more than two neighbouring columns do, likewise its rows) and its mean colour SHALL lie within 12 per channel of its palette entry in `docs/design/look.md`. Check: unit tests in `src/art/`.
- AC4 WHEN `--textures out.png` runs, IT SHALL write one PNG of every texture in layer order, the same bytes every run, with no window and no GPU, and exit 0; `--screenshot` SHALL draw a view without a window (it needs a GPU) into the path given; a bad option or value SHALL exit 2 with the usage; a runtime error (no GPU adapter, an unwritable path) SHALL exit 1 with its message. Check: `tests/textures.rs`, `tests/gpu.rs`, `tests/smoke.rs`, parse tests.
- AC5 WHEN `ravine-start`, `forest-clearing` and `ravine-monster` are drawn at 1920 x 1080 without the HUD, THEIR mean luminance (0.2126 R + 0.7152 G + 0.0722 B on display values from 0 to 255) and mean saturation (per pixel (max - min) / max, the HSV one) over rows 10 % to 90 % SHALL lie in these ranges (the pictures measure 66 and 0.20 in the forest, 31 and 0.27 and 26 and 0.29 in the ravine): forest 45 to 85 and 0.10 to 0.30; ravine 18 to 42 and 0.15 to 0.40; and each patch that `docs/design/look.md` lists for the view (three per view, placed by the reference's framing, coloured as measured on the reference) SHALL average within 30 per channel of its colour. Check: `tests/gpu.rs`, and the main session's look beside the references.
- AC6 WHEN the fog is computed at its end distance or beyond, ITS blend SHALL be 1 and the sky's horizon colour SHALL equal the fog colour, and the terrain SHALL reach beyond that distance from every walkable point, so no edge shows. Check: unit tests.
- AC7 WHEN the window starts in a release build, THE ravine SHALL be ready within 3 s, and `--bench 10` at 1920 x 1080 with V-Sync off SHALL report 100 frames a second or more at each of `--start ravine`, `forest` and `gate`, on the development PC. Check: the implementer's runs (the load ends by itself; the agent loads the `pc-load` skill first), written as a `Measured:` line.
- AC8 WHEN the window is closed or Quit is chosen, THE process SHALL exit 0; WHEN the pause menu or the equipment screen is open, or the window has lost focus, THE game clock SHALL stand still (no monster, bar, timer or fade advances), and the held keys SHALL clear on losing focus. Check: unit tests of the pure screen and clock in `src/app.rs`; `tests/smoke.rs`.
- AC9 WHEN keys and the mouse are read, THE move keys SHALL be physical positions and the mouse SHALL not be inverted, and the pitch SHALL stop at its limit. Check: unit tests in `src/input.rs` (keys) and `src/game/player.rs` (look).
- AC10 WHEN Forward is held on flat ground for 10 s in steps of 1/60 s, THE distance SHALL be the walk speed times 10 within 2 %, and strafing and walking back SHALL use their own speeds; WHEN the player walks into a rock, a trunk, the statue, a cliff, a monster or the gate, IT SHALL slide along it and never enter it; a slope above the limit SHALL not be climbed; no key SHALL lift the player off the ground. Check: unit tests in `src/game/player.rs`.
- AC11 WHEN Shift is pressed with Forward held and the red bar at its starting amount or more, THE player SHALL move at the run speed, the bar SHALL fall at the run cost without refilling, and the run SHALL end when Shift is released or the bar is empty and not restart while Shift stays held. Check: unit tests in `src/game/player.rs` and `src/game/bars.rs`.
- AC12 WHEN an attack starts, THE weapon SHALL pass through startup, active part and return with the times of its row in the items table of `docs/design/gameplay.md`; damage SHALL apply at most once per monster per swing, only in the active part, only to a monster within the weapon's reach plus its radius and the arc in front; a new attack SHALL not start before the return ends, and with no weapon in hand the attack button SHALL do nothing. Check: unit tests in `src/game/combat.rs`.
- AC13 WHEN a swing's active part starts, ITS power SHALL be the red bar's value and the bar SHALL fall to 0, stay there for the weapon's recovery delay, then refill at the weapon's rate; a power under the glancing threshold SHALL deal the glancing share of the damage with no flinch; otherwise the damage SHALL be the sum over slash, hit and stab of the weapon's damage times the monster's weakness, times the power factor, times the recovering bonus while the monster recovers; a power at or above the flinch threshold SHALL make a monster other than the guardian flinch; a landed hit SHALL freeze the picture for the hit-stop time. Check: unit tests in `src/game/combat.rs`; the user's feel at the stop after M1.6.
- AC14 WHEN a monster's strike lands, THE damage to the player SHALL be its damage times one minus the worn defence against its kind, never below 1. Check: unit tests in `src/game/combat.rs`.
- AC15 WHEN the player's health reaches 0, THE screen SHALL fade out and the player SHALL stand at the last waystone touched (the wake-up point before any) with full health, keeping the pack and the worn items, the dead monsters staying dead and the living ones whole again; WHEN the action key is pressed at a waystone, THE player SHALL be healed fully and the respawn point set there. Check: unit tests in `src/game/mod.rs`.
- AC16 WHEN a monster acts, IT SHALL follow its row of the Monsters table in `docs/design/gameplay.md` (distances, windup, strike and recovery times, reach and arc), strike what is inside its reach and arc whichever way the player looks, only after its windup, and never act during a conversation or an item cue. Check: unit tests in `src/game/monsters.rs` with fixed time steps.
- AC17 WHEN an item is worn or taken off, THE load SHALL be the sum of the worn weights, running SHALL be refused above the load limit of the capacity, a wrong slot SHALL be refused, and the worn defence SHALL be the sum per kind; WHEN a herb is eaten, IT SHALL heal and be used up only when health is below the maximum. Check: unit tests in `src/game/items.rs` and `src/game/player.rs`.
- AC18 WHEN the action key is pressed on an item lying within reach, THE item SHALL float to the centre of the view, turn slowly, then go into the pack, and the world SHALL stand still meanwhile as `docs/design/gameplay.md` says; the same item SHALL never be taken twice. Check: unit tests of the pickup state; a `--screenshot --view item-get` picture beside `06-item-get.png`.
- AC19 WHEN a conversation starts, THE text SHALL appear letter by letter, a press SHALL show the rest of the line and the next press SHALL go on, the scene SHALL be dimmed, and after the last line the world SHALL resume; talking to the stranger again SHALL give only his hint, never a second weapon; WHEN a new game starts, THE view SHALL fade in from black while it rises, and each hint SHALL show once. Check: unit tests in `src/game/dialogue.rs` and `src/game/story.rs`; a `--screenshot --view stranger` picture of the longest line beside `04-dialogue-line.png`.
- AC20 WHEN the level is built, EVERY place the story needs (start, stranger, each item, each monster, both waystones, the guardian's clearing, the gate's doorway) SHALL be reachable from the start on the walk grid with the player's radius and step height, the path from the start to the gate SHALL be 300 to 360 m long, no item or monster SHALL stand inside a collider, and the gate SHALL be shut until the guardian is dead. Check: unit tests in `src/world/` and `src/game/story.rs`.
- AC21 WHEN the player steps into the open gate's doorway, THE view SHALL fade to black and the closing text SHALL show; WHEN Enter is pressed, THE game SHALL start again from the wake-up with every monster, item, flag and hint reset. Check: unit tests in `src/game/story.rs`; the user's playthrough.
- AC22 WHEN the HUD, the equipment screen and a conversation are drawn at 16:9, EACH element SHALL lie where the Layout boxes of `target-look.md` put it (its centre within 0.03 of the width or height, its size within 15 %); the orb SHALL show its health fraction from the bottom up and each bar its value from the left; and the colours that carry meaning (the red bar filled and drained, the blue bar filled and drained, text on the dimmed scene) SHALL score fine with the `color-pairs` skill at their drawn size. Check: unit tests of the layout functions against the table; pictures beside the references, looked at by the main session; the skill's script.
- AC23 WHEN any string the game shows (the stranger's lines, item and slot names, prompts, hints, the title, the menus, the ending) is drawn, EVERY character SHALL have a glyph, and a line SHALL wrap at the box's width without cutting a word. Check: unit tests in `src/font.rs` and `src/ui/` over the strings of `src/game/texts.rs`.
- AC24 WHEN a sound of `docs/design/sound.md` is made at any sample rate from 8000 to 192000 Hz, ITS samples SHALL lie within -0.5 to 0.5 and the same arguments SHALL give the same samples; WHEN the mixer fills a buffer, volume 0 SHALL give zeros and the output SHALL stay within -1 to 1; WHEN no output device opens, THE game SHALL run in silence with one warning. Check: unit tests in `src/audio/`; `--sounds out.wav`.
- AC25 WHEN the game starts without `--start`, THE title SHALL show first, Enter SHALL begin at the wake-up and Esc SHALL quit; WHEN the pause menu is open, THE keys of `docs/design/gameplay.md` SHALL choose a row, change V-Sync (and Volume when M1.11 is done), act and resume, and each row SHALL do what it names. Check: unit tests of the pure `Screen` in `src/app.rs` and of `src/menu/`.

## Design

- **Stack** (`docs/decisions.md` D1 and D2): one package, a library holding the game and a thin `src/main.rs`, edition 2024, Rust 1.99 pinned in `mise.toml`, run through mise. Dependencies, all approved by this plan and checked on 2026-12-16 with `cargo info`: `wgpu` 31, `winit` 0.30, `glam` 0.34, `bytemuck` 1.25 (derive), `pollster` 1, `png` 0.18, `rand` 0.10 (`chacha`, no default features), `env_logger` 0.11, `log` 0.4, `anyhow` 1, and from M1.11 `cpal` 0.18. No noise, ECS or gamepad crate: the noise is ours and pure, the creatures are structs in `Vec`s. `[profile.dev.package."*"] opt-level = 1` as in `Dungeon`; if texture generation is too slow in a dev build, the item says so and picks a fix. GPU tests draw in-process through the library, share one lock and draw at 960 x 540 unless a criterion names 1920 x 1080, since `Dungeon`'s GPU suite takes about 155 s starting a binary per picture (its B8). Pictures that checks draw go under `target/shots/`.
- **The frame**: the 3D scene is drawn into a picture of 540 lines at the window's aspect (`--lines N`) and enlarged with linear filtering (D3: no hard blocks, no wobble, no colour steps), in this order: sky; world (opaque and cut-out: terrain, props, trees); creatures (parts with model matrices: monsters, the stranger, the items and the mannequin in the preview); sprites (motes, flames, sparks as soft billboards, additive or blended); view-model (the weapon, depth cleared, its own projection, lit by the same lights). The present pass applies a fade to black and a dim for conversations. The overlay is a CPU image of 720 lines, smooth, with alpha, drawn after (HUD, screens, text), redrawn and uploaded only when something it shows changes; the equipment screen's item turns in a 3D picture of its own that the overlay shows through a transparent hole. In other window shapes the picture keeps the vertical angle of view and fills the window, and the overlay scales with the height and keeps its corners; layouts are specified and checked at 16:9.
- **Light and fog**: colour is written as display values (D3). Vertices carry a baked tint (ambient, cavity shading and wide tree-shadow bands, painted by code from the heights). Up to 8 point lights (torches, the campfire, a monster's glow), the nearest to the camera, add `colour * (1 - d / reach)^2 * flicker` per pixel. Fog blends toward the zone's fog colour from its start to its end distance. `docs/design/look.md` holds the numbers; the starting ones: forest fog `#4f5658` from 10 m to 90 m, ravine fog and sky near black (`#101511`) with storm clouds `#444442`, 65 degrees vertical angle of view.
- **Textures made by code** (`src/art/`): tileable noise (value, gradient, fractal, ridged, cellular, domain-warped) mapped through colour ramps taken from `target-look.md`, then softened. One 256 x 256 array with mipmaps, trilinear and anisotropic filtering, fixed layer order (`TextureId`): ravine cliff rock, ravine ground, red dirt, moss rock, forest floor, path dirt, bark, weeping leaf strands (cut-out), leaf card (cut-out), statue stone, carved stone, wood, rusted iron, leather, cloth, fungus and pale skin for the creatures, storm clouds, pale clouds; small textures for sprites (mote, flame, spark). Terrain mixes three layers by vertex weights. `--seed N` (default 1) changes only the scatter of trees, rocks and motes; the authored layout and the textures never change.
- **The world** (`src/world/`; `docs/design/gameplay.md` has the layout): one terrain of about 480 x 400 m, a ravine (steep cliffs, a flat stone floor) and a forest, joined by a pass; the atmosphere (sky, fog, ambient tint, mote density) is a function of the position along the path, blended over 30 m at the pass. Props (stone doorway and gate, statue and waystone, rocks, trunks, the weeping tree, the campfire) are built from a few hundred triangles each. Collision: the terrain's height, circles for trunks, rocks, the statue and the monsters, boxes for the doorway and the gate's slab; the player is a circle of 0.35 m with a step height and a slope limit. The walk grid (0.5 m cells, blocked by the same colliders, the slope limit and the cliffs) exists for the reachability test (AC20); monsters walk straight at the player and slide along colliders, with no path-finding (B10).
- **Game rules** (`src/game/`): fixed steps of 1/60 s, `Game::update(&Input) -> Vec<Event>`; the window turns events into sounds, flashes and pictures, interpolates the camera between the last two steps and applies the mouse's turn at every frame, and nothing in `src/game/` reads the clock or draws. The rules are `docs/design/gameplay.md`; the numbers sit in `tuning.rs`, one constant each, so the two stops change them in one place.
- **Creatures** (`src/art/creatures.rs`): a rig is a list of parts (a mesh, a pivot, a parent); its pose is a function of state and time, so there are no keyframe files: sways, windups, strikes and staggers are curves. The humanoid rig first serves as the equipment screen's mannequin, then the stranger, the walking undead and the guardian (scale, skin and gear differ).
- **Screens** (`src/ui/`): the HUD (the orb for health, the red bar for the swing bar; the arc, the blue bar and the small bar are drawn empty, since magic and swimming wait (B4, B5); all procedural, with a metal frame texture made by code), the equipment screen (slots, the item turning in its panel, the mannequin wearing what is worn, the load as `x.x / 18.0`), the conversation (dimmed scene, text at the lower left), the item cue, the prompts and hints, the title and the pause menu (Resume, Volume, V-Sync, Quit). The layouts are the user's pictures, so no layout canvas is made. Text earns its place: the HUD has none and prompts are one or two words.
- **Text**: `src/font.rs` grows to a 5 x 9 cell (seven rows above the baseline, two below, for lower case) with a to z and `. , : ; / ' ! ? ( ) -` besides the capitals and digits it has; `Canvas` draws text alpha-blended at a scale of about 4 canvas pixels per font pixel, edges smoothed by bilinear sampling and a smoothstep, with a soft shadow, so 38 characters span about 68 % of the width at 1280 x 720. Every string the game shows lives in `src/game/texts.rs`.
- **Command line**: the window by default; `--start ravine|stranger|forest|gate` (a named place, for checking: `ravine` and `stranger` with nothing worn, `forest` with the hatchet and the cap worn and 2 herbs, `gate` with everything worn and 3 herbs), `--weapon hatchet|maul` (that weapon worn, for checking), `--bench SECONDS`, `--seed`, `--lines`, `--size WxH`, `--vsync on|off`, `--screenshot out.png [--view NAME] [--hud] [--menu equipment|pause [--slot weapon|head|body|legs]] [--time T] [--yaw DEG]`, `--textures out.png`, `--sounds out.wav`; usage errors exit 2, runtime errors 1. Views: `ravine-start`, `ravine-stranger`, `ravine-monster`, `ravine-fight` (a swing in progress, as `10-first-person-fight.png`), `item-get`, `forest-clearing`, `forest-gate`, `stranger` (the conversation, its longest line).
- **Run notes**: a measurement is written as a `Measured:` line under its item. A stop's answer is written under the stopped item as `Answer:`, and the next item's first sub-task applies it. M1.11 is optional: M1.12 does not depend on it and shows the Volume row only when sound exists.

## Checklist

### M1.1 Project and plumbing

- [x] `Cargo.toml` (a library and a thin binary), `mise.toml` (`rust = "1.99"`, `cargo-audit`), `rustfmt` defaults, `AGENTS.md` (the commands and the layout, added to the invariants and the docs map it holds), the ported plumbing, the adapted passes (`present.rs` with linear filtering at any scale and the fade and dim, `targets.rs` with a picture of 540 lines at the window's aspect, `overlay.rs` and `pixels.rs` with an alpha-blended 720-line overlay, `camera.rs` first person with a far plane of 300 m), `src/input.rs`, `src/main.rs` with the usage and exit codes, `src/headless.rs`, a test scene (a lit block on a plane with fog) in the window and in `--screenshot`.
- [x] `tests/assets.rs` (AC2), `tests/smoke.rs` (the exit codes; the window tests skip without a GPU or a desktop; the ported close test waits longer and shares the GPU tests' lock, since `Dungeon`'s B8 shows it flaking; it is not skipped), `tests/gpu.rs` (in-process, the test scene's picture is the same twice and not blank), `docs/technical/rendering.md` (the frame as built).
- [x] Check: AC1, AC2, AC4 (exit codes), AC8 (closing).

Visible after: `cargo run --release` opens a window with a fogged block on a plane; `--screenshot out.png` writes it.
Needs you: nothing.
Decided during the run: input lives in `src/input.rs`: `Action` (the controls table; the arrows turn and look, as `docs/design/gameplay.md` says), `Actions` (a bit set the game reads) and `Held` (the physical keys and mouse buttons that are down; a key repeat is never a press); it is the one non-test file that names winit's key types. Why: the plan names `src/input.rs`. Alternative: `Action` in `src/game/` with `input.rs` mapping keys into it. To change: M1.5 moves the enum and its importers.
Decided during the run: `set_overlay` multiplies the overlay's colour by its alpha on the CPU and the overlay pass blends `One` / `OneMinusSrcAlpha`. Why: the bilinear filter then leaves no dark or bright fringe on the edge of a translucent shape. Alternative: `Dungeon`'s straight-alpha blend, harmless there because its blocks are hard. To change: `premultiplied` in `src/render/overlay.rs` and `Mode::Over` in `src/render/present.rs`.
Decided during the run: the picture is at most 8192 wide (wgpu's texture limit) and a window side of 0 counts as 1, so a resize or an extreme `--size` never asks the GPU for an impossible texture; the plan's rule gives no answer there. Alternative: refuse such sizes only in `src/cli.rs`, which also refuses a `--size` or `--lines` over 8192. To change: `PictureSize::new` in `src/render/targets.rs`.
Decided during the run: `Frame` holds the camera, the lines, the fade and the dim, and no time; `Offscreen` (one renderer and its image, kept between frames) sits beside `render_image` (one frame), and `Renderer::overlay_uploads` is public, so a test can show that a stored overlay is drawn every frame and uploaded once. Alternative: a `time` field now, unused until M1.4 needs it for the flicker. To change: add the field in `src/render/mod.rs`.
Decided during the run: `--size WxH` sets the window's first size and the `--screenshot` picture's size (1280x720 for both); `--vsync` with `--screenshot` is a usage error, since a file has nothing to sync; an empty `--screenshot` path is a usage error; a repeated option takes its last value. Alternative: ignore `--vsync` in a screenshot. To change: `parse` in `src/cli.rs`.
Decided during the run: the window's camera circles the block at 0.1 radians a second on the play clock, so a stopped clock (lost focus) can be seen, and `--screenshot` takes the camera at time 0, so the same arguments give the same file. Alternative: a still camera. To change: `camera_at` in `src/render/test_scene.rs`, which M1.4 replaces.
Decided during the run: `WindowSurface::new` takes the V-Sync choice and `Dungeon`'s `set_vsync` is left out, since nothing calls it before the pause menu. Alternative: keep the unused setter. To change: M1.12 adds the setter.
Decided during the run: `tests/gpu.rs` draws at several window shapes and scales (down to 7 x 300 and up to 2560 x 1080), not only at 960 x 540, since this item's checks are about shapes and scales; the file runs in about 4 s. Alternative: 960 x 540 only. To change: the size lists in `tests/gpu.rs`.
Decided during the run: the closing tests start the binary from Rust (its messages go to a file under `CARGO_TARGET_TMPDIR`) and use PowerShell only to post `CloseMainWindow` to that process's window, up to 60 times 500 ms apart after waiting up to 30 s for the window; they hold the GPU lock, skip only when there is no GPU adapter or the log says the event loop or the window could not start, and stop a stuck program by its id. Why: the test then owns the program's exit code, its messages and its process id, and PowerShell only posts `CloseMainWindow`. Alternative: start it from PowerShell as `Dungeon`'s test does. To change: `open_and_close_window` in `tests/smoke.rs`.

### M1.2 Textures made by code

Depends on: M1.1

- [x] `src/art/noise.rs` (tileable value, gradient, fractal, ridged, cellular and warped noise, seeded, pure) and `src/art/textures.rs` (every texture of Design's list), `docs/design/look.md` (created: the palette entry of every texture), `--textures out.png` (the sheet, layer order, names on stdout).
- [x] Tests for AC3 (textures) and the `--textures` part of AC4 (`tests/textures.rs`); the generation time measured in a release and a dev build and written as a `Measured:` line.
- [x] Check: AC1, AC3, AC4; the sheet looked at beside `01-forest-mist.png`, `02-ravine-torches.png` and `09-ravine-monster.png`, each texture named as the surface it should read as.

Visible after: `--textures out.png` writes the sheet of every texture.
Needs you: nothing.
Measured: `generate_all()` takes 0.045 s in a release build and 0.34 s in a dev build on the development PC (32 threads, one thread per texture); one thread alone takes 0.42 s in release and 2.9 s in a dev build, so the aim of under 1 s holds on a single core too and the dev profile stays as it is. `kf5 --textures out.png` takes 0.45 s end to end in release, most of it the PNG encoder.
Decided during the run: the image tools the recipes share (`Grid`, `Ramp`, the blur, the bleed under a cut-out, the mean fix, the dither and `bake`) sit in `src/art/paint.rs`, beside the two files the item names; `sprites.rs` holds the three sprites and `mips.rs` the mip chain, and `textures.rs` keeps the ids, the recipes and the sheet. `Grid` turns a texel into noise coordinates (cells across and down, an optional whole-number lean), so a recipe cannot break the tiling. Why: the recipes share about a dozen helpers and one file would hold nothing else. Alternative: everything in `textures.rs`. To change: merge `paint.rs` into `textures.rs`.
Decided during the run: `noise.rs` has two families, `tiled` (repeats after a period in cells, for the textures) and `plane` (no repeat, for the terrain and the scatter of M1.3), over one integer hash and only the float operations that every machine rounds the same (`+ - * /`, `floor`, `abs`, `sqrt`), so the same seed gives the same bytes everywhere. Why: AC3 compares bytes, and `sin`, `cos` and `powf` differ in their last bits between math libraries. Alternative: a noise crate (the plan says none). To change: `src/art/noise.rs`.
Decided during the run: the sheet is 1280 x 1024: five 256-pixel cells across and four down, the 19 textures in layer order left to right and top to bottom, then the three sprites side by side at their own size in the 20th cell; cut-outs and sprites lie over `#808080`. `--textures` prints its lines once the file is written (`<layer> <name>` for each texture, then `sprite <name>` for each sprite), and `--textures` with `--screenshot`, `--size`, `--lines` or `--vsync` is a usage error, since none of them applies to a sheet (the item names only `--screenshot`). Alternative: scaled sprites, or ignoring the other options. To change: `SHEET_COLUMNS`, `SHEET_ROWS` and `sheet_from` in `src/art/textures.rs`; `parse` in `src/cli.rs`.
Decided during the run: the palette entries are written in `docs/design/look.md` and in the code as `TextureId::palette()`, a test keeps the two equal, and each texture's mean is pulled to its entry within 1 level per channel, not only within the 12 that AC3 allows. Why: the light and fog of M1.4 then start from the colours as written. Alternative: let the means float within 12. To change: `bake` in `src/art/paint.rs` and the tests of `src/art/textures.rs`.
Decided during the run: the tiling test compares the seam's mean difference with the most contrasting of the four pairs of columns (rows) on each side of it and allows 1.5 times that, where AC3 reads "no more than two neighbouring columns do". Why: against the tile's mean difference, an honest tile reached 1.7 (the strands, whose columns differ in grain), while this rule gives 0.57 to 1.15 for the 19 textures and flags a step at the seam of 3 levels of 255 in each of four textures tried (the ratio is 1.4 to 2.0 for a step of 2 levels, 1.8 to 2.9 for 3, 4.7 to 8.2 for 8); a test injects a step of 3 levels into three textures and expects the rule to fail. Alternative: the literal "two neighbouring columns", which fails on chance for some textures. To change: `seam_ratios` and `MAX_SEAM_RATIO` in the tests of `src/art/textures.rs`.
Decided during the run: `mip_chain` (`src/art/mips.rs`; the item names no mip code) scales the alpha of a texture that has any alpha under 255, a gain of 1 to 4 per level found by bisection so that as many texels reach one half as in level 0; the colour keeps the unscaled alpha as its weight, and an opaque texture gets the plain average. Why: the alpha test drops a texel under one half, and the plain average of the strands (42% of the tile is solid) keeps 35% at 16 x 16 and 20% at 8 x 8, so they would melt away with distance; with the gain the share stays within 5 points down to 16 x 16 (the strands' two finest levels, 128 x 128 and 64 x 64, stay 9 and 5 points over: half-covered blocks sit exactly on the threshold, and no gain moves some of them and not the others). Alternative: alpha-to-coverage with multisampling, or mips made by the GPU, which both keep the plain average. To change: delete `Level::gain_for` and the gain in `mip_chain`.

### M1.3 The level's shape

Depends on: M1.1

- [ ] `src/art/terrain.rs`, `trees.rs` and `props.rs` (the meshes: terrain with its baked tint, trunks, the weeping tree, rocks, the stone doorway and gate, the statue and waystone, the campfire) and `src/world/` (terrain heights, the scatter, colliders, the walk grid, the zone atmosphere function, the lights, and the spawn marker of the stranger, every item, every monster, both waystones and the gate with its slab). Pure: no GPU.
- [ ] Tests for AC3 (the meshes), the fog function and terrain reach of AC6, and AC20 (reachability, path length, nothing inside a collider, the gate shut by its slab).
- [ ] Check: AC1, AC3, AC6, AC20 (the level part).

Visible after: nothing: the level is data until M1.4 draws it.
Needs you: nothing.

### M1.4 Drawing the ravine and the forest

Depends on: M1.2, M1.3

- [ ] `src/render/world.rs`, `sky.rs`, `sprites.rs` and the shaders (fog, lights, cut-outs, motes, flames), the views `ravine-start` (the framing of `02-ravine-torches.png`), `ravine-monster` (the framing of `09-ravine-monster.png`; the empty ravine until M1.6), `forest-clearing` (the framing of `01-forest-mist.png`) and `forest-gate`; `docs/design/look.md` extended (fog and light numbers, the recipes, three patches per view), `docs/technical/rendering.md` (the passes).
- [ ] Tests for AC5 (`ravine-monster` is measured again with its monster at M1.6) and the drawn side of AC6.
- [ ] Check: AC1, AC5, AC6; each view looked at beside its reference by the main session, the differences named and fixed or listed.

Visible after: `--screenshot out.png --view ravine-start` and `--view forest-clearing` draw the two places.
Needs you: nothing (you judge the look at M1.5).

### M1.5 Walking and the HUD

Depends on: M1.4

- [ ] `src/game/bars.rs` (health and the swing bar: spend, hold at 0 for a delay, refill), `src/game/player.rs` (walk, strafe, back, run, turn, look, collision against the world's colliders, the load speed rule, a little head bob), `src/app.rs` (the loop, fixed steps with the camera interpolated and the mouse applied per frame, the grabbed cursor, Esc releasing it, pause and focus, the title with the frame rate), `src/ui/hud.rs` (the orb and the red bar live; the arc, the blue bar and the small bar empty), `--start` and `--bench`; `docs/design/gameplay.md` (Controls and Moving as built).
- [ ] Tests for AC7 to AC11 and the HUD part of AC22 (the layout function against the HUD boxes; the bars' colour pairs scored with `color-pairs`; the picture `--screenshot --hud` beside `01-forest-mist.png`).
- [ ] Check: AC1, AC7 to AC11, AC22 (HUD).

Visible after: `cargo run --release` opens the ravine; you walk, run and look through it and into the forest, with the HUD at the top left and the red bar falling while you run.
Needs you: walk the ravine and the forest, compare with the pictures in `docs/design/references/`, and say what to change in the look and the walk (stops the run).

### M1.6 Weapon, swings and the first monster

Depends on: M1.5

- [ ] `src/game/combat.rs` (the swing's phases and sweep, the bar's value as power, glancing blows, damage by kind and weakness, flinch, hit-stop), `src/game/monsters.rs`, `src/art/creatures.rs` and `src/render/creatures.rs` (the rig and the first monster, the Mawworm, in the ravine), `src/render/viewmodel.rs` and `src/art/items.rs` (both weapons in hand and their swing curves), health live in the orb, hurt and death feedback (a flash, a kick), the waystone's touch and the respawn (the first waystone stands at 125 m; before it, dying returns to the wake-up), `--weapon`, the view `ravine-fight`. The hatchet is in hand from the start until M1.7.
- [ ] Tests for AC12 to AC16 (the first monster), AC3 (their meshes) and `ravine-monster` of AC5 with its monster; `docs/design/gameplay.md` updated with the numbers as built.
- [ ] Check: AC1, AC3, AC5, AC12 to AC16.

Visible after: you hold a weapon, swing it, hurt a monster that fights back, and the red bar and the orb move; dying puts you back at the waystone.
Needs you: fight the monster with each weapon (`--start ravine --weapon hatchet`, then `--weapon maul`), and say what to change in the feel: weight, reach, timing, the bar, hits (stops the run).

### M1.7 Items and picking up

Depends on: M1.6

- [ ] `src/game/items.rs` (items, the pack, the four slots, the load, defence by kind, the herb), the pickup state and the item cue (`docs/design/gameplay.md` says for how long and what the world does meanwhile), items lying at their final places against walls and rocks, the meshes of the three armour pieces and the herb (`src/art/items.rs`), the start no longer gives the hatchet (it lies against the cliff; `--start` and `--weapon` give the checking loadouts of Design).
- [ ] Tests for AC17, AC18 and AC3 (the item meshes); the `item-get` picture beside `06-item-get.png`.
- [ ] Check: AC1, AC3, AC17, AC18.

Visible after: the action key takes the items lying around, with the floating cue, and they go into the pack (the equipment screen comes next).
Needs you: look at the item cue's picture beside `06-item-get.png` (at the end).

### M1.8 Text and the equipment screen

Depends on: M1.7

- [ ] `src/font.rs` and the text drawing of Design's Text bullet, `src/game/texts.rs`, the humanoid rig as a grey mannequin (`src/art/creatures.rs`) wearing the worn pieces, `src/ui/equipment.rs` and `src/render/preview.rs` (the screen of `07-equipment-weapon.png`: the item turning in its panel, the slot and item triangles, the `E` badge, the load; the keys of `docs/design/gameplay.md`), `--screenshot --menu equipment [--slot ...]`.
- [ ] Tests for AC23 (every character of the strings has a glyph; wrapping), the equipment part of AC22 (the layout function against the boxes; the screen's colour pairs) and the equipment screen's pause of AC8; pictures of the weapon and legs slots beside `07-equipment-weapon.png` and `08-equipment-legs.png`.
- [ ] Check: AC1, AC8 (equipment), AC22 (equipment), AC23.

Visible after: Tab opens the equipment screen; E wears and takes off; a heavy load stops your running.
Needs you: look at the screen's pictures beside `07` and `08` (at the end).

### M1.9 The stranger and the opening

Depends on: M1.8

- [ ] The stranger (the humanoid rig with a hood, a seat, a campfire with its light), `src/game/dialogue.rs` and `src/ui/conversation.rs` (the dimmed scene, typed text at the lower left, press to go on), `src/game/story.rs` (the flags: woke, talked, took the weapon, readied it; the hints and prompts), the wake-up (the fade in and the rising view), his lines in `texts.rs`, `--start stranger`.
- [ ] Tests for AC19 and the conversation part of AC22; the `stranger` picture (the longest line) beside `04-dialogue-line.png` and the `ravine-stranger` picture beside `03-dialogue-start.png` and `05-item-by-cliff.png`.
- [ ] Check: AC1, AC19, AC22 (conversation).

Visible after: the game opens with the wake-up; the stranger talks and points to the weapon; you take it, ready it and go.
Needs you: look at the conversation's pictures beside `03`, `04` and `05` (at the end).

### M1.10 The forest, the guardian and the ending

Depends on: M1.9

- [ ] The walking undead and the guardian (their rows of the Monsters table, the humanoid rig with gear), the remaining monsters and pickups placed as `docs/design/gameplay.md` lays out, the second waystone, the stone gate that opens when the guardian dies, the end trigger, the closing screen and its text, the new game reset, `--start forest|gate`.
- [ ] Tests for AC16 (all kinds), the gate of AC20 and AC21; the `forest-gate` picture.
- [ ] Check: AC1, AC16, AC20, AC21.

Visible after: the game can be played from the wake-up to the ending.
Needs you: nothing.

### M1.11 Sound

Depends on: M1.10

- [ ] `src/audio/` (`synth.rs` pure sounds from sines, filtered noise and envelopes; `mixer.rs`; `device.rs` the one file naming a `cpal` type, on its own thread, silent with one warning when there is no output; `KF5_AUDIO=off` opens nothing, and the window tests set it), `docs/design/sound.md` (the table of sounds and when each plays: wind, footsteps by ground, swings and the clink of a glancing blow, hits, monster cries, the fire, the item cue, the gate), `--sounds out.wav`, the Volume setting, an entry in `docs/decisions.md` for the audio crate.
- [ ] Tests for AC24; `AGENTS.md` (the audio invariants).
- [ ] Check: AC1, AC24.

Visible after: the game has sound everywhere; `--sounds out.wav` writes every sound.
Needs you: nothing (you judge the sound in the playthrough).

### M1.12 Title, pause menu and README

Depends on: M1.10

- [ ] `src/ui/title.rs` (the forest in the background, the name and one prompt), the pause menu (`src/menu/`, adapted from `Dungeon`'s: Resume, Volume when M1.11 is done, V-Sync, Quit; Esc), `README.md` (what it is, how to run it; written with the `user-docs` skill), `docs/roadmap.md` (M1 removed when you accept it), the plan's decisions moved to `docs/decisions.md` when they pass its test.
- [ ] Tests for AC25 and the pause menu's part of AC8.
- [ ] Check: AC1 to AC25 (AC24 only if M1.11 is done), once more in full.

Visible after: the finished prototype.
Needs you: play it through, about 10 minutes, and say whether M1 is accepted (at the end).
