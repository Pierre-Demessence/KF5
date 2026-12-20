//! The baked height grid: one sample every metre over 480 x 400 m, and the ground's height, gradient
//! and normal between the samples.
//!
//! **Triangles.** Each 1 m cell is two triangles split along the diagonal from its `(min x, min z)`
//! corner to its `(max x, max z)` corner. [`Terrain::height`] interpolates over those triangles, so
//! a mesh that draws every cell with the same split shows exactly the surface the player walks on.
//!
//! **Shape.** The ground is a rolling land, tame near the path and wilder far from it, lifted by a
//! plateau (26 m high around the ravine, 12 m in the forest, each varying by up to 1.6 m from place
//! to place) into which the walkable ground is cut as a trench with steep banks:
//!
//! ```text
//! height = roll * tame + plateau * bank(sd) + micro
//! ```
//!
//! `sd` is the signed distance to the walkable ground ([`Walkable`]), `bank` rises from 0 at the
//! ground's edge to 1 over a run of `plateau / 2.4` (an average slope of 67 degrees at every
//! height, steeper than 60 in the middle of the wall), `roll` is the land's slow swell and `micro`
//! is the low noise at two scales that keeps a floor from being a flat plane. Because the bank
//! rises by the plateau's own height, every wall around the walkable ground is steep whatever the
//! land does beside it, which is what makes the walkable region a corridor around the path.
//!
//! **The fence.** The walls are the level's only fence: no collider runs along the edge of the
//! walkable ground, so a walker stays on it because the walk rule refuses ground over 45 degrees.
//! A bank at a fraction `t` of its run rises at `6 * 2.4 * t * (1 - t)` metres per metre: over 45
//! degrees from `t = 0.075` to `t = 0.925` and about 74 degrees in the middle, easing into the
//! ground it meets at the foot and at the top. The tests hold this: every wall has a band over 55
//! degrees at least half a metre wide (the narrowest measured is 3.0 m, beside the weeping tree),
//! and a walker that zigzags up a wall stops at its foot.
//!
//! **The doorway's notch.** Round the notch cut into the ravine's west cliff (`layout.rs`) the
//! ratio is 7.4: its walls rise the plateau's 26 m over 3.5 m, 84.9 degrees at their steepest, the
//! most the wall test allows (under 85). It holds up to 1 m from the notch's rectangle and eases
//! back to 2.4 by 4 m, so the ravine's own bank resumes beyond.
//!
//! The ratio 2.4 can go down to about 1.2 and no lower. Measured on seed 1: at 1.15 the terrain's
//! border is 3.25 m beyond where the fog ends from the nearest place a walker reaches (the test
//! asks for more than 3), and at 1.0 the walls leak, so that the walker reaches the plateau and
//! the border. A gentler hillside keeps its fence with a steep foot (over 50 degrees for its
//! first 1 to 2 m of rise) under the gentle part, or with colliders along the edge; the band test
//! and the climber test say when the fence is gone.
//!
//! Built only from `+ - * /`, `floor`, `abs`, `sqrt` and comparisons, so every machine makes the
//! same grid.

use std::thread;

use glam::{Vec2, Vec3};

use super::default_threads;
use super::layout::Walkable;
use super::path::Path;
use crate::art::noise::{lerp, plane};
use crate::art::paint::smoothstep;

/// The distance between two samples, in metres.
pub const CELL: f32 = 1.0;
/// The cells along x and along z.
pub const CELLS_X: usize = 480;
pub const CELLS_Z: usize = 400;
/// The samples along x and along z: a cell has a sample at each corner.
pub const COLUMNS: usize = CELLS_X + 1;
pub const ROWS: usize = CELLS_Z + 1;
/// The size of the terrain in metres. Its north-west corner, `x = 0` and `z = 0`, is the origin
/// of the world.
pub const WIDTH: f32 = CELLS_X as f32 * CELL;
pub const DEPTH: f32 = CELLS_Z as f32 * CELL;

/// The red-brown ground near the wake-up, as a circle on the ground: the texture mix of the
/// ravine's floor puts the red dirt here, thinning to the edge.
pub const RED_PATCH_CENTRE: Vec2 = Vec2::new(251.5, 311.0);
pub const RED_PATCH_RADIUS: f32 = 7.0;

/// The plateau's height above the walkable ground, in metres: around the ravine and in the forest.
const PLATEAU_RAVINE: f32 = 26.0;
const PLATEAU_FOREST: f32 = 12.0;
/// The plateau eases from the forest's height to the ravine's between these two `z`: the ravine
/// ends and the forest begins across this band, the sky and fog following it.
pub const PLATEAU_FROM_Z: f32 = 205.0;
pub const PLATEAU_TO_Z: f32 = 235.0;
/// The plateau's height varies from place to place by this much times a noise held to +-0.8, so
/// by 1.6 m at most, up or down.
const PLATEAU_VARIATION: f32 = 2.0;
/// A bank rises by the plateau's height over a run of that height divided by this. The walls are
/// the level's only fence and 1.2 is about the lowest that keeps them: see the module's text.
const BANK_RATIO: f32 = 2.4;
/// The ratio round the ravine doorway's notch, whose walls rise 26 m over 3.5 m: the steepest that
/// stays under 85 degrees. It holds up to `NOTCH_STEEP.0` metres from the notch's rectangle and
/// eases back to [`BANK_RATIO`] by `NOTCH_STEEP.1`.
const NOTCH_RATIO: f32 = 7.4;
const NOTCH_STEEP: (f32, f32) = (1.0, 4.0);
/// The land's swell far from the walkable ground, at most, in the forest and around the ravine.
const ROLL_FOREST: f32 = 16.0;
const ROLL_RAVINE: f32 = 7.0;
/// How much of the swell reaches the walkable ground and its banks: the rest comes in with
/// distance, over [`ROLL_REACH`] metres.
const ROLL_NEAR: f32 = 0.35;
const ROLL_REACH: f32 = 60.0;
/// The hill the gate is cut into: its height, its radius, and where its middle is, in the gate's
/// frame.
const GATE_HILL: f32 = 9.0;
const GATE_HILL_RADIUS: f32 = 38.0;
const GATE_HILL_AT: f32 = 14.0;

const ROLL_SEED: u32 = 0x7011_0001;
const PLATEAU_SEED: u32 = 0x7011_0002;
const MICRO_SEED: u32 = 0x7011_0003;
const FINE_SEED: u32 = 0x7011_0004;

/// The height grid. See the module's text for its shape and its triangles.
#[derive(Clone, PartialEq)]
pub struct Terrain {
    heights: Vec<f32>,
}

/// A terrain is 193 000 numbers: its `Debug` text names its size and no more, so that a failing
/// test that shows a whole world stays readable.
impl std::fmt::Debug for Terrain {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Terrain")
            .field("columns", &COLUMNS)
            .field("rows", &ROWS)
            .finish_non_exhaustive()
    }
}

impl Terrain {
    /// Builds the terrain along `path`, cut to the shape of `walkable`, on as many threads as the
    /// machine has (16 at most).
    pub fn build(path: &Path, walkable: &Walkable) -> Terrain {
        Self::build_with(path, walkable, default_threads())
    }

    /// Builds the terrain on `threads` threads (at least one). The rows are independent, so the
    /// result does not depend on how many: the tests build it on several and compare every bit.
    pub(crate) fn build_with(path: &Path, walkable: &Walkable, threads: usize) -> Terrain {
        let rows_per_chunk = ROWS.div_ceil(threads.max(1));
        let mut heights = vec![0.0f32; COLUMNS * ROWS];
        thread::scope(|scope| {
            for (chunk_number, chunk) in heights.chunks_mut(rows_per_chunk * COLUMNS).enumerate() {
                scope.spawn(move || {
                    let first = chunk_number * rows_per_chunk * COLUMNS;
                    for (k, height) in chunk.iter_mut().enumerate() {
                        let index = first + k;
                        let (x, z) = (
                            (index % COLUMNS) as f32 * CELL,
                            (index / COLUMNS) as f32 * CELL,
                        );
                        *height = height_at(path, walkable, x, z);
                    }
                });
            }
        });
        Terrain { heights }
    }

    /// All the samples, row by row from `z = 0`: the sample at column `ix` and row `iz` is
    /// `heights()[iz * COLUMNS + ix]` and lies at `(ix * CELL, iz * CELL)`.
    pub fn heights(&self) -> &[f32] {
        &self.heights
    }

    /// The sample at column `ix` and row `iz`.
    pub fn sample(&self, ix: usize, iz: usize) -> f32 {
        self.heights[iz * COLUMNS + ix]
    }

    /// The cell that holds `(x, z)` (held inside the terrain) and where in it the point lies, from
    /// 0 to 1 each way.
    fn locate(x: f32, z: f32) -> (usize, usize, f32, f32) {
        let (x, z) = (x.clamp(0.0, WIDTH), z.clamp(0.0, DEPTH));
        let ix = ((x / CELL).floor() as usize).min(CELLS_X - 1);
        let iz = ((z / CELL).floor() as usize).min(CELLS_Z - 1);
        (ix, iz, x / CELL - ix as f32, z / CELL - iz as f32)
    }

    /// The corner heights of cell `(ix, iz)`: `(min x, min z)`, `(max x, min z)`, `(min x, max z)`
    /// and `(max x, max z)`.
    fn corners(&self, ix: usize, iz: usize) -> (f32, f32, f32, f32) {
        let i = iz * COLUMNS + ix;
        (
            self.heights[i],
            self.heights[i + 1],
            self.heights[i + COLUMNS],
            self.heights[i + COLUMNS + 1],
        )
    }

    /// The ground's height at `(x, z)`, held inside the terrain: linear over the triangle of the
    /// cell that holds the point (the diagonal runs from the cell's `(min x, min z)` corner to its
    /// `(max x, max z)` corner), so it is continuous and the same surface the mesh draws.
    pub fn height(&self, x: f32, z: f32) -> f32 {
        let (ix, iz, fx, fz) = Self::locate(x, z);
        let (h00, h10, h01, h11) = self.corners(ix, iz);
        if fx >= fz {
            h00 + fx * (h10 - h00) + fz * (h11 - h10)
        } else {
            h00 + fz * (h01 - h00) + fx * (h11 - h01)
        }
    }

    /// The ground's height at the point, as the point `(x, height, z)`.
    pub fn ground(&self, x: f32, z: f32) -> Vec3 {
        Vec3::new(x, self.height(x, z), z)
    }

    /// The rise of the ground per metre toward +x and toward +z at `(x, z)`: constant over each
    /// triangle.
    pub fn gradient(&self, x: f32, z: f32) -> Vec2 {
        let (ix, iz, fx, fz) = Self::locate(x, z);
        let (h00, h10, h01, h11) = self.corners(ix, iz);
        if fx >= fz {
            Vec2::new(h10 - h00, h11 - h10) / CELL
        } else {
            Vec2::new(h11 - h01, h01 - h00) / CELL
        }
    }

    /// The unit vector the ground faces at `(x, z)`, pointing up.
    pub fn normal(&self, x: f32, z: f32) -> Vec3 {
        let g = self.gradient(x, z);
        Vec3::new(-g.x, 1.0, -g.y).normalize()
    }
}

#[cfg(test)]
impl Terrain {
    /// A terrain whose sample at `(x, z)` is `height(x, z)`, for the tests of what stands on it.
    pub(crate) fn from_fn(height: impl Fn(f32, f32) -> f32) -> Terrain {
        let heights = (0..COLUMNS * ROWS)
            .map(|i| height((i % COLUMNS) as f32 * CELL, (i / COLUMNS) as f32 * CELL))
            .collect();
        Terrain { heights }
    }
}

/// The plateau's height at `(x, z)` before the bank: its zone height, a gentle variation and the
/// hill of the gate.
fn plateau_at(walkable: &Walkable, p: Vec2) -> f32 {
    let ravine = smoothstep(PLATEAU_FROM_Z, PLATEAU_TO_Z, p.y);
    let variation =
        (plane::gradient(PLATEAU_SEED, p.x / 48.0, p.y / 48.0) * 2.0 - 1.0).clamp(-0.8, 0.8);
    let hill_centre = walkable.gate().to_world(GATE_HILL_AT, 0.0);
    let hill = GATE_HILL
        * smoothstep(
            GATE_HILL_RADIUS,
            GATE_HILL_RADIUS / 6.0,
            (p - hill_centre).length(),
        );
    lerp(PLATEAU_FOREST, PLATEAU_RAVINE, ravine) + PLATEAU_VARIATION * variation + hill
}

/// The height of the sample at `(x, z)`: see the module's text.
fn height_at(path: &Path, walkable: &Walkable, x: f32, z: f32) -> f32 {
    let p = Vec2::new(x, z);
    let sd = walkable.sd(p, &path.project(x, z));
    let plateau = plateau_at(walkable, p);
    let steep = 1.0 - smoothstep(NOTCH_STEEP.0, NOTCH_STEEP.1, walkable.notch_distance(p));
    let ratio = lerp(BANK_RATIO, NOTCH_RATIO, steep);
    let run = plateau / ratio;
    let wall = plateau * smoothstep(0.0, run, sd);

    let ravine = smoothstep(PLATEAU_FROM_Z, PLATEAU_TO_Z, z);
    let swell = lerp(ROLL_FOREST, ROLL_RAVINE, ravine);
    let roll = (plane::fractal(ROLL_SEED, x / 120.0, z / 120.0, 3, 0.5) - 0.5) * 2.0 * swell;
    let tame = lerp(ROLL_NEAR, 1.0, smoothstep(run, run + ROLL_REACH, sd));

    let micro = 0.4 * (plane::gradient(MICRO_SEED, x / 11.0, z / 11.0) - 0.5)
        + 0.1 * (plane::gradient(FINE_SEED, x / 3.1, z / 3.1) - 0.5);
    roll * tame + wall + micro
}

#[cfg(test)]
pub(crate) fn built() -> &'static Terrain {
    static TERRAIN: std::sync::OnceLock<Terrain> = std::sync::OnceLock::new();
    TERRAIN.get_or_init(|| {
        let path = super::path::built();
        Terrain::build(path, &Walkable::new(path))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::layout::{CLEARINGS, CLEFT_S, DOORWAY_S, Side};
    use crate::world::path;

    /// The angle of the ground from level at `(x, z)`, in radians: 0 on the flat, PI / 2 on a
    /// wall.
    fn slope(terrain: &Terrain, x: f32, z: f32) -> f32 {
        terrain.gradient(x, z).length().atan()
    }

    /// How wide the ground is across the path at `s`, in metres, between the two places where it
    /// has risen `rise` metres above the path's own height: the floor of a trench.
    fn width_at(path: &Path, terrain: &Terrain, s: f32, rise: f32) -> f32 {
        let at = path.at(s);
        let floor = terrain.height(at.position.x, at.position.y);
        let mut width = 0.0;
        for side in [-1.0f32, 1.0] {
            let mut across = 0.0;
            while across < 60.0 {
                let p = at.offset(side * across);
                if terrain.height(p.x, p.y) - floor > rise {
                    break;
                }
                across += 0.05;
            }
            width += across;
        }
        width
    }

    #[test]
    fn the_grid_is_481_by_401_finite_samples_over_480_by_400_metres() {
        let terrain = built();
        assert_eq!((COLUMNS, ROWS), (481, 401));
        assert_eq!((WIDTH, DEPTH), (480.0, 400.0));
        assert_eq!(terrain.heights().len(), 481 * 401);
        assert!(terrain.heights().iter().all(|h| h.is_finite()));
        let (low, high) = terrain
            .heights()
            .iter()
            .fold((f32::MAX, f32::MIN), |(l, h), &v| (l.min(v), h.max(v)));
        assert!(low > -10.0 && high < 45.0, "heights from {low} to {high}");
        assert_eq!(terrain.sample(7, 3), terrain.heights()[3 * COLUMNS + 7]);
    }

    #[test]
    fn the_height_is_the_sample_at_a_sample_and_the_diagonal_runs_from_the_min_corner_to_the_max_one()
     {
        let terrain = built();
        for (ix, iz) in [
            (0, 0),
            (255, 325),
            (480, 400),
            (100, 17),
            (480, 0),
            (0, 400),
        ] {
            assert_eq!(terrain.height(ix as f32, iz as f32), terrain.sample(ix, iz));
        }
        // The two triangles of the cell (ix, iz), as a mesh with the same split draws them:
        // (min x, min z), (max x, min z), (max x, max z) and (min x, min z), (max x, max z),
        // (min x, max z).
        let mut twisted = 0;
        for k in 0..400 {
            let (ix, iz) = ((k * 37) % 479 + 1, (k * 53) % 399 + 1);
            let (h00, h10) = (terrain.sample(ix, iz), terrain.sample(ix + 1, iz));
            let (h01, h11) = (terrain.sample(ix, iz + 1), terrain.sample(ix + 1, iz + 1));
            for (fx, fz) in [
                (0.75, 0.25),
                (0.25, 0.75),
                (0.5, 0.5),
                (0.9, 0.1),
                (0.1, 0.4),
            ] {
                let expected = if fx >= fz {
                    h00 * (1.0 - fx) + h10 * (fx - fz) + h11 * fz
                } else {
                    h00 * (1.0 - fz) + h01 * (fz - fx) + h11 * fx
                };
                let at = terrain.height(ix as f32 + fx, iz as f32 + fz);
                assert!(
                    (at - expected).abs() < 1e-3,
                    "cell ({ix}, {iz}) at ({fx}, {fz}): {at} against {expected}"
                );
            }
            // On the diagonal both triangles agree, and its middle is the mean of the diagonal's ends.
            let middle = terrain.height(ix as f32 + 0.5, iz as f32 + 0.5);
            assert!((middle - (h00 + h11) / 2.0).abs() < 1e-3);
            if (middle - (h10 + h01) / 2.0).abs() > 1e-3 {
                twisted += 1;
            }
        }
        assert!(
            twisted > 100,
            "the ground is not planar in its cells, so the split matters: {twisted}"
        );
    }

    #[test]
    fn the_height_is_held_inside_the_terrain_and_continuous() {
        let terrain = built();
        assert_eq!(terrain.height(-5.0, 10.0), terrain.height(0.0, 10.0));
        assert_eq!(terrain.height(500.0, 450.0), terrain.sample(480, 400));
        let mut steepest: f32 = 0.0;
        for k in 0..6000 {
            let (x, z) = (
                (k * 7919 % 4790) as f32 / 10.0 + 0.3,
                (k * 104_729 % 3990) as f32 / 10.0 + 0.2,
            );
            for (dx, dz) in [(0.01, 0.0), (0.0, 0.01), (0.007, 0.007)] {
                let step = terrain.height(x + dx, z + dz) - terrain.height(x, z);
                steepest = steepest.max(step.abs() / Vec2::new(dx, dz).length());
            }
        }
        assert!(steepest < 4.5, "a jump: {steepest} m per metre");
    }

    #[test]
    fn the_gradient_normal_and_slope_agree() {
        let flat = Terrain::from_fn(|_, _| 3.0);
        assert_eq!(flat.gradient(10.3, 20.7), Vec2::ZERO);
        assert_eq!(flat.normal(10.3, 20.7), Vec3::Y);
        assert_eq!(slope(&flat, 10.3, 20.7), 0.0);
        let east = Terrain::from_fn(|x, _| x);
        assert!((east.gradient(10.3, 20.7) - Vec2::new(1.0, 0.0)).length() < 1e-5);
        assert!((slope(&east, 10.3, 20.7) - std::f32::consts::FRAC_PI_4).abs() < 1e-5);
        assert!((east.normal(10.3, 20.7) - Vec3::new(-1.0, 1.0, 0.0).normalize()).length() < 1e-5);
        let south = Terrain::from_fn(|_, z| 2.0 * z);
        for (x, z) in [(10.3, 20.7), (10.7, 20.3)] {
            assert!(
                (south.gradient(x, z) - Vec2::new(0.0, 2.0)).length() < 1e-5,
                "both triangles"
            );
        }
        let terrain = built();
        for k in 0..500 {
            let (x, z) = (
                (k * 7919 % 4790) as f32 / 10.0 + 0.3,
                (k * 104_729 % 3990) as f32 / 10.0 + 0.2,
            );
            let (normal, angle) = (terrain.normal(x, z), slope(terrain, x, z));
            assert!((normal.length() - 1.0).abs() < 1e-5 && normal.y > 0.0);
            assert!((normal.y - angle.cos()).abs() < 1e-4);
        }
    }

    #[test]
    fn the_ravine_has_cliffs_that_rise_at_least_20_metres_at_60_degrees_or_more() {
        let (path, terrain) = (path::built(), built());
        for s in (0..=95).step_by(5) {
            let at = path.at(s as f32);
            for side in [-1.0f32, 1.0] {
                let floor = terrain.height(at.position.x, at.position.y);
                let mut rise: f32 = 0.0;
                let mut steepest: f32 = 0.0;
                let mut at_half = None;
                for step in 0..240 {
                    let p = at.offset(side * step as f32 * 0.25);
                    let up = terrain.height(p.x, p.y) - floor;
                    rise = rise.max(up);
                    steepest = steepest.max(slope(terrain, p.x, p.y));
                    if at_half.is_none() && up >= 10.0 {
                        at_half = Some(slope(terrain, p.x, p.y));
                    }
                }
                assert!(
                    rise >= 20.0,
                    "s = {s}, side {side}: the cliff rises {rise} m"
                );
                let slope = at_half
                    .expect("the wall reaches half its height")
                    .to_degrees();
                assert!(
                    slope >= 60.0,
                    "s = {s}, side {side}: {slope} degrees half way up"
                );
                assert!(steepest.to_degrees() < 85.0, "a wall, not an overhang");
            }
        }
    }

    #[test]
    fn the_ravine_floor_is_14_to_22_wide_and_the_cleft_narrows_then_opens_into_the_forest() {
        let (path, terrain) = (path::built(), built());
        for s in (0..=90).step_by(6) {
            // The pockets that hold the worms and the doorway's notch are recesses off the floor,
            // not part of it.
            let in_a_pocket = CLEARINGS
                .iter()
                .any(|c| c.spot.s < 95.0 && (c.spot.s - s as f32).abs() < c.radius + 1.0)
                || (s as f32 - DOORWAY_S).abs() < 6.0;
            if in_a_pocket {
                continue;
            }
            let width = width_at(path, terrain, s as f32, 1.0);
            assert!((14.0..=22.0).contains(&width), "{width} m wide at {s} m");
        }
        let cleft = width_at(path, terrain, CLEFT_S, 1.0);
        assert!(cleft < 10.0, "the cleft is {cleft} m wide");
        assert!(
            cleft < width_at(path, terrain, 80.0, 1.0) * 0.7,
            "it narrows"
        );
        assert!(
            width_at(path, terrain, 140.0, 1.0) > cleft * 1.3,
            "and opens into the forest"
        );
        // The narrowest place is the cleft's.
        let narrowest = (90..=125)
            .map(|s| (s, width_at(path, terrain, s as f32, 1.0)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap();
        assert!(
            (narrowest.0 as f32 - CLEFT_S).abs() <= 3.0,
            "narrowest at {}",
            narrowest.0
        );
    }

    /// The walls of the doorway's notch rise 26 m over 3.5 m on the cliff's side, and as high as the
    /// spur between the notch and the lane allows on the other: steeper than the ravine's own, and
    /// still not an overhang; its floor is level, and the fence is kept, since no wall of it has
    /// a band narrower than half a metre over 55 degrees.
    #[test]
    fn the_notch_has_a_level_floor_and_steep_walls_that_are_not_overhangs() {
        use crate::world::layout::{NOTCH_HALF, NOTCH_TO};
        let (path, terrain) = (path::built(), built());
        let notch = Walkable::new(path).doorway();
        let at = |u: f32, v: f32| notch.to_world(u, v);
        let floor = terrain.height(at(3.0, 0.0).x, at(3.0, 0.0).y);
        for u in [2.2, 3.5, 5.0, NOTCH_TO - 0.5] {
            for v in [-3.0, -1.5, 0.0, 1.5, 3.0] {
                let p = at(u, v);
                let off = terrain.height(p.x, p.y) - floor;
                assert!(
                    off.abs() < 0.4,
                    "the floor is {off} m off level at u {u}, v {v}"
                );
            }
        }
        for u in [3.5, 5.0, NOTCH_TO - 0.5] {
            for side in [-1.0f32, 1.0] {
                let (mut steepest, mut band, mut rise) = (0.0f32, 0.0f32, f32::MIN);
                let mut out = 0.0;
                while out < 12.0 {
                    let p = at(u, side * (NOTCH_HALF + out));
                    steepest = steepest.max(slope(terrain, p.x, p.y));
                    if slope(terrain, p.x, p.y).to_degrees() > 55.0 {
                        band += 0.05;
                    }
                    rise = rise.max(terrain.height(p.x, p.y) - floor);
                    out += 0.05;
                }
                assert!(rise > 8.0, "u {u}, side {side}: the wall rises {rise} m");
                assert!(
                    band >= 0.5,
                    "u {u}, side {side}: a band of {band} m over 55 degrees"
                );
                assert!(
                    steepest.to_degrees() < 85.0,
                    "u {u}, side {side}: {} degrees",
                    steepest.to_degrees()
                );
            }
        }
    }

    /// Every triangle of the ground within 20 m of the notch's origin is under 85 degrees.
    #[test]
    fn no_triangle_round_the_notch_is_an_overhang() {
        let (path, terrain) = (path::built(), built());
        let origin = Walkable::new(path).doorway().origin;
        let steepest = (-20..=20)
            .flat_map(|dx| (-20..=20).map(move |dz| (dx, dz)))
            .map(|(dx, dz)| {
                let (x, z) = (origin.x + dx as f32 + 0.25, origin.y + dz as f32 + 0.25);
                slope(terrain, x, z).max(slope(terrain, x + 0.5, z + 0.5))
            })
            .fold(0.0f32, f32::max);
        assert!(
            steepest.to_degrees() < 85.0,
            "{} degrees",
            steepest.to_degrees()
        );
    }

    #[test]
    fn the_floor_is_never_dead_flat_but_always_walkable() {
        let (path, terrain) = (path::built(), built());
        let walkable = Walkable::new(path);
        // Over the middle of the ravine's floor and the forest's lane, away from the walls.
        let (mut fine, mut coarse, mut count) = (0.0, 0.0, 0);
        let mut steepest: f32 = 0.0;
        for s in (4..=330).step_by(2) {
            let at = path.at(s as f32);
            for lateral in [-2.0f32, 0.0, 2.0] {
                let p = at.offset(lateral);
                if walkable.sd_at(path, p) > -3.0 || s > 300 {
                    continue;
                }
                let along = at.forward;
                let h = |q: Vec2| terrain.height(q.x, q.y);
                fine += (h(p + along) - h(p)).abs();
                coarse += (h(p + along * 10.0) - h(p)).abs();
                steepest = steepest.max(slope(terrain, p.x, p.y));
                count += 1;
            }
        }
        let (fine, coarse) = (fine / count as f32, coarse / count as f32);
        assert!(count > 300);
        assert!(fine > 0.01, "the floor varies from metre to metre: {fine}");
        assert!(coarse > 0.1, "and from ten metres to ten: {coarse}");
        assert!(
            steepest.to_degrees() < 25.0,
            "yet it is a floor: {} degrees",
            steepest.to_degrees()
        );
    }

    /// The walk module says the floors are gentle and the walls steep: both are held here, at the
    /// place that makes them true (the terrain), and not only by the routes that happen to work.
    #[test]
    fn a_metre_inside_the_edge_every_triangle_of_the_ground_is_under_10_degrees() {
        let (path, terrain) = (path::built(), built());
        let walkable = Walkable::new(path);
        let (mut steepest, mut inside) = (0.0f32, 0);
        for iz in 0..CELLS_Z {
            for ix in 0..CELLS_X {
                // The slope is the same over a whole triangle, so its middle stands for it.
                for (fx, fz) in [(2.0 / 3.0, 1.0 / 3.0), (1.0 / 3.0, 2.0 / 3.0)] {
                    let p = Vec2::new(ix as f32 + fx, iz as f32 + fz);
                    if walkable.sd_at(path, p) >= -1.0 {
                        continue;
                    }
                    steepest = steepest.max(slope(terrain, p.x, p.y));
                    inside += 1;
                }
            }
        }
        assert!(inside > 10_000, "{inside} triangles inside the edge");
        assert!(
            steepest.to_degrees() < 10.0,
            "the floor rises {} degrees somewhere",
            steepest.to_degrees()
        );
    }

    /// The walls are the level's only fence (see the module's text): at every tenth metre of the
    /// path, on both sides, there is a stretch of at least half a metre across that rises over 55
    /// degrees, well past the 45 that a walker climbs.
    #[test]
    fn every_wall_holds_a_band_over_55_degrees_at_least_half_a_metre_wide() {
        let (path, terrain) = (path::built(), built());
        let walkable = Walkable::new(path);
        let mut narrowest = (f32::MAX, 0, Side::Left);
        for s in (0..=330).step_by(10) {
            let at = path.at(s as f32);
            for side in [Side::Left, Side::Right] {
                let edge = walkable.edge(path, s as f32, side);
                let (mut run, mut widest) = (0.0f32, 0.0f32);
                for step in 0..400 {
                    let across = edge + step as f32 * 0.05;
                    let p = at.offset(across * side.sign());
                    if slope(terrain, p.x, p.y).to_degrees() > 55.0 {
                        run += 0.05;
                        widest = widest.max(run);
                    } else {
                        run = 0.0;
                    }
                }
                assert!(
                    widest >= 0.5,
                    "s = {s}, {side:?}: the steepest stretch is {widest} m wide"
                );
                if widest < narrowest.0 {
                    narrowest = (widest, s, side);
                }
            }
        }
        eprintln!(
            "measured: the narrowest band is {} m, at s = {}, {:?}",
            narrowest.0, narrowest.1, narrowest.2
        );
    }

    /// The rows are made on as many threads as the machine has: the bytes must be those of one
    /// thread on any machine, so a world is the same on every one.
    #[test]
    fn the_terrain_is_the_same_bits_on_any_number_of_threads() {
        let path = path::built();
        let walkable = Walkable::new(path);
        let reference = built();
        for threads in [1, 3, 7, 16] {
            let other = Terrain::build_with(path, &walkable, threads);
            let differing = reference
                .heights()
                .iter()
                .zip(other.heights())
                .filter(|(a, b)| a.to_bits() != b.to_bits())
                .count();
            assert_eq!(differing, 0, "{threads} threads: samples with other bits");
        }
    }

    #[test]
    fn the_red_patch_is_on_the_ravine_floor_near_the_wake_up() {
        let (path, terrain) = (path::built(), built());
        let walkable = Walkable::new(path);
        let start = path.at(0.0).position;
        assert!((RED_PATCH_CENTRE - start).length() < 20.0);
        assert!(
            walkable.sd_at(path, RED_PATCH_CENTRE) < -2.0,
            "on the walkable ground"
        );
        const { assert!(RED_PATCH_RADIUS > 2.0 && RED_PATCH_RADIUS < 10.0) };
        assert!(
            terrain
                .height(RED_PATCH_CENTRE.x, RED_PATCH_CENTRE.y)
                .is_finite()
        );
    }
}
