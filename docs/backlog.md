# Backlog

Everything not done yet: bugs, debt, ideas and deferred work. One line per entry, `B<n>` IDs never reused. Each entry sits in the section of its kind, and entries stand in ID order within a section: a new entry goes last in its section, and an entry whose kind changes moves to its new section at its ID's place.

- **Bugs**: the game, a tool or a test does something wrong now.
- **Debt**: the code breaks a rule of the project or will cost later, with nothing wrong on screen.
- **Watch after updates**: a check to run again when a dependency changes, dropped once it passes.
- **Look**: where the picture falls short of the user's pictures in `docs/design/references/`. Such an entry asks for the quality of the look, not for a likeness: the original is an inspiration, not a blueprint (`docs/decisions.md` D4).
- **Features**: play and content not built yet.

Next ID: B32

## Bugs

- B27 The doorway's treads raise only the player: a monster that follows the player into the notch, an item dropped there and the walk grid read the terrain's height and sink into the steps, and the player's eye jumps 0.2 m at each riser (`Ground::height` in `src/game/player.rs`, `Stairs::height` in `src/world/stairs.rs`); monsters and items would take `Stairs::height`, and the eye would ease toward the ground.
- B10 Monsters that steer round obstacles: M1 monsters walk straight at the player and slide along trunks and rocks, so one can stall behind a trunk; a search on the walk grid of `src/world/` fixes it.
- B23 Flaky crash of `tests/mesh_sheets.rs` in debug builds: about 1 run in 8 (8 of 60 at the code before M1.7 part b2) ends with exit code 0xc0000005, an access violation in `Raster::draw` at the line that maps `mix` over the three colour channels, through a stack pointer that has lost its upper 32 bits, and it passes on a rerun; a release build never crashed, and the repository has no `unsafe`. The cause is not known. Suspects: the toolchain's debug code (rustc 1.99.1) or the machine (13th-generation Intel Core CPUs such as this i9-13900K have a known instability that crashes programs at random). To tell them apart, run `cargo test --test mesh_sheets` about 40 times on another machine, or with that line written without `map`. If `cargo test` fails with this exit code, run it again.
- B26 The model viewer's weapon clips (`Clip::Swing` and `Clip::Stage` in `src/viewer/models.rs`) pose the weapon with `swing_pose` alone, without the hand and forearm the game's view-model draws with it (`hand_mesh`, `forearm_mesh` and `forearm_matrix` in `src/art/hand.rs`), so a clip shows a swing that differs from the game's.

## Debt

## Watch after updates

- B11 Device teardown: `Gpu`'s `Drop` in `src/render/gpu.rs` leaks the device because `Dungeon` ended with exit code 2173 when it destroyed its own at exit (Vulkan and Direct3D 12 both loaded, NVIDIA GeForce RTX 4080, wgpu 31.0.1); this program exited 0 without the leak in 14 runs (the window, debug and release, and `--screenshot`), so retry removing the leak after each wgpu update, and report the crash upstream if it shows.
- B12 Audit warning: `cargo audit` reports `ttf-parser` 0.25.1 as unmaintained (RUSTSEC-2026-0192, no fix); only `winit`'s Wayland title-bar code pulls it in, so it is not built on Windows (`cargo tree -i ttf-parser` prints nothing there). Run `cargo audit` after each `winit` update and drop this entry when the warning goes.

## Look

- B9 Smooth text: an outline or stroke font made by code, closer to the smooth serif face of the user's pictures than the 5 x 9 pixel font M1 draws large with smoothing; it replaces the glyph tables in `src/font.rs` and keeps the text drawing in `src/ui/`.
- B15 The surfaces are smoother than the references': the cliffs and the ground show soft blobs where the pictures show rock facets, streaks and leaf litter, and the ground stretches into streaks at a grazing angle. More detail at close range for the ground and cliff textures (`src/art/textures.rs`, `fs_ground` in `src/render/shaders/world.wgsl`).
- B17 A torch's flame is a teardrop with a round halo; the reference's is a flat bowl of light with a wide orange halo that also warms the wall behind it. A flame texture and halo closer to it (`SpriteId::Flame` in `src/art/sprites.rs`, the halo in `src/render/sprites.rs`).
- B30 The foot of a forest bank shows a row of teeth: pale triangles 1 m apart where the floor meets the moss, seen along the bank (`--view forest-clearing --yaw 180`), at the old bank height as at the new. Unconfirmed cause: the texture mix of the ground's 1 m triangles where the floor's share gives way to the moss's (`shares` in `src/world/meshes.rs`, `docs/technical/meshes.md`).
- B31 The trees end bare: a slim trunk has a few leaf cards at its top and no branch, and a giant's capped top shows against the sky as if cut. Give the slim trunks 3 to 5 branches from their upper half, thin tubes leaning up and out, each with a cluster of leaf cards, as well as their crown (budget 150 to about 350 triangles). Make the giants 80 to 100 m tall, so that their tops are past the fog's end (75 m) from anywhere on the lane and dissolve into the sky, and give them a canopy: branches with leaf clusters from about 25 to 45 m up, reaching 8 to 10 m out, with gaps so the pale sky still shows (budget 450 to about 1 200). Keep the ground's baked shadow bands as long as a 45 m giant's, or the whole forest floor goes dark. Check the forest view's brightness and its far-mist patch against the reference (`src/art/trees.rs`, `GIANT` and `BANK_GIANT` in `src/world/scatter.rs`, `casters_of` in `src/world/meshes.rs`).

## Features

- B1 Gamepad: play with a dual-stick pad as the original does; needs the `gilrs` crate and a pad to test with, and `src/input.rs` is the one place that names key types.
- B2 Caves and dungeons: interiors with their own builder, textures, torches and doors, as the original has; none of the user's pictures in `docs/design/references/` shows one, `docs/design/references/king-s-field-iv.md` has notes from press screenshots, and `src/world/` and `src/game/` stay free of drawing code so an interior can sit beside the terrain.
- B3 Saving: position, pack, worn items and killed monsters kept between runs; it persists data on disk, so where and in what form need a decision first.
- B4 Magic: spells cast with the blue bar and the magic points of the arc around the orb (M1 draws both empty), mushrooms that restore magic, sword magic; read the original's rules first (`docs/design/references/king-s-field-iv.md`).
- B5 More content: weapons, armour, monsters, places, the six elements and resistances to them, poison and other ailments, swimming with the small breath bar, falls and fall damage, weapon wear and repair.
- B6 Shields and guarding.
- B7 Levels, experience and stats.
- B8 Key rebinding and a controls page in the pause menu.
