# The world

How the level is made as data. The code is `src/world/`; it knows nothing of the GPU or the window (`tests/layers.rs` checks that no file names either library), so everything here is tested without them. The design of the places is `docs/design/gameplay.md`; the meshes that draw them are `src/art/` and `src/render/`.

The level is one path of 330 m from the wake-up to the gate, and everything stands at a distance along that path and a side offset from it. The ground is a trench cut into a rolling plateau: a ravine, a narrow cleft, then a forest lane with clearings and a gate at its end. `World::build(seed)` makes all of it in about 0.13 s in a dev build. Only the scatter of trunks and rocks depends on the seed; the path, the ground, the props and the markers are the same for every seed.

```mermaid
flowchart LR
    Path --> Walkable[walkable shape]
    Walkable --> Terrain
    Terrain --> Props
    Props --> Markers
    Props --> Lights
    Seed([seed]) --> Scatter
    Markers --> Scatter
    Props --> Scatter
    Props --> Colliders
    Markers --> Colliders
    Scatter --> Colliders
    Colliders --> WalkGrid[walk grid]
    Terrain --> WalkGrid
```

## Frame and numbers

Metres, x east, y up, z south. The origin is the terrain's north-west corner: x runs from 0 to 480 and z from 0 to 400. A yaw of 0 looks north (-z) and grows clockwise (east is PI / 2); a direction of yaw is `(sin yaw, -cos yaw)` on the ground, and the right of a direction `(x, z)` is `(-z, x)`. A `Frame` is an origin and a forward: `u` is the distance along it and `v` the distance to its right, and the authored things are written in the frame of the place they belong to, so no angle is computed to place them.

The build uses only `+ - * /`, `sqrt`, `floor`, `abs` and comparisons, which every machine rounds the same way, so a seed gives the same level everywhere (AC3). The yaw of a direction and the direction of a yaw have their own routines (`yaw_of` and `forward_of`, in `src/art/trig.rs` with the `sin_cos` the meshes turn by) because `atan2`, `sin` and `cos` differ in their last bits between math libraries. They are within 1e-6 of the true values (up to two turns from zero for `forward_of`; the worst error measured is 3.8e-7), which tests hold against `f64`, and the tests pin their bits at fixed inputs. The scatter's random numbers are the integers of ChaCha8, turned into floats by hand (24 bits, so exactly); the first two draws of seed 1 are pinned to the last bit. The terrain's rows are made on up to 16 threads and the bits do not depend on how many (a test builds it on 1, 3, 7 and 16).

## The path

`Path` (`path.rs`) is a uniform Catmull-Rom curve through sixteen hand-written control points, resampled at exactly 1 m: `points()[k]` is the place at `s = k`, `len()` is 330, `at(s)` gives the position, direction and yaw between two samples, and `project(x, z)` gives the nearest point of the path with its `s`, its signed offset (positive to the right) and its distance. `project` is exact and costs about a hundred distance tests. The first three control points lie on one line running north, so the wake-up faces yaw 0. The curve is gentle: its tightest bend, near `s` = 187, has a radius of 17 m.

The places as built (`layout.rs` holds their distances; the tests check that each is within 3 m of its distance in `gameplay.md`):

| Place | s (m) | Side (m) | x, z |
| --- | --- | --- | --- |
| Wake-up | 0 | 0 | 255.0, 325.0 |
| Stranger on his rock (east wall) | 15 | +7.8 | 262.8, 310.0 |
| Stone doorway's notch (west wall): where its axis meets the cliff's foot; the door is 5.7 m in, at s 26.7 | 25 | -9.2 | 245.8, 300.0 |
| First mawworm, in its alcove | 50 | +5.0 | 260.0, 275.5 |
| Herb, then second mawworm among boulders | 81, 85 | -2.4, -5.5 | 259.1, 244.0 and 257.3, 239.3 |
| The cleft, narrowest | 110 | 0 | 265.7, 216.3 |
| First waystone | 125 | +4.2 | 263.4, 199.9 |
| Weeping tree (herb at 162) | 160 | +9.5 | 228.6, 182.2 |
| First husk | 190 | +6.0 | 206.0, 177.3 |
| Second husk's loop, middle | 230 | 0 | 194.4, 142.7 |
| Fallen traveller | 250 | -4.5 | 203.1, 122.9 |
| Second waystone | 280 | +2.6 | 234.7, 122.8 |
| Ring of stones, middle | 300 | 0 | 254.6, 120.1 |
| Hollow Warden | 322 | 0 | 276.6, 121.1 |
| Gate's doorway | 330 | 0 | 284.6, 121.3 |

## The ground

`Terrain` (`terrain.rs`) is a grid of 481 x 401 samples, one per metre, `heights()[iz * 481 + ix]` at `(ix, iz)` metres. Each 1 m cell is two triangles split along the diagonal from its `(min x, min z)` corner to its `(max x, max z)` corner, so the surface between the samples is the one a mesh with that split draws: `height(x, z)` interpolates over those triangles, and `gradient`, `normal` and `slope` are constant on each. A point outside the terrain gets the nearest edge's values.

**Intuition.** The walkable ground is a trench cut into a plateau, and the walls are steep by construction. Each sample is

```text
height = roll * tame + plateau * bank(sd) + micro
```

where `sd` is the signed distance to the walkable ground (`Walkable`, below), `bank` is a smoothstep from 0 at the edge of the walkable ground to 1 over a run of `plateau / 2.4` metres, `roll` is the land's slow swell (a three-octave noise of up to 16 m in the forest and 7 m round the ravine, damped to 35 % near the trench), and `micro` is a low noise at wavelengths of 11 m and 3.1 m so that a floor is never a flat plane. A wall rises by the plateau's own height over a run proportional to it, so it is steep at every height: on average 67 degrees, and over 60 through the middle of the wall. That is what makes the walkable region a corridor, whatever the land does beside it.

**The fence.** The walls are the level's only fence: no collider runs along the edge of the walkable ground. A walker stays on it because the walk rule refuses ground over 45 degrees (see Walking), and a wall is steeper than that almost everywhere: at a fraction `t` of its run a bank rises at `6 * 2.4 * t * (1 - t)` metres per metre, so it is over 45 degrees from `t = 0.075` to `t = 0.925` and about 74 degrees in the middle, easing into the ground at the foot and the top.

- The tests hold it: every wall has a band over 55 degrees at least half a metre wide (the narrowest measured is 3.0 m, beside the weeping tree), and a walker that zigzags up a wall stops at its foot (the test allows 2 m past the edge; the worst of its ten starts is 1.3 m).
- The limit: the ratio 2.4 (`BANK_RATIO`) can go down to about 1.2 and no lower. Measured on seed 1, at 1.15 the terrain's border is 3.25 m beyond where the fog ends, seen from the nearest place a walker reaches (the test asks for more than 3), and at 1.0 the walls leak: a walker reaches the plateau and the border.
- A gentler hillside keeps its fence with a steep foot under it (over 50 degrees for the first 1 to 2 m of rise) or with colliders along the edge; the band test and the climber test say when the fence is gone.

The plateau is 26 m above the floor round the ravine and 12 m in the forest, so that the forest's banks are a mossy slope that fills the view beside the lane, easing from one to the other over `z` 205 to 235 (`PLATEAU_FROM_Z` and `PLATEAU_TO_Z`; a function of `z`, so no seam shows where the nearest point of the path changes, and the meshes' texture mix follows the same band far from the path), varying by up to 1.6 m from place to place, with a hill of 9 m round the gate. The ravine's floor is 14 to 22 m wide between its cliffs, its cliffs rise 20 m or more, the cleft is about 8 m wide at its narrowest and the forest's lane about 13 m. Pockets and clearings widen it.

`RED_PATCH_CENTRE` and `RED_PATCH_RADIUS` name the red-brown patch of the ravine's floor near the wake-up, a circle on the ground for the mesh's texture mix.

**The walkable shape** (`layout.rs`). `Walkable::sd` is the distance function the terrain is cut from and the props and markers measure against: the lane along the path (half widths of 8.0 to 9.2 m in the ravine, 3.6 at the cleft, 6.0 in the forest, narrowing to 0.6 at the gate), joined with rounded corners to the clearings (the alcove, the boulders' hollow, the first waystone, the grove, the first husk, the husk's loop, the traveller, the second waystone and the ring, each a disc with a name, a spot and a radius) and to the gate's courtyard (12 m deep and 17 m wide) and slot (8.2 m deep and 3.8 m wide, under the gate's hill), and to the ravine doorway's notch, with a gentle wander of 0.8 m so that no wall is a ruled line. `Walkable::edge` measures how far the walkable ground reaches from the path at a given `s` and side.

**The doorway's notch.** The stone doorway stands at the back of a notch cut into the foot of the west cliff, so that it reads as part of the rock. `Walkable::doorway()` is its frame: the origin is where the doorway's axis meets the lane's cliff at s 25 (measured with `edge`, before the notch exists) and `u` runs into the cliff along the axis, which faces the ravine turned 20 degrees toward the wake-up (`doorway_facing`; the turn is a table of its cosine and sine, so no angle is computed), so that the opening view sees the door and both flames. The notch is the rectangle from `u` -1.5 to 6.7 (`NOTCH_FROM`, `NOTCH_TO`) and 3.6 m either side (`NOTCH_HALF`), joined to the lane with a 0.5 m round, like the gate's slot; the wander is gone within 3 m of it, so the masonry meets its walls where it is built to. The terrain's bank is steeper round it (`NOTCH_RATIO` 7.4 against 2.4: 26 m over 3.5 m, 84.9 degrees at the steepest, under the wall test's 85), up to 1 m from the rectangle and easing back by 4 m. The cliff's foot crosses the axis at 20 degrees, so at the lining's outer faces, 4.6 m either side of it, the foot is 1.7 m further in along the axis on the north side and 1.7 m further out on the south side. The notch's mouth, where the masonry begins, is at `u` 1.8 (`DOORWAY_MOUTH`, in `props.rs`), just past the foot's farthest point there, so that the lining's outer faces stand in rock all along. The ravine's floor is 14 to 22 m wide except in the pockets and in the notch. `Walkable::notch_distance` is the rectangle's signed distance, for the terrain. The meshes' texture mix does not need `sd`: a wall is steep by construction, so it reads the slope and the distance to the path (`docs/technical/meshes.md`).

## The air

`Atmosphere` (`atmosphere.rs`) holds what makes a place's air: the fog's colour, which is also the sky's colour at the horizon (one field, so the two cannot differ), the fog's start and end distances, the sky's colour overhead and how high up it reaches it (`sky_ease`), the cloud mix and how much of the clouds' texture shows (`cloud_contrast`), how much of the clouds shows in place of what the fog has swallowed (`clouds_through_fog`), an ambient tint and the mote density. `RAVINE` and `FOREST` are the two sets (near-black fog from 4 to 60 m, storm clouds and no motes; pale grey-green fog from 4 to 75 m, a pale sky and motes); their numbers are in `docs/design/look.md`, tuned against the reference pictures, and a test keeps the two equal. `forest_weight(s)` is a smoothstep over `s` = 95 to 125, and `atmosphere_at_s` blends the two sets by it. `World::atmosphere_at(x, z)` is the air around a viewer at `(x, z)`: that of the nearest point of the path.

`fog_blend(distance, &atmosphere)` is a smoothstep from the fog's start to its end: 0 up to the start and exactly 1 at the end and beyond, so no edge of the world shows. That holds because the level keeps away from the edges: from every cell a walker can reach, each edge of the terrain is at least `fog_end` away. The slack is 6.25 m at the end that comes closest, the ravine's cul-de-sac behind the wake-up (66 m from the south edge against 60), and 21 m at the ring's north side (96 m from the north edge against 75). A renderer that raises a fog end by more than that must move the level, not the fog.

The distance is the one to the eye: the straight line from the eye to the surface, not the depth along the view axis, which is shorter toward the sides of the picture. The check above is a straight-line distance from the walker to each edge, so the renderer must fog by the distance to the eye (M1.4); fogged by depth, the terrain's edge would show at the sides of the picture, where the 6.25 m of slack is not enough.

## Solid things

`Colliders` (`colliders.rs`) holds circles (`Circle`) and oriented boxes (`OrientedBox`: a centre, half sizes `x` across and `y` along its `forward`, and the unit `forward`) seen from above, in an index of 8 m buckets, and the gate's slab apart. `overlaps(centre, radius, gate)` says whether a circle touches anything (resting against a solid is not touching it), and `push_out(centre, radius, gate)` gives the position a circle that was moved to `centre` ends at: only the part of the move that goes into a solid is undone, so a walker that pushes at a wall at an angle slides along it, and a move of 8 cm (5 m/s for 1/60 s) cannot skip over the thinnest solid. `GateState::Shut` makes the slab solid and `Open` removes it. `blocks_sight(from, to, gate)` says whether any of these lies across the straight line between two points of the plan, which is how a walking monster fails to notice the player behind a trunk.

The solids are the footprints of the props (below; the ravine doorway's are its lining's walls and its facade instead of one box), the trunks, giants and rocks of the scatter as circles of their radii, and the slab (`Markers::gate.slab`, kept apart because it is solid only while the gate is shut). A monster is a circle of `MonsterKind::radius()` (0.6 mawworm, 0.4 husk, 0.7 warden), the player one of `PLAYER_RADIUS` (0.35). These numbers live here and not in the game's `tuning.rs`, which re-exports them: the level's tests need them and `world` cannot import `game`.

**Steps.** The terrain's grid is 1 m, so it cannot hold a tread 0.4 m deep. `Stairs` (`stairs.rs`) lists the treads of the level, each a rectangle on the plan and a top height, and `Stairs::height(terrain, p)` is the higher of the terrain and the tops of the treads that cover `p`. The player stands at that height (`Ground::height`). A step is a block that reaches the facade, so its tread runs from the step's foot to the facade; the higher steps cover the back of the lower. A riser is steeper than the slope limit by design, so `move_allowed_on` puts the slope rule on the terrain under the walker and the rise of a move, tread included, under `STEP_HEIGHT`: a walker climbs 0.2 m risers and a tread higher than 0.45 m is a wall. The only treads are the doorway's four (0.2 m high, 0.4 m deep, 3.8 m wide, from the doorway's foot to its facade). The player is on a tread at once, and the eye glides to it (`Player::step` in `src/game/player.rs`): when the tread under the player changes, the eye keeps its old height and covers the rest over `EYE_GLIDE_LENGTH` (0.4 m, a tread's depth) of walking, so the glide lasts as long as one tread takes and a flight is one even slope to the eye. Standing, or slower than the walk back, the eye goes on at that speed, so a glide lasts 0.2 s at the most. The terrain's own slopes never start one, and a new game or a respawn begins with the eye at its height. A walking monster stands on them as the player does, with its own radius (`Ground::walk`). Items and the walk grid read the terrain only and ignore the treads: no item lies on them.

## Props

`props::build` places the authored props, each with a kind, a position on the ground (`y` is the ground's height) and a yaw, the direction its front faces. The footprint and height of each kind are in `PropKind::footprint` and `PropKind::height`; a mesh must match them.

| Kind | Footprint | Height (m) | Where |
| --- | --- | --- | --- |
| `RavineDoorway` | box 9.2 x 5.9 m (`DOORWAY_HALF`) | 5.0 | the notch in the west cliff, from its mouth 1.8 m in from the cliff's foot (s 25) to 5.9 m further, facing the ravine, turned 20 degrees toward the wake-up; the box is the footprint the scatter keeps clear; what is solid is the lining's walls and the facade (`doorway_solids`), and the four steps are treads (see Steps) |
| `Torch` x 4 | circle 0.3 m (`TORCH_RADIUS`) | 1.9 | two inside the doorway's notch, 1.4 m behind its mouth and 1.95 m each side of the axis; two 2.3 m before the gate's doorway line and 3.8 m to each side of it |
| `StrangerRock` | circle 1.1 | 0.5 (`art::stranger::SEAT_HEIGHT`) | against the east cliff, s 15 |
| `Campfire` | circle 0.5 | 0.45 | 2.1 m before the rock, along the cliff; the rock is turned to it |
| `Waystone` x 2 | circle 0.75 | 3.2 | beside the path at s 125 and 280, facing it |
| `StandingStone` x 12 | circle 0.9 | 4.6 | on a circle of 20.5 m round the ring's middle, at 15 + 30 k degrees, facing its middle: a gap on the path at each end |
| `WeepingTree` | circle 1.0 | 15.0 | the grove, s 160 |
| `Body` | none | 0.4 | the traveller, lying along the path |
| `GatePillar` x 2 | box 1.4 x 1.8 | 5.6 | either side of the opening |
| `GateWing` x 2 | box 7.2 x 1.2 | 4.2 | from each pillar to the courtyard's wall |
| `GateLintel` | none | 1.2 | over the opening, 4.4 m up |
| `GateSlab` | box 3.3 x 0.6 | 4.0 | in the opening (3.2 m wide) |
| `GatePassage` | none | 4.4 | behind the opening, from the pillars' backs to 6 m behind the doorway's line: the dark way that shows when the slab is down; the game ends in the trigger before the player is far into it |

The gate faces back along the path, toward the player arriving; its pieces stand on the doorway's line, 0.8 m before the courtyard's end wall. The doorway's frame is `Markers::gate`.

## Markers

`markers::build` gives the data the game turns into things (`Markers`): where the player wakes (`start`, facing north), the stranger (`stranger`, on his rock, facing his fire), the way from him to who talks to him (`visit`: between his fire and the path, so the fire is not in between), `items` (`ItemSpawn`: a kind, a position, a yaw for the direction its top points and a `Rest`, which says how a mesh lies there: the Rusted Hatchet is `Leaning`, its foot at the cliff's foot 0.1 m inside the end of the ravine's floor, 4 m further along the cliff than the stranger (s 19), its top toward the cliff (the bank there is a ramp of 35 degrees, so the haft rests its top on it by lying 62 degrees from the vertical, `art::items::LEAN`: a test of `objects.rs` measures, on the real terrain, that the top is within a few centimetres of the bank and that no part of the hatchet is in the ground by more than 3 cm; a second test holds each of the seven items on the real ground: its lowest vertex within 3 cm of the terrain under it, no vertex more than 3 cm in the ground and neither end of its length more than 3 cm over it, the Grave Maul on its 3 degree slope being the one that rests farthest off, by 2.6 cm); a Healing Herb at s 81 and one at s 162 are `Flat`, their top along the path; the traveller's four things are `Flat` too, each with its top away from the body and clear of it (the same test measures 10 cm or more between the body's mesh and each thing's box), lying on the body's own axes by their sizes: the Grave Maul 1.65 m ahead of the body's middle, beyond his head (it is 1.3 m long), the Hide Cap 1.1 m to its right, the Padded Coat 1.8 m behind it, beyond his feet, and the Wrapped Boots 1.1 m to its left. Only the hatchet is near a wall: the others are 4 to 17 m from one and, since the scatter keeps 4 m from every marker, at least 4 m from any rock), `monsters` in order along the path (`MonsterSpawn`: a kind, a post, a yaw and a `patrol`: both mawworms, both husks and the warden; the second husk's `patrol` is a closed loop of eight points on a circle of 5 m round the path at s 230, so it crosses the path twice; the others have none), `waystones` (the statue and a `Placement` of the point where the player wakes, 2.3 m before it on the path's side, facing along the path) and `gate`: the `doorway` point, `into` (the unit direction of travel through it), `yaw` (the way its front faces), the `slab` box, the `trigger` box just behind it (stepping into it ends the game) and an `approach` point 2 m before the slab. `Markers::points` lists every marker as a point of the ground plan.

## Lights

`Lights` (`lights.rs`) has seven point lights: the flame of each of the four torches and of the campfire, and a faint cool glow at each waystone. A `Light` is a position (at its flame's foot: 1.7 m up on a torch's cup, 0.2 m up among the campfire's logs), a colour, a strength that multiplies it, a reach, how much the way a surface faces counts (`facing`, 0 to 1), a flicker, the height of its flame (0 for a waystone, which has none; the renderer draws the others as sprites) and `stand`, how far from the flame a thing starts to cast a shadow (torch 0.35 m, campfire 0.5 m; 0 for a waystone, whose light has no shadows; `docs/technical/rendering.md`, Shadows). Torch: `#d3a260`, strength 4, reach 4.5 m, facing 1, flicker 0.07, flame 0.22 m. Campfire: `#e38d3a`, strength 1.7, reach 9 m, facing 0.6, flicker 0.18, flame 0.45 m. Waystone: `#6f9ec9`, strength 1, reach 5 m, facing 0, flicker 0.04. The numbers are in `docs/design/look.md` too, and a test keeps the two equal. `nearest(position, n)` gives the `n` lights nearest a point, nearest first.

## Scatter

`Scatter` (`scatter.rs`) is what the seed places: `giants` (very tall wide trunks), `trunks` and `rocks`, each an `Instance` with a position (on the ground), a radius (of its collider too), a height, a yaw and a number of its own for the mesh's variations. Each kind walks a jittered grid with ChaCha8 (always the same seven draws per candidate), or a line of candidates along each side of the path: the ravine's rocks against its walls, and the giants at the foot of the forest's banks, one candidate every 16 m, its middle on the floor within 1.6 m of the bank and its foot buried in it, so that the player walks past huge trunks. The forest is a few huge trunks among fewer slim ones: giants of radius 2.0 to 3.2 m and 80 to 100 m tall, so that their tops are past the fog's end from anywhere on the lane, 20 m apart on their grid, and slim trunks in groves, a seeded noise in patches of about 30 m keeping a candidate in a grove and dropping it in the open ground between, so they are not evenly spaced. A candidate stands where it passes every test:

- 3 m inside the terrain's edge, from its edge, or for a giant from the tips of its canopy (`GIANT_REACH`, 12 m from its middle, `src/art/trees.rs`; a test checks it on the five seeds);
- the right ground: trunks and giants where `z` is under 205 (the forest's, none in the ravine), rocks at the foot of the ravine's walls and in the boulders' hollow and across the forest; within its range of `sd` and on ground no steeper than the kind allows; a tree's foot does not hang over the top of a bank (the ground at eight points round its edge falls no more steeply than that from its middle), though it may be buried in the bottom of one;
- 2.5 m from the path and 4 m from every marker and prop, measured from its edge; the second mawworm's post is the one marker that rocks may come within 2.2 m of (from the worm's circle), so that it lies among boulders (a test wants 3 rocks or more within 8 m of its post on every seed);
- 2 m from the walk from each marker to the path and from the husk's loop, so every place of the story stays reachable whatever the seed (the second mawworm's walk keeps its 2 m);
- off the gate's yard and out of the ring of standing stones (the guardian's ground), and 1.4 m from every other thing of the scatter, so no two overlap and a walker passes between.

Over the five seeds of `src/world/acceptance.rs` (1, 2, 3, 7 and 42) a world holds 30 props, 62 to 72 giants, 306 to 341 trunks and 108 to 126 rocks, depending on the seed; no test pins the counts.

## Walking

`walk.rs` holds the three numbers the game and the level share: `PLAYER_RADIUS` 0.35 m, `STEP_HEIGHT` 0.45 m and `MAX_SLOPE_DEGREES` 45 (the game's `tuning.rs` re-exports them). `can_step(rise, run)` is the rule for the two ends of a move: a walker goes from ground to ground when the ground between rises or falls by at most `STEP_HEIGHT` and by no more than the slope limit allows over `run` (both must hold: either alone would let a walker climb a wall in small steps or a ledge in a long one).

`move_allowed(terrain, from, to)` applies it to two points of a terrain, and adds a second condition: the ground the walker lands on is itself under the slope limit. `can_step` alone lets a walker zigzag up a wall: a move along its contour gains nothing, and a shallow diagonal gains less per metre than the limit, so each 8 cm step passes (measured on the ravine's west wall at 60 m: a climber that always takes the allowed move that gains most reaches 27 m up the cliff). The grid and the tests use `move_allowed`; the game applies `move_allowed_on` to each fixed step: the same slope rule on the terrain, with the whole rise, a tread included, limited to `STEP_HEIGHT`.

`WalkGrid::new(terrain, colliders, gate)` cuts the level into cells of 0.5 m. A cell is walkable when the ground at its centre is under the slope limit and a circle of `PLAYER_RADIUS` there overlaps no collider (the slab only when the gate is `Shut`). `reachable_from(start)` runs Dijkstra over the 8 moves to the next cells (a straight move costs 0.5 m and a diagonal 0.707 m; a diagonal also needs the two cells it cuts across) and gives a `Reach`: `distance_to(p)` is the length of the shortest route to the cell of `p`, `distance_near(p, r)` the shortest to any cell within `r`, and `cells()` lists every reached cell. The grid's moves are 0.5 m, so its step test is stricter than the game's 8 cm steps: the grid does not climb a slope over 42 degrees (over 32 on a diagonal move) and the player climbs up to 45. That changes no route: a floor a metre inside the edge of the walkable ground is under 10 degrees (a test over every triangle of the terrain: the steepest is 8.9), and every wall has a band over 55 degrees at least half a metre wide (see The fence). The grid exists for the tests of the level and `World::route_to_gate`; monsters walk straight at the player and have no path-finding (B10).

## What draws it

`src/world/meshes.rs` and `src/world/objects.rs` turn the level into the chunks the renderer draws: `LevelMeshes::build(&World)` (how: `docs/technical/meshes.md`). They read this module's public constants and footprints (`RED_PATCH_CENTRE` and `RED_PATCH_RADIUS`, `forest_weight`, `PLATEAU_FROM_Z` and `PLATEAU_TO_Z`, the path's nearest point, the terrain's samples, the giants as what shades the ground; each scatter instance's radius, height and seed; each prop's footprint, height and place, and `TORCH_AT`) and the terrain's triangles, which are the contract: a mesh draws exactly the surface the player walks on, and an object reaches down to meet it. `src/art/` never imports `world`: the mesh builders take plain data (the height grid, the shadow casters, a rule per vertex, the size, seed, shadow and depth of an object) as arguments, and `meshes.rs` and `objects.rs`, the two files that know both, pass it in. The chunks hold the ground, the trunks, the rocks and the props; the gate's slab is apart, since it sinks (`LevelMeshes::slab`).

## The views

`views.rs` holds the eight named views, the cameras that `--screenshot --view NAME` draws, that the window starts from (`ravine-start`) and that the checks of the look compare with the references. Six are a row of a table: where the eye stands (a distance along the path and a side offset), what it is a view of (another place), how far the camera is turned to the right of that subject, and its pitch. The eye is `EYE_HEIGHT` (1.6 m) above the ground there and the yaw looks at the subject, turned by the row's angle. The other two have no row. `stranger` stands 2.3 m before the middle of the stranger's rock (`TALK_DISTANCE`), beside his fire (`Markers::visit`), and looks level at him. `item-get` follows the Rusted Hatchet's marker, the eye `ITEM_GET_DISTANCE` (1.7 m, within the action key's reach) before the hatchet's foot along the way its top points, looking at it, pitched 10 degrees down. `views::all(&world)`, `views::named(&world, name)` and `views::NAMES` give them; the world map draws each as an arrow from `views::all`.

| View | Stands | Looks at | Framed on |
| --- | --- | --- | --- |
| `ravine-start` | 13 m, 1 m to the right of the path | the stone doorway, which sits left of the middle: the camera is turned 25 degrees right of it | `02-ravine-torches.png` |
| `ravine-stranger` | 13.1 m, 3.7 m to the right of the path, 4 m from the stranger | the stranger on his rock, pitched 8 degrees down, turned to his fire at the right and the Rusted Hatchet on the cliff's foot behind him, from the game | `03-dialogue-start.png`, `05-item-by-cliff.png`, for the feel |
| `stranger` | 2.3 m from the stranger, beside his fire: his marker and no row | the stranger; the player presses the action key and listens to his longest line, whole, from the game (`docs/technical/rendering.md`, The views) | `04-dialogue-line.png`, for the feel |
| `item-get` | 1.7 m before the Rusted Hatchet's foot (s 19, on the right of the path), the hatchet's marker and no row | the hatchet, pitched 10 degrees down; the player presses the action key and the item cue runs, from the game (`docs/technical/rendering.md`, The views) | `06-item-get.png`, for the feel |
| `ravine-monster` | 6.7 m from the first mawworm's post, on the floor (45 m, 0.5 m) | the post, pitched 4 degrees down; the worm is drawn risen and alert, from the game (`docs/technical/rendering.md`, The views) | `09-ravine-monster.png` |
| `ravine-fight` | 3.3 m from the same post (47.7 m, 2.7 m), outside its strike | the post, pitched 2 degrees down; a swing is in progress, at its impact time (the head at the middle of the view) | `10-first-person-fight.png` |
| `forest-clearing` | 146 m | the weeping tree | `01-forest-mist.png` |
| `forest-gate` | 279 m, the guardian's ring's entry | the gate, with the Warden at its post before it (and every monster unaware at its own, from the game: `docs/technical/rendering.md`, The views) | none: the ring and the gate with its torches |

## What the tests check

`src/world/acceptance.rs` builds the worlds of the seeds 1, 2, 3, 7 and 42 once, together, and shares them; each module holds the tests of its own numbers.

- **AC3**: a seed builds an equal world twice, by `==` and by a fingerprint of the bits of every float of it (`==` calls 0.0 and -0.0 equal); the path, terrain, props, markers and lights are equal for every seed; two seeds scatter differently. In their modules, the terrain is the same bits on 1, 3, 7 and 16 threads, `yaw_of` and `forward_of` (`art::trig`) are within 1e-6 of the true values and pinned to the last bit at fixed inputs, the first two draws of the scatter's generator are pinned the same way, and the level's meshes (`meshes.rs`) are the same bytes when built twice from nothing and on 1, 3, 7 and 16 threads.
- **AC6**: the fog function and the horizon (also in `atmosphere.rs`), and for every cell a walker can reach, each edge of the terrain is at least the air's `fog_end` away. `tests/views.rs` checks the drawn side (`docs/technical/rendering.md`).
- **The views** (`views.rs`): each view's eye is 1.6 m over the ground, inside the level, on ground a walker stands on and in no solid thing; its yaw looks at its subject, within 35 degrees; it looks nearly level; the table is the same for every seed; the eight stand in the order of the path (`stranger` just after `ravine-stranger`; `item-get` at the hatchet between the start and the worm's two views; `ravine-fight` after `ravine-monster`: both look at the first worm, the fight from nearer); and `item-get` stands 1.7 m from the hatchet, looking straight at it with its yaw the hatchet's.
- **AC20**: every place of the story is reachable from the start on the walk grid with the gate shut; the stranger and each waystone are within the action key's 2.0 m of a cell the walker reaches; the path is 330 m and the shortest walk to the gate's doorway is 318 to 322 m (the limit is 300 to 360); no item, monster, waystone's respawn point or the start is inside a collider (the stranger is the one exception, since he sits on his rock: the test checks that his place is inside his rock's circle and no other); the trigger behind the gate is unreachable with the slab shut and reachable with the gate open; every authored place is within 3 m of its distance; the scatter keeps its clearances; and every reachable cell is at the foot of the walls or inside them (no leak onto the plateau).
- **The doorway's notch** (`layout.rs`, `terrain.rs`, `objects.rs`): the notch is floor deep in the cliff and rock beside and behind it, its axis meets the cliff's foot, it faces the ravine 20 degrees toward the wake-up and has no wander at its walls; its floor is level and its walls rise 8 m or more with a band over 55 degrees and nowhere over 85; no edge along the lining's outer sides is above the rock beside it by more than 5 cm, and the ground shows nowhere in the recess; the door and both flames are in sight from the `ravine-start` eye with nothing of the ground or the level's meshes between (every seed); the player walking at it goes into the notch, climbs the four steps and stops at the shut door, and the lining's walls stop it (`src/game/player.rs`); the treads are the tops of the steps as drawn, in every seed (`objects.rs`).
- **The design's pictures**: from the path 14 m before it, at the eye's 1.6 m, nothing of the ground or the scatter crosses the straight line to the first mawworm's post (every 0.25 m of it, every seed); the second mawworm has 3 rocks or more within 8 m.
- **The gate's corner**: a walker pressed into the gate at the run speed, 8 cm at a time through `push_out`, from across the courtyard at the doorway, the pillars' and the slab's corners, the joints of pillars and wings and the wings, never stands inside a collider, a pillar, a wing or, shut, the slab, and never gets past the slab's face while the gate is shut; with the gate open it passes the opening, and a walker straight at a pillar or a wing is stopped.
- **The walls and the floors**: a walker that always takes the allowed move that gains most height stops within 2 m of the edge, from ten places on both sides of the lane (`move_allowed`'s second condition is what makes it so); every wall has a band over 55 degrees at least half a metre wide, at every tenth metre of the path on both sides; and every triangle of the terrain a metre inside the walkable ground is under 10 degrees.

`tests/world_map.rs` draws the level from above into `target/shots/world-map.png` (960 x 800: one pixel is one walk cell, 0.5 m). The ground is hill-shaded and toned by height; cells a walker cannot stand on are dark and the cells it reaches from the start (gate open) are green; the white line is the path, with a tick every 50 m (longer every 100); dashed lines are the margins from the edges that the two fogs need, 60 m and 75 m (cyan and orange). The dots and shapes, in the order of the legend squares at the top left:

| Colour | What |
| --- | --- |
| yellow | the stranger |
| cyan | items other than herbs |
| green dot | herbs |
| red | monsters (a dot per post, an outline for the husk's loop) |
| blue | waystones (the big dot is the statue, the small one the respawn point) |
| magenta | the gate's doorway, and the dashed box of its trigger |
| orange | lights |
| dark green | trunks |
| darkest green | giants |
| grey | rocks |
| lilac | the footprints of the props |
| white | the path; and the eight arrows, where each named view's camera stands and which way it looks (`views::all`) |
