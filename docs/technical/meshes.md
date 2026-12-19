# Meshes

How the level's shapes become triangles. A mesh is a list of corners (vertices) and a list of triangles that join them. Every mesh of the level is made by code before the first frame and cut into blocks of 32 x 32 m, the chunks, so that the renderer draws the blocks in view and skips the rest. The code is `src/art/mesh.rs` (the vertex, the mesh and its box), `src/art/terrain.rs` (the ground), `src/art/shapes.rs` (the tools of the objects), `src/art/trees.rs` and `src/art/props.rs` (the trees, rocks and props), `src/art/creatures.rs` and `src/art/items.rs` (the creature rig and the items), `src/art/humanoid.rs` (the people's rig, the mannequin and the gear it wears), `src/art/hand.rs` (the hand and forearm that hold the weapon in the view), `src/art/trig.rs` (the turns), `src/world/objects.rs` (each tree, rock and prop of the level, made and placed) and `src/world/meshes.rs` (`LevelMeshes`, the chunks). Nothing here names the GPU: the renderer (M1.4) uploads each chunk's bytes as they are.

`src/art/` makes meshes from plain numbers and never imports `src/world/`. `src/world/meshes.rs` and `src/world/objects.rs` are the two files that know both the level and `art`. `meshes.rs` hands `art` the height grid, the giants as what shades the ground, and the rule that says what each vertex of the ground is made of; `objects.rs` hands the builders of the trees, rocks and props the size, the seed, the shadow and the depth of each, and `meshes.rs` puts what they make into the chunks.

```mermaid
flowchart LR
    World["World: terrain, path, scatter, props"] --> Build["world/meshes.rs: LevelMeshes::build"]
    World --> Objects["world/objects.rs: Objects::build"]
    Build -->|"heights, casters, ground rule"| Terrain["art/terrain.rs: build"]
    Objects -->|"size, seed, shadow, sink"| Builders["art/trees.rs, art/props.rs"]
    Shapes["art/shapes.rs: Light, Paint, Shaper"] -.-> Builders
    Mesh["art/mesh.rs: Vertex, Mesh, Aabb"] -.-> Terrain
    Mesh -.-> Shapes
    Terrain --> Chunks["195 chunks: terrain, opaque, cutout, box"]
    Objects -->|"each in the chunk of its base"| Chunks
    Objects -->|"the slab, apart"| Slab["LevelMeshes::slab"]
    Chunks --> Renderer["renderer, M1.4"]
    Slab --> Renderer
```

## The vertex

Every vertex of every mesh is a `Vertex` (`#[repr(C)]`, `Pod`): 52 bytes with no padding, the vertex buffer's stride. `Vertex::SIZE` and the `*_OFFSET` constants hold the numbers, and a test pins them.

| Field | Rust | Offset | wgpu format | In WGSL |
| --- | --- | --- | --- | --- |
| `position` | `[f32; 3]` | 0 | `Float32x3` | `vec3<f32>` |
| `normal` | `[f32; 3]` | 12 | `Float32x3` | `vec3<f32>` |
| `uv` | `[f32; 2]` | 24 | `Float32x2` | `vec2<f32>` |
| `tint` | `[f32; 3]` | 32 | `Float32x3` | `vec3<f32>` |
| `layers` | `[u8; 4]` | 44 | `Uint8x4` | `vec4<u32>` |
| `weights` | `[u8; 4]` | 48 | `Unorm8x4` | `vec4<f32>`, each 0 to 1 |

Indices are `u32` (`IndexFormat::Uint32`). `Mesh::vertex_bytes()` and `index_bytes()` are the contents of the two buffers.

- **Frame.** Metres, x east, y up, z south, as the level.
- **Winding.** A triangle is counter-clockwise seen from outside, so `(b - a) x (c - a)` points out of the surface and the renderer culls back faces.
- **Cut-outs.** A leaf card that must show from both sides is two faces, the second turned inside out (reversed winding, negated normals): `Shaper::quad_double` and `Shaper::card` (`shapes.rs`) make the pair, so no pass needs a two-sided pipeline.
- **uv** is in tile units: one unit is one repeat of a 256 x 256 texture, and how many metres that is depends on the mesh (the terrain's are below).
- **tint** multiplies the texture's colour: light and shade baked in by code, in display values with no sRGB step (D3). 1 leaves the texture as painted; it is never negative.
- **Materials.** A vertex shows up to three textures: `layers` are their places in the texture array, the heaviest first (a rock keeps its two layers in fixed slots instead, see the objects below), and `weights` how much of each shows (255 is all of it; the four sum to 255). The fourth slot has no weight, and a slot with no weight repeats the first layer, so every slot names a layer that exists. `Materials::single` is one texture at the full weight and `Materials::mix` weighs candidates: it keeps the three heaviest, renormalises them with the largest-remainder rule (a weight is within one unit of its share; a tie goes to the lower layer) and gives the same bytes for the same candidates. A vertex of half ravine ground and half red dirt holds `layers [1, 2, 1, 1]` and `weights [128, 127, 0, 0]`.

**For the shader.** The three vertices of a ground triangle hold different layers, so `layers` cannot be interpolated. The vertex shader turns each vertex's layers and weights into weights over a fixed set of layers (for the terrain its six ground layers, 0 to 5, as two `vec3` varyings) and the rasteriser interpolates those; the fragment shader samples each layer by its weight. Every triangle of an object (`opaque`, `cutout`) has the same `layers` on its three vertices, so a pipeline passes them through flat and interpolates only the `weights`: a trunk is one layer at the full weight, a rock two layers (cliff rock and moss rock) whose weights vary. Where two paints meet, an object repeats its vertices instead of sharing them, so this holds for every triangle (a test checks it).

## The mesh and its box

`Mesh { vertices, indices }` is built with `push_vertex`, `push_triangle` and `append` (the other mesh's indices move by the vertices already there), moved with `translate` and `rotate_yaw` (about the vertical axis through the origin: a thing that faced north faces `forward_of(yaw)`), and read with `bounds`, `triangle_count`, `is_empty` and the byte slices. `validate` checks what a renderer relies on and gives the first fault: whole triangles whose indices name vertices; finite positions, normals, uvs and tints; unit normals; no negative tint; weights that sum to 255; layers the array has, none twice among the slots with weight; no triangle without area. A test runs it on every chunk.

`Aabb` is a box (`from_points`, `union`, `contains`, `size`): what a chunk fills, so that the renderer can cull it by the view's frustum.

`rotate_yaw` turns with `art::trig::sin_cos`, within 1e-6 of the true values up to two turns from zero. `art::trig` also holds `yaw_of` and `forward_of`, which `src/world/` uses for its yaws. Like the rest of `src/art/` they use only operations that every machine rounds the same (`+ - * /`, `sqrt`, `floor`, `abs`, comparisons), so a seed gives the same bytes everywhere (AC3); `atan2`, `sin` and `cos` of the standard library differ in their last bits between math libraries. `tests/layers.rs` scans the text of `src/art/` and of the two files of `src/world/` that make meshes, outside their tests, for the ones that differ, a clock, a graphics or window library and (for `art`) an import of the level.

## The chunks

The level is 15 chunks across and 13 down, 195 in all. `LevelMeshes::chunks[row * 15 + column]` covers the block from `x = column * 32` and `z = row * 32`, row by row from the north-west; the last row is 16 m deep (400 / 32 = 12.5). `chunk(column, row)` and `chunk_index(x, z)` find one.

A `LevelChunk` has three meshes, one for each pipeline that draws them, and `bounds`, the box of all three:

| Mesh | Holds | Layers |
| --- | --- | --- |
| `terrain` | the ground | up to three of the six ground textures (layers 0 to 5) at each vertex |
| `opaque` | trunks, rocks and props | one set of layers to a triangle |
| `cutout` | leaf cards and strands, alpha-tested | one set of layers to a triangle, always a cut-out texture (layer 7 or 8) |

An object is whole in the chunk that holds its base (`chunk_index(position.x, position.z)`), in the order of `Objects::items`, even where its crown, its branches or its skirt reach over a border: `bounds` grows to hold it, so the renderer culls by what is really there. `finish()` sets `bounds` from the three meshes again; a part that adds meshes to a chunk calls it. The gate's slab is in no chunk (The slab, below). `LevelMeshes::kinds` has the count and the triangles of each kind of object.

| What | Count |
| --- | --- |
| Ground vertices | 204 435: the grid's 192 881 samples, and a vertex on a border once more in each chunk that touches it |
| Ground triangles | 384 000, which is 2 x 480 x 400 |
| Object vertices, seed 1 | 170 098, and the slab's 112 |
| Object triangles, seed 1 | 168 082, and the slab's 56 |
| In all, seed 1 | 374 533 vertices (19.5 MB at 52 bytes each) and 552 082 triangles (6.6 MB of indices); seed 2 has 376 236 and 553 242 |
| The busiest chunk, seed 1 | 6 708 triangles: 2 048 ground, 4 068 opaque and 592 cut-out |

## The ground

**Intuition.** The ground is the terrain's grid of heights drawn as triangles. Each corner carries the light that falls on it (the tint) and the mix of textures it shows (the layers and weights), both worked out by code from the heights and the level, so the ground is painted before the game runs.

**The triangles are the contract.** A 1 m cell is two triangles split from its (min x, min z) corner to its (max x, max z) corner, the split `Terrain::height` interpolates over (`world.md`, The ground): the mesh is the surface the player stands on, to the rounding of a float. A cell's triangles are `(P00, P11, P10)` and `(P00, P01, P11)`, counter-clockwise seen from above (the plan area in x, z is -0.5 because z runs south). A position is `(x, height, z)` with the sample's own metres. The tests, on seed 1: the surface is `Terrain::height` within 1e-4 at every sample, at three points of every cell (on each triangle and on the diagonal) and at points a quarter of a metre either side of the chunk borders and their corners; every cell has two triangles that split it along that diagonal; every triangle faces up with half a square metre of plan, so together they cover the 480 x 400 m exactly once.

**One vertex, one value.** Normals come from central differences over the whole grid (one-sided at its edge), never from the chunk. The vertices of the whole grid are made first, once each, and each chunk is cut from them, so a vertex on the border of two chunks is the same bytes in both: no seam, crack or step of light shows (a test compares the border vertices byte for byte). The normal is the smooth vertex normal, not the flat face's that `Terrain::normal` gives.

**The uv** is planar: `(x, z) / UV_METRES` with `UV_METRES` = 8, the same for every layer, so that it never runs backwards between two vertices whose materials want other sizes. The renderer scales it per layer by `UV_METRES / tile_metres(layer)`. `tile_metres` is how many metres one repeat covers on flat ground: cliff rock 12, ravine ground 7, red dirt 6, moss rock 10, forest floor 6, path dirt 4 (any other layer 8). A steep wall stretches a planar uv (by 2.6 at 67 degrees); the vertex holds its position and normal, so the renderer samples the two rock layers on a wall from the side (`walled_texel`, `docs/technical/rendering.md`).

### What each vertex is made of

`world/meshes.rs` decides it with `shares(at, normal.y, forest, distance_to_path)`: the share of each of six ground textures (layers 0 to 5), which `Materials::mix` turns into a vertex's three. The rule has three parts.

- **How much of the forest a place is**, `forest` from 0 (ravine) to 1 (forest). The floor changes over the first half (`floor_switch`, a smoothstep from 0 to 0.5) and the walls over the second (`wall_switch`, 0.5 to 1), so at most three textures are in play at once. Near the path (within 10 m) `forest` is `atmosphere::forest_weight(s)` of the path's nearest point: the pass is `s` 95 to 125, so the ground and the air change together. Far from the path (over 24 m) it is the plateau's own, `1 - smoothstep(205, 235, z)` (`PLATEAU_FROM_Z` and `PLATEAU_TO_Z`, the band where the plateau steps down), because the nearest point of the path means nothing there: two legs of the path can be equally near, a hundred metres apart along it, and the weight would jump in a seam. Between 10 and 24 m the two blend. The path bends with a radius of 17 m at its tightest, and a test walks the level on a 1 m grid: the nearest point of the path first jumps by over 40 m of `s` 29 m from it, past the blend.
- **Walls.** The steepness is `1 - normal.y` (0 is flat, 0.29 is 45 degrees), moved by up to 0.04 by a slow noise (patches of 7 m) so that no rock's edge is a contour line. Cliff rock is `smoothstep(0.10, 0.30, steepness)` of the ravine side (`1 - wall_switch`) and moss rock `smoothstep(0.03, 0.14, steepness)` of the forest side (`wall_switch`). A wall needs no other rule, since it is steep by construction. Moss starts on gentler ground than cliff rock, since the forest's banks are lower.
- **Floor**, what is left (`1 - cliff - moss`): on the ravine side ravine ground with red dirt in the patch by the wake-up (whole inside 0.4 of `RED_PATCH_RADIUS`, gone at the radius, its edge moved by up to 1.2 m by a noise of 3 m patches); on the forest side forest floor with path dirt along the path (whole within 0.7 m of the centreline, gone at 1.9 m, moved by up to 0.5 m by a noise of 4 m patches).

On the level's own ground at most three textures are ever in play: the largest share a vertex drops by keeping three is 1.2e-7, which is rounding (measured at every second sample in each direction). Across the pass a share changes by 0.134 per metre of path at most (the test allows 0.2), and two neighbouring vertices of the pass floor differ by 0.137 at most in the ravine ground's weight or the forest ground's (the test allows 0.25). The forest weight changes by 0.17 at most between two samples 2 m apart anywhere in the level (a seam would be 1).

### The baked light

The tint of a vertex is

```text
tint = clamp(shade(dark) * ambient(normal) * cavity(heights), least, most)
```

`TINT` (`TintParams`, `src/art/terrain.rs`) holds every number.

- **`ambient`** is `lerp(ambient_side, 1, normal.y)`: level ground has all the sky's light and a vertical wall 0.62 of it.
- **`cavity`** is how hollow the ground is. The heights are smoothed by a box of `radius` cells, twice in each direction, which makes a triangle-shaped kernel, so a step of the relief becomes a ramp. The measure `h` is the smoothed height at the vertex minus its own, divided by the radius in metres and by a `reference` curvature. A hollow (`h` above 0) darkens by up to `strength`, along `h / (1 + h)`, which tends to 1 without a step; a crest lightens along the same curve mirrored, by up to `crest_gain` times as much. Two scales multiply: fine (radius 2, reference 0.10, strength 0.12: bumps a few metres across) and broad (radius 6, reference 0.30, strength 0.35: the foot of a wall, the floor of a ravine, a hill's top). A steep face gets none of it, weighted by `smoothstep(0.3, 0.97, normal.y)`: along a wall the measure flips sign mid-wall, in a step, and the foot and the rim, where the ground is gentle again, carry the shading.
- **`dark`** is how much of the ground the giants' shadows cover, from 0 to 1, and `shade` goes from white to `shadow_colour` (0.55, 0.52, 0.42: warmer and darker) with it. A giant's shadow is a soft band along one fixed horizontal direction `(0.55, 0.835)` (toward the south-east), as long as its height times 1.1, as wide as its radius times 2.2 on each side and 50 % wider and softer at its tip, edges 2.5 m soft at the root, fading out over the last 65 % of its length. Bands cover the ground together: each takes its share of the light the ones before it left, so `dark` is `1 - product of (1 - band)`, which two bands raise above either alone and never above 1. `shadow_at` gives the number for a point, and a test shows that the build's fast way (each giant painted into its box only) gives the same bits as a walk over every giant.
- The range is 0.25 to 1.2; the whole level measures 0.279 to 1.173.

| Number | Value |
| --- | --- |
| `ambient_side` | 0.62 |
| `fine` (radius, reference, strength) | 2, 0.10, 0.12 |
| `broad` (radius, reference, strength) | 6, 0.30, 0.35 |
| `crest_gain` | 0.4 |
| `cavity_flatness` | 0.3 to 0.97 |
| `shadow_direction` | (0.55, 0.835) |
| `shadow_length`, `shadow_width` | 1.1 x height, 2.2 x radius |
| `shadow_edge`, `shadow_spread`, `shadow_fade_from` | 2.5 m, 0.5, 0.35 |
| `shadow_colour` | (0.55, 0.52, 0.42) |
| `least`, `most` | 0.25, 1.2 |

`tests/views.rs` draws the views and checks their brightness, colour and patches against the ten pictures in `docs/design/references/` (`docs/design/look.md`, Pictures).

## The trees, rocks and props

**Intuition.** Each tree, rock and prop is built where it will stand: at its own origin, on the ground, facing north. A builder is told only plain numbers (a size, a seed, how much of a giant's shadow lies at its foot, how far below its place it has to reach) and gives back triangles with the light of the sky and the ground already in them, as the ground's is. `world/objects.rs` works the numbers out from the level, turns what a builder made to the object's yaw and moves it to its place; `meshes.rs` appends it to the chunk that holds its base. `Objects::build(&World, threads)` makes all of them, and `LevelMeshes::build` calls it.

**The frame.** A builder works in the object's own frame: the origin on the ground at its place, y up, the front toward -z, so that a yaw of 0 faces north as the level does. `Mesh::rotate_yaw(yaw)` and then `translate(position)` place it. The tint is baked in that frame, from the height above the ground and the way a face looks, so neither move changes it.

**The tools** are in `src/art/shapes.rs`. A `Shaper` makes flat faces, boxes (`cuboid`, with the faces named), lofts of rings (`surface`, `surface_painted` with a colour for each point, `tube`, `cap`), double-sided cards and a skin over a dome (`shell`), and gives `Parts { opaque, cutout }`: a paint whose first layer is a cut-out texture goes to `cutout`, any other to `opaque`. A `Paint` is a face's materials and a colour multiplier (a recess or a hood's opening is the stone dimmed), `Dice` a seeded stream of numbers and `Light` the baked light. The uv is the vertex's own position over the metres one repeat of its texture covers, so a wall made of several boxes shows one continuous texture: 2 m of carved stone, 3 of statue stone, 1.5 of wood, 1 of iron, 2.5 of rock, 0.6 of cloth, 0.5 of skin, 3 of bark (5.5 on a giant), 2.4 of a leaf card and 2.5 by 5 of strands; `v` runs down, so that a texture stands upright.

**Seeds.** A giant, a trunk or a rock of the scatter gets the seed the scatter gave it, so another world seed makes other trees. A prop's seed is its number in `World::props`, so the props are the same for every world seed, as the world says they are. One seed makes one object: its lobes, lean, crown, outline and brightness.

### The baked light of an object

```text
tint = brightness * foot * sky * shade        (times the paint's colour)
```

`Light::tint(y, normal)` gives it, `y` being the height above the object's own ground.

- **`brightness`** is 1 plus or minus 0.04, from the object's seed, so that no two trunks are alike.
- **`foot`** goes from 0.55 at the ground to 1 over `contact` metres (a smoothstep): the trunks of the references go dark toward their bases. `contact` is 2 m, or half the height of an object lower than that, so that a low rock is not dark all over.
- **`sky`** is the ground's own `ambient` of the normal: `lerp(0.62, 1, normal.y)` for a face that looks up or sideways, down to 0.45 for one that looks straight down, so an object is lit like the ground it stands on.
- **`shade`** is the ground's tree shadow at the object's foot (`shadow_at`, 0 to 1), white to the ground's shadow colour (0.55, 0.52, 0.42), fading out between 1 m and 6 m of height, so that a giant's shadow darkens a trunk's foot and not its crown.

The numbers are constants at the top of `shapes.rs` (`CONTACT_TINT`, `CONTACT_METRES`, `SHADOW_FADE`, `BRIGHTNESS_SPREAD`, `UNDERSIDE`) and, like the ground's, are checked by the picture tests of `tests/views.rs`.

### What the ground does to an object

- **Moss.** A rock mixes two fixed layers, cliff rock and moss rock, by the weights of its vertices: moss where a face looks up (`smoothstep(0.35, 0.85, normal.y)` of the rock's moss share). The share is 0.35 in the ravine and 1 in the forest, by the same forest weight as the ground's textures (`MOSS`, `forest_at`), so the forest's rocks are green on top and the ravine's are mostly bare. The stranger's seat is a rock too.
- **Depth.** An object reaches below its place so that no gap shows on a slope. `drop_under` looks at eight points of its footprint (a circle's rim, or the corners and the middles of the sides of a box, in the object's own axes), takes the most any of them lies below the place and adds 0.3 m; the result is kept between the bounds of `TREE_SINK` (1.5 to 8 m), `ROCK_SINK` (0.5 to 8) and `PROP_SINK` (1 to 3). A trunk's skin, a rock's skirt and a prop's foot are drawn down to there, and the ground covers them. A wall of the level falls 2.4 m for each metre across, so a giant or a rock that the scatter stands on one (the most measured over seeds 3 to 60: 4.1 m under a giant 1.6 m wide, 4.6 m under a rock 1.9 m wide) needs the longer reach; the props stand on level ground and the most any of them needs is 0.11 m. Eight points are enough: a test looks at the footprint on dense points (32 turns round a circle and 9 points a side round a box, each at the full size and at half) on eight seeds, and no object floats more than 3.3 cm above the lowest ground it finds there (the test allows 5 cm).
- **Shadow.** `shadow_at` at its place: the same rule as the ground's, so an object in a giant's shadow is as dark as the ground round it.

### What each is

| Builder | Shape | Textures | Footprint and height |
| --- | --- | --- | --- |
| `giant` | 5 or 6 buttresses of four sides that reach the base radius while the shaft is half of it, 4.6 m up; a leaning, bending shaft; a coarse bark; capped, with no crown (its top is lost in the fog) | `Bark` | the scatter's circle and height |
| `trunk` | 4 to 6 buttresses (8 to 12 sides) that die out into a round shaft of 0.72 of the base radius, tapering to 0.38 of itself; a crown of double-sided leaf cards, some rising and some drooping | `Bark`; `LeafCard` (cut-out) | the scatter's |
| `rock` | a lumpy dome of 144 triangles, its widest ring a third of the way up, and a skirt of 48 into the ground; moss on what faces up | `RavineCliffRock` and `MossRock`, mixed | the scatter's |
| `rock`, flat top: `StrangerRock` | the same, cut flat for the stranger to sit on | the same | circle 1.1 m, 1.4 m |
| `campfire` | seven stones round a ring, four logs leaning on each other, a bed of ash (the flame is a sprite the renderer draws) | `RavineCliffRock`, `Wood`, `RavineGround` | circle 0.5 m, 0.45 m |
| `ravine_doorway` | four steps up to a facade of carved stone, a door of planks set back in it with three iron bands, jambs, a moulded lintel and cornice, a parapet on ten corbels; its back is in the cliff | `CarvedStone`, `Wood`, `RustedIron` | box 5.8 x 3.8 m, 5 m |
| `torch` | two poles crossed in an X and held by an iron clamp, a cup in the fork whose top is at the flame's 1.7 m (`TORCH_AT`, `lights.rs`); the poles go on down along their lines to the sink | `Wood`, `RustedIron` | none; 1.9 m |
| `waystone` | a hooded figure in a robe with its arms folded, on a plinth of two stages with a flat top that the robe stands on; a dark opening is the face | `StatueStone` | circle 0.75 m, 3.2 m |
| `standing_stone` | a rough seven-sided monolith, each corner at its own distance from the middle, tapering to 0.55 of its base, leaning a little, its top cut at a slant (the walls run up to the slanted rim, which a cap closes), with two carved bands | `StatueStone`, `CarvedStone` | circle 0.9 m, 4.6 m |
| `weeping_tree` | a thin leaning trunk, 3 to 5 branches that arc out and down with leaf cards, and crossed pairs of sheets of strands that hang to a couple of metres from the ground | `Bark`, `LeafCard`, `WeepingLeafStrands` (both cut-outs) | circle 1 m (the trunk's), 15 m |
| `body` | a fallen traveller on his back along the front: a coat, trousers of rags, boots, a pale head and hand | `Cloth`, `Leather`, `PaleSkin` | none; 0.4 m |
| `gate_pillar` | a plinth, a shaft set in a hand's breadth, a band, a capital of two stages | `CarvedStone` | box 1.4 x 1.8 m, 5.6 m |
| `gate_wing` | a plinth, a wall of coursed stone with three pilasters on its front, a coping | `CarvedStone` | box 7.2 x 1.2 m, 4.2 m |
| `gate_lintel` | a lower course, a recessed middle and a cornice, its underside drawn; no roof closes the slot behind it, since the slot's walls reach the lintel's height 4 m to each side of the middle, past the lintel's 3 m half-width, so a roof would hang over open ground | `CarvedStone` | 6 x 1.8 m and 1.2 m thick, its underside 4.4 m up; no collider |
| `gate_slab` | a panel of carved stone between a raised frame, three iron straps, half a metre of its foot below its ground | `CarvedStone`, `RustedIron` | box 3.3 x 0.6 m, 4 m; solid only while the gate is shut |

A prop stays within its collider's circle or box plus 1 cm, reaches at least 70 % of its radius or width, and is as tall as its kind within 10 % (the lintel's underside is exactly 4.4 m up and it is exactly 1.2 m thick). The weeping tree's footprint is its trunk's, judged on the vertices below 2 m, since its branches droop wide above. A torch and the body have no collider; their tests use the size they take up.

### How big, how many

Each kind has a budget of triangles in one table (`objects::budget`, in the builders' own constants) that a test holds every object to. As built, on seed 1:

| Kind | Things | Vertices | Triangles | Most in one (budget) |
| --- | --- | --- | --- | --- |
| Giant | 95 | 22 070 | 35 904 | 408 (450) |
| Trunk | 756 | 101 591 | 110 820 | 148 (150) |
| Rock | 83 | 40 006 | 15 936 | 192 (200) |
| StrangerRock | 1 | 482 | 192 | 192 (200) |
| Campfire | 1 | 545 | 294 | 294 (300) |
| RavineDoorway | 1 | 528 | 264 | 264 (600) |
| Torch | 4 | 384 | 328 | 82 (100) |
| Waystone | 2 | 496 | 644 | 322 (500) |
| StandingStone | 12 | 1 728 | 2 100 | 175 (200) |
| WeepingTree | 1 | 1 355 | 1 132 | 1 132 (1 500) |
| Body | 1 | 465 | 244 | 244 (300) |
| GatePillar | 2 | 192 | 96 | 48 (180) |
| GateWing | 2 | 192 | 96 | 48 (230) |
| GateLintel | 1 | 64 | 32 | 32 (100) |
| GateSlab, apart | 1 | 112 | 56 | 56 (120) |
| All | 963 | 170 210 | 168 138 | |

The gate's five pieces without the slab add up to 224 triangles (the plan allows 1 000) and the doorway has 264: both are plain boxes with a few mouldings, and the carved stone texture carries the detail. The giants and trunks are 87 % of the objects' triangles. Seed 2 has 90 giants, 773 trunks and 84 rocks, and its objects have 171 913 vertices and 169 298 triangles.

### The slab

The gate's slab is in no chunk, since it moves. `LevelMeshes::slab` (and `Objects::slab`) is a `GateSlab { mesh, position, yaw }`:

- `mesh` is built at its own origin: the ground at the middle of its foot, the front toward -z, 3.3 m wide and 0.6 m thick, from 0.5 m below the origin (so that no gap shows under it while it is shut) to 4 m above it.
- `position` is the middle of the doorway on the ground and `yaw` the way it faces, back toward the player arriving: `world.markers.gate.slab`'s centre and `yaw()`.
- `GateSlab::model(drop)` is the matrix that draws it: the mesh turned to `yaw` as `Mesh::rotate_yaw` does, then moved to `position` less `drop` metres. `drop` is 0 while the gate is shut and `GateSlab::SUNK` (4.5 m: the top is 4 m up, so the ground hides it with 0.5 m to spare) when it is gone. M1.10 runs `drop` between the two as the gate opens (M1.4 draws it shut); the matrix is a plain `Mat4`, so nothing here names the GPU. A test checks that `model(0)` gives the vertices `rotate_yaw` and `translate` would.

Its collider is not part of the mesh: it counts only while the gate is `Shut` (`world.md`).

### Order and threads

The objects are made on up to `threads` threads (`std::thread::scope`), each taking every n-th of the list and the results put back in the list's order: the giants, the trunks and the rocks as `World::scatter` lists them, then the props as `World::props` lists them, but for the slab. The bytes do not depend on the number of threads (a test builds on 1 and 5), and each chunk takes its objects in that order.

## The creature rig and the items

**Intuition.** A creature is not one mesh but a few that turn about joints, and there is no animation file: a pose is a function of what the creature is doing (an `Act`), how far through it is (0 to 1) and the clock, so a windup, a strike and a sway are curves in code. A weapon is one mesh, and where it is in the player's hand at each moment of a swing is a curve too. An item that lies in the level is one mesh as well, and where it rests is a function of a ground point, a yaw and whether it leans.

**The rig** (`src/art/creatures.rs`). A `Rig` is a list of `Part`s, each a `Mesh` made in the creature's rest pose, a pivot (a point of that pose) and a parent (an index lower than its own). `Rig::pose(act, progress, time)` gives one model matrix per part in the creature's own frame (the ground at the origin, y up, the front toward -z, as the objects'): `parent * T(pivot) * R * T(-pivot)`. `Rig::pose_with_jolt(act, progress, time, jolt)` gives the same with the push of a blow added (below), and `pose` is the one with none. The renderer draws part `i` with `placement * pose[i]`, `placement` being the creature's turn to its yaw and move to its place. The art's `Act` is its own list (`Sleep`, `Rise`, `Idle`, `Windup`, `Strike`, `Recover`, `Flinch`, `Sink`, `Die`); the renderer maps the game's phases onto it. The curves meet at every boundary at the same `time` (a test checks every pair), so the caller keeps one clock: a sway and a tremble depend on it and nothing else does. Only exactly rounded operations are used (smoothstep polynomials and `sin_cos`).

The **Mawworm** (`Rig::mawworm()`) has 8 parts and 599 triangles (the budget is 600): the mound (96), six ringed segments (48 each) and the head (215). The mound is a lumpy dome of ravine ground with a little red dirt on top, 0.42 m high with a radius of 0.8 m. The segments are 0.46 m long, their widest ring 0.4 m across at the burrow and 0.31 m at the head, each reaching 0.14 m back into the one below so that a bend leaves no gap, every other one a shade darker. The head is a bulb whose lip folds into a dark throat of `Fungus`, with ten teeth round the lip and five deeper down, pointing in and up. The skin is `PaleSkin` dimmed to 0.55, so that it reads grey in the ravine's dusk and not white against it, the teeth brightened by 1.5. Its light is baked with a foot that darkens the first 0.9 m, so it comes out of a burrow.

| Constant | Value |
| --- | --- |
| `MAWWORM_HEIGHT` | 2.5 m: the top of the idle worm's head (a test measures it within 0.15 m; the sway moves it by a few centimetres) |
| `MAWWORM_REACH` | 3.0 m: what the strike's reach is (a test holds the farthest vertex within half a metre of it: it is 3.3 m, the mouth's middle 3.15 m) |

Asleep, the chain is lowered 3.7 m under the ground and only the mound shows. `Rise` lifts the chain straight up through the mound while the joints curl it to the idle curve (the head leans toward -z, at the player) and the mound settles 0.2 m; `Sink` is `Rise` backwards. `Idle` sways each joint side to side (the mouth moves 0.21 m each way, 0.35 turns a second) and breathes. `Windup` rears it up and back with the head cocked (the top rises to 3.1 m) and a tremble; `Strike` drops it forward as a gravity curve (progress squared) to the head in the ground about 3 m out; `Recover` holds that for 70 % and lifts back to `Idle`. `Flinch` recoils from the idle curve and eases back, the peak a fifth of the way in; it starts from the idle curve even when the monster was winding up, striking or recovering, a pop that the quick recoil hides. `Die` also starts from the idle curve, whatever the worm was doing, and tips it to its side over the first half; over the last 60 % it sinks it 1.6 m under the ground and the mound with it (0.55 m, its top and its lumps under the ground), so nothing is left to vanish when the monster is gone.

A **jolt** (`Jolt { progress, strength }`, both from 0 to 1) is a blow's push: the `Flinch` recoil and duck (`RECOIL` and `FLINCH_DROP`) times the strength and times the flinch's own curve of the jolt's progress, added to the stance of the act. The curve is 0 at both ends of the progress (and outside them) and 1 a fifth of the way in, so a jolt of strength 1 at its peak is the flinch's peak (a test holds the two poses equal) and one of half the strength is half of it. A jolt adds nothing at its ends or with no strength, a strength is held between 0 and 1, and `pose` is the pose with no jolt. Every act takes it but `Sleep` (only the mound shows), `Flinch` and `Die` (they move on their own); the mound never moves with it, only the chain is pushed back and ducks. The jolt is the same on both sides of a boundary between two acts that take it, so their curves still meet there (a test checks those pairs). `src/actors.rs` takes the jolt's progress from `MonsterView::jolt_progress` (0 to 1 over the 0.35 s of `HIT_JOLT_TIME`) and its strength from the blow, and `src/render/creatures.rs` poses each creature with it.

**The weapons** (`src/art/items.rs`). `weapon_mesh(WeaponKind)` gives the Rusted Hatchet (192 triangles, budget 250) and the Grave Maul (360, budget 400) in a frame with the grip at the origin, the haft along +y, the head toward +y and facing +x. The hatchet is a haft of wood with a wrapped leather grip, an iron butt cap, a collar and an iron head: a wedge in the xy plane, 6.8 cm thick at the eye and a hair at the edge, whose honed edge is brighter than the rest. The maul has a 1.2 m haft with a longer wrapped grip, an iron collar and a head of statue stone across the top (an octagonal barrel 0.48 m long and 0.26 m across, chamfered, with an iron band near each end and an iron plate on the striking end). The point that lands the blow (the middle of a hatchet's edge, of a maul's striking face) is a helper of the tests. They are lit as baked, without a dark foot.

`swing_pose(kind, stage, progress, time, bob)` gives a `ViewModelPose` for a `SwingStage` (`Rest`, `Startup`, `Held`, `Active`, `Return`): the grip's place in the camera's frame (x right, y up, the view looking toward -z as the world does at a yaw of 0, so a grip in front has a negative z), the direction of the haft and the direction the head faces. `ViewModelPose::matrix()` is the turn and move that takes the weapon's mesh there, built from square roots only. The numbers assume a vertical angle of view of about 65 degrees: at 0.7 m in front of the camera the view is 0.45 m up and 0.8 m to each side at 16:9. Each weapon has a table of four poses (rest, readied, through, follow) and four numbers (`SwingCurve`); below, a place on the 16:9 view runs from -1 to 1 across and up, and "the head" is a point at the middle of the head (the middle of the maul's head's box, and a hatchet's 4 cm above the middle of its box).

| Pose | Hatchet: grip, head | Maul: grip, head |
| --- | --- | --- |
| rest | (0.58, -0.62), (0.34, -0.01) | (0.62, -0.66), (0.46, -0.22) |
| readied | (0.62, -0.45), (0.56, 0.52): upright at the right side | (0.55, -0.15), (0.33, 0.69): overhead, the head at the top edge |
| through | (0.36, -0.50), (-0.01, -0.04) | (0.12, -0.75), (-0.02, -0.09) |
| follow | (-0.55, -1.00), (-0.89, -0.82) | (-0.45, -1.00), (-0.78, -0.68) |

At `Rest` the weapon is low at the right, its grip in the view with room under it for the hand and the forearm, with a drift of a few millimetres (0.3 turns a second) and the walk bob added to its height. `Startup` eases it to the readied pose (smoothstep), and `Held` is the readied pose with a tremble of 2.5 mm (hatchet) or 3.5 mm (maul) made of three waves (4.1, 5.3 and 7.9 turns a second); `Held` has no progress, so the clock alone moves it. `Active` is two cubic Hermite curves: from the readied pose to `through`, reached at the crossing share of the active part (`WeaponKind::crossing()`: 0.32 for the hatchet, 0.417 for the maul, the game's impact time over its active time, which a test of `src/actors.rs` holds equal), leaving at `launch` (0.6) of its mean speed and gathering speed into the blow (`drive`, 1.5 and 1.6, scales the speed at `through`); then on from `through` in the same direction at the same speed, turning toward `follow` and slowing to a stop there (a crossing under about 0.12 for the hatchet or 0.25 for the maul would carry it past `follow` and back, by about 10 cm at 0.08 and 0.2). So the head is seen moving from the first step after the release, crosses the middle of the view at the impact time, at its fastest, and goes on down to the lower left. `Return` eases back to rest (smoothstep). The sway and the bob fade out through the startup and in through the return; the tremble fades in over the last 40 % of the startup and out over the first 25 % of the active part; so the stages meet at the same `time` and `bob`: rest and the startup's start, the startup's end, the held pose and the active part's start (a click goes from the startup to the active part with no held step), the active part's end and the return's start, the return's end and rest. Every stage keeps the weapon inside the view-model's planes (`src/render/viewmodel.rs`).

**The hand** (`src/art/hand.rs`). The weapon is held by a right hand and the arm behind it, so that it does not float. `hand_mesh(kind)` is the hand closed round the weapon's grip, in the weapon's own frame, so the matrix that poses the weapon poses the hand and the two never part; `forearm_mesh()` is a sleeve one unit long along +y, and `forearm_matrix(kind, pose)` stretches it each frame from the wrist, where the pose puts it, to `SHOULDER` (0.35, -0.85, -0.45) in the camera's frame. That point is about as deep as the grip and far below the view (the forearm's far end is 1.7 to 2.2 times the view's half height under its lower edge, at every pose), so the arm rises into the picture from its lower edge at every window shape and neither of its ends shows. The matrix's columns are the side, the arm (its length is the stretch), the side facing the eye and the wrist; the world's shader ignores the normals, so the stretch changes no light.

- *The fist.* Seen down the haft from the head, the back of the hand is at +x (the side the edge faces), the wrist at +z and the palm against the haft. Four fingers (index, middle, ring, little: 9.5, 10.3, 9.7 and 8.0 cm long, 1.9 to 2.2 cm thick, 2 cm apart up the haft, so they press together) leave the knuckles 20 degrees in front of the back of the hand and curl round the front of the haft toward the palm. Each is a six-sided rod of six rings, swollen at its two joints and narrower at the tip, that rests 0.4 of its radius into the leather (the grip's wrap is eight-sided, so its flat faces lie a little inside its rings and a shallower finger would leave a gap of light). The back of the hand runs 8 cm from the knuckles to the wrist, 9.4 cm wide at the knuckles and 4.4 cm at the wrist; the heel of the palm wraps the back of the grip; the thumb leaves the back of the hand and closes round the haft just over the index finger. The hand is the same for both weapons; the grip's radius (`Grip::radius_at`, from the wrap's own rings) sets how far round the fingers reach, and the maul's hand sits 3 cm lower on its longer grip, so that its butt does not hide the fingers when it is held.
- *The wrist.* The hand's axis runs from the knuckles halfway between square to the haft and the way the cuff points; a leather cuff, capped at both ends, closes round the wrist. The cuff points the way (`Hold::arm`, one for each weapon) that leaves the forearm's widest bend over every pose of the swing least, and the forearm leaves toward `SHOULDER` within 32 degrees of it (at most about 25 for the hatchet and 31 for the maul): out of the cuff's far end at a small bend and through its wall at a larger one, with its near end always inside the cuff, so no end of the sleeve shows.
- *Paint.* The skin is `PaleSkin`, the cuff `Leather` and the sleeve `Cloth`, with the colours of `docs/design/look.md` (The hand); the light is baked as the weapons' is, with no dark foot.
- *Budget.* `HAND_BUDGET` is 600 triangles and `FOREARM_BUDGET` 80: each hand is 538 and the forearm 64.

**The items** (`src/art/items.rs`). `ItemShape` is the art's own list of the six things that lie in the level (`Hatchet`, `Maul`, `HideCap`, `PaddedCoat`, `WrappedBoots`, `HealingHerb`, in the order of the world's `ItemKind`) and `item_mesh(shape)` gives each as one mesh of one part, opaque. The weapons are `weapon_mesh`'s, in the weapon's frame above: the hatchet's box runs from x -0.04 to 0.195, y -0.12 to 0.64 and z -0.034 to 0.034 (0.76 m long, butt 0.12 under the grip), the maul's from x -0.21 to 0.27, y -0.22 to 1.092 and z -0.142 to 0.142 (1.31 m long, butt 0.22 under the grip). The other four are in a frame of their own: the origin on the ground under the middle of their box, y up, the front toward -z, the lowest point at y = 0. They are lit as the weapons are (no dark foot: an item floats in the pickup cue, and is too small for one) and made of the existing textures with colours painted into the vertices (`Shaper::surface_painted` gives each point of a loft its own colour, since a triangle keeps one set of layers), with no alpha-tested card, so no second pipeline draws them. Each has a budget of triangles in one table beside the builders (`ItemShape::budget`), which a test holds it to, with at least half of it used:

| Item | Shape | Textures | Box, x by y by z | Triangles (budget) |
| --- | --- | --- | --- | --- |
| `HideCap` | a crown of twelve columns in six panels (every other column is a seam, sunk 2.5 % and a third darker), a rolled band at the brim, a stiff peak toward -z, a button on top and a dark lining under it; it lies crown up on its brim | `Leather` | 0.21 x 0.12 x 0.27 m | 202 (250) |
| `PaddedCoat` | a heap of five puffs between valleys (a half-pillow section, bent 3 cm and uneven by a few millimetres, a flat underside), a rolled collar of darker leather at the neck end (-z), two sleeves folded across the chest in an X with darker cuffs, three wooden toggles on the puffs nearest the hem | `Cloth`, `Leather`, `Wood` | 0.46 x 0.24 x 0.78 m | 280 (300) |
| `WrappedBoots` | a pair 17 cm apart, turned out 7 and 5 degrees and staggered by 4 cm, toes toward -z; each a foot of leather in six sections with a darker sole and a rounded toe, and a six-sided shaft of cloth 25 cm high whose rows alternate in radius and in brightness, each turned half a column from the one below so that the bands spiral | `Leather`, `Cloth` | 0.28 x 0.25 x 0.35 m (each boot 0.31 m long) | 276 (300) |
| `HealingHerb` | a mound of forest floor, eight lance-shaped leaves turned by the golden angle (the middle ones tall, the outer ones leaning out and bent by their length, each a closed lens of four columns: solid geometry, no card) and two thin stalks with a cream bud each | `Fungus` tinted green (0.82, 1.25, 0.68), `ForestFloor`, `PaleSkin` tinted cream | 0.30 x 0.31 x 0.32 m | 282 (300) |

`ItemShape::longest_side()` is the longest side of an item's box in metres, to the centimetre (0.76, 1.31, 0.27, 0.78, 0.35 and 0.32): a table for the renderer to size an item by, which a test holds to the meshes within half a centimetre. `ItemShape::footprint_diagonal()` is how far apart two opposite corners of the box are seen from above, to the centimetre (0.24, 0.56, 0.34, 0.91, 0.45 and 0.44): the most an item reaches sideways as it turns about its vertical axis, which the pickup cue sizes a narrow window by (`docs/technical/rendering.md`); a test holds it to the meshes the same way.

`ItemShape::model(position, yaw, leaning)` is the matrix that puts the mesh where it rests, from the ground point, the yaw and the rest (flat or leaning) of an `ItemSpawn`. It is a turn and a move built from exactly rounded operations and `sin_cos`, the same for the same numbers. A yaw is the level's: 0 faces -z.

| Item | `leaning` false: it lies | `leaning` true |
| --- | --- | --- |
| Cap, coat, boots, herb | as built: the middle of the box over `position`, the underside on the ground, the front toward `yaw` (the same as `Mesh::rotate_yaw(yaw)` then `translate(position)`) | the same: only a weapon leans |
| Weapon | on its side, the flat of the head up and the head toward `yaw`; the box's middle over `position`, its underside on the ground (the maul's head end is raised 5 degrees so that its butt and the bottom of its head both touch) | on its butt at `position`, tipped `LEAN` (62 degrees from the vertical: the hatchet rests its top on the foot of a bank that rises at 35 degrees, so it lies nearly down) toward `yaw`, toward the bank, the flat of its head up and to the walker and its edge sideways; the butt's lowest rim is on the ground, so its middle is 23 mm (hatchet) or 35 mm (maul) up |

A weapon's two poses use numbers measured on its mesh (`HATCHET_REST` and `MAUL_REST`: the tilt of a lying maul, the move that centres the lying box, the butt's middle and its radius), which a test holds to the mesh: a lying weapon's lowest point is on the ground within 3 mm (the maul's butt and the bottom of its head within 4 mm) and its middle is over the point within 1 cm, and a leaning weapon's lowest point is on the ground within 2 mm.

`tests/mesh_sheets.rs` draws `meshes-creatures.png` (1800 x 960) with the same rasteriser: the worm asleep, idle, at 90 % of the windup, at 55 % of the strike, at 30 % of the recovery and at 50 % of its death, in three-quarter view (row 1) and from the side (row 2), 58 pixels to the metre with a 1.7 m bar; then the hatchet and the maul upright, each in profile and turned, and a close-up of the idle worm's maw; and the sleeping mound close up at the bottom left.

## The humanoid and the mannequin

**Intuition.** The people of the game (the grey mannequin of the equipment screen, later the stranger and the dead) share one body: a rig of sixteen parts that a look shapes (a size and a skin) and that wears pieces of gear. As in the creatures' rig, a part's mesh is made in the rest pose and never moves; a later pose turns it about its pivot. Wearing something only adds meshes, each carried by the part it covers: the body is the same bare or dressed.

**The rig** (`src/art/humanoid.rs`). A `Humanoid` holds `parts` (the creatures' `Part`: a mesh, a pivot and a parent index lower than its own, in the order of `Joint::ALL`) and `pieces` (every piece of gear a figure can wear, in a fixed order). `Humanoid::new(Look)` makes it and `Humanoid::mannequin()` is `Look::mannequin()`'s; `Humanoid::pose()` is the rest pose, the identity of every part (the figure stands at ease; as for the creatures, a part is drawn with `placement * pose[i]`). The frame is the art's: the ground between the feet at the origin, y up, the front toward -z, the right hand at +x. The mannequin is 1.75 m tall (`MANNEQUIN_HEIGHT`, the top of its head), 0.52 m across at the hands and 0.32 m from the toes to the back of the pelvis.

Every part is a loft of rings (`rings`): each ring has a place along the part's axis, a half width, a half depth and how far its middle is moved toward the front, and a surface is laid over them (`Shaper::surface_painted`). A part narrows toward each joint and reaches into its neighbour (the chest overhangs the pelvis by a few millimetres, a forearm starts inside the elbow's round end), so that a turned joint leaves no gap. Only the right side and the middle are built: a left part is the right's mesh with x negated and every triangle turned (a mirror to the bit), its pivot reflected.

| Part | Parent | Pivot (x, y, z in metres; the right side) | Rings by sides | Triangles |
| --- | --- | --- | --- | --- |
| Pelvis | none | 0, 0.950, 0 | 4 by 10, closed on top | 70 |
| Chest | Pelvis | 0, 1.070, 0 (the waist) | 5 by 10, closed on top | 90 |
| Neck | Chest | 0, 1.455, 0 | 3 by 6 | 24 |
| Head | Neck | 0, 1.560, 0.010 | 7 by 10, closed both ends | 140 |
| Upper arm | Chest | 0.172, 1.395, 0 (the shoulder) | 5 by 8, closed on top | 72 |
| Forearm | Upper arm | 0.222, 1.110, -0.020 (the elbow) | 5 by 6 | 48 |
| Hand | Forearm | 0.236, 0.883, -0.107 (the wrist) | 4 by 6, closed, and a thumb | 57 |
| Thigh | Pelvis | 0.095, 0.915, 0 (the hip) | 4 by 8, closed on top | 56 |
| Shin | Thigh | 0.120, 0.490, -0.012 (the knee) | 4 by 6 | 36 |
| Foot | Shin | 0.150, 0.083, 0.010 (the ankle) | 4 by 8, closed both ends | 64 |

The whole body is 990 triangles (`MANNEQUIN_BUDGET` 1 000): the four middle parts (324) and the six parts of each side (333 a side). The head is an ovoid with no face, a little forward of its neck. At ease the upper arms hang 10 degrees away from the body with the elbows bent 18 degrees, and each hand hangs from its wrist 28 degrees forward of the vertical: a flat mitten (0.084 m wide and 0.048 m thick, its palm toward the body) with a short thumb on its front edge. The feet are turned out 7 degrees, and the bare foot's sole is 2 mm above the ground so that it never lies in the plane of a boot's.

**The look** (`Look`): `scale` and `skin`. Every mesh and pivot is made `scale` times as big about the origin (the normals are left as they are) and the gear with them; the mannequin's is 1. The skin is a `Paint`, a texture and a colour multiplier: the mannequin's is the pale skin drawn a neutral grey (`docs/design/look.md` has the colour). The skin repeats every 0.5 m (the creatures' `SKIN_METRES`), and the light is baked with `Light::new(0x6d61_6e6e, 0.0, 0.2)`: no shadow, and the foot darkened over the first 0.2 m.

**The gear.** `Gear` has a slot each for the weapon, the head, the body and the legs, each an `Option<ItemShape>`. `Gear::shows(item)` is true when the slot the item goes in holds it, so an item in another slot, or the herb, shows nothing; `Humanoid::worn(&gear)` is the pieces it shows. A `Piece` is an item, a mesh in the rest pose in the figure's frame and the part that carries it, so that an item over several parts (the coat, the boots) is several pieces that each turn with their part; the left ones are the right ones mirrored. The pieces are painted as the items are, in the same textures with the same colour multipliers, and a test holds each to its item's textures.

| Item | Pieces (carrier) | Triangles (budget) | How it sits |
| --- | --- | --- | --- |
| `Hatchet`, `Maul` | one (right hand) | 192 (250), 360 (400): the item's own | `weapon_mesh` turned rigidly: its grip at the middle of the fist (0.085 m down the hand's axis from the wrist), the haft leaning 24 degrees forward and 4 outward at its top, the flat of the head to the viewer in a front view |
| `HideCap` | one (head) | 202 (250) | the item's mesh made 12 % narrower, its brim at 1.652 m, the middle of its crown over the middle of the head there, the peak to the front |
| `PaddedCoat` | six: the chest with its collar and toggles (chest), the skirt (pelvis), two upper sleeves (upper arm) and two forearm sleeves (forearm) | 436 (450) | cloth in puffs and valleys over the body's own rings, 22 mm thick at a puff and 10 mm at a valley, with a yoke row at 1.428 m that keeps it over the shoulder's slope; a leather collar from 1.446 to 1.518 m and three wooden toggles on the puffs; a skirt of five rows from 1.04 m to 0.74 m that flares to close over both thighs; sleeves with darker cuffs |
| `WrappedBoots` | four: a foot (foot) and a shaft (shin) for each side | 320 (400) | the item's own foot and bands of cloth (the same builders as the item's), the shaft taller (to 0.37 m, eight columns) and following the shin; the bare foot lies inside the boot's |

The budgets are constants, one for each item worn (`WORN_COAT_BUDGET` and `WORN_BOOTS_BUDGET`; the cap's and a weapon's are their items') and `DRESSED_BUDGET` 2 500 for a figure with a piece in every slot: 2 140 with the hatchet and 2 308 with the maul. The coat's tubes are open at the cuffs, the hem and the neck. The boot's shaft and the cap each close with a disc (the shaft's top, the cap's underside) whose middle vertex is inside the shin or the head, which the tests allow.

The haft passes through the fist: the hand is a flat mitten and the maul's wrapped grip is 0.078 m across, so the haft shows on both of the hand's faces and no fingers close round it. The middle of the cap item's crown is 0.0251 m back of the origin of its mesh (`CAP_CROWN_Z`, measured on the mesh and held to it by a test).

## The pictures

`tests/terrain_map.rs` draws the ground from above into `target/shots/` (no GPU): the 480 x 400 m at two pixels per metre, 960 x 816 with a strip of legend of 16 pixels above. Each pixel takes the vertex nearest to it. The path's centreline is dotted in black, so that a picture reads against `world-map.png`. The hill shading is a light from the north-west, `0.45 + 0.55 * max(0, normal . (-0.5, 0.7, -0.5))` after normalising the direction.

`terrain-layers.png` colours each vertex by its heaviest texture over the hill shading. The swatches at the top left are the colours in layer order:

| Layer | Texture | Colour |
| --- | --- | --- |
| 0 | ravine cliff rock | dark blue `#2a3f8f` |
| 1 | ravine ground | light blue `#7fb2e5` |
| 2 | red dirt | red `#d93636` |
| 3 | moss rock | lime `#a3e635` |
| 4 | forest floor | dark green `#1b7a43` |
| 5 | path dirt | cream `#f4ead0` |

The colours were chosen with the colour-difference check for the user's colour vision: every pair is told apart (the lowest score is 13.3, at the darkest shading). `terrain-blend.png` is the same with each vertex coloured by the mix of its up to three textures, by weight. `terrain-tint.png` shows the tint as brightness: grey is the tint times 0.8, so the tint of 1 is the grey 204; the ramp at the top left runs from 0.25 (left) to 1.2 (right) with a white tick at 1; the giants are black dots of 3 x 3 pixels.

`tests/mesh_sheets.rs` draws the trees, rocks and props as the game will draw them, so that their shapes, textures and tints can be looked at before the renderer exists (no GPU). A small software rasteriser does it: orthographic, drawn at twice the size and averaged down, with a depth test, back faces culled and the texels of a cut-out that are under half opaque left out. Each triangle is its textures mixed by the vertex weights, times its baked tint, times one light from the camera's upper left (`0.7 + 0.5 * max(0, normal . light)`). There is no fog and no sky, and what lies below the ground is left out. The ground is a flat quad of forest floor, and the yellow bar in a cell is one metre unless the legend says another.

`meshes-props.png` is 1280 x 1280: cells of 320 x 320, each fitted to its object and seen from 35 degrees to the right of the front and 22 degrees up. Row by row, left to right:

| Row | Cells |
| --- | --- |
| 1 | the ravine doorway, a torch, the stranger's rock, the campfire (bar 0.5 m) |
| 2 | a waystone, a standing stone, the body (bar 0.5 m), a gate pillar |
| 3 | a gate wing, the gate's lintel, the slab, the doorway seen straight from the front |
| 4 | the whole gate from the front (two cells wide), the whole gate in three-quarter view (two cells wide) |

`meshes-trees.png` is 1280 x 768. The top 512 pixels show, at one scale of 12 pixels to the metre and from left to right, a giant, the weeping tree, a trunk and a rock, each of middle height for its kind, with a bar of 1.7 m, a person's height, at the right. Under them, five close-ups of 256 x 256 in the same view: the foot of a trunk (its first 5 m, bar 1.7 m), the crown of a trunk (its top 4.5 m, bar 1 m), the foot of a giant (its first 10 m, bar 1.7 m), the weeping tree whole (bar 1.7 m) and a rock (bar 1 m). The test asserts that every cell shows its object.

`meshes-items.png` is 1920 x 960: cells of 320 x 320, each fitted to its item, in the same rasteriser, with the yellow bar in the left corner of each cell (0.25 m for the hatchet and the coat, 0.5 m for the maul and 0.1 m for the cap, the boots and the herb). Row 1 has the six items lying as `ItemShape::model` puts them at a yaw of 0, in three-quarter view: the hatchet, the maul, the cap, the coat, the boots and the herb. Row 2 has the same six from above, the bar lying along the bottom of the cell (a standing one would be a stub). Row 3 has the hatchet leaning on the foot of a bank in three-quarter view and from the side, the maul leaning on one, and then the cap, the boots and the herb from the front. The bank is a ramp of cliff rock that rises at 35 degrees, the ravine's slope at the hatchet, and starts on the ground where it just touches the weapon's deepest point; from the side it is a thin line in profile. The test counts the samples that the item covers, the bank not included, and asserts that every cell shows its item.

`meshes-mannequin.png` is 2640 x 1040: sixteen cells of 330 x 520 in the same rasteriser, the figure on a square of the forest floor at 0.22 of its light (so that a grey figure reads against it) and no yellow bar. Row 1 has, at 255 pixels to the metre, the bare mannequin from the front, the side and the back; the dressed one with the hatchet from the front and the side and with the maul from the front and the side (this view is centred 0.15 m forward, so that the maul's head fits); and the dressed one from the back with the hatchet (a dressed figure wears the cap, the coat and the boots). Row 2 has each piece alone on the bare body: the cap (800 pixels to the metre, three-quarter view), the coat (330, three-quarter view), the boots (420, three-quarter view), the hatchet from the front and the maul from the front (330 and 255); then the fist with the hatchet (three-quarter view) and with the maul (from the side), both at 900 pixels to the metre; and the coat from behind. The test counts the samples that the figure covers, not the ground's, and asserts that every cell shows its figure (over 2 000 samples).

## Speed

`LevelMeshes::build` makes the objects first (Order and threads, above), then the vertices of the grid in bands of rows on up to 16 threads (`std::thread::scope`), then cuts the chunks from them in order on the same number of threads and appends the objects. No number is added up across threads, so the bytes do not depend on how many: a test builds the level on 1, 3, 7 and 16 threads and compares every byte. `LevelMeshes::build` uses the machine's threads, 16 at most.

Best of five on the development PC (32 threads): the whole build, the objects alone, and the ground with its chunks alone. `World::build` is 0.118 s in a dev build and 9.5 ms in a release build.

| Threads | Whole, dev | Objects, dev | Ground and chunks, dev | Whole, release | Objects, release | Ground and chunks, release |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | 899 ms | 67.8 ms | 837 ms | 75.6 ms | 9.3 ms | 66.2 ms |
| 3 | 355 ms | 23.6 ms | 330 ms | 36.3 ms | 4.0 ms | 30.7 ms |
| 7 | 217 ms | 10.8 ms | 206 ms | 26.3 ms | 1.6 ms | 19.1 ms |
| 16 | 154 ms | 8.1 ms | 143 ms | 20.6 ms | 1.6 ms | 15.0 ms |

On the machine's own number (`LevelMeshes::build`) the whole level takes 153 ms in a dev build and 17.7 ms in a release build, well under the aim of 150 ms in release; one thread alone takes 75.6 ms in release. `cargo test --release --lib build_times -- --ignored --nocapture` measures them again.

## What the tests check

- **`art::trig`**: `yaw_of` and `forward_of` are within 1e-6 of the true values and pinned to the last bit at fixed inputs; `sin_cos` is within 1e-6 and on the unit circle.
- **`art::mesh`**: the vertex's size and offsets and its bytes; `single` and `mix` (the three heaviest, 255 in all, the ties, a texture listed twice, a weight that is no number); `append`, `translate`, `rotate_yaw` (it agrees with `forward_of`), `bounds`, the box (`union`, `size`, `contains`) and every fault `validate` names.
- **`art::terrain`**: the chunk grid and a grid that is not a whole number of chunks; every cell, its two triangles and their winding; a vertex is the grid sample with a planar uv; the chunks of a border hold the same vertices; the normals; the same bytes on 1, 2, 3, 7, 16 and 200 threads; the ground rule is asked once per sample with its position and normal; the tint (flat ground is exactly 1, a wall gets the side light and no cavity, a hollow is darker and a crest lighter, a tall wall never steps, the shadow's length, width and soft edges, bands that cover together, the build against a walk over every giant, the range, `tile_metres`).
- **`art::shapes`**: the baked light (the foot darkens, the shadow fades with height and shades toward the ground's shadow colour, the sky term follows the normal; the brightness is the instance's and within its spread); the same numbers from a seed and other ones from another; a box has six outward faces that enclose its volume; a surface wraps into a tube with smooth outward normals and a seam that agrees; a painted surface colours each point by its row and column, the seam's extra vertex agreeing; a double-sided surface is a face and its back; a dome has `4 n^2` outward triangles and a rim of `4 n` points; a shell over a dome is a smooth closed skin with a skirt; a tube follows its path and a cap closes it; a frame is a right-handed set of unit axes for any direction; parts move and turn both meshes.
- **`art::trees`**: a tree is the same twice and another for another seed; it reaches down by its sink and at least 1.5 m; a trunk is valid, within its budget and has a crown of cut-out cards; its foot flares into lobes that die out into the shaft; a giant has strong buttresses, a cap and no crown, and its bark repeats less often; the weeping tree is a thin leaning trunk with branches and curtains of strands; each tree is made of its own textures only; the foot is darker and a shadow darkens it.
- **`art::props`**: every prop is valid, faces outward, has one set of layers to a triangle and is within its budget, on six seeds; it is the same twice and another for another seed; it stays within its footprint and is as tall as its kind within 10 %; it reaches down by its sink; the torch's cup tops out at the flame and does not move with the sink; a rock sweep (the corners and the middle of the scatter's sizes on 40 seeds) keeps to its circle, reaches its height, has moss only where it faces up and a flat top where asked, and a rock of another seed has another outline; each prop is made of the textures its kind calls for; the doorway has steps in front and its door set back; a waystone's plinth has a top between its walls and the robe's foot (seen from above at 36 turns and three distances, on six seeds); a standing stone tapers and its walls end in the slanted rim of its cap; the body is a person long and nothing rises above 0.4 m; the campfire has stones, logs and ash in a circle; the gate's pieces fit the opening and add up to at most 1 000 triangles; the slab is at its own origin with its foot half a metre down.
- **`art::creatures`**: the Mawworm is the same twice, every part valid with outward faces, in budget, with one set of layers to a triangle and tints within range; the head has teeth; every pose of every act is finite; the curves meet at every boundary for five clocks; asleep it is a low mound with the chain under the ground and no clock; risen it is as tall as `MAWWORM_HEIGHT`, its mouth forward; idle sways; the windup rears up, the strike reaches the worm's reach with the head in the ground and only goes forward, and the recovery holds it; a flinch recoils; a jolt adds nothing at its ends, with no strength or out of its range, every jolted pose is finite, it pushes the head back fast and lets it settle slowly (the most a fifth of the way in), it is the flinch's recoil scaled by the strength (strength 1 at its peak is the flinch's peak), a harder blow pushes further in every act that takes one, a flinch, a death and a sleep take none and the mound never moves with one, and the curves of acts that take one still meet at their boundaries; a dead worm lies on its side and ends under the ground.
- **`art::items`**: a weapon is the same twice, valid with outward faces, in budget and of its textures (the maul's head stone); the haft runs up from the grip, the head faces +x and the maul is the longer and thicker; every pose is finite and its matrix is a proper turn and a move; the stages meet for three clocks and bobs, the held pose and a click's (the startup straight into the strike) included; at rest the grip is in the view at the lower right, at 4:3 too, with the head at the right and no higher than the middle, and it sways and bobs; the hatchet readies at the side of the view and the maul overhead, and the startup ends in the readied pose; the strike falls from the right through the middle of the view at the crossing to the lower left, only going left and down, starts moving at once, is fastest at the blow with no jump of speed there and slows to a stop, and a crossing at the very start or end of the active part still gives finite poses; the maul falls from higher than the hatchet; the held weapon trembles faintly and the tremble fades into the strike; the point taken for the head is within 5 cm of the middle of the mesh's head; the return comes back to rest, nearer it at every step; every item is the same twice (the bytes) and no two are alike, a weapon's item mesh is its view-model mesh, and the cap, the coat, the boots and the herb are valid, wound outward (every triangle agrees with its normals and the mesh encloses a positive volume), solid (no cut-out), in budget with at least half of it used, one set of layers to a triangle, tints within 0 to 1.6, made of their own textures only and each of them used; they stand on y = 0 under the middle of their box within the sizes asked of them (the cap about 0.25 m across, the coat about 0.8 m long, a boot about 0.3 m, the herb about 0.3 m tall), and the longest-side table is the meshes' to the centimetre (within half of one); a resting matrix is a turn and a move for every item, lean and yaw; the four others rest as `rotate_yaw` and `translate` would put them, their front toward the yaw, and never lean; a weapon lies with its middle over the point within 1 cm, its lowest point on the ground within 3 mm and its head toward the yaw (the maul on both its butt and its head, within 4 mm), and leans on its butt at the point, `LEAN` (62 degrees) from the vertical toward the yaw, its lowest point on the ground and its butt's middle at the height of its tipped rim, each within 2 mm, its top higher than the haft alone leaves it by under 0.2 m, the hatchet's flat up and to the walker and its edge sideways.
- **`art::hand`**: each hand and the forearm are the same twice and the two weapons' hands differ; they are valid, wound outward, one set of layers to a triangle, within their budgets with more than half of each used, tints within 0 to 1.6, the hand of skin and leather only and the forearm of cloth only; the hand closes round the grip: its box overlaps the grip's, the fist is 9.5 to 12 cm high, every eighth of the way round the haft is covered and each finger is nearer the haft's axis than the wrap's flat faces (no gap); the cuff is clear of the haft and the hand well below the head; over every pose of both swings (the five stages, 41 progresses each, four pairs of clock and bob) the forearm runs from the wrist to `SHOULDER`, its matrix has unit side and facing axes, square to each other, a positive determinant and the facing side toward the eye, it bends from the cuff by under 32 degrees and its near end lies inside the cuff; its far end is below the view's lower edge and its axis crosses that edge inside the view's width at 4:3, 16:9 and 21:9; neither the hand nor the forearm covers the weapon's head on the view.
- **`art::humanoid`** (AC3 for the mannequin): the figure is the same twice, the bytes of its parts, pivots and pieces; every part and piece is valid, wound outward, with one set of layers to a triangle and tints within 0 to 1.6, and under half of its triangles face into the volume they enclose (a surface laid over its rings the wrong way round passes the winding check, so a test turns a cube inside out and finds it); the parts follow the order of the joints, each after its parent, with the pelvis the one root, and the rest pose is the identity; every budget holds (the body, each worn item, the figure dressed with each weapon); the body is the pale skin as a neutral mid grey and each piece is made of its item's own textures only; the figure stands on the ground within 1 cm, its head top is 1.75 m up and it is a person wide and deep; a left part is the right one mirrored to the bit and the middle parts are even within 1 cm; each pivot is at its joint's constant times the look's scale, and in or within 5 cm of the surface of its part and of its parent; in the built hand the fingertips curl toward the body, and the thumb is toward the front edge and the palm and sticks out of the mitten; a slot shows only the item that goes in it, a weapon at a time; a bigger figure is the mannequin made bigger about the ground, its pivots and gear too; the cap's brim is within 3 cm of the head with nothing of it in the head but the lining's middle, the head's top is under the crown and the head does not come through it; the cap's crown constant is the item mesh's; the coat is not in the torso or its own arm, is within 10 cm of the body, its collar within 4 cm of the neck, and the torso, thighs and arms do not come through it; the boots' soles are on the ground within 5 mm, the bare feet are inside the boots and each shaft is round its shin and the shin inside it; a weapon's grip is in the fist, nothing of it is in the body but the hand, its head is 2 cm clear of the body and it is held at its grip; each piece is near the part that carries it; and the helpers that tell inside from outside and measure to a surface are checked on a cube.
- **`world::objects`**: the level has every tree, rock and prop of the world, in the order of the scatter's lists and then the props', with the slab apart (29 props, 28 in the chunks); every object is valid, faces outward, is within its budget and has one set of layers to a triangle, a solid texture in `opaque` and a cut-out in `cutout`, and the gate's pieces add up to at most 1 000; the totals add up, and the test prints the numbers of this doc; a prop fits its footprint and its height on the real data, the lintel's underside is 4.4 m up and it is 1.2 m thick; the gate's doorway is crossed by nothing from the ground to the lintel, no two pieces of the gate have a face in one plane looking the same way (they would flicker), and the slab is as big as its collider, at its place and yaw, with `model` agreeing with `rotate_yaw` and `translate` and its top under the ground at `SUNK`; a torch's cup is at `TORCH_AT` under a light; every object is inside the level and meets the ground under its footprint, judged on dense points (32 turns round a circle, 9 points a side round a box, each at the full size and at half) against the lowest ground there, within 5 cm; a tree or a rock keeps the size the scatter gave it; the leaning hatchet's top rests on the bank (its highest vertex from 3 cm in to 5 cm over the terrain there, no vertex more than 3 cm in) and each of the traveller's four things lies at least 10 cm from every vertex of his body on the ground plan, on the two fixture seeds; rocks are mossier in the forest than in the ravine; the props are the same for every seed and the trees are not; the objects are the same bytes on 1 and 5 threads; six other seeds (3, 7 and 42, and 11, 34 and 57, where a giant or a rock stands on a wall) give sound objects that reach down to the ground under their footprints.
- **`world::meshes`** (AC3 for the meshes): a seed builds the same bytes twice, the world built again from nothing, and on 1, 3, 7 and 16 threads; the bytes include the objects and the slab, and another seed makes other trees; two seeds give the same ground except the tint where a giant's shadow falls; the surface and the triangles, as above; neighbouring chunks agree to the byte; every chunk validates and its box holds exactly the vertices of its three meshes; each object is in the chunk that holds its base, whole, with nothing lost or added; every triangle of `opaque` and `cutout` has one set of layers (a solid texture in `opaque`, a cut-out in `cutout`) and no vertex of `terrain` uses a layer above 5; a tint is in range, a vertex has up to three distinct ground layers that sum to 255 and every ground texture shows somewhere; the ravine's floor is ravine ground and its walls cliff rock; the red patch is red dirt at its core and nowhere past its edge; the forest's floor is forest floor, the path path dirt and its banks moss rock; the pass is smooth; keeping three textures drops nothing; the forest weight has no seam, and the nearest point of the path does not jump between far legs within the blend; a giant's shadow is baked downwind of its foot and not upwind (the built vertex is darker than the other seed's where only these giants shade it); `finish` boxes the three meshes.
- **`tests/layers.rs`**: `src/world/` and `src/game/` name neither the graphics nor the window library; `src/art/` and the two files of `src/world/` that make meshes hold, outside their tests, no such name, no clock, none of the operations that math libraries round differently (`sin`, `cos`, `tan`, `atan`, `powf`, `powi`, `exp`, `ln`, `log`, `hypot`, `mul_add`, `cbrt` and the like) and, for `art`, no import of `world`; planted lines of each kind are found and exact operations pass.
- **`tests/terrain_map.rs`**: the pictures above are written, every ground texture is the heaviest somewhere on the map, the legend's swatches are the map's colours, and the tint varies over the level.
- **`tests/mesh_sheets.rs`**: the five sheets are written, every cell shows its object (a weapon leaning on a bank is counted without the bank, a figure without its ground), and the files are real pictures.
