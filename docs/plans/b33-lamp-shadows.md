# B33 Lamps cast shadows

Status: B33.1 and B33.2 are done. Next: the user's look (AC10), then B33 leaves the backlog and this plan is deleted.

## Goal

A torch or the campfire lights only what its flame can see. The stone behind a wall or a rock stays dark, so the dark is deeper round a lit place and the lit place has depth. The aim is that mood, not a likeness to a reference picture (`docs/decisions.md` D4).

## Acceptance criteria

Two measures, both clear of flames, halos, sparks and sky. "Gets a lamp's light" is "differs between two times of the clock", since only the flicker changes still stone. "Kept share" is a pixel's brightness over the same pixel of the same frame drawn from a scene whose lights all have `stand` 0 (no shadows), so the ground's texture does not count.

- AC1 WHEN a wall stands between a torch and a surface, THE surface SHALL get none of that torch's light: the cliff beside the outer side of the doorway's walls is the same at two times. Check: a test of `tests/views.rs`, seen failing before B33.2.
- AC2 WHEN the stranger's rock stands between the campfire and the ground or cliff behind it, THE place behind it SHALL get none of the fire's light, while a place as far from the fire on its open side does. Check: a test of `tests/views.rs`, seen failing before B33.2.
- AC3 WHEN a lamp burns, ITS own stand and the floor's bumps SHALL throw no shadow across what it lights: on rings 0.8 m and 3 m from the campfire, over the open side, and 0.8 m from a torch's foot, the kept share is 0.9 or more everywhere. Nearer than 0.5 m to a torch's foot its poles and clamp throw a small one. Check: a test of `tests/views.rs`.
- AC4 WHEN a surface faces a lamp with nothing between, THE surface SHALL be as bright as without shadows, with no dots, stripes or bands. Check: a test: the kept share is 0.97 or more at every pixel of a box on the doorway's inner wall beside a torch, clear of its corners; and pictures at 2560 x 1440, looked at.
- AC5 WHEN a shadow ends on a surface, ITS edge SHALL be soft, wider farther from the lamp, with no step (D3). Check: a test across the edge of the rock's shadow on the ground at two distances from the fire: the kept share falls over 4 pixels or more at 960 x 540 without rising by more than 0.03 on the way, and over a longer stretch of ground at the farther one.
- AC6 WHEN an item or a monster is in a shadow, IT SHALL not get that lamp's light; WHEN the player's eye is in one, THE weapon in hand SHALL not either, and a weapon that reaches into a wall SHALL not go dark. Check: tests with an item laid behind the doorway's wall, and with the weapon drawn from an eye in a shadow and from one close to the lit wall.
- AC7 WHEN no torch or campfire reaches what is drawn (`ravine-monster`, `ravine-fight`, `forest-clearing`, the equipment screen, the title), THE picture SHALL be as before, within 1 level per channel. Check: `--screenshot` files of the commit before B33.1 and of the new build compared pixel by pixel.
- AC8 WHEN the views are drawn, THEIR brightness, colour and patches, and the stone beside a torch and over the door, SHALL stay in the ranges the tests hold now. Check: the existing tests of `tests/views.rs`, limits unchanged but one: `item-get`'s ground at the feet lies in the shadow of the stranger's rock, which AC2 asks for, so its least distance from the fog goes from 8 to 7 levels (7.9 measured; 10.3 without shadows, under 1 with no ground).
- AC9 WHEN the window starts in a release build at `--start ravine`, THE game SHALL be ready within 3 s, and the same arguments SHALL still give the same picture. Check: the log's `ready in` line; the existing tests of `tests/gpu.rs`.
- AC10 WHEN the user looks at the doorway and the stranger's fire, THE places SHALL read as darker and deeper. Check: the user's look at the end of B33.2.

## Design

**How.** Each of the five flames gets a shadow map: a cube of six depth pictures taken from the flame, which says how far the light gets each way. The GPU draws them once, in `Renderer::new`, from the level's meshes it already holds, and never again. `point_lights` then asks the map, for each lamp in reach, whether the surface is nearer than what the flame sees. The lamps' strength, flicker and falloff stay as they are; the shadows stand still while the light flickers. A shadow takes all of a lamp's light, the campfire's glow on every side included (`facing` 0.6), so the far side of a rock goes dark.

Rejected: baking the shadows into the vertices (the ground has one each metre, too coarse for an edge; monsters and the weapon would get none), and maps redrawn each frame (nothing that casts moves).

**What casts.** The ground and the solid objects (`terrain` and `opaque` of the chunks whose box meets the lamp's reach), both faces drawn, since the doorway's walls have no outer side.

- *The lamp's own stand does not.* A torch's cup is right under its flame and would black out all the ground below. A new number of `Light`, `stand`, is how far from the flame a thing starts to cast, used as the maps' near plane: torch 0.35 m, campfire 0.5 m (stones and logs), waystone 0. The lower poles and the iron clamp under a torch are farther than that and throw a small shadow at its foot, which sets it on the ground. The wall beside a torch is 0.65 m away, so it is never cut.
- *Waystones cast none* (`stand` 0): the light sits inside the statue, which would block all of it, and it is a glow, not a flame.
- *The gate's slab does not.* While it is shut nobody sees behind it, and when it sinks (M1.10) the light goes through with no map to redraw.
- *Leaf cards do not*: thin leaves would sparkle in a map.
- *Monsters, items and people do not*, since the maps are drawn once. They still receive shadows. B34 in the backlog holds the rest.

**The maps** (`src/render/shadows.rs`, `shaders/shadow.wgsl`). One `Depth32Float` cube array, 512 x 512 a face, one cube for each light with a `stand` in the order of `Lights::all` (5 cubes, 31 MB). The eye of a map is the middle of the flame (the light's position plus half its `flame_height`); from the foot of the fire it would see every bump of the floor edge-on. Near plane `stand`, far plane the reach plus that half height. Position is the only vertex field read; the pass has a group of its own for its matrix, since a texture cannot be drawn into and read through group 0 at once. The faces' matrices are a pure function with a test against the cube-map convention (which mirrors a face), without a GPU.

**Reading them** (`common.wgsl`). Group 0 gains the cube array and a comparison sampler with a linear filter; `Bindings::new` and `another` give every set the same view, so every pass has them. The texture must exist before the bindings and be drawn after `WorldPass::new` has uploaded the meshes. A light slot grows from 32 to 48 bytes: `rise` (half the flame), `stand`, `map` (the cube's number, -1 for none; `LightSlot::OFF` has -1) and padding; `Globals` goes from 480 to 608. One of its two padding floats becomes `shadow_at_eye`.

- A lamp out of reach is skipped before any read, so most pixels read no map.
- The edge is soft by 16 reads on a disc laid in the surface's own plane, its radius 0.03 of the distance to the lamp, each read compared at its own distance. A disc across the light's direction would make a floor lit at a low angle shadow itself.
- The point is first lifted along its normal by 0.03 m plus 0.01 of the distance, against dots on lit surfaces.
- The reads use `textureSampleCompareLevel`, which is allowed inside a branch. The pattern is fixed, with no noise from pixel to pixel (D3).
- What is held is drawn over the walls, so its place may lie inside one, where the map says dark. The point looked up is therefore the surface's own moved toward the eye by `shadow_at_eye`: 0 for the world, 1 for the weapon in hand, and the float's own curve for the cue's item, so the hand-over shows no jump.

The four numbers (0.03, 0.03, 0.01, 512) are first values: B33.2 tunes them on the pictures within the criteria. If the floor's bumps fail AC3, the eye of the map goes up to the tip of the flame and `stand` grows by the same half flame (0.46 and 0.73 m), so the stand still throws nothing.

**If the GPU cannot.** Every desktop backend of wgpu 31 offers cube arrays (Vulkan and OpenGL report it as a flag). OpenGL also needs `GL_EXT_texture_shadow_lod` for this read (naga 31 has no other way). Without them wgpu's error ends the program with exit code 1 through `Gpu::take_error`, as any device error does; there is no second path.

**Not in this plan.** The sky's light (`ambient`) stays: beyond the reach of a flame (4.5 m for a torch, 9 m for the campfire) the ravine is as dark as it is now. The lamps' strength and reach stay.

## Checklist

### B33.1 The maps, drawn once at load

- [x] Before any change, `target/shots/b33/before/` gets the pictures of AC7 (`--screenshot`) and of four places drawn by a new test of `tests/views.rs`, whose cameras `--screenshot` does not have: the doorway from 6 m, the campfire and the rock from the path, the ground behind the rock, the gate's torches from 6 m.
- [x] `src/world/lights.rs`: `Light::stand`, a `Stand` column at the end of the Light table of `docs/design/look.md` (metres, with its meaning in the text), and the test that keeps them equal.
- [x] `src/render/shadows.rs` and `shaders/shadow.wgsl`: the face matrices, the texture, the pass; `WorldPass` lends its buffers and the spans of the chunks in reach; `Renderer::new` draws the maps.
- [x] Tests: the face matrices against the cube convention; which chunks and which lights are drawn; no vertex of a torch's cup or tips, or of the campfire, outside its lamp's `stand`. On the GPU, in `tests/` under its lock, a map read back (the maps' type is public for it, as `TextureArray` is): from a doorway torch, the depth toward the wall beside it is the wall's distance, and toward the open ravine it is farther than the wall.
- [x] The five commands of `AGENTS.md` pass; its layout names the new files.

Visible after: nothing: the maps are drawn and nothing reads them yet.
Needs you: nothing.

### B33.2 The lamps read them

- [x] The tests of AC1, AC2, AC3, AC5 and AC6 written first; AC1, AC2 and AC6 seen failing. The scene without shadows is the shared one with `Lights` made with every `stand` 0.
- [x] `common.wgsl`, `globals.rs` (`LightSlot`, `Globals`, their layout tests), `bindings.rs`, `preview.rs`'s slots, `viewmodel.rs` (`shadow_at_eye`); the comments that say there are no shadows.
- [x] Tuned on the four places and `ravine-start`, each beside its picture from before, under `target/shots/b33/`.
- [x] AC1 to AC9 checked, and one picture drawn with each of `WGPU_BACKEND=vulkan`, `dx12` and `gl`; the five commands of `AGENTS.md` pass.
- [x] Docs: `docs/design/look.md` (Light), `docs/technical/rendering.md` (the frame, group 0, Light and fog, the uniform table), `docs/technical/world.md` (Lights), `AGENTS.md` (`tests/views.rs`), `docs/decisions.md` (D6: lamp shadows are maps drawn once, and what that rules out).
- [ ] After the user's look (AC10): B33 leaves the backlog and this plan is deleted.

Visible after: at the doorway, the light stops at the walls and no longer glows on the cliff outside; at the stranger's fire, his rock throws a soft shadow on the ground and the cliff; the gate's torches do the same with its pillars.
Needs you: look at the before and after pictures, then walk to the fire and the doorway (at the end).
