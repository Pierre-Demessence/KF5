//! Seeded 2D noise, made only of integer hashing and the float operations that every machine rounds
//! the same way (`+ - * /`, `floor`, `abs`, `sqrt`): no `sin`, `cos`, `powf` or `exp`, whose last
//! bits differ between math libraries, so the same seed draws the same bytes everywhere. Pure: no
//! GPU, no clock, no global state.
//!
//! Two families share the hash and the interpolation:
//!
//! - [`tiled`] wraps its lattice after a whole number of cells (its [`Period`]), so a picture of
//!   exactly that many cells repeats with no seam. Textures are made from it.
//! - [`plane`] never wraps: it is the infinite plane, for the terrain's heights, the scatter masks
//!   and the baked shading.
//!
//! Coordinates are in lattice cells (one cell is the distance between two lattice points). A
//! function returns an `f32` from 0 to 1 unless its documentation says otherwise. A `seed` picks
//! one of 2^32 independent noises; two seeds, or two coordinates of the lattice, are unrelated.

use std::f32::consts::FRAC_1_SQRT_2;

/// Scrambles the bits of `x`: a multiply-xorshift (the "lowbias32" of Chris Wellons) in which each
/// input bit flips each output bit with a chance close to one half.
pub const fn scramble(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ (x >> 16)
}

/// The hash of the lattice point `(x, y)` under `seed`. Scatter, jitter and tone all start here:
/// `unit(hash(seed, x, y))` is a number from 0 up to, not including, 1 that belongs to that point.
pub const fn hash(seed: u32, x: i32, y: i32) -> u32 {
    let h = scramble(seed ^ (x as u32).wrapping_mul(0x9e37_79b1));
    scramble(h ^ (y as u32).wrapping_mul(0x85eb_ca77))
}

/// A hash as a number from 0 up to, not including, 1. It keeps 24 bits, so every value is exact.
pub fn unit(h: u32) -> f32 {
    (h >> 8) as f32 * (1.0 / 16_777_216.0)
}

/// How many lattice cells a tiled picture spans across (`x`) and down (`y`) before it repeats.
/// Both are at least 1, and only [`Period::new`] and the conversions that go through it make one:
/// a `u32` stands for a square period and a `(u32, u32)` for `(x, y)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Period {
    x: u32,
    y: u32,
}

impl Period {
    /// A period of 0 cells means "never wraps", which only [`plane`] uses; it has no public way
    /// in, so a tiled function never meets it.
    const PLANE: Period = Period { x: 0, y: 0 };

    /// `x` cells across and `y` down. Panics when either is 0.
    pub fn new(x: u32, y: u32) -> Self {
        assert!(
            x >= 1 && y >= 1,
            "a period is at least one cell each way: {x} x {y}"
        );
        Period { x, y }
    }

    /// The cells across.
    pub fn x(self) -> u32 {
        self.x
    }

    /// The cells down.
    pub fn y(self) -> u32 {
        self.y
    }
}

impl From<u32> for Period {
    fn from(cells: u32) -> Self {
        Period::new(cells, cells)
    }
}

impl From<(u32, u32)> for Period {
    fn from((x, y): (u32, u32)) -> Self {
        Period::new(x, y)
    }
}

/// The most octaves a fractal sums: each doubles the frequency and the period, and 2^12 cells of
/// the finest octave still fit a `u32` period of any texture.
const MAX_OCTAVES: u32 = 12;

/// Added to the seed of each octave, so the octaves are unrelated to one another.
const OCTAVE_SEED_STEP: u32 = 0x632b_e5ab;

/// Unit vectors every 22.5 degrees, from east and turning toward `y`; a gradient noise picks one
/// per lattice point. A table keeps trigonometry out of the noise, and the leaf card of
/// `textures.rs` lays its leaves along the first eight (the axes from 0 to 157.5 degrees).
pub(crate) const GRADIENTS: [[f32; 2]; 16] = [
    [1.0, 0.0],
    [0.923_879_5, 0.382_683_43],
    [FRAC_1_SQRT_2, FRAC_1_SQRT_2],
    [0.382_683_43, 0.923_879_5],
    [0.0, 1.0],
    [-0.382_683_43, 0.923_879_5],
    [-FRAC_1_SQRT_2, FRAC_1_SQRT_2],
    [-0.923_879_5, 0.382_683_43],
    [-1.0, 0.0],
    [-0.923_879_5, -0.382_683_43],
    [-FRAC_1_SQRT_2, -FRAC_1_SQRT_2],
    [-0.382_683_43, -0.923_879_5],
    [0.0, -1.0],
    [0.382_683_43, -0.923_879_5],
    [FRAC_1_SQRT_2, -FRAC_1_SQRT_2],
    [0.923_879_5, -0.382_683_43],
];

/// `a` to `b` as `t` goes 0 to 1.
pub(crate) fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// The quintic ease of Perlin's improved noise: 0 at 0, 1 at 1, flat at both ends, so the noise
/// has no creases at the lattice.
fn fade(t: f32) -> f32 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

/// Wraps a lattice index into `0..period`; a period of 0 never wraps.
fn wrap(i: i32, period: u32) -> i32 {
    if period == 0 {
        i
    } else {
        i.rem_euclid(period as i32)
    }
}

fn lattice(seed: u32, ix: i32, iy: i32, period: Period) -> u32 {
    hash(seed, wrap(ix, period.x), wrap(iy, period.y))
}

fn value_at(seed: u32, x: f32, y: f32, period: Period) -> f32 {
    let (fx, fy) = (x.floor(), y.floor());
    let (ix, iy) = (fx as i32, fy as i32);
    let (u, v) = (fade(x - fx), fade(y - fy));
    let corner = |dx, dy| unit(lattice(seed, ix + dx, iy + dy, period));
    lerp(
        lerp(corner(0, 0), corner(1, 0), u),
        lerp(corner(0, 1), corner(1, 1), u),
        v,
    )
}

fn gradient_at(seed: u32, x: f32, y: f32, period: Period) -> f32 {
    let (fx, fy) = (x.floor(), y.floor());
    let (ix, iy) = (fx as i32, fy as i32);
    let (tx, ty) = (x - fx, y - fy);
    let corner = |dx: i32, dy: i32| {
        let g = GRADIENTS[(lattice(seed, ix + dx, iy + dy, period) >> 28) as usize];
        g[0] * (tx - dx as f32) + g[1] * (ty - dy as f32)
    };
    let (u, v) = (fade(tx), fade(ty));
    let n = lerp(
        lerp(corner(0, 0), corner(1, 0), u),
        lerp(corner(0, 1), corner(1, 1), u),
        v,
    );
    // Unit gradients bound the noise by one over the square root of 2.
    (0.5 + n * FRAC_1_SQRT_2).clamp(0.0, 1.0)
}

/// Sums `octaves` layers of `layer`, each with twice the frequency (and so twice the period) and
/// `gain` times the weight of the one before, and divides by the weights: the result stays in the
/// layer's range. Each octave has its own seed and a shifted origin, so the lattice points of the
/// octaves never line up.
fn sum_octaves(
    seed: u32,
    x: f32,
    y: f32,
    period: Period,
    octaves: u32,
    gain: f32,
    layer: fn(u32, f32, f32, Period) -> f32,
) -> f32 {
    assert!(
        (1..=MAX_OCTAVES).contains(&octaves),
        "octaves are 1 to {MAX_OCTAVES}, got {octaves}"
    );
    let (mut sum, mut total, mut weight) = (0.0, 0.0, 1.0);
    for octave in 0..octaves {
        let seed = seed.wrapping_add(octave.wrapping_mul(OCTAVE_SEED_STEP));
        let scale = 1u32 << octave;
        let frequency = scale as f32;
        let shift = unit(scramble(seed ^ 0x6a09_e667)) * 64.0;
        let period = Period {
            x: period.x * scale,
            y: period.y * scale,
        };
        sum += weight * layer(seed, x * frequency + shift, y * frequency + shift, period);
        total += weight;
        weight *= gain;
    }
    sum / total
}

fn ridge_at(seed: u32, x: f32, y: f32, period: Period) -> f32 {
    let ridge = 1.0 - (gradient_at(seed, x, y, period) * 2.0 - 1.0).abs();
    ridge * ridge
}

/// The nearest two feature points of a cellular noise.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    /// The distance to the nearest feature point, in lattice cells: 0 on a point, about 0.5 on
    /// average, and 1.0 or a little more at most.
    pub f1: f32,
    /// The distance to the second nearest.
    pub f2: f32,
    /// The hash of the nearest point's lattice cell: the same for every position nearest to that
    /// point, so `unit(id)` gives each cell a tone of its own.
    pub id: u32,
}

impl Cell {
    /// `f2 - f1`: 0 on the line between two cells and growing toward the middle of each, so
    /// `1 - edge` draws cell borders. Between 0 and about 1.
    pub fn edge(&self) -> f32 {
        self.f2 - self.f1
    }
}

fn cellular_at(seed: u32, x: f32, y: f32, period: Period) -> Cell {
    let (ix, iy) = (x.floor() as i32, y.floor() as i32);
    let (mut f1, mut f2, mut id) = (f32::MAX, f32::MAX, 0);
    for dy in -1..=1 {
        for dx in -1..=1 {
            let (cx, cy) = (ix + dx, iy + dy);
            let h = lattice(seed, cx, cy, period);
            // The point lies in its cell; the cell's index is unwrapped so it sits where it was met.
            let px = cx as f32 + unit(h) - x;
            let py = cy as f32 + unit(scramble(h ^ 0xa511_e9b3)) - y;
            let d = px * px + py * py;
            if d < f1 {
                f2 = f1;
                f1 = d;
                id = h;
            } else if d < f2 {
                f2 = d;
            }
        }
    }
    Cell {
        f1: f1.sqrt(),
        f2: f2.sqrt(),
        id,
    }
}

/// Noise that repeats: after `period` lattice cells across and down the lattice wraps, so every
/// function here has the value at `(x + period.x(), y)` and at `(x, y + period.y())` that it has at
/// `(x, y)`. A fractal doubles the period with each octave, so it repeats too. To paint a texture
/// of `period` cells, map its width to `0..period.x()` and its height to `0..period.y()`.
pub mod tiled {
    use super::{Cell, Period, cellular_at, gradient_at, ridge_at, sum_octaves, value_at};

    /// Value noise: random values at the lattice points, eased between them. Blotchy, with a
    /// slight grid look. Never reaches exactly 0 or 1.
    pub fn value(seed: u32, x: f32, y: f32, period: impl Into<Period>) -> f32 {
        value_at(seed, x, y, period.into())
    }

    /// Gradient (Perlin) noise: smooth, with no grid look; 0.5 at every lattice point and rarely
    /// below 0.2 or above 0.8.
    pub fn gradient(seed: u32, x: f32, y: f32, period: impl Into<Period>) -> f32 {
        gradient_at(seed, x, y, period.into())
    }

    /// Fractal Brownian motion: `octaves` (1 to 12) layers of gradient noise, each with twice the
    /// frequency and `gain` times the weight of the one before (0.5 is the usual). Large soft
    /// shapes with finer detail on them; it clusters near 0.5, so stretch it before using its
    /// whole range.
    pub fn fractal(
        seed: u32,
        x: f32,
        y: f32,
        period: impl Into<Period>,
        octaves: u32,
        gain: f32,
    ) -> f32 {
        sum_octaves(seed, x, y, period.into(), octaves, gain, gradient_at)
    }

    /// Ridged noise: like [`fractal`] but each octave is folded at its middle, so thin bright
    /// ridges run where the plain noise crosses 0.5 and the rest is darker. `1 - ridged` gives
    /// cracks.
    pub fn ridged(
        seed: u32,
        x: f32,
        y: f32,
        period: impl Into<Period>,
        octaves: u32,
        gain: f32,
    ) -> f32 {
        sum_octaves(seed, x, y, period.into(), octaves, gain, ridge_at)
    }

    /// Cellular (Worley) noise: one jittered feature point per lattice cell, and for a position
    /// the distances to its nearest two and the identity of the nearest. Not limited to 0 to 1:
    /// see [`Cell`].
    pub fn cellular(seed: u32, x: f32, y: f32, period: impl Into<Period>) -> Cell {
        cellular_at(seed, x, y, period.into())
    }

    /// The position `(x, y)` pushed by a fractal noise of its own by up to `amount` lattice
    /// cells each way. Feed the result to any function of this module to warp its shapes into
    /// swirls and wisps; the warp repeats with the same period, so the result still tiles.
    pub fn warp(seed: u32, x: f32, y: f32, period: impl Into<Period>, amount: f32) -> (f32, f32) {
        let period = period.into();
        let dx = sum_octaves(seed ^ 0x517c_c1b7, x, y, period, 3, 0.5, gradient_at) - 0.5;
        let dy = sum_octaves(seed ^ 0x2545_f491, x, y, period, 3, 0.5, gradient_at) - 0.5;
        (x + 2.0 * amount * dx, y + 2.0 * amount * dy)
    }

    /// Domain-warped fractal noise: [`fractal`] read at the position [`warp`] gives. With an
    /// `amount` of 1 or 2 the shapes flow like smoke or water-worn stone.
    pub fn warped(
        seed: u32,
        x: f32,
        y: f32,
        period: impl Into<Period>,
        octaves: u32,
        gain: f32,
        amount: f32,
    ) -> f32 {
        let period = period.into();
        let (wx, wy) = warp(seed ^ 0x1f83_d9ab, x, y, period, amount);
        fractal(seed, wx, wy, period, octaves, gain)
    }
}

/// Noise on the infinite plane: it never repeats, so it serves the terrain's heights, the scatter
/// masks and the baked shading, whose coordinates are metres times a frequency. Precision holds
/// to about 2^12 cells from the origin at the finest octave.
pub mod plane {
    use super::{Period, gradient_at, sum_octaves, value_at};

    /// Value noise (see [`super::tiled::value`]).
    pub fn value(seed: u32, x: f32, y: f32) -> f32 {
        value_at(seed, x, y, Period::PLANE)
    }

    /// Gradient noise (see [`super::tiled::gradient`]).
    pub fn gradient(seed: u32, x: f32, y: f32) -> f32 {
        gradient_at(seed, x, y, Period::PLANE)
    }

    /// Fractal noise of `octaves` (1 to 12) layers of gradient noise (see
    /// [`super::tiled::fractal`]).
    pub fn fractal(seed: u32, x: f32, y: f32, octaves: u32, gain: f32) -> f32 {
        sum_octaves(seed, x, y, Period::PLANE, octaves, gain, gradient_at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sample positions that cross lattice lines, with negative coordinates and fractions, and
    /// the lattice points themselves.
    fn positions() -> Vec<(f32, f32)> {
        let mut points = Vec::new();
        for i in -20..60 {
            for j in -20..60 {
                points.push((i as f32 * 0.37 + 0.11, j as f32 * 0.53 - 0.07));
            }
        }
        points.extend([(0.0, 0.0), (1.0, 1.0), (-1.0, -1.0), (12.0, -7.0)]);
        points
    }

    /// Every tiled function as a closure of `(seed, x, y, period)`.
    type TiledFn = fn(u32, f32, f32, Period) -> f32;

    fn tiled_functions() -> Vec<(&'static str, TiledFn)> {
        vec![
            ("value", |s, x, y, p| tiled::value(s, x, y, p)),
            ("gradient", |s, x, y, p| tiled::gradient(s, x, y, p)),
            ("fractal", |s, x, y, p| tiled::fractal(s, x, y, p, 4, 0.5)),
            ("ridged", |s, x, y, p| tiled::ridged(s, x, y, p, 3, 0.55)),
            ("cellular f1", |s, x, y, p| {
                tiled::cellular(s, x, y, p).f1.clamp(0.0, 1.0)
            }),
            ("cellular edge", |s, x, y, p| {
                tiled::cellular(s, x, y, p).edge().clamp(0.0, 1.0)
            }),
            ("warped", |s, x, y, p| {
                tiled::warped(s, x, y, p, 3, 0.5, 1.5)
            }),
        ]
    }

    #[test]
    fn the_hash_is_deterministic_and_matches_its_known_values() {
        assert_eq!(hash(1, 2, 3), hash(1, 2, 3));
        // Changing the hash changes every texture: these values are the guard. They were
        // computed apart from this code, by the same published recipe written in Python.
        assert_eq!(scramble(0), 0);
        assert_eq!(scramble(1), 0x6889_90c0);
        assert_eq!(hash(1, 0, 0), 0x58f5_4975);
        assert_eq!(hash(1, 2, 3), 0xd782_3a91);
        assert_eq!(hash(7, -1, 5), 0x116e_6fc3, "a negative coordinate wraps");
    }

    #[test]
    fn the_hash_tells_seeds_and_coordinates_apart() {
        let mut seen = std::collections::HashSet::new();
        for seed in 0..4 {
            for x in -8..8 {
                for y in -8..8 {
                    assert!(seen.insert(hash(seed, x, y)), "collision at {seed} {x} {y}");
                }
            }
        }
        assert_ne!(hash(1, 2, 3), hash(1, 3, 2), "x and y are not symmetric");
    }

    #[test]
    fn units_lie_from_0_to_below_1_and_are_balanced() {
        assert_eq!(unit(0), 0.0);
        assert!(unit(u32::MAX) < 1.0);
        let mut sum = 0.0;
        let mut high_bits = [0u32; 8];
        let count = 40_000;
        for i in 0..count {
            let u = unit(hash(9, i % 200, i / 200));
            assert!((0.0..1.0).contains(&u));
            sum += f64::from(u);
            high_bits[(u * 8.0) as usize] += 1;
        }
        let mean = sum / f64::from(count);
        assert!((mean - 0.5).abs() < 0.01, "mean {mean}");
        for (bucket, n) in high_bits.iter().enumerate() {
            let share = f64::from(*n) / f64::from(count);
            assert!((share - 0.125).abs() < 0.01, "bucket {bucket}: {share}");
        }
    }

    #[test]
    fn tiled_noise_stays_in_range_and_is_never_nan() {
        for (name, f) in tiled_functions() {
            for period in [Period::from(1), Period::from(5), Period::new(7, 3)] {
                for (x, y) in positions() {
                    let v = f(5, x, y, period);
                    assert!((0.0..=1.0).contains(&v), "{name} at {x} {y}: {v}");
                }
            }
        }
    }

    #[test]
    fn cells_have_ordered_distances() {
        for (x, y) in positions() {
            let c = tiled::cellular(4, x, y, 6);
            assert!(c.f1.is_finite() && c.f2.is_finite());
            assert!(0.0 <= c.f1 && c.f1 <= c.f2, "{x} {y}: {c:?}");
            assert!(c.f1 < 1.5 && c.f2 < 2.5, "{x} {y}: {c:?}");
            assert!(c.edge() >= 0.0);
        }
    }

    #[test]
    fn tiled_noise_repeats_after_its_period() {
        for (name, f) in tiled_functions() {
            for period in [Period::from(4), Period::from(9), Period::new(6, 2)] {
                let (px, py) = (period.x() as f32, period.y() as f32);
                for (x, y) in positions().into_iter().step_by(7) {
                    let here = f(3, x, y, period);
                    let across = f(3, x + px, y, period);
                    let down = f(3, x, y + py, period);
                    let both = f(3, x - px, y - py, period);
                    for (what, there) in [("x", across), ("y", down), ("both", both)] {
                        assert!(
                            (here - there).abs() < 1e-3,
                            "{name} {period:?} at {x} {y}: {here} against {there} ({what})"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn cell_identities_repeat_too() {
        let period = Period::new(5, 3);
        for (x, y) in positions().into_iter().step_by(11) {
            let a = tiled::cellular(8, x, y, period);
            let b = tiled::cellular(8, x + 5.0, y - 3.0, period);
            assert_eq!(a.id, b.id, "{x} {y}");
        }
    }

    #[test]
    fn a_warp_repeats_and_moves_the_position_by_at_most_its_amount() {
        let period = Period::new(4, 6);
        for (x, y) in positions().into_iter().step_by(13) {
            let (wx, wy) = tiled::warp(2, x, y, period, 1.5);
            assert!((wx - x).abs() <= 1.5 && (wy - y).abs() <= 1.5, "{x} {y}");
            let (ax, ay) = tiled::warp(2, x + 4.0, y + 6.0, period, 1.5);
            assert!((ax - 4.0 - wx).abs() < 1e-3 && (ay - 6.0 - wy).abs() < 1e-3);
        }
    }

    #[test]
    fn noise_is_deterministic_and_seeds_differ() {
        for (name, f) in tiled_functions() {
            let mut total = 0.0;
            let mut count = 0.0;
            for (x, y) in positions().into_iter().step_by(5) {
                assert_eq!(f(1, x, y, 8.into()), f(1, x, y, 8.into()), "{name}");
                total += (f(1, x, y, 8.into()) - f(2, x, y, 8.into())).abs();
                count += 1.0;
            }
            assert!(total / count > 0.04, "{name}: seeds 1 and 2 are alike");
        }
    }

    #[test]
    fn noise_is_continuous() {
        // A step of 0.001 cell moves a smooth noise by far less than a tenth.
        for (name, f) in tiled_functions() {
            if name.starts_with("cellular") {
                continue;
            }
            for (x, y) in positions().into_iter().step_by(9) {
                let step = (f(6, x + 0.001, y, 8.into()) - f(6, x, y, 8.into())).abs();
                assert!(step < 0.05, "{name} jumps by {step} at {x} {y}");
            }
        }
    }

    #[test]
    fn fractals_cluster_around_the_middle_and_the_octaves_add_detail() {
        let mut sum = 0.0;
        let mut count = 0.0;
        for (x, y) in positions() {
            sum += tiled::fractal(4, x, y, 12, 5, 0.5);
            count += 1.0;
        }
        let mean = sum / count;
        assert!((mean - 0.5).abs() < 0.04, "mean {mean}");

        // One octave is smooth at a small step; five octaves move more. A gain of 0.5 keeps
        // the slope of each octave equal, so a rough gain shows the added detail plainly.
        let roughness = |octaves| {
            let mut total = 0.0;
            for (x, y) in positions().into_iter().step_by(3) {
                total += (tiled::fractal(4, x + 0.05, y, 12, octaves, 0.8)
                    - tiled::fractal(4, x, y, 12, octaves, 0.8))
                .abs();
            }
            total
        };
        let (smooth, rough) = (roughness(1), roughness(5));
        assert!(rough > smooth * 1.5, "{smooth} against {rough}");
    }

    #[test]
    fn the_plane_stays_in_range_and_never_repeats() {
        for (x, y) in positions() {
            for v in [
                plane::value(7, x, y),
                plane::gradient(7, x, y),
                plane::fractal(7, x, y, 5, 0.5),
            ] {
                assert!((0.0..=1.0).contains(&v), "{x} {y}: {v}");
            }
        }
        // It does not repeat after any small whole number of cells.
        for shift in [4.0, 8.0, 12.0, 16.0, 64.0] {
            let mut different = 0;
            for (x, y) in positions().into_iter().step_by(17) {
                if (plane::fractal(7, x, y, 4, 0.5) - plane::fractal(7, x + shift, y, 4, 0.5)).abs()
                    > 0.01
                {
                    different += 1;
                }
            }
            assert!(different > 100, "shift {shift}: {different}");
        }
    }

    #[test]
    fn the_plane_is_deterministic_and_seeds_differ() {
        assert_eq!(
            plane::fractal(3, 1.5, 2.5, 4, 0.5),
            plane::fractal(3, 1.5, 2.5, 4, 0.5)
        );
        assert_ne!(plane::gradient(3, 1.5, 2.5), plane::gradient(4, 1.5, 2.5));
        assert_ne!(plane::value(3, 1.5, 2.5), plane::value(4, 1.5, 2.5));
    }

    #[test]
    fn the_plane_is_the_same_noise_as_a_tile_far_from_its_seam() {
        // With a period larger than the area looked at, a tile never wraps, so it equals the
        // plane: the two families are one noise, wrapped or not.
        for (x, y) in positions().into_iter().step_by(23) {
            if (0.0..60.0).contains(&x) && (0.0..60.0).contains(&y) {
                assert_eq!(tiled::value(5, x, y, 1000), plane::value(5, x, y));
                assert_eq!(tiled::gradient(5, x, y, 1000), plane::gradient(5, x, y));
            }
        }
    }

    #[test]
    fn some_noise_values_are_pinned_to_their_last_bit() {
        // The textures, the terrain and the scatter are bytes made from these functions, and every
        // machine must make the same ones: only exactly rounded float operations are used. These
        // five values were read from this code and are kept to the bit. A change of one of them
        // means the noise changed, on purpose, and every texture and the terrain change with it.
        let cell = tiled::cellular(5, 2.3, 7.7, 9);
        let pinned = [
            ("tiled::value", tiled::value(21, 3.25, 5.75, 8), 0x3e7a_6b18),
            (
                "tiled::fractal",
                tiled::fractal(11, 12.375, 1.625, (16, 8), 4, 0.5),
                0x3ef2_ca57,
            ),
            ("tiled::cellular f1", cell.f1, 0x3efa_727a),
            (
                "plane::gradient",
                plane::gradient(9, -3.4, 17.6),
                0x3e35_4aa8,
            ),
            (
                "plane::fractal",
                plane::fractal(4, 100.25, -50.5, 5, 0.55),
                0x3f0f_876e,
            ),
        ];
        for (name, value, bits) in pinned {
            assert_eq!(
                value.to_bits(),
                bits,
                "{name} is {value} ({:#010x}), pinned at {:#010x}",
                value.to_bits(),
                bits
            );
        }
    }

    #[test]
    fn a_period_keeps_its_sides_and_converts_from_one_number_or_two() {
        let period = Period::new(4, 6);
        assert_eq!((period.x(), period.y()), (4, 6));
        assert_eq!(Period::from(5), Period::new(5, 5));
        assert_eq!(Period::from((7, 2)), Period::new(7, 2));
    }

    #[test]
    #[should_panic(expected = "at least one cell")]
    fn a_period_with_a_side_of_zero_is_refused() {
        let _ = Period::new(3, 0);
    }

    #[test]
    #[should_panic(expected = "at least one cell")]
    fn a_pair_with_a_side_of_zero_is_refused_by_the_noise() {
        let _ = tiled::value(1, 0.0, 0.0, (0, 3));
    }

    #[test]
    #[should_panic(expected = "at least one cell")]
    fn a_period_of_zero_is_refused() {
        let _ = tiled::value(1, 0.0, 0.0, 0);
    }

    #[test]
    #[should_panic(expected = "octaves are 1 to 12")]
    fn too_many_octaves_are_refused() {
        let _ = tiled::fractal(1, 0.0, 0.0, 4, 13, 0.5);
    }

    #[test]
    #[should_panic(expected = "octaves are 1 to 12")]
    fn no_octave_is_refused() {
        let _ = plane::fractal(1, 0.0, 0.0, 0, 0.5);
    }
}
