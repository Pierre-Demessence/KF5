# KF5

A desktop game: a first-person prototype in the style of King's Field IV, with every texture, model and sound made by code. Rust 1.99 (pinned in `mise.toml`; run commands through mise, e.g. `mise exec -- cargo test`), edition 2024, one package (a library with everything and a thin binary, so tests call the drawing directly), wgpu + winit + glam, no game engine (D1). Windows is the target and the code stays portable. `S:/Dev/Rust/Games/Dungeon` and `S:/Dev/Rust/Games/Voxels` are the models for the stack and the layout (read-only from here).

## Commands

Run each through mise, from the project folder (`mise exec -- cargo …`).

- `cargo run --release` opens the window; `cargo run --release -- --screenshot out.png [--view NAME]` draws one of the four views (`--help` names them; also `--time`, `--yaw`, `--seed`) without a window and exits (it needs a GPU); `-- --textures out.png` paints every texture, writes the sheet of them and names them on stdout (no window, no GPU); `-- --help` lists the options. Exit codes: 0 done, 1 a runtime error (no GPU adapter, an unwritable path), 2 a usage error.
- The checks, each of which must pass: `cargo build`, `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `cargo audit`.
- `RUST_LOG=kf5=debug` raises the log level (the default is `warn,wgpu_hal=error,kf5=info`); `WGPU_BACKEND` limits the graphics backends, as in wgpu.
- `tests/gpu.rs` and `tests/views.rs` draw in-process through the library; they skip, with a message, without a GPU adapter. `tests/smoke.rs` starts the binary: its two window-closing tests run on Windows only and set `KF5_OFFSCREEN_WINDOW`, which opens the window off every screen, without the focus or a taskbar button, so no window pops up; its window tests skip, with a message, without a desktop (the closing ones also without an adapter). Every test that opens a GPU device or a window takes the one lock of `tests/common/mod.rs`, so they run one at a time. Pictures that checks draw go under `target/shots/`, which git ignores. `tests/textures.rs` starts the binary with `--textures`; it needs no GPU, so it takes no lock and never skips.

## Layout

One package: the library `kf5` (`src/lib.rs`) holds everything, and `src/main.rs` only calls `kf5::cli::run`.

- `src/cli.rs`: the command line, the usage text, the exit codes. `src/app.rs`: the window, the event loop, the play clock, the title. `src/headless.rs`: `--screenshot`, `--textures` and the PNG writer.
- `src/input.rs`: the actions and the held keys; the one non-test file that names winit's key and button types.
- `src/pixels.rs`: `Canvas`, the CPU image of the overlay (HUD, screens, text).
- `src/render/`: everything that names a wgpu type, with `src/app.rs`. `mod.rs` holds `Renderer` and the order of the frame; `gpu.rs`, `surface.rs`, `offscreen.rs`, `targets.rs` (the picture's size), `camera.rs`, `present.rs` and `overlay.rs` with their `shaders/`; `scene.rs` (`Scene`: the level, its meshes and the mip chains of the textures, made without a GPU), `texture_array.rs`, `bindings.rs` and `globals.rs` (what every pass of the picture reads once a frame: the uniform, the fog, the nearest lights), `frustum.rs` (which chunks are in view), and the passes of the picture, `sky.rs` and `world.rs`, with `shaders/common.wgsl`, `sky.wgsl` and `world.wgsl`.
- `src/art/`: everything painted by code, pure (no wgpu, winit or clock): `noise.rs` (seeded noise, tileable and plane), `paint.rs` (the tools the recipes share: grid, ramps, blur, the bake into bytes), `textures.rs` (the nineteen tiles by `TextureId`, in the GPU's layer order, and the `--textures` sheet), `sprites.rs` (the three sprites by `SpriteId`), `mips.rs` (`mip_chain`: the mip levels, with a cut-out's alpha scaled to keep its shape), `trig.rs` (`yaw_of`, `forward_of`, `sin_cos`: the turns, exactly rounded), `mesh.rs` (`Vertex`, `Mesh`, `Aabb`: what every mesh is made of), `terrain.rs` (the ground in chunks, with its baked light), `shapes.rs` (what the next two share: the objects' baked light, paint and shaper), `trees.rs` (trunk, giant, weeping tree), `props.rs` (rocks and the authored props).
- `src/world/`: the level as data, pure: `path.rs` (the 330 m centreline), `layout.rs` (where each place is, the walkable shape), `terrain.rs` (the height grid), `atmosphere.rs`, `colliders.rs`, `props.rs`, `markers.rs` (spawns), `lights.rs`, `scatter.rs` (the only part the seed changes), `walk.rs` (the step rule, the walk grid), `views.rs` (the four named views), `meshes.rs` (`LevelMeshes`: the level's chunks of meshes) and `objects.rs` (each tree, rock and prop as meshes, the gate's slab apart), the two files that know both the level and `art`; `World::build(seed)` makes all the data.
- `tests/`: `assets.rs` (D2), `gpu.rs`, `smoke.rs`, `textures.rs`, `layers.rs` (what `src/world/` may not name, and what `src/art/` and the two mesh files of `src/world/` may not use), `views.rs` (draws the four views and checks the fog, the sky and the textures on the GPU), `world_map.rs` (draws the level from above), `terrain_map.rs` (draws the ground's textures and light from above), `mesh_sheets.rs` (draws the trees, rocks and props), `common/mod.rs` (the lock, and what the files that start the binary share).

## Invariants

- Every texture, model, font and sound comes from code: no image, model, font or sound file under `src/` or `assets/` (`tests/assets.rs`, D2). Nothing is downloaded. The pictures in `docs/design/references/` are the owner's, for comparison only, and the game never loads them; they are tracked so every checkout has them, and they must leave the history, not only the files, before the repository is ever published.
- The look is smooth: filtered textures, correct perspective, no vertex wobble, no colour steps; colour is written as display values with no sRGB step (D3).
- The art code in `src/art/` uses only exactly rounded float operations (arithmetic, `sqrt`, comparisons, `round`), never `sin`, `cos`, `powf`, `exp` or `ln`, so a seed gives the same bytes on every machine; the tests of `noise.rs` pin some values to their last bit, and `tests/layers.rs` scans the text of `src/art/` and of `src/world/meshes.rs` and `objects.rs`, outside their tests, for those operations, a clock and wgpu or winit. It never imports `src/world/` (the same scan): `src/world/meshes.rs` and `objects.rs` hand it plain data.
- Nothing of the original game's content is reused: every creature, item, name and line is invented (`docs/design/gameplay.md`).
- `src/game/` and `src/world/` know nothing of wgpu or winit (`tests/layers.rs`): they take input and fixed steps of 1/60 s and give events. The numbers a player feels sit in `src/game/tuning.rs`, one constant each; the player's radius, step height and slope limit (`src/world/walk.rs`) and the monsters' radii (`src/world/markers.rs`) live in `src/world/`, since the level's own tests need them and `world` cannot import `game`, and `tuning.rs` re-exports them.
- The level's build in `src/world/` uses only exactly rounded float operations, like `src/art/`, and turns directions into yaws with `art::trig`'s `yaw_of` and `forward_of`, so a seed gives the same level on every machine; only the scatter depends on the seed.
- Move keys are physical positions (WASD is ZQSD on AZERTY); the mouse is not inverted.
- Units are metres, y up; yaw 0 looks north and grows clockwise.
- `Gpu` never destroys its device: its `Drop` in `src/render/gpu.rs` leaks it, since `Dungeon` ended with exit code 2173 when it destroyed its own at exit. Closing the window must exit 0 (B11).

## Docs map

- `docs/roadmap.md`: milestones. `docs/backlog.md`: everything not done. `docs/decisions.md`: why no game engine, why all art comes from code, why a smooth look. `docs/plans/`: the plan being run.
- `docs/technical/rendering.md`: how a frame is drawn: the picture rule, the passes, the overlay, the fade and dim, the uniform layouts.
- `docs/technical/world.md`: how the level is built as data: the frame, the path and its places as built, the terrain and its triangles, the air, the solids, the markers, the scatter, the walk grid, the map's legend.
- `docs/technical/meshes.md`: how the level becomes meshes: the vertex's byte layout, the chunks, the ground's triangles, textures and baked light, the pictures' legends, build times.
- `docs/design/gameplay.md`: the rules, the numbers and the world as designed. `docs/design/look.md`: the colours the code paints, starting with the palette entry of every texture, which the tests read. `docs/design/references/target-look.md`: the user's ten pictures and what was measured on them. `docs/design/references/king-s-field-iv.md`: what is known of the original game, marked confirmed, reported or unknown.
