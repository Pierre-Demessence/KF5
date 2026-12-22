# Backlog

Everything not done yet: bugs, debt, ideas and deferred work. One line per entry, `B<n>` IDs never reused. Each entry sits in the section of its kind, and entries stand in ID order within a section: a new entry goes last in its section, and an entry whose kind changes moves to its new section at its ID's place.

- **Bugs**: the game, a tool or a test does something wrong now.
- **Debt**: the code breaks a rule of the project or will cost later, with nothing wrong on screen.
- **Watch after updates**: a check to run again when a dependency changes, dropped once it passes.
- **Look**: where the picture falls short of the user's pictures in `docs/design/references/`, or moves roughly. Such an entry asks for the quality of the look, not for a likeness: the original is an inspiration, not a blueprint (`docs/decisions.md` D4).
- **Features**: play and content not built yet.

Next ID: B35

## Bugs

- B23 Flaky crash of `tests/mesh_sheets.rs` in debug builds: about 1 run in 8 (8 of 60 at the code before M1.7 part b2) ends with exit code 0xc0000005, an access violation in `Raster::draw` at the line that maps `mix` over the three colour channels, through a stack pointer that has lost its upper 32 bits, and it passes on a rerun; a release build never crashed, and the repository has no `unsafe`. The cause is not known. It did not come back in 28 debug runs, four at a time, at the code after B9, which a crash in 1 run of 8 would allow about 1 time in 40. Suspects: the toolchain's debug code (rustc 1.99.1) or the machine (13th-generation Intel Core CPUs such as this i9-13900K have a known instability that crashes programs at random), the likelier one: the Windows log of this machine holds 77 blue screens in nine weeks and access violations in Defender, Windows Search and Chrome, though none of this test. To tell them apart, run `cargo test --test mesh_sheets` about 40 times on another machine, or with that line written without `map`. If `cargo test` fails with this exit code, run it again.
- B26 The model viewer's weapon clips (`Clip::Swing` and `Clip::Stage` in `src/viewer/models.rs`) pose the weapon with `swing_pose` alone, without the hand and arm the game's view-model draws with it (`hand_mesh`, `forearm_mesh`, `upper_arm_mesh` and `arm_matrices` in `src/art/hand.rs`), so a clip shows a swing that differs from the game's.

## Debt

## Watch after updates

- B11 Device teardown: `Gpu`'s `Drop` in `src/render/gpu.rs` leaks the device because `Dungeon` ended with exit code 2173 when it destroyed its own at exit (Vulkan and Direct3D 12 both loaded, NVIDIA GeForce RTX 4080, wgpu 31.0.1); this program exited 0 without the leak in 14 runs (the window, debug and release, and `--screenshot`), so retry removing the leak after each wgpu update, and report the crash upstream if it shows.
- B12 Audit warning: `cargo audit` reports `ttf-parser` 0.25.1 as unmaintained (RUSTSEC-2026-0192, no fix); only `winit`'s Wayland title-bar code pulls it in, so it is not built on Windows (`cargo tree -i ttf-parser` prints nothing there). Run `cargo audit` after each `winit` update and drop this entry when the warning goes.

## Look

- B15 The surfaces are smoother than the references': the cliffs and the ground show soft blobs where the pictures show rock facets, streaks and leaf litter, and the ground stretches into streaks at a grazing angle. More detail at close range for the ground and cliff textures (`src/art/textures.rs`, `fs_ground` in `src/render/shaders/world.wgsl`).
- B27 The view jumps on each step of the doorway's stairs: the eye stays level for the 0.13 s a tread takes at a walk, then rises 0.2 m in one step of 1/60 s, four times in a row (`Player::step` in `src/game/player.rs` puts the eye at `Ground::height`). Make it glide: the eye eases toward the ground's height over about the time one tread takes, up and down, and the player's own height, speed and collisions stay as they are.
- B30 The foot of a forest bank shows a row of teeth: pale triangles 1 m apart where the floor meets the moss, seen along the bank (`--view forest-clearing --yaw 180`), at the old bank height as at the new. The cause is the texture mix of the ground's 1 m triangles where the floor's share gives way to the moss's (`shares` in `src/world/meshes.rs`, `docs/technical/meshes.md`): drawn with one texture everywhere the teeth all but vanish, and with an even baked light they stay.
- B32 Distant trees cut flat stripes out of the clouds: past the fog's end a trunk or a leaf card takes the sky's colour without its clouds (`haze` in `src/render/shaders/common.wgsl`, while `fs_sky` in `sky.wgsl` adds the clouds on top), so the forest beyond the ravine shows as plain grey bars and speckles over the storm sky (`--view ravine-start`, `--view ravine-fight`).
- B33 Lamps cast no shadows: a torch or the campfire lights a surface turned toward it through a wall (the cliff beside the doorway's outer walls glows, `--view ravine-start`), and nothing standing in a lamp's light darkens the stone behind it, so the lit places look flat and the dark is less deep than the mood asks for. The lamps do not move, so each one's shadows can be worked out once; `point_lights` in `src/render/shaders/common.wgsl` would read them. Plan: `docs/plans/b33-lamp-shadows.md`.
- B34 Monsters and people cast no shadow in a lamp's light: B33's shadow maps are drawn once, from the level alone, so the stranger by his fire (M1.9) and the undead and the guardian by the gate's torches (M1.10) will throw none. The stranger sits still, so he could be drawn into the campfire's map at load; one that walks needs the maps of the lamps in its reach redrawn each frame.

## Features

- B1 Gamepad: play with a dual-stick pad as the original does; needs the `gilrs` crate and a pad to test with, and `src/input.rs` is the one place that names key types.
- B2 Caves and dungeons: interiors with their own builder, textures, torches and doors, as the original has; none of the user's pictures in `docs/design/references/` shows one, `docs/design/references/king-s-field-iv.md` has notes from press screenshots, and `src/world/` and `src/game/` stay free of drawing code so an interior can sit beside the terrain.
- B3 Saving: position, pack, worn items and killed monsters kept between runs; it persists data on disk, so where and in what form need a decision first.
- B4 Magic: spells cast with the blue bar and the magic points of the arc around the orb (M1 draws both empty), mushrooms that restore magic, sword magic; read the original's rules first (`docs/design/references/king-s-field-iv.md`).
- B5 More content: weapons, armour, monsters, places, the six elements and resistances to them, poison and other ailments, swimming with the small breath bar, falls and fall damage, weapon wear and repair.
- B6 Shields and guarding.
- B7 Levels, experience and stats.
- B8 Key rebinding and a controls page in the pause menu.
