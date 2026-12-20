//! The level as meshes, chunk by chunk: the terrain's ground, and what stands on it (trunks, rocks,
//! props). `art` makes meshes without knowing the level; this file and `objects.rs` are the ones
//! that know both, so they turn the level's data into what `art` takes (the height grid, the
//! shadow casters, the rule that says what each vertex of the ground is made of, the size and seed
//! of each thing) and keep the result in the order the renderer draws it. `objects.rs` makes the
//! trees, rocks and props; this file makes the ground and puts each of them into the chunk that
//! holds its base. `docs/technical/meshes.md` is the long form.
//!
//! **Chunks.** The level is cut into blocks of 32 x 32 m, 15 across and 13 down (the last row is
//! half as deep), row by row from the north-west. Each [`LevelChunk`] has three meshes and the box
//! that holds them, so the renderer can skip a block that is behind the player or beyond the fog:
//! the `terrain` (the ground, whose vertices mix up to three textures), the `opaque` objects
//! (trunks, rocks, props, one texture to a triangle) and the `cutout` ones (alpha-tested leaves
//! and strands, likewise). They are three meshes because they are drawn by three pipelines. The
//! gate's slab is the one thing in none of them: it moves, so [`LevelMeshes::slab`] holds it
//! apart.
//!
//! **What the ground is made of.** Six textures cover the ground, and a vertex shows up to three
//! of them ([`crate::art::mesh::Materials`]). Which ones comes from four things at the vertex:
//! how steep the ground is, how much of the forest it is (see below), how far from the path it
//! is, and whether it is in the red patch by the wake-up. [`shares`] is the rule:
//!
//! - **Ravine**: a steep wall is cliff rock, the floor is ravine ground, and the patch by the
//!   wake-up is red dirt.
//! - **Forest**: a wall is moss rock, the floor is forest floor, and a strip along the path is
//!   path dirt.
//! - **The pass** fades the floor first, over the first half of it, and the walls over the second.
//!   On the level's own ground at most three textures are ever in play (a test measures what a
//!   vertex drops by keeping three: nothing but rounding); a rule's input the level never makes
//!   could have more, and the lightest are dropped.
//!
//! **How much of the forest.** Near the path it is `forest_weight` of the nearest point's distance
//! along the path, as the air is (the pass is where the ravine becomes the forest). Far from the
//! path that number means nothing: two legs of the path can be equally near, a hundred metres
//! apart along it, and the weight would jump between them in a seam. There the weight is the
//! plateau's own, from `z` alone (forest north of the band where the plateau steps down, ravine
//! south of it), and the two are blended over the distances [`NEAR_PATH`] to [`FAR_PATH`].
//!
//! The edges between two textures are never a ruled line: a slow noise moves them a little.

use glam::{Vec2, Vec3};

use super::World;
use super::atmosphere::forest_weight;
use super::default_threads;
use super::objects::{GateSlab, KindStats, Objects};
use super::path::Path;
use super::terrain::{
    CELL, COLUMNS, PLATEAU_FROM_Z, PLATEAU_TO_Z, RED_PATCH_CENTRE, RED_PATCH_RADIUS, ROWS,
};
use crate::art::mesh::{Aabb, Materials, Mesh};
use crate::art::noise::{lerp, plane};
use crate::art::paint::smoothstep;
use crate::art::terrain::{self, CHUNK_CELLS, Caster, HeightGrid, TINT};
use crate::art::textures::TextureId;

/// How steep the ground has to be, as `1 - normal.y` (0 is flat, 0.29 is 45 degrees, 0.5 is 60),
/// for cliff rock to start to show and to be all there is.
const CLIFF_STEEPNESS: (f32, f32) = (0.10, 0.30);
/// The same for moss rock: it starts on the gentler slopes of the forest, where a wall is only
/// 2.5 m high.
const MOSS_STEEPNESS: (f32, f32) = (0.03, 0.14);
/// How much a slow noise moves the steepness the two thresholds see, up or down, so that the
/// edge of a wall's rock is not a contour line.
const STEEPNESS_NOISE: f32 = 0.04;
/// How long the noise's patches are, in metres.
const STEEPNESS_NOISE_METRES: f32 = 7.0;

/// Where the pass fades the floor and the walls, as `forest_weight` values: the floor over the
/// first half of the pass, the walls over the second. They never fade together, which keeps a
/// vertex of the level to three textures at most (the red patch and the path dirt are far apart,
/// and the path is not steep).
const FLOOR_PASS: (f32, f32) = (0.0, 0.5);
const WALL_PASS: (f32, f32) = (0.5, 1.0);

/// The distances from the path, in metres, over which the forest weight goes from the path's to
/// the plateau's. The path bends with a radius of 17 m at its tightest (near `s` = 187), so the
/// nearest point is a single one all within `NEAR_PATH`, and the first jump of `s` of over 40 m
/// between two far legs of the path starts 29 m from it, past `FAR_PATH`.
const NEAR_PATH: f32 = 10.0;
const FAR_PATH: f32 = 24.0;

/// The red patch is whole inside this share of its radius and thins out to the edge; its edge
/// wanders by `RED_JITTER` metres, on noise of patches `RED_JITTER_METRES` long.
const RED_CORE: f32 = 0.4;
const RED_JITTER: f32 = 1.2;
const RED_JITTER_METRES: f32 = 3.0;

/// The path dirt, in the forest: whole within `PATH_FULL` metres of the centreline, gone at
/// `PATH_EDGE`, the edge wandering by `PATH_WOBBLE` metres on noise of `PATH_WOBBLE_METRES`.
const PATH_FULL: f32 = 0.7;
const PATH_EDGE: f32 = 1.9;
const PATH_WOBBLE: f32 = 0.5;
const PATH_WOBBLE_METRES: f32 = 4.0;

const STEEPNESS_SEED: u32 = 0x6d65_0001;
const RED_SEED: u32 = 0x6d65_0002;
const PATH_SEED: u32 = 0x6d65_0003;

/// The share of each ground texture at a point of the ground. They sum to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Shares {
    pub cliff: f32,
    pub ravine: f32,
    pub red: f32,
    pub moss: f32,
    pub forest: f32,
    pub path: f32,
}

impl Shares {
    /// Each texture with its share, in the order of the texture array.
    pub(crate) fn list(&self) -> [(TextureId, f32); 6] {
        [
            (TextureId::RavineCliffRock, self.cliff),
            (TextureId::RavineGround, self.ravine),
            (TextureId::RedDirt, self.red),
            (TextureId::MossRock, self.moss),
            (TextureId::ForestFloor, self.forest),
            (TextureId::PathDirt, self.path),
        ]
    }

    /// The share of the three heaviest textures: what a vertex keeps.
    #[cfg(test)]
    pub(crate) fn kept(&self) -> f32 {
        let mut shares: Vec<f32> = self.list().iter().map(|entry| entry.1).collect();
        shares.sort_by(|a, b| b.total_cmp(a));
        shares[..Materials::MAX].iter().sum()
    }
}

/// What the ground is made of at `at` on the plan: where the ground's normal has the height
/// `normal_y`, how much of the forest the place is (0 to 1) and how far from the path it is. The
/// rule is in the file's text: it says which textures show and in what shares.
pub(crate) fn shares(at: Vec2, normal_y: f32, forest: f32, path_distance: f32) -> Shares {
    let floor_switch = smoothstep(FLOOR_PASS.0, FLOOR_PASS.1, forest);
    let wall_switch = smoothstep(WALL_PASS.0, WALL_PASS.1, forest);

    // The walls: rock where the ground is steep, cliff in the ravine and moss in the forest.
    let noise = plane::fractal(
        STEEPNESS_SEED,
        at.x / STEEPNESS_NOISE_METRES,
        at.y / STEEPNESS_NOISE_METRES,
        3,
        0.5,
    ) - 0.5;
    let steepness = 1.0 - normal_y + STEEPNESS_NOISE * 2.0 * noise;
    let cliff = smoothstep(CLIFF_STEEPNESS.0, CLIFF_STEEPNESS.1, steepness) * (1.0 - wall_switch);
    let moss = smoothstep(MOSS_STEEPNESS.0, MOSS_STEEPNESS.1, steepness) * wall_switch;
    // Cliff and moss are never more than one together; the clamp is for the last bit of rounding.
    let floor = (1.0 - cliff - moss).max(0.0);

    // The floor: the ravine's ground, with the red patch in it, or the forest's, with the path.
    let jitter =
        plane::gradient(RED_SEED, at.x / RED_JITTER_METRES, at.y / RED_JITTER_METRES) * 2.0 - 1.0;
    let from_red = (at - RED_PATCH_CENTRE).length() + RED_JITTER * jitter;
    let red_patch = 1.0 - smoothstep(RED_CORE * RED_PATCH_RADIUS, RED_PATCH_RADIUS, from_red);
    let wobble = plane::gradient(
        PATH_SEED,
        at.x / PATH_WOBBLE_METRES,
        at.y / PATH_WOBBLE_METRES,
    ) * 2.0
        - 1.0;
    let path_strip = 1.0 - smoothstep(PATH_FULL, PATH_EDGE, path_distance + PATH_WOBBLE * wobble);
    let ravine_floor = floor * (1.0 - floor_switch);
    let forest_floor = floor * floor_switch;
    Shares {
        cliff,
        ravine: ravine_floor * (1.0 - red_patch),
        red: ravine_floor * red_patch,
        moss,
        forest: forest_floor * (1.0 - path_strip),
        path: forest_floor * path_strip,
    }
}

/// How much of the forest a place is: the path's weight near the path, the plateau's far from it
/// (see the file's text).
pub(crate) fn forest_at(z: f32, s: f32, path_distance: f32) -> f32 {
    let by_path = forest_weight(s);
    let by_plateau = 1.0 - smoothstep(PLATEAU_FROM_Z, PLATEAU_TO_Z, z);
    lerp(
        by_path,
        by_plateau,
        smoothstep(NEAR_PATH, FAR_PATH, path_distance),
    )
}

/// The rule of [`shares`] with the path's nearest point looked up: what the terrain's builder asks
/// for each vertex.
struct Ground<'a> {
    path: &'a Path,
}

impl Ground<'_> {
    fn materials(&self, position: Vec3, normal: Vec3) -> Materials {
        let near = self.path.project(position.x, position.z);
        let at = Vec2::new(position.x, position.z);
        let forest = forest_at(position.z, near.s, near.distance);
        Materials::mix(&shares(at, normal.y, forest, near.distance).list())
    }
}

/// The share of a giant's height whose shadow the ground gets: its canopy is open and its top is
/// lost in the mist, so a band as long as the whole tree would darken the whole forest floor. A
/// giant of 80 to 100 m casts the band of one of 40 to 50 m.
const SHADOW_SHARE: f32 = 0.5;

/// The giant trunks as what shades the ground: the terrain's light is baked from them, and the
/// objects at their feet are darkened by the same shadows.
pub(crate) fn casters_of(world: &World) -> Vec<Caster> {
    world
        .scatter
        .giants
        .iter()
        .map(|giant| Caster {
            position: Vec2::new(giant.position.x, giant.position.z),
            radius: giant.radius,
            height: SHADOW_SHARE * giant.height,
        })
        .collect()
}

/// One block of the level: the ground, what is drawn solid on it, what is drawn with its alpha cut
/// out, and the box that holds all three.
#[derive(Clone, Debug, PartialEq)]
pub struct LevelChunk {
    /// The box that holds every vertex of the three meshes. [`LevelChunk::finish`] sets it again
    /// after meshes were added.
    pub bounds: Aabb,
    /// The ground: its vertices may carry different layers inside one triangle (a mix of up to
    /// three of the ground's six textures, layers 0 to 5), so the renderer expands them per
    /// vertex.
    pub terrain: Mesh,
    /// What stands on it and is solid: trunks, rocks, props. Every triangle has one set of layers:
    /// its three vertices carry the same `layers`, so a renderer passes them flat.
    pub opaque: Mesh,
    /// What stands on it and is alpha-tested (leaves, strands), by the same rule as `opaque`.
    pub cutout: Mesh,
}

impl LevelChunk {
    /// Sets [`LevelChunk::bounds`] to the box that holds the three meshes. Call it after adding to
    /// any of them.
    pub fn finish(&mut self) {
        let parts = [
            self.terrain.bounds(),
            self.opaque.bounds(),
            self.cutout.bounds(),
        ];
        if let Some(bounds) = parts.into_iter().flatten().reduce(Aabb::union) {
            self.bounds = bounds;
        }
    }
}

/// The level's chunks, `across` by `down` of them, row by row from the north-west: the chunk at
/// `(column, row)` is `chunks[row * across + column]` and covers the block of `CHUNK_CELLS` metres
/// from `(column * 32, row * 32)`.
#[derive(Clone, Debug, PartialEq)]
pub struct LevelMeshes {
    pub across: usize,
    pub down: usize,
    pub chunks: Vec<LevelChunk>,
    /// The gate's slab, apart from the chunks: it sinks into the ground when the gate opens.
    pub slab: GateSlab,
    /// How many trees, rocks and props the chunks hold of each kind and what they add up to, with
    /// the slab last.
    pub kinds: Vec<KindStats>,
}

impl LevelMeshes {
    /// Builds the level's meshes, on as many threads as the machine has (16 at most).
    pub fn build(world: &World) -> LevelMeshes {
        Self::build_with(world, default_threads())
    }

    /// Builds the meshes on `threads` threads (at least one): the same bytes whatever the number,
    /// which the tests check.
    pub(crate) fn build_with(world: &World, threads: usize) -> LevelMeshes {
        Self::assemble(world, &Objects::build(world, threads), threads)
    }

    /// The ground cut into chunks, and each of `objects` in the chunk that holds its base, the
    /// objects' order kept inside a chunk; every chunk's box is then set again.
    pub(crate) fn assemble(world: &World, objects: &Objects, threads: usize) -> LevelMeshes {
        let grid = HeightGrid::new(COLUMNS, ROWS, CELL, world.terrain.heights());
        let ground = Ground { path: &world.path };
        let classify = |position: Vec3, normal: Vec3| ground.materials(position, normal);
        let terrain = terrain::build(&grid, &casters_of(world), &TINT, &classify, threads);
        let mut meshes = LevelMeshes {
            across: terrain.across,
            down: terrain.down,
            chunks: terrain
                .chunks
                .into_iter()
                .map(|chunk| LevelChunk {
                    bounds: chunk.bounds,
                    terrain: chunk.mesh,
                    opaque: Mesh::default(),
                    cutout: Mesh::default(),
                })
                .collect(),
            slab: objects.slab.clone(),
            kinds: objects.stats(),
        };
        for object in &objects.items {
            let at = meshes.chunk_index(object.position.x, object.position.z);
            let chunk = &mut meshes.chunks[at];
            chunk.opaque.append(&object.parts.opaque);
            chunk.cutout.append(&object.parts.cutout);
        }
        for chunk in &mut meshes.chunks {
            chunk.finish();
        }
        meshes
    }

    /// The chunk at `(column, row)`.
    pub fn chunk(&self, column: usize, row: usize) -> &LevelChunk {
        &self.chunks[row * self.across + column]
    }

    /// The index in [`LevelMeshes::chunks`] of the chunk that holds the point `(x, z)`: the
    /// nearest one for a point off the level.
    pub fn chunk_index(&self, x: f32, z: f32) -> usize {
        let size = CHUNK_CELLS as f32 * CELL;
        let column = ((x / size).max(0.0) as usize).min(self.across - 1);
        let row = ((z / size).max(0.0) as usize).min(self.down - 1);
        row * self.across + column
    }

    /// How many vertices the chunks hold in all, the three meshes of each (a ground vertex on a
    /// border is in each chunk it touches).
    pub fn vertex_count(&self) -> usize {
        self.chunks
            .iter()
            .map(|c| c.terrain.vertices.len() + c.opaque.vertices.len() + c.cutout.vertices.len())
            .sum()
    }

    /// How many triangles the chunks hold in all, the three meshes of each.
    pub fn triangle_count(&self) -> usize {
        self.chunks
            .iter()
            .map(|c| {
                c.terrain.triangle_count() + c.opaque.triangle_count() + c.cutout.triangle_count()
            })
            .sum()
    }
}

/// What the tests of this file and of `objects.rs` share: the levels of seeds 1 and 2, built once.
#[cfg(test)]
pub(crate) mod fixture {
    use std::sync::OnceLock;
    use std::thread;

    use super::*;

    /// A level of one seed, its objects and its meshes.
    pub(crate) struct Level {
        pub world: World,
        pub objects: Objects,
        pub meshes: LevelMeshes,
    }

    /// The levels of seeds 1 and 2, built together once for every test.
    pub(crate) fn levels() -> &'static [Level; 2] {
        static LEVELS: OnceLock<[Level; 2]> = OnceLock::new();
        LEVELS.get_or_init(|| {
            thread::scope(|scope| {
                let builds = [1u64, 2].map(|seed| {
                    scope.spawn(move || {
                        let world = World::build(seed);
                        let threads = default_threads();
                        let objects = Objects::build(&world, threads);
                        let meshes = LevelMeshes::assemble(&world, &objects, threads);
                        Level {
                            world,
                            objects,
                            meshes,
                        }
                    })
                });
                builds.map(|build| build.join().expect("a level builds"))
            })
        })
    }

    pub(crate) fn first() -> &'static Level {
        &levels()[0]
    }
}

#[cfg(test)]
mod tests {
    use std::ops::Range;
    use std::sync::OnceLock;
    use std::thread;
    use std::time::{Duration, Instant};

    use super::fixture::{Level, first, levels};
    use super::*;
    use crate::art::mesh::Vertex;
    use crate::art::terrain::{Surface, shadow_at};
    use crate::world::path::Projection;
    use crate::world::terrain::{CELLS_X, CELLS_Z};

    /// Everything the chunks hold, as bytes: the three meshes' vertices and indices, and the box;
    /// then the slab's mesh and where it stands.
    fn bytes(meshes: &LevelMeshes) -> Vec<u8> {
        let mut all = Vec::new();
        for chunk in &meshes.chunks {
            for mesh in [&chunk.terrain, &chunk.opaque, &chunk.cutout] {
                all.extend_from_slice(mesh.vertex_bytes());
                all.extend_from_slice(mesh.index_bytes());
            }
            for corner in [chunk.bounds.min, chunk.bounds.max] {
                for c in corner.to_array() {
                    all.extend_from_slice(&c.to_bits().to_le_bytes());
                }
            }
        }
        all.extend_from_slice(meshes.slab.mesh.vertex_bytes());
        all.extend_from_slice(meshes.slab.mesh.index_bytes());
        for c in meshes.slab.position.to_array() {
            all.extend_from_slice(&c.to_bits().to_le_bytes());
        }
        all.extend_from_slice(&meshes.slab.yaw.to_bits().to_le_bytes());
        all
    }

    /// The vertex of the sample `(ix, iz)`, from the chunk that holds it (the first of the chunks
    /// that share a border sample).
    fn vertex(meshes: &LevelMeshes, ix: usize, iz: usize) -> &Vertex {
        let column = (ix / CHUNK_CELLS).min(meshes.across - 1);
        let row = (iz / CHUNK_CELLS).min(meshes.down - 1);
        let (x0, z0) = (column * CHUNK_CELLS, row * CHUNK_CELLS);
        let width = (CELLS_X - x0).min(CHUNK_CELLS);
        let found =
            &meshes.chunk(column, row).terrain.vertices[(iz - z0) * (width + 1) + (ix - x0)];
        assert_eq!(
            found.position[0], ix as f32,
            "the vertex of sample ({ix}, {iz})"
        );
        assert_eq!(found.position[2], iz as f32);
        found
    }

    fn heaviest(v: &Vertex) -> TextureId {
        TextureId::ALL[v.layers[0] as usize]
    }

    /// How much of a texture a vertex shows, from 0 to 1.
    fn weight_of(v: &Vertex, texture: TextureId) -> f32 {
        (0..4)
            .filter(|&slot| u32::from(v.layers[slot]) == texture.layer())
            .map(|slot| f32::from(v.weights[slot]))
            .sum::<f32>()
            / 255.0
    }

    /// A sample of the ground with what the classification looks at: its vertex, where the path's
    /// nearest point is and the walkable ground's signed distance.
    struct Sample {
        vertex: &'static Vertex,
        near: Projection,
        sd: f32,
    }

    /// The samples of the level in a block of the grid.
    fn samples(level: &'static Level, x: Range<usize>, z: Range<usize>) -> Vec<Sample> {
        let mut found = Vec::new();
        for iz in z {
            for ix in x.clone() {
                let near = level.world.path.project(ix as f32, iz as f32);
                let at = Vec2::new(ix as f32, iz as f32);
                found.push(Sample {
                    vertex: vertex(&level.meshes, ix, iz),
                    near,
                    sd: level.world.walkable.sd(at, &near),
                });
            }
        }
        found
    }

    /// How many of the samples `keep` selects have `texture` as their heaviest, and how many it
    /// selects.
    fn heaviest_count(
        samples: &[Sample],
        keep: impl Fn(&Sample) -> bool,
        texture: TextureId,
    ) -> (usize, usize) {
        let chosen: Vec<&Sample> = samples.iter().filter(|s| keep(s)).collect();
        let hits = chosen
            .iter()
            .filter(|s| heaviest(s.vertex) == texture)
            .count();
        (hits, chosen.len())
    }

    /// How many vertices and triangles the ground alone has: what the objects add is not in them.
    fn ground_counts(meshes: &LevelMeshes) -> (usize, usize) {
        meshes
            .chunks
            .iter()
            .fold((0, 0), |(vertices, triangles), c| {
                (
                    vertices + c.terrain.vertices.len(),
                    triangles + c.terrain.triangle_count(),
                )
            })
    }

    #[test]
    fn the_ground_is_15_by_13_chunks_of_204435_vertices_and_384000_triangles() {
        let meshes = &first().meshes;
        assert_eq!((meshes.across, meshes.down), (15, 13));
        assert_eq!(meshes.chunks.len(), 195);
        let (vertices, triangles) = ground_counts(meshes);
        assert_eq!(vertices, 15 * (12 * 33 * 33 + 33 * 17));
        assert_eq!(vertices, 204_435);
        assert_eq!(triangles, 2 * CELLS_X * CELLS_Z);
        for (k, chunk) in meshes.chunks.iter().enumerate() {
            let (column, row) = (k % 15, k / 15);
            // The ground fills its block exactly; a tree's crown may stick out of it.
            let ground = chunk.terrain.bounds().expect("a chunk has ground");
            assert_eq!(ground.min.x, (column * 32) as f32);
            assert_eq!(ground.min.z, (row * 32) as f32);
            assert!(chunk.bounds.contains(ground.min) && chunk.bounds.contains(ground.max));
        }
        // The grid of chunks and the lookup agree.
        assert_eq!(meshes.chunk_index(0.0, 0.0), 0);
        assert_eq!(meshes.chunk_index(31.9, 31.9), 0);
        assert_eq!(meshes.chunk_index(32.0, 31.9), 1);
        assert_eq!(meshes.chunk_index(31.9, 32.0), 15);
        assert_eq!(meshes.chunk_index(255.0, 311.0), 9 * 15 + 7);
        assert_eq!(meshes.chunk_index(480.0, 400.0), 194);
        assert_eq!(meshes.chunk_index(-5.0, 900.0), 12 * 15);
        let held = meshes.chunks[meshes.chunk_index(255.0, 311.0)].bounds;
        assert!(held.min.x <= 255.0 && 255.0 <= held.max.x);
        assert!(held.min.z <= 311.0 && 311.0 <= held.max.z);
    }

    /// AC3 of `docs/plans/prototype.md`: a seed gives the same meshes twice, to the byte, even
    /// when the world is built again from nothing; and another seed gives other trees.
    #[test]
    fn a_seed_builds_the_same_meshes_twice_and_another_seed_other_trees() {
        for (seed, level) in [1u64, 2].into_iter().zip(levels()) {
            let again = LevelMeshes::build(&World::build(seed));
            assert!(
                bytes(&level.meshes) == bytes(&again),
                "the meshes of seed {seed} differ between two builds"
            );
        }
        let [one, two] = levels();
        let objects = |level: &Level| -> Vec<u8> {
            let mut all = Vec::new();
            for chunk in &level.meshes.chunks {
                for mesh in [&chunk.opaque, &chunk.cutout] {
                    all.extend_from_slice(mesh.vertex_bytes());
                }
            }
            all
        };
        assert!(
            objects(one) != objects(two),
            "the seeds make the same trees"
        );
    }

    #[test]
    fn the_bytes_do_not_depend_on_the_number_of_threads() {
        let level = first();
        let reference = bytes(&level.meshes);
        for threads in [1, 3, 7, 16] {
            let other = LevelMeshes::build_with(&level.world, threads);
            assert!(
                bytes(&other) == reference,
                "{threads} threads give other bytes"
            );
        }
    }

    /// Only the shadows of the giant trunks depend on the seed: every other number of the ground
    /// is the same, and a tint is the same wherever no giant's shadow of either seed falls.
    #[test]
    fn the_ground_is_the_same_for_every_seed_except_the_tint_where_a_tree_shadow_falls() {
        let [one, two] = levels();
        let (casters_one, casters_two) = (casters_of(&one.world), casters_of(&two.world));
        assert_ne!(casters_one, casters_two, "the seeds place the giants alike");
        let mut differing = 0;
        for (a, b) in one.meshes.chunks.iter().zip(&two.meshes.chunks) {
            assert_eq!(a.terrain.indices, b.terrain.indices);
            for (p, q) in a.terrain.vertices.iter().zip(&b.terrain.vertices) {
                assert_eq!(p.position, q.position);
                assert_eq!(p.normal, q.normal);
                assert_eq!(p.uv, q.uv);
                assert_eq!(p.layers, q.layers);
                assert_eq!(p.weights, q.weights);
                if p.tint != q.tint {
                    differing += 1;
                    let at = Vec2::new(p.position[0], p.position[2]);
                    assert!(
                        shadow_at(&casters_one, &TINT, at) > 0.0
                            || shadow_at(&casters_two, &TINT, at) > 0.0,
                        "a tint differs at {at} where no shadow falls"
                    );
                }
            }
        }
        assert!(
            differing > 500,
            "the shadows differ between seeds: {differing}"
        );
    }

    /// A giant shades the ground downwind of its foot and not the ground upwind of it, whatever
    /// way `casters_of` hands the giants over: 2 m along the shadow's axis the giant alone covers
    /// the ground by more than a half, and a half metre past its radius the other way it covers
    /// none. Where the giants of seed 1 shade a sample 2, 4 or 6 m downwind by at least 0.2 more
    /// than those of seed 2 do, its built vertex is darker in every channel than seed 2's: the
    /// ground's light is baked from those casters.
    #[test]
    fn a_giants_shadow_is_baked_downwind_of_its_foot_and_not_upwind() {
        let [one, two] = levels();
        let casters = casters_of(&one.world);
        let others = casters_of(&two.world);
        let giants = &one.world.scatter.giants;
        assert_eq!(casters.len(), giants.len());
        let direction = TINT.shadow_direction.normalize();
        let mut compared = 0;
        for (caster, giant) in casters.iter().zip(giants) {
            // The points come from the giant, the shade from the caster made of it.
            let foot = Vec2::new(giant.position.x, giant.position.z);
            let alone = std::slice::from_ref(caster);
            let downwind = foot + direction * 2.0;
            let upwind = foot - direction * (giant.radius + 0.5);
            let (under, behind) = (
                shadow_at(alone, &TINT, downwind),
                shadow_at(alone, &TINT, upwind),
            );
            assert!(under > 0.5, "{under} of shade 2 m downwind of {caster:?}");
            assert_eq!(behind, 0.0, "shade upwind of {caster:?}");

            // The ground 2, 4 and 6 m downwind: the giants are few, and their shadows long.
            for far in [2.0, 4.0, 6.0] {
                let ground = foot + direction * far;
                let (ix, iz) = (
                    ground.x.round().clamp(0.0, CELLS_X as f32) as usize,
                    ground.y.round().clamp(0.0, CELLS_Z as f32) as usize,
                );
                let sample = Vec2::new(ix as f32, iz as f32);
                let (mine, theirs) = (
                    shadow_at(&casters, &TINT, sample),
                    shadow_at(&others, &TINT, sample),
                );
                if mine < theirs + 0.2 {
                    continue;
                }
                let (shaded, lit) = (vertex(&one.meshes, ix, iz), vertex(&two.meshes, ix, iz));
                for channel in 0..3 {
                    assert!(
                        shaded.tint[channel] < lit.tint[channel],
                        "the ground at ({ix}, {iz}) is not darker under {caster:?}: {:?} against \
                         {:?}",
                        shaded.tint,
                        lit.tint
                    );
                }
                compared += 1;
            }
        }
        eprintln!(
            "measured: {compared} vertices compared under {} giants",
            casters.len()
        );
        assert!(compared >= 40, "{compared} vertices compared");
    }

    /// The mesh is the terrain: at every sample, and at points inside every cell, on both
    /// triangles and on the diagonal between them, within 1e-4 of `Terrain::height`; the triangles
    /// are two per cell, once each, split from the cell's (min x, min z) corner to its (max x,
    /// max z) one (`Surface::new` panics otherwise), and cover the level's plan exactly.
    #[test]
    fn the_surface_is_the_terrains_height_and_the_triangles_tile_it_exactly_once() {
        let level = first();
        let surface = Surface::new(
            level.meshes.chunks.iter().map(|c| &c.terrain),
            CELLS_X,
            CELLS_Z,
            CELL,
        );
        let terrain = &level.world.terrain;
        let mut worst = 0.0f32;
        let mut check = |x: f32, z: f32| {
            let gap = (surface.height(x, z) - terrain.height(x, z)).abs();
            assert!(gap < 1e-4, "at ({x}, {z}) the mesh is {gap} m off");
            worst = worst.max(gap);
        };
        for iz in 0..=CELLS_Z {
            for ix in 0..=CELLS_X {
                check(ix as f32, iz as f32);
            }
        }
        for iz in 0..CELLS_Z {
            for ix in 0..CELLS_X {
                let (x, z) = (ix as f32, iz as f32);
                check(x + 0.5, z + 0.5);
                check(x + 0.8, z + 0.3);
                check(x + 0.2, z + 0.7);
            }
        }
        // Points on a border of two chunks and a quarter of a metre to each side of it, then
        // around the corners where four chunks meet (the last row of chunks is half as deep, so
        // its border is at 384).
        let (borders_x, borders_z) = ([32.0, 64.0, 320.0, 448.0], [32.0, 64.0, 320.0, 384.0]);
        for (border_x, border_z) in borders_x.into_iter().zip(borders_z) {
            for along in [0.0, 5.25, 17.75, 31.5] {
                check(border_x, along + 96.0);
                check(border_x - 0.25, along + 96.0);
                check(along + 96.0, border_z);
                check(along + 96.0, border_z + 0.25);
            }
        }
        for border_x in borders_x {
            for border_z in borders_z {
                for (dx, dz) in [(-0.25, -0.25), (-0.25, 0.25), (0.25, -0.25), (0.25, 0.25)] {
                    check(border_x + dx, border_z + dz);
                }
            }
        }
        assert!(worst < 1e-4);

        assert_eq!(ground_counts(&level.meshes).1, 2 * CELLS_X * CELLS_Z);
        // Every triangle faces up and half a square metre of plan: together exactly the level.
        let mut plan = 0.0f64;
        for chunk in &level.meshes.chunks {
            for triangle in chunk.terrain.indices.as_chunks::<3>().0 {
                let p = terrain::corners(&chunk.terrain, triangle);
                assert!(
                    (p[1] - p[0]).cross(p[2] - p[0]).y > 0.0,
                    "a triangle faces down"
                );
                let area =
                    (p[1].x - p[0].x) * (p[2].z - p[0].z) - (p[2].x - p[0].x) * (p[1].z - p[0].z);
                plan += f64::from(-area) * 0.5;
            }
        }
        assert_eq!(plan, (CELLS_X * CELLS_Z) as f64);
    }

    #[test]
    fn neighbouring_chunks_agree_on_their_borders_to_the_byte() {
        let meshes = &first().meshes;
        for row in 0..meshes.down {
            for column in 0..meshes.across {
                let chunk = meshes.chunk(column, row);
                if column + 1 < meshes.across {
                    let east = meshes.chunk(column + 1, row);
                    let x = ((column + 1) * CHUNK_CELLS) as f32;
                    let on = |c: &LevelChunk| -> Vec<Vertex> {
                        c.terrain
                            .vertices
                            .iter()
                            .filter(|v| v.position[0] == x)
                            .copied()
                            .collect()
                    };
                    let (a, b) = (on(chunk), on(east));
                    assert!(
                        !a.is_empty() && a.len() == b.len(),
                        "({column}, {row}) east"
                    );
                    assert!(
                        bytemuck::cast_slice::<Vertex, u8>(&a)
                            == bytemuck::cast_slice::<Vertex, u8>(&b)
                    );
                }
                if row + 1 < meshes.down {
                    let south = meshes.chunk(column, row + 1);
                    let z = ((row + 1) * CHUNK_CELLS) as f32;
                    let on = |c: &LevelChunk| -> Vec<Vertex> {
                        c.terrain
                            .vertices
                            .iter()
                            .filter(|v| v.position[2] == z)
                            .copied()
                            .collect()
                    };
                    let (a, b) = (on(chunk), on(south));
                    assert!(
                        !a.is_empty() && a.len() == b.len(),
                        "({column}, {row}) south"
                    );
                    assert!(
                        bytemuck::cast_slice::<Vertex, u8>(&a)
                            == bytemuck::cast_slice::<Vertex, u8>(&b)
                    );
                }
            }
        }
    }

    #[test]
    fn every_chunk_validates_and_its_box_holds_exactly_its_vertices() {
        for level in levels() {
            for chunk in &level.meshes.chunks {
                let meshes = [&chunk.terrain, &chunk.opaque, &chunk.cutout];
                for mesh in meshes {
                    assert_eq!(mesh.validate(), Ok(()));
                }
                let held = meshes.map(Mesh::bounds).into_iter().flatten();
                assert_eq!(held.reduce(Aabb::union), Some(chunk.bounds));
            }
        }
    }

    /// Each object is in the chunk that holds its base, with nothing lost or added, in the order
    /// the objects come in, and the chunk's box holds all of it.
    #[test]
    fn each_object_is_in_the_chunk_that_holds_its_base() {
        for level in levels() {
            let meshes = &level.meshes;
            let mut expected = vec![(0usize, 0usize, 0usize); meshes.chunks.len()];
            for object in &level.objects.items {
                let at = meshes.chunk_index(object.position.x, object.position.z);
                let chunk = &meshes.chunks[at];
                let held = object.bounds();
                assert!(
                    chunk.bounds.contains(held.min) && chunk.bounds.contains(held.max),
                    "{:?} sticks out of its chunk's box",
                    object.kind
                );
                // The base is inside the block of the chunk (a crown may reach past it).
                let (column, row) = (at % meshes.across, at / meshes.across);
                let size = (CHUNK_CELLS as f32) * CELL;
                assert!(object.position.x >= column as f32 * size - 1e-3);
                assert!(object.position.z >= row as f32 * size - 1e-3);
                assert!(object.position.x <= (column + 1) as f32 * size + 1e-3);
                assert!(object.position.z <= (row + 1) as f32 * size + 1e-3);
                let entry = &mut expected[at];
                entry.0 += object.parts.opaque.vertices.len();
                entry.1 += object.parts.opaque.triangle_count();
                entry.2 += object.parts.cutout.triangle_count();
            }
            for (chunk, (vertices, triangles, cut)) in meshes.chunks.iter().zip(expected) {
                assert_eq!(chunk.opaque.vertices.len(), vertices);
                assert_eq!(chunk.opaque.triangle_count(), triangles);
                assert_eq!(chunk.cutout.triangle_count(), cut);
            }
            // The slab is in no chunk: it is the one mesh with its own origin.
            assert_eq!(meshes.slab, level.objects.slab);
            let everything = meshes.triangle_count();
            let ground = ground_counts(meshes).1;
            let objects: usize = level
                .objects
                .items
                .iter()
                .map(|o| o.parts.triangle_count())
                .sum();
            assert_eq!(everything, ground + objects);
        }
    }

    /// The rule that lets a renderer pass an object's layers flat: every triangle of `opaque` and
    /// of `cutout` has one set of layers on its three vertices; and a cut-out texture is in
    /// `cutout` only, a solid one in `opaque` only. The ground's layers are the six of the ground.
    #[test]
    fn an_objects_triangle_has_one_set_of_layers_and_the_ground_only_the_ground_layers() {
        for level in levels() {
            for chunk in &level.meshes.chunks {
                for (mesh, cut_out) in [(&chunk.opaque, false), (&chunk.cutout, true)] {
                    for triangle in mesh.indices.as_chunks::<3>().0 {
                        let layers = mesh.vertices[triangle[0] as usize].layers;
                        assert!(
                            triangle
                                .iter()
                                .all(|&k| mesh.vertices[k as usize].layers == layers),
                            "a triangle mixes layers"
                        );
                        let texture = TextureId::ALL[usize::from(layers[0])];
                        assert_eq!(texture.is_cutout(), cut_out, "{}", texture.name());
                    }
                }
                for v in &chunk.terrain.vertices {
                    assert!(v.layers.iter().all(|&layer| layer < 6));
                }
            }
        }
    }

    #[test]
    fn a_vertex_has_a_tint_in_range_and_up_to_three_distinct_ground_layers_summing_to_255() {
        let mut used = [false; 6];
        let (mut least, mut most) = (f32::MAX, f32::MIN);
        for level in levels() {
            for chunk in &level.meshes.chunks {
                for v in &chunk.terrain.vertices {
                    for t in v.tint {
                        assert!((TINT.least..=TINT.most).contains(&t), "{t}");
                        least = least.min(t);
                        most = most.max(t);
                    }
                    assert_eq!(v.weights.iter().map(|&w| u32::from(w)).sum::<u32>(), 255);
                    assert_eq!(v.weights[3], 0, "a vertex shows three textures at most");
                    assert!(v.weights[0] >= v.weights[1] && v.weights[1] >= v.weights[2]);
                    for slot in 0..4 {
                        // Every slot, with weight or not: the renderer expands the six ground
                        // layers, and a slot with no weight repeats the first one.
                        assert!(v.layers[slot] < 6, "only the six ground layers");
                        if v.weights[slot] > 0 {
                            used[usize::from(v.layers[slot])] = true;
                            for other in 0..slot {
                                assert_ne!(v.layers[slot], v.layers[other], "a layer twice");
                            }
                        }
                    }
                }
            }
        }
        assert_eq!(used, [true; 6], "every ground texture shows somewhere");
        eprintln!("measured: tint from {least} to {most}");
        assert!(
            least < 0.5 && most > 1.1,
            "the range is used: {least} to {most}"
        );
    }

    #[test]
    fn the_ravine_floor_is_ravine_ground_and_its_walls_are_cliff_rock() {
        let samples = samples(first(), 232..280, 240..322);
        let far_from_red = |s: &Sample| {
            (Vec2::new(s.vertex.position[0], s.vertex.position[2]) - RED_PATCH_CENTRE).length()
                > RED_PATCH_RADIUS + 2.0
        };
        let (hits, total) = heaviest_count(
            &samples,
            |s| s.sd < -3.0 && s.near.s < 85.0 && far_from_red(s),
            TextureId::RavineGround,
        );
        assert!(
            total > 500 && hits * 100 >= total * 99,
            "floor: {hits} of {total}"
        );
        let (hits, total) = heaviest_count(
            &samples,
            |s| s.sd > 1.0 && s.vertex.normal[1] < 0.5 && s.near.s < 85.0,
            TextureId::RavineCliffRock,
        );
        assert!(
            total > 1000 && hits * 100 >= total * 99,
            "wall: {hits} of {total}"
        );
    }

    #[test]
    fn the_red_patch_is_red_dirt_at_its_core_and_nowhere_past_its_edge() {
        let meshes = &first().meshes;
        let mut reach = 0.0f32;
        let (mut core, mut core_red) = (0, 0);
        for iz in 0..ROWS {
            for ix in 0..COLUMNS {
                let v = vertex(meshes, ix, iz);
                let distance = (Vec2::new(ix as f32, iz as f32) - RED_PATCH_CENTRE).length();
                if weight_of(v, TextureId::RedDirt) > 0.0 {
                    reach = reach.max(distance);
                }
                if distance < 2.0 {
                    core += 1;
                    core_red += usize::from(heaviest(v) == TextureId::RedDirt);
                }
            }
        }
        assert!(core > 8 && core_red == core, "core: {core_red} of {core}");
        assert!(
            reach <= RED_PATCH_RADIUS + RED_JITTER,
            "red dirt reaches {reach} m from the patch's centre"
        );
        assert!(
            reach > RED_PATCH_RADIUS - 2.5,
            "the patch thins out to its edge: {reach}"
        );
    }

    #[test]
    fn the_forest_floor_is_forest_floor_the_path_is_path_dirt_and_its_banks_are_moss() {
        let samples = samples(first(), 180..310, 95..200);
        let in_forest = |s: &Sample| s.near.s > 140.0;
        let (hits, total) = heaviest_count(
            &samples,
            |s| in_forest(s) && s.sd < -2.0 && s.near.lateral.abs() < 0.4,
            TextureId::PathDirt,
        );
        assert!(
            total > 100 && hits * 100 >= total * 99,
            "path: {hits} of {total}"
        );
        let (hits, total) = heaviest_count(
            &samples,
            |s| {
                in_forest(s)
                    && s.sd < -2.0
                    && (3.0..5.0).contains(&s.near.distance)
                    && s.vertex.normal[1] > 0.95
            },
            TextureId::ForestFloor,
        );
        assert!(
            total > 300 && hits * 100 >= total * 99,
            "floor: {hits} of {total}"
        );
        let (hits, total) = heaviest_count(
            &samples,
            |s| in_forest(s) && s.vertex.normal[1] < 0.6 && s.near.distance < 14.0,
            TextureId::MossRock,
        );
        assert!(
            total > 400 && hits * 100 >= total * 99,
            "bank: {hits} of {total}"
        );
    }

    /// The most a share of a texture changes per metre along the pass, on its middle line (where
    /// the floor changes) and along a steep wall (where the rock does), as documented in
    /// `docs/technical/meshes.md`.
    const PASS_STEP_PER_METRE: f32 = 0.2;

    #[test]
    fn the_shares_change_smoothly_across_the_pass() {
        let world = &first().world;
        let mut biggest = 0.0f32;
        for (normal_y, distance) in [(1.0f32, 0.0f32), (0.3, 8.0)] {
            let mut last: Option<Shares> = None;
            for k in 0..=240 {
                let s = 80.0 + k as f32 * 0.25;
                let at = world.path.at(s).position;
                let here = shares(at, normal_y, forest_at(at.y, s, 0.0), distance);
                let sum: f32 = here.list().iter().map(|e| e.1).sum();
                assert!((sum - 1.0).abs() < 1e-5, "the shares sum to {sum}");
                if let Some(before) = last {
                    for (a, b) in before.list().iter().zip(here.list()) {
                        let rate = (b.1 - a.1).abs() / 0.25;
                        biggest = biggest.max(rate);
                        assert!(
                            rate <= PASS_STEP_PER_METRE,
                            "{} changes {rate} a metre at s = {s}",
                            b.0.name()
                        );
                    }
                    if normal_y == 1.0 {
                        let forestry = |s: &Shares| s.forest + s.path + s.moss;
                        assert!(
                            here.ravine <= before.ravine + 1e-6,
                            "the ravine ground only goes"
                        );
                        assert!(
                            forestry(&here) >= forestry(&before) - 1e-6,
                            "the forest's ground only comes"
                        );
                    } else {
                        assert!(
                            here.cliff <= before.cliff + 1e-6 && here.moss >= before.moss - 1e-6
                        );
                    }
                }
                last = Some(here);
            }
        }
        eprintln!("measured: the pass changes a share by {biggest} a metre at most");
        // The ends of the pass are the two places whole.
        let start = world.path.at(80.0).position;
        let end = world.path.at(140.0).position;
        let ravine = shares(start, 1.0, forest_at(start.y, 80.0, 0.0), 0.0);
        let forest = shares(end, 1.0, forest_at(end.y, 140.0, 0.0), 0.0);
        assert!(ravine.ravine > 0.99);
        assert!(forest.forest + forest.path > 0.99);
        let ravine_wall = shares(start, 0.3, forest_at(start.y, 80.0, 8.0), 8.0);
        let forest_wall = shares(end, 0.3, forest_at(end.y, 140.0, 8.0), 8.0);
        assert!(ravine_wall.cliff > 0.99 && forest_wall.moss > 0.99);
    }

    /// Across the pass the vertices' weights change little from one to the next, the way the
    /// renderer interpolates them: the ravine's ground and the forest's (floor and path together,
    /// as the path's own edge is a step of its own) between two neighbouring vertices of the
    /// floor, a metre apart.
    #[test]
    fn neighbouring_vertices_across_the_pass_differ_by_little() {
        let level = first();
        let block = samples(level, 222..276, 184..224);
        let on_the_floor = |s: &Sample| {
            (95.0..125.0).contains(&s.near.s) && s.sd < -2.0 && s.vertex.normal[1] > 0.95
        };
        let kinds = |v: &Vertex| {
            [
                weight_of(v, TextureId::RavineGround),
                weight_of(v, TextureId::ForestFloor) + weight_of(v, TextureId::PathDirt),
            ]
        };
        let mut biggest = 0.0f32;
        let mut pairs = 0;
        for iz in 0..39 {
            for ix in 0..53 {
                let here = &block[iz * 54 + ix];
                for other in [&block[iz * 54 + ix + 1], &block[(iz + 1) * 54 + ix]] {
                    if on_the_floor(here) && on_the_floor(other) {
                        pairs += 1;
                        for (a, b) in kinds(here.vertex).iter().zip(kinds(other.vertex)) {
                            biggest = biggest.max((a - b).abs());
                        }
                    }
                }
            }
        }
        eprintln!("measured: {pairs} neighbour pairs on the pass floor, biggest step {biggest}");
        assert!(pairs > 50, "{pairs}");
        assert!(biggest <= PASS_STEP_PER_METRE + 0.05, "a step of {biggest}");
    }

    /// The forest weight and what a vertex drops by keeping three textures, at every other sample
    /// of the level.
    struct Field {
        forest: Vec<f32>,
        dropped: f32,
    }

    fn field() -> &'static Field {
        static FIELD: OnceLock<Field> = OnceLock::new();
        FIELD.get_or_init(|| {
            let level = first();
            let mut forest = vec![0.0f32; (COLUMNS / 2 + 1) * (ROWS / 2 + 1)];
            let mut dropped = 0.0f32;
            for jz in 0..=ROWS / 2 {
                for jx in 0..=COLUMNS / 2 {
                    let (x, z) = ((jx * 2) as f32, (jz * 2) as f32);
                    let near = level.world.path.project(x, z);
                    let weight = forest_at(z, near.s, near.distance);
                    forest[jz * (COLUMNS / 2 + 1) + jx] = weight;
                    let normal_y = vertex(&level.meshes, jx * 2, jz * 2).normal[1];
                    let here = shares(Vec2::new(x, z), normal_y, weight, near.distance);
                    dropped = dropped.max(1.0 - here.kept());
                }
            }
            Field { forest, dropped }
        })
    }

    #[test]
    fn keeping_three_textures_drops_almost_nothing() {
        let dropped = field().dropped;
        eprintln!("measured: the most a vertex drops by keeping three textures is {dropped}");
        assert!(dropped < 1e-4, "a vertex drops {dropped} of its textures");
    }

    /// The forest weight has no seam anywhere: two samples 2 m apart differ by little, while a
    /// jump between two legs of the path would be 1.
    #[test]
    fn the_forest_weight_has_no_seam_anywhere() {
        let field = field();
        let columns = COLUMNS / 2 + 1;
        let mut biggest = 0.0f32;
        for (k, weight) in field.forest.iter().enumerate() {
            assert!((0.0..=1.0).contains(weight));
            if k % columns + 1 < columns {
                biggest = biggest.max((field.forest[k + 1] - weight).abs());
            }
            if k + columns < field.forest.len() {
                biggest = biggest.max((field.forest[k + columns] - weight).abs());
            }
        }
        eprintln!("measured: the forest weight changes by {biggest} in 2 m at most");
        assert!(biggest < 0.4, "a seam of {biggest}");
    }

    #[test]
    fn the_forest_weight_is_the_paths_near_it_and_the_plateaus_far_from_it() {
        for s in [0.0, 60.0, 100.0, 110.0, 120.0, 200.0, 330.0] {
            assert_eq!(forest_at(250.0, s, 0.0), forest_weight(s));
            assert_eq!(forest_at(100.0, s, NEAR_PATH), forest_weight(s));
        }
        for (z, forest) in [(100.0, 1.0), (205.0, 1.0), (235.0, 0.0), (300.0, 0.0)] {
            assert_eq!(forest_at(z, 330.0, FAR_PATH), forest);
            assert_eq!(forest_at(z, 0.0, 100.0), forest);
        }
        let middle = forest_at(220.0, 0.0, 0.5 * (NEAR_PATH + FAR_PATH));
        assert!(0.0 < middle && middle < 1.0, "{middle}");
    }

    /// What [`FAR_PATH`] stands on: within it of the path, the nearest point of the path never
    /// jumps by over 40 m of `s` between two samples a metre apart. The first such jump, between
    /// two far legs of the path, is about 29 m from it, where the plateau's weight has taken over.
    #[test]
    fn the_nearest_point_of_the_path_does_not_jump_between_far_legs_within_the_blend() {
        let path = &first().world.path;
        let nearest: Vec<Projection> = (0..ROWS)
            .flat_map(|iz| (0..COLUMNS).map(move |ix| (ix, iz)))
            .map(|(ix, iz)| path.project(ix as f32, iz as f32))
            .collect();
        let mut first_jump = f32::INFINITY;
        for iz in 0..ROWS {
            for ix in 0..COLUMNS {
                let here = nearest[iz * COLUMNS + ix];
                for (jx, jz) in [(ix + 1, iz), (ix, iz + 1)] {
                    if jx < COLUMNS && jz < ROWS {
                        let there = nearest[jz * COLUMNS + jx];
                        if (here.s - there.s).abs() > 40.0 {
                            first_jump = first_jump.min(here.distance.min(there.distance));
                        }
                    }
                }
            }
        }
        eprintln!("measured: the nearest point first jumps by over 40 m of s {first_jump} m out");
        assert!(first_jump > FAR_PATH, "a jump {first_jump} m from the path");
    }

    #[test]
    fn shares_are_whole_numbers_of_a_unit_whatever_the_ground() {
        for k in 0..4000 {
            let at = Vec2::new(
                200.0 + (k % 100) as f32 * 1.3,
                290.0 + ((k * 7) % 61) as f32 * 0.7,
            );
            let normal_y = 0.2 + 0.8 * ((k * 13) % 100) as f32 / 99.0;
            let forest = ((k * 31) % 101) as f32 / 100.0;
            let distance = ((k * 17) % 90) as f32 / 4.0;
            let here = shares(at, normal_y, forest, distance);
            let list = here.list();
            assert!(list.iter().all(|e| e.1 >= 0.0), "{here:?}");
            let sum: f32 = list.iter().map(|e| e.1).sum();
            assert!((sum - 1.0).abs() < 1e-5, "{here:?} sums to {sum}");
        }
    }

    #[test]
    fn finish_boxes_the_three_meshes() {
        // A chunk of nothing but its ground, so that the objects of the level do not count.
        let terrain = first().meshes.chunk(3, 3).terrain.clone();
        let ground = terrain.bounds().expect("a chunk has ground");
        let mut chunk = LevelChunk {
            bounds: ground,
            terrain,
            opaque: Mesh::default(),
            cutout: Mesh::default(),
        };
        let corner = |p: Vec3| {
            Vertex::new(
                p,
                Vec3::Y,
                Vec2::ZERO,
                Vec3::ONE,
                Materials::single(TextureId::Bark),
            )
        };
        // A tall thing in the opaque mesh, a wide one in the cut-out and a deep one in the ground.
        let top = ground.max.y + 40.0;
        let bottom = ground.min.y - 5.0;
        for (mesh, apex) in [
            (&mut chunk.opaque, Vec3::new(100.0, top, 100.0)),
            (
                &mut chunk.cutout,
                Vec3::new(ground.max.x + 7.0, ground.min.y, 100.0),
            ),
            (&mut chunk.terrain, Vec3::new(100.0, bottom, 100.0)),
        ] {
            let first = mesh.vertices.len() as u32;
            mesh.push_vertex(corner(Vec3::new(100.0, ground.min.y, 100.0)));
            mesh.push_vertex(corner(Vec3::new(101.0, ground.min.y, 100.0)));
            mesh.push_vertex(corner(apex));
            mesh.push_triangle(first, first + 1, first + 2);
        }
        assert_eq!(chunk.bounds, ground, "the box is only set by finish");
        chunk.finish();
        assert_eq!(chunk.bounds.max.y, top);
        assert_eq!(chunk.bounds.max.x, ground.max.x + 7.0);
        assert_eq!(chunk.bounds.min.y, bottom);
        assert_eq!(chunk.bounds.min.x, ground.min.x);
        // And an empty chunk keeps the box it has.
        let mut empty = LevelChunk {
            bounds: ground,
            terrain: Mesh::default(),
            opaque: Mesh::default(),
            cutout: Mesh::default(),
        };
        empty.finish();
        assert_eq!(empty.bounds, ground);
    }

    /// Not a check, a measurement: how long the level's meshes take to build on 1, 3, 7 and 16
    /// threads and on the machine's own number, the best of five each, the whole and its two parts
    /// (the trees, rocks and props, then the ground and the chunks), for `docs/technical/meshes.md`.
    /// Run it with `cargo test --release --lib build_times -- --ignored --nocapture`.
    #[test]
    #[ignore = "a measurement, not a check"]
    fn build_times() {
        fn best_of(runs: usize, mut build: impl FnMut()) -> Duration {
            (0..runs)
                .map(|_| {
                    let start = Instant::now();
                    build();
                    start.elapsed()
                })
                .min()
                .expect("at least one run")
        }
        let world = &first().world;
        eprintln!(
            "measured: {} cores, World::build {:?}",
            thread::available_parallelism().map_or(0, |n| n.get()),
            best_of(3, || drop(World::build(1)))
        );
        for threads in [1, 3, 7, 16] {
            let whole = best_of(5, || drop(LevelMeshes::build_with(world, threads)));
            let objects = best_of(5, || drop(Objects::build(world, threads)));
            let made = Objects::build(world, threads);
            let ground = best_of(5, || drop(LevelMeshes::assemble(world, &made, threads)));
            eprintln!(
                "measured: {threads} threads {whole:?}: objects {objects:?}, ground and chunks {ground:?}"
            );
        }
        let time = best_of(5, || drop(LevelMeshes::build(world)));
        eprintln!("measured: the default number of threads {time:?}");
    }
}
