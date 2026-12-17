# Backlog

Everything not done yet: bugs, debt, ideas and deferred work. One line per entry, `B<n>` IDs never reused, entries in ID order.

Next ID: B14

- B1 Gamepad: play with a dual-stick pad as the original does; needs the `gilrs` crate and a pad to test with, and `src/input.rs` is the one place that names key types.
- B2 Caves and dungeons: interiors with their own builder, textures, torches and doors, as the original has; none of the user's pictures in `docs/design/references/` shows one, `docs/design/references/king-s-field-iv.md` has notes from press screenshots, and `src/world/` and `src/game/` stay free of drawing code so an interior can sit beside the terrain.
- B3 Saving: position, pack, worn items and killed monsters kept between runs; it persists data on disk, so where and in what form need a decision first.
- B4 Magic: spells cast with the blue bar and the magic points of the arc around the orb (M1 draws both empty), mushrooms that restore magic, sword magic; read the original's rules first (`docs/design/references/king-s-field-iv.md`).
- B5 More content: weapons, armour, monsters, places, the six elements and resistances to them, poison and other ailments, swimming with the small breath bar, falls and fall damage, weapon wear and repair.
- B6 Shields and guarding.
- B7 Levels, experience and stats.
- B8 Key rebinding and a controls page in the pause menu.
- B9 Smooth text: an outline or stroke font made by code, closer to the smooth serif face of the user's pictures than the 5 x 9 pixel font M1 draws large with smoothing; it replaces the glyph tables in `src/font.rs` and keeps the text drawing in `src/ui/`.
- B10 Monsters that steer round obstacles: M1 monsters walk straight at the player and slide along trunks and rocks, so one can stall behind a trunk; a search on the walk grid of `src/world/` fixes it.
- B11 Device teardown: `Gpu`'s `Drop` in `src/render/gpu.rs` leaks the device because `Dungeon` ended with exit code 2173 when it destroyed its own at exit (Vulkan and Direct3D 12 both loaded, NVIDIA GeForce RTX 4080, wgpu 31.0.1); this program exited 0 without the leak in 14 runs (the window, debug and release, and `--screenshot`), so retry removing the leak after each wgpu update, and report the crash upstream if it shows.
- B12 Audit warning: `cargo audit` reports `ttf-parser` 0.25.1 as unmaintained (RUSTSEC-2026-0192, no fix); only `winit`'s Wayland title-bar code pulls it in, so it is not built on Windows (`cargo tree -i ttf-parser` prints nothing there). Run `cargo audit` after each `winit` update and drop this entry when the warning goes.
- B13 Inexact math in the level's data code: `steepest_rise` in `src/world/walk.rs` calls `tan` (and `Terrain::slope` in `src/world/terrain.rs` calls `atan`; only tests use it), which math libraries round differently in their last bit, while `AGENTS.md` says the level's build uses only exactly rounded operations. The tangent of 45 degrees is 1, so `steepest_rise` can be a constant, and `slope` can take an exact form or leave the build; then `tests/layers.rs` can scan all of `src/world/` outside its tests, as it scans `src/art/` and the two mesh files.
