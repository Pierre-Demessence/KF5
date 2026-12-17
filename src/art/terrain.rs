//! The terrain's mesh: a grid of heights cut into chunks of 32 x 32 cells, each a [`Mesh`] with its
//! [`Aabb`], so that the renderer can draw what is near and in view and skip the rest.
//!
//! **Intuition.** The ground the player walks on is a grid of heights, one sample per metre, and
//! the mesh is that grid drawn as triangles. Each cell is split into two along the diagonal from
//! its (min x, min z) corner to its (max x, max z) corner: the split `Terrain::height` in `world`
//! interpolates over, so the surface drawn at any `(x, z)` is the height the player stands at, to
//! the rounding of a float. Every vertex carries its own colour of light, painted by code from the
//! heights alone (no light is computed at run time): a soft sky light that is brightest on level
//! ground, shade in hollows, and wide soft bands where the giant trunks shade the ground.
//!
//! **What the vertices hold.** Positions are `(x, height, z)` with `x = ix * cell` and
//! `z = iz * cell`. A normal comes from central differences over the whole grid (one-sided at its
//! edge), never from the chunk, and a vertex on the border of two chunks is in both, copied from
//! one computation, so the chunks agree bit for bit and no seam, crack or step of light shows. The
//! uv is planar, `(x, z) / UV_METRES`; the same for every layer, so that it never runs backwards
//! between two vertices whose materials want other sizes. A layer's own size is [`tile_metres`],
//! which the renderer applies per layer. A steep wall stretches a planar uv (by 2.6 at 67
//! degrees); the vertex holds its position and normal, so the renderer can sample a wall from the
//! side instead. What ground a vertex is made of is the caller's: [`build`] asks a closure for it,
//! once per grid sample, with the position and the normal.
//!
//! **The tint** is a display-value multiplier of the texture's colour (1 leaves it as painted),
//! and [`TINT`] holds its every number in one place:
//!
//! ```text
//! tint = clamp(shade(dark) * ambient(normal) * cavity(heights), least, most)
//! ```
//!
//! `ambient` is `lerp(ambient_side, 1, normal.y)`: level ground has all the sky and a wall less.
//! `cavity` reads how far the heights, smoothed at a scale, lie above the vertex's own: a hollow
//! darkens by up to the scale's `strength` and a crest lightens by up to `crest_gain` times as
//! much, both along a curve that saturates without a step, at two scales (small bumps, and the
//! foot of a wall or the floor of a ravine); a steep face gets none of it (`cavity_flatness`),
//! since along its face it is neither hollow nor crest. `dark` is how much of the ground the
//! casters' bands cover, from 0 to 1, and `shade` goes from white to `shadow_colour` with it. A
//! caster's band runs from its base along one fixed horizontal direction, as long as its height
//! times `shadow_length`, as wide as its radius times `shadow_width` on each side and widening
//! along its length (the penumbra), with soft edges and a tip that fades out. Bands cover the
//! ground together: each takes its share of the light the ones before it left, so `dark` is
//! `1 - product of (1 - band)`, which two bands raise above either alone and never above 1.
//!
//! Pure: only exactly rounded float operations, and the bytes do not depend on the number of
//! threads. `docs/technical/meshes.md` is the long form.

use std::ops::Range;
use std::thread;

use bytemuck::Zeroable;
use glam::{Vec2, Vec3};

use super::mesh::{Aabb, Materials, Mesh, Vertex};
use super::noise::lerp;
use super::paint::smoothstep;
use super::textures::TextureId;

/// A chunk is this many cells along each side (the last one of a row or a column may have fewer).
pub const CHUNK_CELLS: usize = 32;

/// One unit of the terrain's uv is this many metres. Every layer shares it: the renderer scales
/// the uv per layer by `UV_METRES / tile_metres(layer)`.
pub const UV_METRES: f32 = 8.0;

/// How many metres one repeat of a texture covers where it lies flat on the terrain, per layer:
/// the starting sizes of the ground's six layers, which the renderer tunes. A texture that is
/// not a ground layer gets [`UV_METRES`], that is, no scaling.
pub fn tile_metres(texture: TextureId) -> f32 {
    match texture {
        TextureId::RavineCliffRock => 12.0,
        TextureId::RavineGround => 7.0,
        TextureId::RedDirt => 6.0,
        TextureId::MossRock => 10.0,
        TextureId::ForestFloor => 6.0,
        TextureId::PathDirt => 4.0,
        _ => UV_METRES,
    }
}

/// The height samples of a terrain: `columns` by `rows` of them, `cell` metres apart, row by row
/// from `z = 0`, each row from `x = 0`. There are `columns - 1` by `rows - 1` cells.
#[derive(Clone, Copy, Debug)]
pub struct HeightGrid<'a> {
    columns: usize,
    rows: usize,
    cell: f32,
    heights: &'a [f32],
}

impl<'a> HeightGrid<'a> {
    /// The grid of `heights`, which must be `columns * rows` of them, with at least one cell.
    pub fn new(columns: usize, rows: usize, cell: f32, heights: &'a [f32]) -> HeightGrid<'a> {
        assert!(columns >= 2 && rows >= 2, "a grid has at least one cell");
        assert_eq!(heights.len(), columns * rows, "one height per sample");
        assert!(cell > 0.0, "a cell has a size");
        HeightGrid {
            columns,
            rows,
            cell,
            heights,
        }
    }

    /// The cells along x.
    pub fn cells_x(&self) -> usize {
        self.columns - 1
    }

    /// The cells along z.
    pub fn cells_z(&self) -> usize {
        self.rows - 1
    }

    fn at(&self, ix: usize, iz: usize) -> f32 {
        self.heights[iz * self.columns + ix]
    }

    /// The unit normal at a sample, from central differences over the whole grid: the samples
    /// either side of it, or the one beside it at the grid's edge.
    fn normal(&self, ix: usize, iz: usize) -> Vec3 {
        let (x0, x1) = (ix.saturating_sub(1), (ix + 1).min(self.columns - 1));
        let (z0, z1) = (iz.saturating_sub(1), (iz + 1).min(self.rows - 1));
        let dx = (self.at(x1, iz) - self.at(x0, iz)) / ((x1 - x0) as f32 * self.cell);
        let dz = (self.at(ix, z1) - self.at(ix, z0)) / ((z1 - z0) as f32 * self.cell);
        Vec3::new(-dx, 1.0, -dz).normalize()
    }

    /// The heights smoothed over a box `radius` cells either side, along x and then along z, and
    /// the same again: a triangle-shaped kernel, so a step of the relief becomes a ramp as wide
    /// as the kernel and what is read from the result changes gently from one sample to the next.
    /// A sample beyond the grid's edge counts as the edge's. Sums are in `f64`, whose operations
    /// are as exactly rounded as `f32`'s and keep a long sum exact enough.
    fn smoothed(&self, radius: usize) -> Vec<f32> {
        let mut data = self.heights.to_vec();
        let mut column = vec![0.0f32; self.rows];
        for _ in 0..2 {
            for row in data.chunks_exact_mut(self.columns) {
                blur_line(row, radius);
            }
            for ix in 0..self.columns {
                for (iz, value) in column.iter_mut().enumerate() {
                    *value = data[iz * self.columns + ix];
                }
                blur_line(&mut column, radius);
                for (iz, value) in column.iter().enumerate() {
                    data[iz * self.columns + ix] = *value;
                }
            }
        }
        data
    }

    /// How hollow the ground is at a sample at one scale: the smoothed height there (from
    /// [`HeightGrid::smoothed`] at the scale's radius) minus the sample's own, per metre of
    /// radius, over the `cavity.reference` that counts as one. Above 0 in a hollow, below 0 on a
    /// crest, not limited.
    fn hollow(&self, smoothed: &[f32], ix: usize, iz: usize, cavity: &Cavity) -> f32 {
        let around = smoothed[iz * self.columns + ix];
        (around - self.at(ix, iz)) / (cavity.radius as f32 * self.cell * cavity.reference)
    }
}

/// Replaces each sample of `line` by the mean of the `2 * radius + 1` samples centred on it, a
/// sample beyond the line's end counting as the end's.
fn blur_line(line: &mut [f32], radius: usize) {
    let last = line.len() - 1;
    let mut sums = Vec::with_capacity(line.len() + 2 * radius + 1);
    let mut total = 0.0f64;
    sums.push(total);
    for k in 0..line.len() + 2 * radius {
        total += f64::from(line[k.saturating_sub(radius).min(last)]);
        sums.push(total);
    }
    let width = (2 * radius + 1) as f64;
    for (i, value) in line.iter_mut().enumerate() {
        *value = ((sums[i + 2 * radius + 1] - sums[i]) / width) as f32;
    }
}

/// A thing that shades the ground: a trunk, as the ground plan sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Caster {
    /// Where its base's middle is, as `(x, z)`.
    pub position: Vec2,
    /// The radius of its base, in metres.
    pub radius: f32,
    /// How tall it is, in metres.
    pub height: f32,
}

/// How the ground's curvature shades it at one scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cavity {
    /// The half-width, in cells, of the box the heights are smoothed with (twice, so the kernel
    /// is a triangle about four times as wide as this): the size of the hollows it reads.
    pub radius: usize,
    /// The curvature that counts as one: how far the smoothed ground lies above the vertex, per
    /// metre of radius. A hollow of one is half as dark as the most the scale can make it, and
    /// the darkness saturates smoothly, so a deep trench never steps.
    pub reference: f32,
    /// How much the deepest hollow darkens: the tint falls by up to this share.
    pub strength: f32,
}

/// The numbers of the terrain's baked light, in one place (see the module's text).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TintParams {
    /// The share of the sky's light that reaches a vertical wall: level ground has 1.
    pub ambient_side: f32,
    /// Small hollows and crests, a few metres across.
    pub fine: Cavity,
    /// Broad hollows and crests: the foot of a wall, the floor of a ravine, a hill's top.
    pub broad: Cavity,
    /// How much a crest lightens at most, as a share of how much a hollow can darken: a crest
    /// saturates at this share of a hollow's full effect, not at the whole of it.
    pub crest_gain: f32,
    /// The `normal.y` under which a slope gets no cavity shading and the one over which it gets
    /// all of it, with a smooth ramp between. A wall is neither hollow nor crest along its face,
    /// and what a kernel as wide as a wall reads there flips sign mid-wall, in a step: the foot
    /// and the rim, where the ground is gentle again, carry the shading.
    pub cavity_flatness: (f32, f32),
    /// The horizontal direction the shadows fall toward, as `(x, z)`; made a unit vector.
    pub shadow_direction: Vec2,
    /// How long a shadow is, per metre of the caster's height.
    pub shadow_length: f32,
    /// How wide a shadow is on each side of its axis, per metre of the caster's radius.
    pub shadow_width: f32,
    /// How soft the sides of a shadow are, in metres, at its root.
    pub shadow_edge: f32,
    /// How much wider and softer a shadow is at its tip than at its root, as a share.
    pub shadow_spread: f32,
    /// Where along its length a shadow starts to fade out, as a share of it.
    pub shadow_fade_from: f32,
    /// The multiplier, per channel, where the ground is fully in shadow: warmer and darker.
    pub shadow_colour: Vec3,
    /// The range a tint is held to.
    pub least: f32,
    pub most: f32,
}

/// The terrain's tint, as the references ask for it: wide soft dark bands across the ground in
/// the forest, darker hollows and foot of walls, no hard sun. The starting numbers: the renderer
/// tunes them against `docs/design/references/`.
pub const TINT: TintParams = TintParams {
    ambient_side: 0.62,
    fine: Cavity {
        radius: 2,
        reference: 0.10,
        strength: 0.12,
    },
    broad: Cavity {
        radius: 6,
        reference: 0.30,
        strength: 0.35,
    },
    crest_gain: 0.4,
    cavity_flatness: (0.3, 0.97),
    shadow_direction: Vec2::new(0.55, 0.835),
    shadow_length: 1.1,
    shadow_width: 2.2,
    shadow_edge: 2.5,
    shadow_spread: 0.5,
    shadow_fade_from: 0.35,
    shadow_colour: Vec3::new(0.55, 0.52, 0.42),
    least: 0.25,
    most: 1.2,
};

/// The light a caster takes from the ground at `offset` from its base, from 0 (none) to 1 (all of
/// it): the band of the module's text. It is exactly 0 outside [`band_box`].
fn band(caster: &Caster, tint: &TintParams, direction: Vec2, offset: Vec2) -> f32 {
    let along = offset.dot(direction);
    let lateral = (offset.x * direction.y - offset.y * direction.x).abs();
    let length = caster.height * tint.shadow_length;
    let grow = 1.0 + tint.shadow_spread * (along / length).clamp(0.0, 1.0);
    let half = caster.radius * tint.shadow_width * grow;
    let soft = tint.shadow_edge * grow;
    let start = smoothstep(-caster.radius, caster.radius, along);
    let end = 1.0 - smoothstep(tint.shadow_fade_from * length, length, along);
    let across = 1.0 - smoothstep(half, half + soft, lateral);
    start * end * across
}

/// The corners, in the ground plan, of the box that holds every point where [`band`] is above 0.
fn band_box(caster: &Caster, tint: &TintParams, direction: Vec2) -> (Vec2, Vec2) {
    let length = caster.height * tint.shadow_length;
    let across =
        (caster.radius * tint.shadow_width + tint.shadow_edge) * (1.0 + tint.shadow_spread);
    let side = Vec2::new(-direction.y, direction.x);
    let (mut low, mut high) = (Vec2::splat(f32::INFINITY), Vec2::splat(f32::NEG_INFINITY));
    for along in [-caster.radius, length] {
        for lateral in [-across, across] {
            let corner = caster.position + direction * along + side * lateral;
            low = low.min(corner);
            high = high.max(corner);
        }
    }
    (low, high)
}

/// How much of the ground at `point` the casters' shadows cover, from 0 (none) to 1: the bands
/// of the casters taken one by one in order, each leaving the light the ones before it left,
/// times its own. [`build`] gives each vertex exactly this number.
pub fn shadow_at(casters: &[Caster], tint: &TintParams, point: Vec2) -> f32 {
    let direction = tint.shadow_direction.normalize();
    let clear = casters.iter().fold(1.0f32, |clear, caster| {
        clear * (1.0 - band(caster, tint, direction, point - caster.position))
    });
    1.0 - clear
}

/// [`shadow_at`] for every sample of the rows `rows`, row by row: each caster is drawn only over
/// the samples its box covers, and a sample's number is the same as the one a walk over every
/// caster gives (a caster that does not reach it multiplies by exactly 1), however the rows are
/// split between threads.
fn shadow_rows(
    grid: &HeightGrid,
    casters: &[Caster],
    tint: &TintParams,
    rows: &Range<usize>,
) -> Vec<f32> {
    let direction = tint.shadow_direction.normalize();
    let mut clear = vec![1.0f32; rows.len() * grid.columns];
    for caster in casters {
        let (low, high) = band_box(caster, tint, direction);
        // A cell of margin each way, since the box is exact only up to rounding.
        let ix0 = ((low.x / grid.cell).floor() - 1.0).max(0.0) as usize;
        let ix1 = (((high.x / grid.cell).ceil() + 1.0).max(0.0) as usize).min(grid.columns - 1);
        let iz0 = (((low.y / grid.cell).floor() - 1.0).max(rows.start as f32)) as usize;
        let iz1 = (((high.y / grid.cell).ceil() + 1.0).max(0.0) as usize).min(rows.end - 1);
        for iz in iz0..=iz1 {
            for ix in ix0..=ix1 {
                let offset =
                    Vec2::new(ix as f32 * grid.cell, iz as f32 * grid.cell) - caster.position;
                clear[(iz - rows.start) * grid.columns + ix] *=
                    1.0 - band(caster, tint, direction, offset);
            }
        }
    }
    for light in &mut clear {
        *light = 1.0 - *light;
    }
    clear
}

/// The grid smoothed at the scale of each of the tint's two cavities.
struct Relief {
    fine: Vec<f32>,
    broad: Vec<f32>,
}

impl Relief {
    fn new(grid: &HeightGrid, tint: &TintParams) -> Relief {
        Relief {
            fine: grid.smoothed(tint.fine.radius),
            broad: grid.smoothed(tint.broad.radius),
        }
    }
}

/// The tint of a vertex: see the module's text. `dark` is how much of its ground the shadows cover.
fn vertex_tint(
    grid: &HeightGrid,
    tint: &TintParams,
    relief: &Relief,
    at: (usize, usize),
    normal: Vec3,
    dark: f32,
) -> Vec3 {
    let (ix, iz) = at;
    let ambient = lerp(tint.ambient_side, 1.0, normal.y.clamp(0.0, 1.0));
    let flat = smoothstep(tint.cavity_flatness.0, tint.cavity_flatness.1, normal.y);
    let mut cavity = 1.0;
    for (smoothed, scale) in [(&relief.fine, &tint.fine), (&relief.broad, &tint.broad)] {
        let hollow = grid.hollow(smoothed, ix, iz, scale);
        // A hollow darkens along `h / (1 + h)`, which tends to 1, a crest lightens along the same
        // curve mirrored, which tends to `crest_gain`: both have slope 1 at 0, so nothing kinks
        // where the ground turns from one to the other, and nothing saturates in a step.
        let shade = if hollow > 0.0 {
            hollow / (1.0 + hollow)
        } else {
            tint.crest_gain * hollow / (tint.crest_gain - hollow)
        };
        cavity *= 1.0 - scale.strength * shade * flat;
    }
    let shade = Vec3::ONE.lerp(tint.shadow_colour, dark);
    (shade * (ambient * cavity)).clamp(Vec3::splat(tint.least), Vec3::splat(tint.most))
}

/// One chunk of the terrain: a block of cells as a mesh, and the box that holds it.
#[derive(Clone, Debug, PartialEq)]
pub struct TerrainChunk {
    /// The chunk's place in the grid of chunks: `column` from the west, `row` from the north.
    pub column: usize,
    pub row: usize,
    pub mesh: Mesh,
    pub bounds: Aabb,
}

/// The terrain as chunks, `across` by `down` of them, row by row from the north-west: the chunk
/// at `(column, row)` is `chunks[row * across + column]` and covers cells `column * CHUNK_CELLS`
/// on in x and `row * CHUNK_CELLS` on in z, as many as the grid has left.
#[derive(Clone, Debug, PartialEq)]
pub struct TerrainMesh {
    pub across: usize,
    pub down: usize,
    pub chunks: Vec<TerrainChunk>,
}

impl TerrainMesh {
    /// The chunk at `(column, row)`.
    pub fn chunk(&self, column: usize, row: usize) -> &TerrainChunk {
        &self.chunks[row * self.across + column]
    }

    /// How many vertices the chunks hold in all: a vertex on a border is in each chunk it touches.
    pub fn vertex_count(&self) -> usize {
        self.chunks.iter().map(|c| c.mesh.vertices.len()).sum()
    }

    /// How many triangles the chunks hold in all: two for each cell.
    pub fn triangle_count(&self) -> usize {
        self.chunks.iter().map(|c| c.mesh.triangle_count()).sum()
    }
}

/// What the ground is made of at a point: given the position (the height included) and the
/// normal, the materials there. It is called once per grid sample, from several threads.
pub type Classify<'a> = &'a (dyn Fn(Vec3, Vec3) -> Materials + Sync);

/// Builds the terrain's chunks on up to `threads` threads (at least one): the same bytes whatever
/// the number. The vertices of the whole grid are made first, in bands of rows, so that a vertex
/// on a border has one value and every chunk holds a copy; then each chunk is cut from them.
pub fn build(
    grid: &HeightGrid,
    casters: &[Caster],
    tint: &TintParams,
    classify: Classify,
    threads: usize,
) -> TerrainMesh {
    let vertices = grid_vertices(grid, casters, tint, classify, threads);
    assemble(grid, &vertices, threads)
}

/// Every sample of the grid as a vertex, row by row.
fn grid_vertices(
    grid: &HeightGrid,
    casters: &[Caster],
    tint: &TintParams,
    classify: Classify,
    threads: usize,
) -> Vec<Vertex> {
    let mut vertices = vec![Vertex::zeroed(); grid.columns * grid.rows];
    let relief = Relief::new(grid, tint);
    let relief = &relief;
    let rows_per_band = grid.rows.div_ceil(threads.clamp(1, grid.rows));
    thread::scope(|scope| {
        for (band, out) in vertices
            .chunks_mut(rows_per_band * grid.columns)
            .enumerate()
        {
            let first_row = band * rows_per_band;
            scope.spawn(move || {
                fill_band(grid, casters, tint, relief, classify, first_row, out);
            });
        }
    });
    vertices
}

/// Makes the vertices of the rows from `first_row` on that `out` has room for.
fn fill_band(
    grid: &HeightGrid,
    casters: &[Caster],
    tint: &TintParams,
    relief: &Relief,
    classify: Classify,
    first_row: usize,
    out: &mut [Vertex],
) {
    let rows = first_row..first_row + out.len() / grid.columns;
    let dark = shadow_rows(grid, casters, tint, &rows);
    for (k, vertex) in out.iter_mut().enumerate() {
        let (ix, iz) = (k % grid.columns, first_row + k / grid.columns);
        let position = Vec3::new(
            ix as f32 * grid.cell,
            grid.at(ix, iz),
            iz as f32 * grid.cell,
        );
        let normal = grid.normal(ix, iz);
        *vertex = Vertex::new(
            position,
            normal,
            Vec2::new(position.x / UV_METRES, position.z / UV_METRES),
            vertex_tint(grid, tint, relief, (ix, iz), normal, dark[k]),
            classify(position, normal),
        );
    }
}

/// Cuts the grid's vertices into chunks, on up to `threads` threads, in order.
fn assemble(grid: &HeightGrid, vertices: &[Vertex], threads: usize) -> TerrainMesh {
    let across = grid.cells_x().div_ceil(CHUNK_CELLS);
    let down = grid.cells_z().div_ceil(CHUNK_CELLS);
    let total = across * down;
    let per_thread = total.div_ceil(threads.clamp(1, total));
    let chunks = thread::scope(|scope| {
        let workers: Vec<_> = (0..total)
            .step_by(per_thread)
            .map(|first| {
                scope.spawn(move || {
                    (first..(first + per_thread).min(total))
                        .map(|k| chunk(grid, vertices, k % across, k / across))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| worker.join().expect("a chunk thread panicked"))
            .collect()
    });
    TerrainMesh {
        across,
        down,
        chunks,
    }
}

/// The chunk at `(column, row)`: the vertices of its block of the grid, and two triangles for
/// each of its cells, split from the cell's (min x, min z) corner to its (max x, max z) one,
/// each wound counter-clockwise seen from above.
fn chunk(grid: &HeightGrid, vertices: &[Vertex], column: usize, row: usize) -> TerrainChunk {
    let (x0, z0) = (column * CHUNK_CELLS, row * CHUNK_CELLS);
    let (x1, z1) = (
        (x0 + CHUNK_CELLS).min(grid.cells_x()),
        (z0 + CHUNK_CELLS).min(grid.cells_z()),
    );
    let (width, depth) = (x1 - x0, z1 - z0);
    let mut mesh = Mesh::with_capacity((width + 1) * (depth + 1), 6 * width * depth);
    for iz in z0..=z1 {
        let start = iz * grid.columns + x0;
        mesh.vertices
            .extend_from_slice(&vertices[start..=start + width]);
    }
    let stride = (width + 1) as u32;
    for cell_z in 0..depth as u32 {
        for cell_x in 0..width as u32 {
            // The corners of the cell: (min x, min z), (max x, min z), (min x, max z), (max x, max z).
            let (c00, c10) = (cell_z * stride + cell_x, cell_z * stride + cell_x + 1);
            let (c01, c11) = (c00 + stride, c10 + stride);
            mesh.push_triangle(c00, c11, c10);
            mesh.push_triangle(c00, c01, c11);
        }
    }
    let bounds = mesh.bounds().expect("a chunk has at least one cell");
    TerrainChunk {
        column,
        row,
        mesh,
        bounds,
    }
}

/// The terrain's surface looked up from its triangles alone, for the tests: it finds, for a
/// point of the ground plan, the triangle that holds it and the height of the triangle there.
/// Building it also checks that every cell has two triangles and that they split it along the
/// diagonal from its (min x, min z) corner to its (max x, max z) one.
#[cfg(test)]
pub(crate) struct Surface {
    cells_x: usize,
    cells_z: usize,
    cell: f32,
    /// The two triangles of each cell, row by row.
    triangles: Vec<[[Vec3; 3]; 2]>,
}

/// The three corners of a triangle given by its three indices, for the tests.
#[cfg(test)]
pub(crate) fn corners(mesh: &Mesh, triangle: &[u32]) -> [Vec3; 3] {
    [0, 1, 2].map(|k| mesh.vertices[triangle[k] as usize].position())
}

#[cfg(test)]
impl Surface {
    /// The surface of the triangles of `meshes` over `cells_x` by `cells_z` cells of `cell` metres.
    pub(crate) fn new<'a>(
        meshes: impl IntoIterator<Item = &'a Mesh>,
        cells_x: usize,
        cells_z: usize,
        cell: f32,
    ) -> Surface {
        let mut found: Vec<Vec<[Vec3; 3]>> = vec![Vec::new(); cells_x * cells_z];
        for mesh in meshes {
            for triangle in mesh.indices.as_chunks::<3>().0 {
                let corners = corners(mesh, triangle);
                let centre = (corners[0] + corners[1] + corners[2]) / 3.0;
                let (cx, cz) = ((centre.x / cell) as usize, (centre.z / cell) as usize);
                assert!(cx < cells_x && cz < cells_z, "a triangle off the terrain");
                found[cz * cells_x + cx].push(corners);
            }
        }
        let triangles = found
            .into_iter()
            .enumerate()
            .map(|(k, pair)| {
                let [a, b] = <[[Vec3; 3]; 2]>::try_from(pair)
                    .unwrap_or_else(|p| panic!("cell {k} has {} triangles, not 2", p.len()));
                // The corner that is not on the diagonal tells which triangle is which: the one
                // that lies east of the diagonal (x - cell origin >= z - cell origin) first.
                let (cx, cz) = ((k % cells_x) as f32 * cell, (k / cells_x) as f32 * cell);
                let side = |t: &[Vec3; 3]| {
                    let c = (t[0] + t[1] + t[2]) / 3.0;
                    (c.x - cx) - (c.z - cz)
                };
                assert!(
                    side(&a) * side(&b) < 0.0,
                    "cell {k}: the two triangles lie on one side of its diagonal"
                );
                // Each triangle holds the diagonal's two ends: (min x, min z) and (max x, max z).
                for t in [&a, &b] {
                    let has = |x: f32, z: f32| {
                        t.iter()
                            .any(|p| (p.x - x).abs() < 1e-4 && (p.z - z).abs() < 1e-4)
                    };
                    assert!(
                        has(cx, cz) && has(cx + cell, cz + cell),
                        "cell {k}: a triangle does not hold both ends of the diagonal"
                    );
                }
                [a, b]
            })
            .collect();
        Surface {
            cells_x,
            cells_z,
            cell,
            triangles,
        }
    }

    /// The height of the surface at `(x, z)`: linear over the triangle of the cell that holds the
    /// point, with a little slack for a point on an edge.
    pub(crate) fn height(&self, x: f32, z: f32) -> f32 {
        let cx = ((x / self.cell) as usize).min(self.cells_x - 1);
        let cz = ((z / self.cell) as usize).min(self.cells_z - 1);
        for t in &self.triangles[cz * self.cells_x + cx] {
            let (a, b, c) = (t[0], t[1], t[2]);
            let area = (b.x - a.x) * (c.z - a.z) - (c.x - a.x) * (b.z - a.z);
            let u = ((b.x - x) * (c.z - z) - (c.x - x) * (b.z - z)) / area;
            let v = ((c.x - x) * (a.z - z) - (a.x - x) * (c.z - z)) / area;
            let w = 1.0 - u - v;
            if u >= -1e-4 && v >= -1e-4 && w >= -1e-4 {
                return u * a.y + v * b.y + w * c.y;
            }
        }
        panic!("no triangle holds ({x}, {z})");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The height grid of `f(x, z)` over `columns` by `rows` samples a metre apart.
    fn heights(columns: usize, rows: usize, f: impl Fn(f32, f32) -> f32) -> Vec<f32> {
        (0..columns * rows)
            .map(|i| f((i % columns) as f32, (i / columns) as f32))
            .collect()
    }

    fn ground(_position: Vec3, _normal: Vec3) -> Materials {
        Materials::single(TextureId::RavineGround)
    }

    /// A rolling surface whose cells are not planar, so that the split matters, built only from
    /// `+ - * /` (no noise, no `sin`).
    fn twisted(x: f32, z: f32) -> f32 {
        let (u, v) = (x / 17.0, z / 13.0);
        6.0 * (u - u.floor()) * (v - v.floor())
            + 0.01 * x * z / 30.0
            + 0.002 * (x - 40.0) * (x - 40.0)
    }

    fn make(
        columns: usize,
        rows: usize,
        f: impl Fn(f32, f32) -> f32,
        threads: usize,
    ) -> TerrainMesh {
        let data = heights(columns, rows, f);
        build(
            &HeightGrid::new(columns, rows, 1.0, &data),
            &[],
            &TINT,
            &ground,
            threads,
        )
    }

    /// The bytes of a terrain: every chunk's vertices, indices and bounds, as one list.
    fn bytes(terrain: &TerrainMesh) -> Vec<u8> {
        let mut all = Vec::new();
        for chunk in &terrain.chunks {
            all.extend_from_slice(&(chunk.column as u32).to_le_bytes());
            all.extend_from_slice(&(chunk.row as u32).to_le_bytes());
            all.extend_from_slice(chunk.mesh.vertex_bytes());
            all.extend_from_slice(chunk.mesh.index_bytes());
            for v in [chunk.bounds.min, chunk.bounds.max] {
                for c in v.to_array() {
                    all.extend_from_slice(&c.to_bits().to_le_bytes());
                }
            }
        }
        all
    }

    #[test]
    fn the_levels_grid_is_15_by_13_chunks_and_the_last_row_is_half_as_deep() {
        let terrain = make(481, 401, |_, _| 0.0, 4);
        assert_eq!((terrain.across, terrain.down), (15, 13));
        assert_eq!(terrain.chunks.len(), 195);
        // Row-major, from the north-west.
        for (k, chunk) in terrain.chunks.iter().enumerate() {
            assert_eq!((chunk.column, chunk.row), (k % 15, k / 15));
        }
        let full = terrain.chunk(3, 5);
        assert_eq!(full.mesh.vertices.len(), 33 * 33);
        assert_eq!(full.mesh.triangle_count(), 2 * 32 * 32);
        assert_eq!(full.bounds.min.x, 96.0);
        assert_eq!(full.bounds.max.x, 128.0);
        assert_eq!((full.bounds.min.z, full.bounds.max.z), (160.0, 192.0));
        let last = terrain.chunk(14, 12);
        assert_eq!(last.mesh.vertices.len(), 33 * 17, "half as deep");
        assert_eq!((last.bounds.min.z, last.bounds.max.z), (384.0, 400.0));
        assert_eq!((last.bounds.min.x, last.bounds.max.x), (448.0, 480.0));
        assert_eq!(terrain.triangle_count(), 2 * 480 * 400);
        assert_eq!(terrain.vertex_count(), 15 * (12 * 33 * 33 + 33 * 17));
    }

    #[test]
    fn a_grid_that_is_not_a_whole_number_of_chunks_ends_in_a_smaller_one() {
        let terrain = make(41, 70, |x, z| x * 0.1 + z * 0.05, 3);
        assert_eq!((terrain.across, terrain.down), (2, 3));
        assert_eq!(
            terrain.chunk(1, 0).mesh.vertices.len(),
            9 * 33,
            "8 cells across"
        );
        assert_eq!(
            terrain.chunk(0, 2).mesh.vertices.len(),
            33 * 6,
            "5 cells down"
        );
        assert_eq!(terrain.triangle_count(), 2 * 40 * 69);
        for chunk in &terrain.chunks {
            assert_eq!(chunk.mesh.validate(), Ok(()));
            assert_eq!(Some(chunk.bounds), chunk.mesh.bounds());
        }
    }

    #[test]
    fn every_cell_is_two_triangles_split_from_its_min_corner_to_its_max_corner_and_faces_up() {
        let terrain = make(100, 80, twisted, 2);
        // `Surface::new` panics unless each cell has two triangles on either side of that
        // diagonal; the heights it reads are the surface of the triangles.
        let surface = Surface::new(terrain.chunks.iter().map(|c| &c.mesh), 99, 79, 1.0);
        let data = heights(100, 80, twisted);
        let sample = |ix: usize, iz: usize| data[iz * 100 + ix];
        let mut twisted_cells = 0;
        for k in 0..2000 {
            let (ix, iz) = ((k * 37) % 98, (k * 53) % 78);
            let (h00, h10) = (sample(ix, iz), sample(ix + 1, iz));
            let (h01, h11) = (sample(ix, iz + 1), sample(ix + 1, iz + 1));
            if ((h00 + h11) - (h10 + h01)).abs() > 1e-3 {
                twisted_cells += 1;
            }
            for (fx, fz) in [
                (0.75, 0.25),
                (0.25, 0.75),
                (0.5, 0.5),
                (0.9, 0.1),
                (0.1, 0.4),
                (0.0, 0.0),
                (1.0, 1.0),
            ] {
                // The two triangles as `Terrain::height` interpolates them.
                let expected = if fx >= fz {
                    h00 + fx * (h10 - h00) + fz * (h11 - h10)
                } else {
                    h00 + fz * (h01 - h00) + fx * (h11 - h01)
                };
                let got = surface.height(ix as f32 + fx, iz as f32 + fz);
                assert!(
                    (got - expected).abs() < 1e-4,
                    "({ix}, {iz}) at ({fx}, {fz}): {got} against {expected}"
                );
            }
        }
        assert!(
            twisted_cells > 1000,
            "the cells are not planar: {twisted_cells}"
        );
        // Every triangle faces up by its winding and has half a square metre of plan.
        for chunk in &terrain.chunks {
            for t in chunk.mesh.indices.as_chunks::<3>().0 {
                let p = corners(&chunk.mesh, t);
                let normal = (p[1] - p[0]).cross(p[2] - p[0]);
                assert!(normal.y > 0.0, "a triangle faces down: {p:?}");
                // z grows south, so a triangle that is counter-clockwise seen from above has a
                // negative area in (x, z).
                let plan = 0.5
                    * ((p[1].x - p[0].x) * (p[2].z - p[0].z)
                        - (p[2].x - p[0].x) * (p[1].z - p[0].z));
                assert!((plan + 0.5).abs() < 1e-5, "plan area {plan}");
            }
        }
    }

    #[test]
    fn a_vertex_is_the_grid_sample_with_a_planar_uv() {
        let terrain = make(70, 50, twisted, 3);
        let data = heights(70, 50, twisted);
        for chunk in &terrain.chunks {
            for v in &chunk.mesh.vertices {
                let (x, z) = (v.position[0], v.position[2]);
                assert_eq!(v.position[1], data[z as usize * 70 + x as usize]);
                assert_eq!(v.uv, [x / UV_METRES, z / UV_METRES]);
            }
        }
    }

    #[test]
    fn the_chunks_of_a_border_hold_the_same_vertices() {
        let terrain = make(100, 100, twisted, 5);
        let key = |v: &Vertex| (v.position[0] as i32, v.position[2] as i32);
        for chunk in &terrain.chunks {
            for (dc, dr) in [(1usize, 0usize), (0, 1)] {
                if chunk.column + dc >= terrain.across || chunk.row + dr >= terrain.down {
                    continue;
                }
                let next = terrain.chunk(chunk.column + dc, chunk.row + dr);
                let mut shared = 0;
                for a in &chunk.mesh.vertices {
                    for b in next.mesh.vertices.iter().filter(|b| key(b) == key(a)) {
                        assert_eq!(bytemuck::bytes_of(a), bytemuck::bytes_of(b));
                        shared += 1;
                    }
                }
                // The whole border line: as many samples as the chunk is long along it.
                let size = chunk.bounds.max - chunk.bounds.min;
                let along = if dc == 1 { size.z } else { size.x } as usize + 1;
                assert_eq!(shared, along, "chunk ({}, {})", chunk.column, chunk.row);
            }
        }
    }

    /// The normal at a vertex on a border between two chunks is the one the whole grid gives, not
    /// one a chunk of its own would (a quadratic's central difference is exact; its one-sided
    /// difference at a chunk's edge is off by one coefficient).
    #[test]
    fn normals_come_from_the_whole_grid_central_differences_inside_and_one_sided_at_its_edge() {
        // Small enough that a height keeps its rounding error well under the tolerance, big
        // enough that a one-sided difference at a border (off by `a`) would show.
        let (a, b) = (0.01f32, 0.004f32);
        let terrain = make(100, 70, |x, z| a * x * x + b * z * z, 4);
        for chunk in &terrain.chunks {
            for v in &chunk.mesh.vertices {
                let (x, z) = (v.position[0], v.position[2]);
                let (dx, dz) = (2.0 * a * x, 2.0 * b * z);
                // Central differences are exact for a quadratic, one-sided ones at the grid's
                // edge differ by one coefficient.
                let dx = if x == 0.0 {
                    a
                } else if x == 99.0 {
                    a * (2.0 * 99.0 - 1.0)
                } else {
                    dx
                };
                let dz = if z == 0.0 {
                    b
                } else if z == 69.0 {
                    b * (2.0 * 69.0 - 1.0)
                } else {
                    dz
                };
                let expected = Vec3::new(-dx, 1.0, -dz).normalize();
                assert!(
                    (v.normal() - expected).length() < 2e-5,
                    "({x}, {z}): {:?} against {expected:?}",
                    v.normal
                );
            }
        }
        // x = 32 is a border between chunks: the normal there is the central one.
        let border = terrain
            .chunk(1, 0)
            .mesh
            .vertices
            .iter()
            .find(|v| v.position[0] == 32.0 && v.position[2] == 10.0)
            .unwrap();
        let expected = Vec3::new(-2.0 * a * 32.0, 1.0, -2.0 * b * 10.0).normalize();
        assert!((border.normal() - expected).length() < 2e-5);
        let one_sided = Vec3::new(-a * (2.0 * 32.0 + 1.0), 1.0, -2.0 * b * 10.0).normalize();
        assert!(
            (border.normal() - one_sided).length() > 1e-3,
            "a chunk's own edge would give another normal"
        );
    }

    #[test]
    fn the_bytes_do_not_depend_on_the_number_of_threads() {
        let casters = [
            Caster {
                position: Vec2::new(30.0, 20.0),
                radius: 1.5,
                height: 30.0,
            },
            Caster {
                position: Vec2::new(42.0, 36.0),
                radius: 1.8,
                height: 36.0,
            },
            Caster {
                position: Vec2::new(90.0, 60.0),
                radius: 1.3,
                height: 28.0,
            },
            Caster {
                position: Vec2::new(5.0, 75.0),
                radius: 2.0,
                height: 40.0,
            },
        ];
        let data = heights(110, 90, twisted);
        let grid = HeightGrid::new(110, 90, 1.0, &data);
        // A classifier that depends on the place, so that a mixed-up band shows.
        let classify = |p: Vec3, n: Vec3| {
            let t = [
                TextureId::RavineGround,
                TextureId::RedDirt,
                TextureId::MossRock,
            ];
            Materials::mix(&[
                (t[(p.x as usize / 7) % 3], 0.6),
                (t[(p.z as usize / 5) % 3], 0.3 + 0.1 * n.y),
                (TextureId::PathDirt, 0.1),
            ])
        };
        let reference = bytes(&build(&grid, &casters, &TINT, &classify, 1));
        for threads in [2, 3, 7, 16, 200] {
            let other = bytes(&build(&grid, &casters, &TINT, &classify, threads));
            assert!(other == reference, "{threads} threads: other bytes");
        }
    }

    #[test]
    fn the_closure_is_asked_once_per_sample_with_its_position_and_normal_and_its_answer_is_kept() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let calls = AtomicUsize::new(0);
        let classify = |p: Vec3, n: Vec3| {
            calls.fetch_add(1, Ordering::Relaxed);
            assert!((n.length() - 1.0).abs() < 1e-6 && n.y > 0.0);
            Materials::single(if p.x < 40.0 {
                TextureId::MossRock
            } else {
                TextureId::PathDirt
            })
        };
        let data = heights(70, 50, twisted);
        let terrain = build(
            &HeightGrid::new(70, 50, 1.0, &data),
            &[],
            &TINT,
            &classify,
            4,
        );
        assert_eq!(
            calls.load(Ordering::Relaxed),
            70 * 50,
            "once per sample, not per chunk vertex"
        );
        for chunk in &terrain.chunks {
            for v in &chunk.mesh.vertices {
                let expected = if v.position[0] < 40.0 { 3 } else { 5 };
                assert_eq!(v.layers[0], expected);
                assert_eq!(v.weights, [255, 0, 0, 0]);
            }
        }
    }

    #[test]
    fn flat_open_ground_is_lit_fully_and_a_wall_gets_the_side_light() {
        let flat = make(80, 80, |_, _| 5.0, 2);
        assert!(
            flat.chunks
                .iter()
                .all(|c| c.mesh.vertices.iter().all(|v| v.tint == [1.0, 1.0, 1.0]))
        );
        // A ramp rising 10 m per metre has a normal nearly sideways: its light is nearly the
        // side's. (A ramp has no curvature but at its edge.)
        let ramp = make(80, 80, |x, _| 10.0 * x, 2);
        let middle = ramp
            .chunk(1, 1)
            .mesh
            .vertices
            .iter()
            .find(|v| v.position[0] == 40.0 && v.position[2] == 40.0)
            .unwrap();
        let up = 1.0 / (1.0f32 + 100.0).sqrt();
        let expected = TINT.ambient_side + (1.0 - TINT.ambient_side) * up;
        assert!(
            (middle.tint[0] - expected).abs() < 1e-4,
            "{:?} against {expected}",
            middle.tint
        );
        assert_eq!(
            middle.tint[0], middle.tint[2],
            "the sky's light has no colour"
        );
    }

    #[test]
    fn a_hollow_is_darker_and_a_crest_lighter() {
        // A valley along x = 40 and a ridge along x = 120, on level ground otherwise.
        let valley = make(
            160,
            80,
            |x, _| 0.02 * (x - 40.0).abs().min(40.0) * (x - 40.0).abs().min(40.0),
            2,
        );
        let at = |t: &TerrainMesh, x: f32, z: f32| {
            let chunk = t.chunk((x / 32.0) as usize, (z / 32.0) as usize);
            chunk
                .mesh
                .vertices
                .iter()
                .find(|v| v.position[0] == x && v.position[2] == z)
                .unwrap()
                .tint
        };
        let hollow = at(&valley, 40.0, 40.0);
        assert!(hollow[0] < 0.9, "the bottom of a valley: {hollow:?}");
        let ridge = make(
            160,
            80,
            |x, _| -0.02 * (x - 40.0).abs().min(40.0) * (x - 40.0).abs().min(40.0),
            2,
        );
        let crest = at(&ridge, 40.0, 40.0);
        assert!(
            crest[0] > 1.0 && crest[0] <= TINT.most,
            "the top of a ridge: {crest:?}"
        );
        // A crest lightens by less than the same hollow darkens.
        assert!(crest[0] - 1.0 < 1.0 - hollow[0]);
    }

    #[test]
    fn smoothing_keeps_a_ramp_and_turns_a_step_into_a_ramp() {
        // Level ground and a ramp come back as they were away from the edge (the sums are exact
        // enough); at the edge a sample beyond it counts as the edge's, which lifts a rising ramp.
        let data = heights(60, 30, |x, z| 0.5 * x + 2.0 * z);
        let grid = HeightGrid::new(60, 30, 1.0, &data);
        let smoothed = grid.smoothed(3);
        for iz in 8..22 {
            for ix in 8..52 {
                let at = iz * 60 + ix;
                assert!((smoothed[at] - data[at]).abs() < 1e-4, "({ix}, {iz})");
            }
        }
        assert!(smoothed[0] > data[0], "the edge counts as the edge's");
        let level = heights(20, 20, |_, _| 7.5);
        let level_grid = HeightGrid::new(20, 20, 1.0, &level);
        assert!(level_grid.smoothed(5).iter().all(|&h| h == 7.5));

        // A step of 20 m is a ramp of about four radii, rising by 20 / (2 radius + 1) a sample
        // at most.
        let step = heights(80, 8, |x, _| if x < 40.0 { 0.0 } else { 20.0 });
        let step_grid = HeightGrid::new(80, 8, 1.0, &step);
        let smoothed = step_grid.smoothed(4);
        let row: Vec<f32> = (0..80).map(|ix| smoothed[3 * 80 + ix]).collect();
        let biggest = row.windows(2).map(|w| w[1] - w[0]).fold(0.0f32, f32::max);
        assert!(biggest <= 20.0 / 9.0 + 1e-3, "{biggest}");
        let in_between = row.iter().filter(|&&h| h > 0.01 && h < 19.99).count();
        assert!(
            (14..=17).contains(&in_between),
            "the ramp is {in_between} samples"
        );
    }

    #[test]
    fn a_steep_face_gets_the_side_light_and_no_cavity_and_a_tall_wall_never_steps() {
        // A face that is steep and strongly curved: its tint is the ambient of its normal alone.
        let curved = make(80, 40, |x, _| 3.0 * x + 0.2 * x * x, 2);
        let middle = curved
            .chunk(0, 0)
            .mesh
            .vertices
            .iter()
            .find(|v| v.position[0] == 20.0 && v.position[2] == 20.0)
            .unwrap();
        assert!(middle.normal[1] < TINT.cavity_flatness.0);
        let ambient = lerp(TINT.ambient_side, 1.0, middle.normal[1]);
        assert_eq!(middle.tint, [ambient; 3]);

        // A wall of 26 m over 10 m, like the ravine's: the tint changes by less than a quarter
        // between two neighbours all the way up, the foot and the rim included.
        let wall = make(80, 40, |x, _| 26.0 * smoothstep(30.0, 40.0, x), 2);
        let row: Vec<f32> = (0..80)
            .map(|x| {
                wall.chunk(x / 32, 0)
                    .mesh
                    .vertices
                    .iter()
                    .find(|v| v.position[0] == x as f32 && v.position[2] == 20.0)
                    .unwrap()
                    .tint[0]
            })
            .collect();
        let biggest = row
            .windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0f32, f32::max);
        assert!(biggest < 0.25, "a step of {biggest} in {row:?}");
        // And the foot is darker than the ground far from the wall, the rim lighter.
        assert!(
            row[28] < row[5] - 0.05 && row[42] > row[75] + 0.03,
            "{row:?}"
        );
    }

    #[test]
    fn a_shadow_has_the_length_of_its_height_the_width_of_its_radius_and_soft_edges() {
        let tint = TINT;
        let caster = Caster {
            position: Vec2::new(50.0, 50.0),
            radius: 1.5,
            height: 30.0,
        };
        let direction = tint.shadow_direction.normalize();
        let side = Vec2::new(-direction.y, direction.x);
        let at = |along: f32, lateral: f32| {
            shadow_at(
                &[caster],
                &tint,
                caster.position + direction * along + side * lateral,
            )
        };
        let length = 30.0 * tint.shadow_length;
        // On the axis it is full for the first part of its length, fades out and is gone at its end.
        assert_eq!(at(3.0, 0.0), 1.0);
        assert_eq!(at(tint.shadow_fade_from * length - 0.1, 0.0), 1.0);
        assert!(at(0.7 * length, 0.0) > 0.0 && at(0.7 * length, 0.0) < 1.0);
        assert_eq!(at(length, 0.0), 0.0);
        assert_eq!(at(length + 5.0, 0.0), 0.0);
        assert_eq!(at(-1.5 * 1.01, 0.0), 0.0, "none behind the trunk");
        // Across: full to its half width (the radius times the width, wider along its length),
        // none past the soft edge.
        let grow = 1.0 + tint.shadow_spread * (5.0 / length);
        let half = caster.radius * tint.shadow_width * grow;
        let edge = tint.shadow_edge * grow;
        assert_eq!(at(5.0, half * 0.99), 1.0);
        assert!(at(5.0, half + edge * 0.5) > 0.0 && at(5.0, half + edge * 0.5) < 1.0);
        assert_eq!(at(5.0, half + edge * 1.01), 0.0);
        assert_eq!(at(5.0, -half * 0.99), 1.0, "both sides alike");
        // And it is wider farther along, before it starts to fade.
        assert!(at(0.3 * length, half * 1.4) > at(5.0, half * 1.4));
        // Smooth: it falls in small steps across the edge, never a jump.
        let mut previous = at(5.0, 0.0);
        for k in 1..=200 {
            let now = at(5.0, k as f32 * 0.05);
            assert!(
                now <= previous && previous - now < 0.06,
                "a step at {}",
                k as f32 * 0.05
            );
            previous = now;
        }
        // A taller trunk casts a longer shadow and a fatter one a wider shadow.
        let tall = Caster {
            height: 40.0,
            ..caster
        };
        let fat = Caster {
            radius: 2.0,
            ..caster
        };
        let probe = |c: &Caster, along: f32, lateral: f32| {
            shadow_at(
                &[*c],
                &tint,
                c.position + direction * along + side * lateral,
            )
        };
        assert!(probe(&tall, 0.9 * length, 0.0) > probe(&caster, 0.9 * length, 0.0));
        assert!(probe(&fat, 5.0, half * 1.2) > probe(&caster, 5.0, half * 1.2));
    }

    #[test]
    fn shadows_cover_the_ground_together_and_two_of_them_do_not_add_up() {
        let a = Caster {
            position: Vec2::new(50.0, 50.0),
            radius: 1.5,
            height: 30.0,
        };
        let b = Caster {
            position: Vec2::new(51.0, 50.5),
            radius: 1.7,
            height: 33.0,
        };
        let direction = TINT.shadow_direction.normalize();
        let p = Vec2::new(50.0, 50.0) + direction * 10.0;
        let (one, two, both) = (
            shadow_at(&[a], &TINT, p),
            shadow_at(&[b], &TINT, p),
            shadow_at(&[a, b], &TINT, p),
        );
        assert!(both >= one.max(two) && both <= 1.0);
        assert!(both <= one + two, "no more than the two together");
        assert!(shadow_at(&[], &TINT, p) == 0.0, "no casters, no shadow");
    }

    /// The splat of the bands over a block of rows is the walk over every caster at every
    /// sample: the same bits, whichever rows a thread has.
    #[test]
    fn the_vertex_tint_is_the_ambient_cavity_and_the_shadow_a_walk_over_every_caster_gives() {
        let casters: Vec<Caster> = (0..14)
            .map(|k| Caster {
                position: Vec2::new(
                    10.0 + 11.0 * (k % 5) as f32,
                    8.0 + 19.0 * (k / 5) as f32 + 0.37 * k as f32,
                ),
                radius: 1.3 + 0.1 * (k % 4) as f32,
                height: 28.0 + (k % 7) as f32,
            })
            .collect();
        let data = heights(80, 70, twisted);
        let grid = HeightGrid::new(80, 70, 1.0, &data);
        let relief = Relief::new(&grid, &TINT);
        let mut covered = 0;
        for threads in [1, 3, 9] {
            let terrain = build(&grid, &casters, &TINT, &ground, threads);
            for chunk in &terrain.chunks {
                for v in &chunk.mesh.vertices {
                    let (ix, iz) = (v.position[0] as usize, v.position[2] as usize);
                    let dark = shadow_at(&casters, &TINT, Vec2::new(ix as f32, iz as f32));
                    let expected = vertex_tint(&grid, &TINT, &relief, (ix, iz), v.normal(), dark);
                    assert_eq!(
                        v.tint,
                        expected.to_array(),
                        "({ix}, {iz}) on {threads} threads"
                    );
                    if dark > 0.5 {
                        covered += 1;
                    }
                }
            }
        }
        assert!(covered > 500, "the casters shade the ground: {covered}");
    }

    #[test]
    fn a_tint_stays_in_its_range_and_a_full_shadow_is_warm_and_dark() {
        let data = heights(110, 90, |x, z| twisted(x, z) * 2.0);
        let caster = Caster {
            position: Vec2::new(40.0, 30.0),
            radius: 2.0,
            height: 40.0,
        };
        let terrain = build(
            &HeightGrid::new(110, 90, 1.0, &data),
            &[caster],
            &TINT,
            &ground,
            3,
        );
        let (mut low, mut high) = (f32::MAX, f32::MIN);
        for chunk in &terrain.chunks {
            for v in &chunk.mesh.vertices {
                for t in v.tint {
                    assert!((TINT.least..=TINT.most).contains(&t), "{t}");
                    low = low.min(t);
                    high = high.max(t);
                }
            }
        }
        assert!(
            low < 0.6 && high > 0.95,
            "the tint uses its range: {low} to {high}"
        );
        // In the full shadow of a trunk on flat ground the tint is the shadow's colour.
        let flat = make_with(&[caster], 110, 90, |_, _| 3.0);
        let direction = TINT.shadow_direction.normalize();
        let p = caster.position + direction * 8.0;
        let (ix, iz) = (p.x.round() as usize, p.y.round() as usize);
        let v = flat
            .chunk(ix / 32, iz / 32)
            .mesh
            .vertices
            .iter()
            .find(|v| v.position[0] == ix as f32 && v.position[2] == iz as f32)
            .unwrap();
        assert!(
            v.tint[0] < 0.6 && v.tint[2] < v.tint[0],
            "warmer and darker: {:?}",
            v.tint
        );
    }

    fn make_with(
        casters: &[Caster],
        columns: usize,
        rows: usize,
        f: impl Fn(f32, f32) -> f32,
    ) -> TerrainMesh {
        let data = heights(columns, rows, f);
        build(
            &HeightGrid::new(columns, rows, 1.0, &data),
            casters,
            &TINT,
            &ground,
            2,
        )
    }

    #[test]
    fn the_ground_layers_have_tile_sizes_and_the_others_keep_the_uv() {
        let ground = [
            TextureId::RavineCliffRock,
            TextureId::RavineGround,
            TextureId::RedDirt,
            TextureId::MossRock,
            TextureId::ForestFloor,
            TextureId::PathDirt,
        ];
        let mut sizes: Vec<f32> = ground.iter().map(|&id| tile_metres(id)).collect();
        for (id, size) in ground.iter().zip(&sizes) {
            assert!((2.0..=16.0).contains(size), "{}: {size}", id.name());
        }
        sizes.sort_by(f32::total_cmp);
        sizes.dedup();
        assert!(
            sizes.len() >= 4,
            "the layers are not all one size: {sizes:?}"
        );
        assert_eq!(tile_metres(TextureId::Bark), UV_METRES);
        assert_eq!(tile_metres(TextureId::StatueStone), UV_METRES);
    }

    #[test]
    fn the_tint_numbers_are_sane() {
        let t = TINT;
        assert!(t.ambient_side > 0.0 && t.ambient_side < 1.0);
        assert!(t.least > 0.0 && t.least < 1.0 && t.most > 1.0);
        for scale in [t.fine, t.broad] {
            assert!(scale.radius >= 1 && scale.reference > 0.0);
            assert!(scale.strength > 0.0 && scale.strength < 1.0);
        }
        assert!(t.fine.radius < t.broad.radius);
        assert!(t.crest_gain > 0.0 && t.crest_gain <= 1.0);
        let (from, to) = t.cavity_flatness;
        assert!(0.0 < from && from < to && to < 1.0);
        assert!((t.shadow_direction.normalize().length() - 1.0).abs() < 1e-6);
        assert!(t.shadow_length > 0.0 && t.shadow_width > 0.0 && t.shadow_edge > 0.0);
        assert!(t.shadow_fade_from > 0.0 && t.shadow_fade_from < 1.0);
        assert!(t.shadow_colour.min_element() > 0.0 && t.shadow_colour.max_element() < 1.0);
        // The darkest tints, in full shadow: a wall (the side light, no cavity) and the foot of
        // one (the full light, both cavities as deep as they go). Close to the floor `least` but
        // not far below it, so that the clamp holds only the extremes.
        let wall = t.shadow_colour.min_element() * t.ambient_side;
        let foot =
            t.shadow_colour.min_element() * (1.0 - t.fine.strength) * (1.0 - t.broad.strength);
        assert!(
            wall >= t.least * 0.9 && foot >= t.least * 0.9,
            "the clamp is not the only floor: {wall}, {foot}"
        );
    }
}
