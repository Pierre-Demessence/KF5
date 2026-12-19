# Backlog

Everything not done yet: bugs, debt, ideas and deferred work. One line per entry, `B<n>` IDs never reused. Each entry sits in the section of its kind, and entries stand in ID order within a section: a new entry goes last in its section, and an entry whose kind changes moves to its new section at its ID's place.

- **Bugs**: the game, a tool or a test does something wrong now.
- **Debt**: the code breaks a rule of the project or will cost later, with nothing wrong on screen.
- **Watch after updates**: a check to run again when a dependency changes, dropped once it passes.
- **Look**: where the picture falls short of the user's pictures in `docs/design/references/`. Such an entry asks for the quality of the look, not for a likeness: the original is an inspiration, not a blueprint (`docs/decisions.md` D4).
- **Features**: play and content not built yet.

Next ID: B27

## Bugs

- B10 Monsters that steer round obstacles: M1 monsters walk straight at the player and slide along trunks and rocks, so one can stall behind a trunk; a search on the walk grid of `src/world/` fixes it.
- B18 Monster strikes should be hitbox based: the worm's damage lands when its head lands (the strike's visible moment), not at the first step of the strike while the head is still rearing (`Monster::step` in `src/game/monsters.rs`, the strike's curve in `src/art/creatures.rs`). The user's feel note after M1.6.
- B23 Flaky crash of `tests/mesh_sheets.rs` in debug builds: about 1 run in 8 (8 of 60 at the code before M1.7 part b2) ends with exit code 0xc0000005, an access violation in `Raster::draw` at the line that maps `mix` over the three colour channels, through a stack pointer that has lost its upper 32 bits, and it passes on a rerun; a release build never crashed, and the repository has no `unsafe`. The cause is not known. Suspects: the toolchain's debug code (rustc 1.99.1) or the machine (13th-generation Intel Core CPUs such as this i9-13900K have a known instability that crashes programs at random). To tell them apart, run `cargo test --test mesh_sheets` about 40 times on another machine, or with that line written without `map`. If `cargo test` fails with this exit code, run it again.
- B26 The model viewer's weapon clips (`Clip::Swing` and `Clip::Stage` in `src/viewer/models.rs`) pose the weapon with `swing_pose` alone, without the hand and forearm the game's view-model draws with it (`hand_mesh`, `forearm_mesh` and `forearm_matrix` in `src/art/hand.rs`), so a clip shows a swing that differs from the game's.

## Debt

- B13 Inexact math in the level's data code: `steepest_rise` in `src/world/walk.rs` calls `tan` (and `Terrain::slope` in `src/world/terrain.rs` calls `atan`; only tests use it), which math libraries round differently in their last bit, while `AGENTS.md` says the level's build uses only exactly rounded operations. The tangent of 45 degrees is 1, so `steepest_rise` can be a constant, and `slope` can take an exact form or leave the build; then `tests/layers.rs` can scan all of `src/world/` outside its tests, as it scans `src/art/` and the two mesh files.

## Watch after updates

- B11 Device teardown: `Gpu`'s `Drop` in `src/render/gpu.rs` leaks the device because `Dungeon` ended with exit code 2173 when it destroyed its own at exit (Vulkan and Direct3D 12 both loaded, NVIDIA GeForce RTX 4080, wgpu 31.0.1); this program exited 0 without the leak in 14 runs (the window, debug and release, and `--screenshot`), so retry removing the leak after each wgpu update, and report the crash upstream if it shows.
- B12 Audit warning: `cargo audit` reports `ttf-parser` 0.25.1 as unmaintained (RUSTSEC-2026-0192, no fix); only `winit`'s Wayland title-bar code pulls it in, so it is not built on Windows (`cargo tree -i ttf-parser` prints nothing there). Run `cargo audit` after each `winit` update and drop this entry when the warning goes.

## Look

- B9 Smooth text: an outline or stroke font made by code, closer to the smooth serif face of the user's pictures than the 5 x 9 pixel font M1 draws large with smoothing; it replaces the glyph tables in `src/font.rs` and keeps the text drawing in `src/ui/`.
- B14 The ravine's stone doorway is a free-standing block with its torches in front, so it reads as a box set on the ground and not as part of the place. A doorway cut into the cliff, with its torches inside it, would belong to the cliff (`RavineDoorway` in `src/art/props.rs`, placed by `src/world/props.rs`; the cliff's shape is `Walkable` in `src/world/layout.rs`).
- B15 The surfaces are smoother than the references': the cliffs and the ground show soft blobs where the pictures show rock facets, streaks and leaf litter, and the ground stretches into streaks at a grazing angle. More detail at close range for the ground and cliff textures (`src/art/textures.rs`, `fs_ground` in `src/render/shaders/world.wgsl`).
- B16 The forest is smaller than `01-forest-mist.png`: its trunks are thin and evenly spaced where the picture has a few huge pale ones, and its banks are lower than the large mossy bank that fills the frame there (`src/world/scatter.rs`, `src/art/trees.rs`, the ground's height in `src/world/terrain.rs`).
- B17 A torch's flame is a teardrop with a round halo; the reference's is a flat bowl of light with a wide orange halo that also warms the wall behind it. A flame texture and halo closer to it (`SpriteId::Flame` in `src/art/sprites.rs`, the halo in `src/render/sprites.rs`).

## Features

- B1 Gamepad: play with a dual-stick pad as the original does; needs the `gilrs` crate and a pad to test with, and `src/input.rs` is the one place that names key types.
- B2 Caves and dungeons: interiors with their own builder, textures, torches and doors, as the original has; none of the user's pictures in `docs/design/references/` shows one, `docs/design/references/king-s-field-iv.md` has notes from press screenshots, and `src/world/` and `src/game/` stay free of drawing code so an interior can sit beside the terrain.
- B3 Saving: position, pack, worn items and killed monsters kept between runs; it persists data on disk, so where and in what form need a decision first.
- B4 Magic: spells cast with the blue bar and the magic points of the arc around the orb (M1 draws both empty), mushrooms that restore magic, sword magic; read the original's rules first (`docs/design/references/king-s-field-iv.md`).
- B5 More content: weapons, armour, monsters, places, the six elements and resistances to them, poison and other ailments, swimming with the small breath bar, falls and fall damage, weapon wear and repair.
- B6 Shields and guarding.
- B7 Levels, experience and stats.
- B8 Key rebinding and a controls page in the pause menu.
