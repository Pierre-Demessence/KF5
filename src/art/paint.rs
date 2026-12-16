//! The tools the texture recipes of `textures.rs` share: a [`Grid`] that turns a texel into noise
//! coordinates so a recipe cannot break the tiling, colour [`Ramp`]s, a wrap-around blur, the
//! bleeding of colour under the transparent part of a cut-out, the correction of the mean colour
//! and the dither that turns the float painting into bytes. Pure: no GPU.
//!
//! A painting is `SIZE` x `SIZE` colours in display values (D3: written as the screen shows them,
//! no sRGB step) held as floats, so nothing is lost before [`bake`] makes the bytes.

use super::noise::{self, Cell, Period, lerp, tiled};

/// Width and height of every tiling texture, in texels.
pub const SIZE: usize = 256;

/// A colour in display values, each channel from 0 to 255 but held as a float.
pub type Rgb = [f32; 3];

/// A painted tile: one colour per texel, row by row from the top, and for a cut-out the texels
/// that stay (the others are transparent).
pub struct Painting {
    pub colour: Vec<Rgb>,
    pub cover: Option<Vec<bool>>,
}

impl Painting {
    /// A tile with no transparent part.
    pub fn opaque(colour: Vec<Rgb>) -> Self {
        Self {
            colour,
            cover: None,
        }
    }

    /// A cut-out: `cover` says which texels are solid.
    pub fn cutout(colour: Vec<Rgb>, cover: Vec<bool>) -> Self {
        debug_assert_eq!(colour.len(), cover.len());
        Self {
            colour,
            cover: Some(cover),
        }
    }
}

/// Calls `f` with the position of each texel's centre, `u` across and `v` down, both from 0 up to,
/// not including, 1, and collects the results row by row.
pub fn texels<T>(mut f: impl FnMut(f32, f32) -> T) -> Vec<T> {
    let mut out = Vec::with_capacity(SIZE * SIZE);
    for y in 0..SIZE {
        let v = (y as f32 + 0.5) / SIZE as f32;
        for x in 0..SIZE {
            out.push(f((x as f32 + 0.5) / SIZE as f32, v));
        }
    }
    out
}

/// How the tile is cut into lattice cells for the tiled noise. Reading a noise through a grid
/// cannot break the tiling: the grid hands the noise a period that fits the tile.
#[derive(Clone, Copy, Debug)]
pub struct Grid {
    across: u32,
    down: u32,
    lean: i32,
}

impl Grid {
    /// `cells` lattice cells across the tile and as many down it. Fewer cells mean larger shapes.
    pub fn new(cells: u32) -> Self {
        Self::stretched(cells, cells)
    }

    /// `across` cells over the width and `down` over the height: shapes grow long along the
    /// direction that has fewer cells, so `stretched(24, 3)` draws vertical streaks.
    pub fn stretched(across: u32, down: u32) -> Self {
        assert!(across >= 1 && down >= 1);
        Self {
            across,
            down,
            lean: 0,
        }
    }

    /// Leans the lattice: the lines along which the noise stays alike run `lean` tile widths
    /// sideways over one tile height, so a stretched grid draws diagonal layers. A whole number,
    /// since the tile must still wrap.
    pub fn leaning(self, lean: i32) -> Self {
        Self { lean, ..self }
    }

    fn at(self, u: f32, v: f32) -> (f32, f32) {
        (
            (u + self.lean as f32 * v) * self.across as f32,
            v * self.down as f32,
        )
    }

    fn period(self) -> Period {
        (self.across, self.down).into()
    }

    /// [`tiled::value`] at the texel position `(u, v)`.
    pub fn value(self, seed: u32, u: f32, v: f32) -> f32 {
        let (x, y) = self.at(u, v);
        tiled::value(seed, x, y, self.period())
    }

    /// [`tiled::gradient`] at the texel position `(u, v)`.
    pub fn gradient(self, seed: u32, u: f32, v: f32) -> f32 {
        let (x, y) = self.at(u, v);
        tiled::gradient(seed, x, y, self.period())
    }

    /// [`tiled::fractal`] at the texel position `(u, v)`.
    pub fn fractal(self, seed: u32, u: f32, v: f32, octaves: u32, gain: f32) -> f32 {
        let (x, y) = self.at(u, v);
        tiled::fractal(seed, x, y, self.period(), octaves, gain)
    }

    /// [`tiled::ridged`] at the texel position `(u, v)`.
    pub fn ridged(self, seed: u32, u: f32, v: f32, octaves: u32, gain: f32) -> f32 {
        let (x, y) = self.at(u, v);
        tiled::ridged(seed, x, y, self.period(), octaves, gain)
    }

    /// [`tiled::cellular`] at the texel position `(u, v)`.
    pub fn cellular(self, seed: u32, u: f32, v: f32) -> Cell {
        let (x, y) = self.at(u, v);
        tiled::cellular(seed, x, y, self.period())
    }

    /// [`tiled::warped`] at the texel position `(u, v)`.
    pub fn warped(self, seed: u32, u: f32, v: f32, octaves: u32, amount: f32) -> f32 {
        let (x, y) = self.at(u, v);
        tiled::warped(seed, x, y, self.period(), octaves, 0.5, amount)
    }

    /// The texel position `(u, v)` pushed by up to `amount` cells of this grid each way
    /// ([`tiled::warp`]), as a position again. Read any other grid's noise there and its shapes
    /// wander; the push repeats with the tile, so the result still tiles.
    pub fn warp(self, seed: u32, u: f32, v: f32, amount: f32) -> (f32, f32) {
        let (x, y) = self.at(u, v);
        let (wx, wy) = tiled::warp(seed, x, y, self.period(), amount);
        (
            u + (wx - x) / self.across as f32,
            v + (wy - y) / self.down as f32,
        )
    }
}

/// 0 below `lo`, 1 above `hi`, and an S-shaped ramp between.
pub fn smoothstep(lo: f32, hi: f32, x: f32) -> f32 {
    let t = ((x - lo) / (hi - lo)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Spreads a noise that clusters near 0.5 over more of 0 to 1: `gain` times its distance from
/// the middle, kept inside 0 to 1.
pub fn stretch(v: f32, gain: f32) -> f32 {
    ((v - 0.5) * gain + 0.5).clamp(0.0, 1.0)
}

/// A colour written as `0xrrggbb`, in display values.
pub fn hex(rgb: u32) -> Rgb {
    [
        ((rgb >> 16) & 255) as f32,
        ((rgb >> 8) & 255) as f32,
        (rgb & 255) as f32,
    ]
}

/// `a` to `b` as `t` goes 0 to 1.
pub fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [
        lerp(a[0], b[0], t),
        lerp(a[1], b[1], t),
        lerp(a[2], b[2], t),
    ]
}

/// Colours at positions from 0 to 1, blended in a straight line between neighbours.
pub struct Ramp {
    stops: Vec<(f32, Rgb)>,
}

impl Ramp {
    /// `stops` are `(position, 0xrrggbb)` in rising order.
    pub fn new(stops: &[(f32, u32)]) -> Self {
        assert!(stops.len() >= 2 && stops.windows(2).all(|w| w[0].0 < w[1].0));
        Self {
            stops: stops.iter().map(|&(at, rgb)| (at, hex(rgb))).collect(),
        }
    }

    /// The colour at `t`; before the first stop it is the first colour, after the last the last.
    pub fn at(&self, t: f32) -> Rgb {
        let first = self.stops[0];
        if t <= first.0 {
            return first.1;
        }
        for pair in self.stops.windows(2) {
            let ((a, ca), (b, cb)) = (pair[0], pair[1]);
            if t <= b {
                return mix(ca, cb, (t - a) / (b - a));
            }
        }
        self.stops[self.stops.len() - 1].1
    }
}

/// One box blur of `radius` texels each side along rows (`stride` 1, `step` `SIZE`) or along
/// columns (`stride` `SIZE`, `step` 1), wrapping at the edges.
fn box_blur(source: &[Rgb], target: &mut [Rgb], radius: usize, stride: usize, step: usize) {
    let width = 2 * radius + 1;
    for line in 0..SIZE {
        for i in 0..SIZE {
            let mut sum = [0.0; 3];
            for d in 0..width {
                let j = (i + SIZE + d - radius) % SIZE;
                for (s, t) in sum.iter_mut().zip(source[line * step + j * stride]) {
                    *s += t;
                }
            }
            target[line * step + i * stride] = sum.map(|s| s / width as f32);
        }
    }
}

/// Blurs the tile with two box passes of `radius` texels each side along each axis (a triangle
/// kernel, close to a Gaussian of `radius` texels), wrapping at the edges so the tile still
/// repeats with no seam. `radius` 0 does nothing.
pub fn blur(colour: &mut [Rgb], radius: usize) {
    if radius == 0 {
        return;
    }
    let mut scratch = vec![[0.0; 3]; colour.len()];
    for (stride, step) in [(1, SIZE), (SIZE, 1)] {
        for _ in 0..2 {
            box_blur(colour, &mut scratch, radius, stride, step);
            colour.copy_from_slice(&scratch);
        }
    }
}

/// Gives every texel outside `cover` the colour of the nearest texel inside it (the average of
/// the nearest ring), wrapping at the edges. The colour under a transparent texel then matches the
/// solid part beside it, so filtering a cut-out never drags its edge toward black.
pub fn bleed(colour: &mut [Rgb], cover: &[bool]) {
    let mut known = cover.to_vec();
    if !known.iter().any(|&k| k) {
        return;
    }
    while known.iter().any(|&k| !k) {
        let before = colour.to_vec();
        let was_known = known.clone();
        for y in 0..SIZE {
            for x in 0..SIZE {
                if was_known[y * SIZE + x] {
                    continue;
                }
                let mut sum = [0.0; 3];
                let mut count = 0.0;
                for dy in [SIZE - 1, 0, 1] {
                    for dx in [SIZE - 1, 0, 1] {
                        let at = ((y + dy) % SIZE) * SIZE + (x + dx) % SIZE;
                        if was_known[at] {
                            for (s, t) in sum.iter_mut().zip(before[at]) {
                                *s += t;
                            }
                            count += 1.0;
                        }
                    }
                }
                if count > 0.0 {
                    colour[y * SIZE + x] = sum.map(|s| s / count);
                    known[y * SIZE + x] = true;
                }
            }
        }
    }
}

/// Scales each channel so that the mean over the texels `counted` marks equals `target`. Clamping
/// to 0 to 255 loses a little of the mean, so it repeats a few times.
fn fix_mean(colour: &mut [Rgb], counted: impl Fn(usize) -> bool, target: Rgb) {
    for _ in 0..6 {
        let mut sum = [0.0f64; 3];
        let mut count = 0.0f64;
        for (i, c) in colour.iter().enumerate() {
            if counted(i) {
                for (s, v) in sum.iter_mut().zip(c) {
                    *s += f64::from(*v);
                }
                count += 1.0;
            }
        }
        if count == 0.0 {
            return;
        }
        let mut worst = 0.0f64;
        let mut scale = [1.0f32; 3];
        for ch in 0..3 {
            let mean = sum[ch] / count;
            worst = worst.max((mean - f64::from(target[ch])).abs());
            if mean > 0.0 {
                scale[ch] = (f64::from(target[ch]) / mean) as f32;
            }
        }
        if worst < 0.02 {
            return;
        }
        for c in colour.iter_mut() {
            for ch in 0..3 {
                c[ch] = (c[ch] * scale[ch]).clamp(0.0, 255.0);
            }
        }
    }
}

/// Noise of a triangular spread, from -1 to 1 with a mean of 0, that belongs to texel `(x, y)`
/// of channel `channel`. Added before rounding it makes a smooth dark ramp step between levels in
/// a fine random pattern instead of in bands.
fn dither(seed: u32, channel: u32, x: usize, y: usize) -> f32 {
    let (x, y) = (x as i32, y as i32);
    let first = seed ^ (channel + 1).wrapping_mul(0x2545_f491);
    let second = seed ^ (channel + 1).wrapping_mul(0x1f83_d9ab);
    noise::unit(noise::hash(first, x, y)) + noise::unit(noise::hash(second, y, x)) - 1.0
}

/// Turns a painting into bytes (`Rgba8`, straight alpha, row by row from the top):
///
/// 1. a cut-out's colour is bled under its transparent part ([`bleed`]);
/// 2. the colours are blurred by `soften` texels, wrapping ([`blur`]);
/// 3. the mean colour of the solid texels is set to `palette`;
/// 4. a triangular dither of one level is added, and the colours are rounded.
///
/// A cut-out's alpha is 0 or 255, never blurred.
pub fn bake(painting: Painting, palette: [u8; 3], soften: usize, seed: u32) -> Vec<u8> {
    let Painting { mut colour, cover } = painting;
    if let Some(cover) = &cover {
        bleed(&mut colour, cover);
    }
    blur(&mut colour, soften);
    let target = palette.map(f32::from);
    match &cover {
        Some(cover) => fix_mean(&mut colour, |i| cover[i], target),
        None => fix_mean(&mut colour, |_| true, target),
    }
    let mut rgba = Vec::with_capacity(colour.len() * 4);
    for (i, c) in colour.iter().enumerate() {
        let (x, y) = (i % SIZE, i / SIZE);
        for (ch, value) in c.iter().enumerate() {
            let level = (value + dither(seed, ch as u32, x, y)).round();
            rgba.push(level.clamp(0.0, 255.0) as u8);
        }
        rgba.push(if cover.as_ref().is_none_or(|c| c[i]) {
            255
        } else {
            0
        });
    }
    rgba
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(colour: Rgb) -> Vec<Rgb> {
        vec![colour; SIZE * SIZE]
    }

    fn mean(colour: &[Rgb]) -> Rgb {
        let mut sum = [0.0f64; 3];
        for c in colour {
            for (s, v) in sum.iter_mut().zip(c) {
                *s += f64::from(*v);
            }
        }
        sum.map(|s| (s / colour.len() as f64) as f32)
    }

    #[test]
    fn texels_visit_the_centres_row_by_row() {
        let seen = texels(|u, v| (u, v));
        assert_eq!(seen.len(), SIZE * SIZE);
        assert_eq!(seen[0], (0.5 / 256.0, 0.5 / 256.0));
        assert_eq!(seen[1].0, 1.5 / 256.0);
        assert_eq!(seen[SIZE].1, 1.5 / 256.0);
        assert!(
            seen.iter()
                .all(|&(u, v)| u > 0.0 && u < 1.0 && v > 0.0 && v < 1.0)
        );
    }

    #[test]
    fn a_grid_wraps_at_the_tile_even_when_stretched_and_leaning() {
        for grid in [
            Grid::new(5),
            Grid::stretched(12, 3),
            Grid::stretched(10, 2).leaning(2),
            Grid::new(4).leaning(-1),
        ] {
            for (u, v) in [(0.1, 0.2), (0.77, 0.31), (0.5, 0.95)] {
                let here = grid.fractal(1, u, v, 3, 0.5);
                assert!(
                    (here - grid.fractal(1, u + 1.0, v, 3, 0.5)).abs() < 2e-3,
                    "{grid:?}"
                );
                assert!(
                    (here - grid.fractal(1, u, v + 1.0, 3, 0.5)).abs() < 2e-3,
                    "{grid:?}"
                );
                let cell = grid.cellular(2, u, v);
                assert_eq!(cell.id, grid.cellular(2, u, v + 1.0).id, "{grid:?}");
                assert_eq!(cell.id, grid.cellular(2, u + 1.0, v).id, "{grid:?}");
            }
        }
    }

    #[test]
    fn a_stretched_grid_makes_shapes_long_along_the_axis_with_fewer_cells() {
        let grid = Grid::stretched(24, 3);
        let (mut across, mut down) = (0.0, 0.0);
        for i in 0..200 {
            let (u, v) = (
                (i % 20) as f32 / 20.0 + 0.013,
                (i / 20) as f32 / 10.0 + 0.017,
            );
            let here = grid.gradient(3, u, v);
            across += (grid.gradient(3, u + 0.01, v) - here).abs();
            down += (grid.gradient(3, u, v + 0.01) - here).abs();
        }
        assert!(across > down * 3.0, "across {across}, down {down}");
    }

    #[test]
    fn a_ramp_blends_between_its_stops_and_holds_at_the_ends() {
        let ramp = Ramp::new(&[(0.0, 0x000000), (0.5, 0xff0000), (1.0, 0xffffff)]);
        assert_eq!(ramp.at(-3.0), [0.0, 0.0, 0.0]);
        assert_eq!(ramp.at(0.25), [127.5, 0.0, 0.0]);
        assert_eq!(ramp.at(0.5), [255.0, 0.0, 0.0]);
        assert_eq!(ramp.at(0.75), [255.0, 127.5, 127.5]);
        assert_eq!(ramp.at(9.0), [255.0, 255.0, 255.0]);
    }

    #[test]
    fn the_small_helpers_do_what_they_name() {
        // Single-precision floats keep seven digits, so the ramps are compared to six.
        let near = |a: f32, b: f32| (a - b).abs() < 1e-5;
        assert_eq!(hex(0x1c1e18), [28.0, 30.0, 24.0]);
        assert_eq!(smoothstep(0.2, 0.6, 0.0), 0.0);
        assert!(near(smoothstep(0.2, 0.6, 0.4), 0.5));
        assert_eq!(smoothstep(0.2, 0.6, 1.0), 1.0);
        assert_eq!(stretch(0.5, 4.0), 0.5);
        assert!(near(stretch(0.6, 4.0), 0.9));
        assert_eq!(stretch(0.9, 4.0), 1.0);
        assert_eq!(lerp(2.0, 4.0, 0.25), 2.5);
        assert_eq!(mix([0.0; 3], [10.0, 20.0, 30.0], 0.5), [5.0, 10.0, 15.0]);
    }

    #[test]
    fn a_blur_keeps_the_mean_wraps_at_the_edges_and_softens() {
        let mut colour = flat([10.0, 20.0, 30.0]);
        colour[0] = [250.0, 250.0, 250.0];
        let before = mean(&colour);
        blur(&mut colour, 2);
        let after = mean(&colour);
        for ch in 0..3 {
            assert!((before[ch] - after[ch]).abs() < 1e-3, "channel {ch}");
        }
        // The spot at the corner spread over its neighbours on the far edges too.
        assert!(colour[SIZE - 1][0] > 10.5, "{:?}", colour[SIZE - 1]);
        assert!(colour[(SIZE - 1) * SIZE][0] > 10.5);
        assert!(colour[0][0] < 250.0);
        // A flat tile stays flat.
        let mut still = flat([7.0, 8.0, 9.0]);
        blur(&mut still, 3);
        assert!(still.iter().all(|c| (c[0] - 7.0).abs() < 1e-4));
        // Radius 0 is the identity.
        let mut same = colour.clone();
        blur(&mut same, 0);
        assert_eq!(same, colour);
    }

    #[test]
    fn bleeding_fills_the_gap_with_the_colour_beside_it_across_the_edge() {
        let mut colour = flat([0.0; 3]);
        let mut cover = vec![false; SIZE * SIZE];
        // A solid band on the left edge, red at the top half and blue at the bottom half.
        for y in 0..SIZE {
            for x in 0..4 {
                colour[y * SIZE + x] = if y < SIZE / 2 {
                    [200.0, 0.0, 0.0]
                } else {
                    [0.0, 0.0, 200.0]
                };
                cover[y * SIZE + x] = true;
            }
        }
        bleed(&mut colour, &cover);
        assert_eq!(colour[10 * SIZE + 4], [200.0, 0.0, 0.0]);
        assert_eq!(colour[200 * SIZE + 6], [0.0, 0.0, 200.0]);
        // Across the wrap, the far right edge is next to the band.
        assert_eq!(colour[10 * SIZE + SIZE - 1], [200.0, 0.0, 0.0]);
        // Nothing stays black and covered texels are untouched.
        assert!(colour.iter().all(|c| c[0] + c[2] > 150.0));
        assert_eq!(colour[0], [200.0, 0.0, 0.0]);
    }

    #[test]
    fn bleeding_an_empty_cover_changes_nothing() {
        let mut colour = flat([1.0, 2.0, 3.0]);
        bleed(&mut colour, &vec![false; SIZE * SIZE]);
        assert_eq!(colour, flat([1.0, 2.0, 3.0]));
    }

    #[test]
    fn the_mean_is_set_over_the_counted_texels_only() {
        let mut colour = flat([40.0, 50.0, 60.0]);
        for c in colour.iter_mut().take(SIZE * SIZE / 2) {
            *c = [100.0, 100.0, 100.0];
        }
        fix_mean(&mut colour, |i| i >= SIZE * SIZE / 2, [20.0, 30.0, 200.0]);
        let counted = mean(&colour[SIZE * SIZE / 2..]);
        for (m, t) in counted.iter().zip([20.0, 30.0, 200.0]) {
            assert!((m - t).abs() < 0.05, "{counted:?}");
        }
    }

    #[test]
    fn the_mean_is_reached_even_when_a_few_bright_texels_clamp() {
        // One texel in eight is bright and ends beyond 255 when the others are scaled up.
        let mut colour = flat([100.0, 100.0, 100.0]);
        for (i, c) in colour.iter_mut().enumerate() {
            if i % 8 == 0 {
                *c = [240.0, 240.0, 240.0];
            }
        }
        fix_mean(&mut colour, |_| true, [180.0, 170.0, 160.0]);
        let m = mean(&colour);
        for (m, t) in m.iter().zip([180.0, 170.0, 160.0]) {
            assert!((m - t).abs() < 0.05, "{m:?}");
        }
        assert!(colour.iter().all(|c| c.iter().all(|&v| v <= 255.0)));
    }

    #[test]
    fn the_dither_is_within_one_level_balanced_and_repeatable() {
        let (mut sum, mut worst) = (0.0f64, 0.0f32);
        for i in 0..20_000usize {
            let d = dither(5, (i % 3) as u32, i % 251, i / 251);
            assert_eq!(d, dither(5, (i % 3) as u32, i % 251, i / 251));
            worst = worst.max(d.abs());
            sum += f64::from(d);
        }
        assert!(worst < 1.0, "{worst}");
        assert!((sum / 20_000.0).abs() < 0.02);
        assert_ne!(dither(5, 0, 1, 2), dither(6, 0, 1, 2));
    }

    #[test]
    fn baking_an_opaque_painting_gives_opaque_bytes_at_the_palette_mean() {
        let colour = texels(|u, v| {
            let t = tiled::fractal(1, u * 4.0, v * 4.0, 4, 3, 0.5);
            [t * 60.0, t * 70.0, t * 50.0]
        });
        let rgba = bake(Painting::opaque(colour), [30, 40, 20], 1, 9);
        assert_eq!(rgba.len(), SIZE * SIZE * 4);
        assert!(rgba.chunks(4).all(|p| p[3] == 255));
        let mut sum = [0.0f64; 3];
        for p in rgba.chunks(4) {
            for ch in 0..3 {
                sum[ch] += f64::from(p[ch]);
            }
        }
        for (ch, want) in [30.0, 40.0, 20.0].into_iter().enumerate() {
            let m = sum[ch] / (SIZE * SIZE) as f64;
            assert!((m - want).abs() < 0.3, "channel {ch}: {m}");
        }
    }

    #[test]
    fn baking_a_cutout_keeps_alpha_binary_and_colours_the_transparent_part() {
        let cover = texels(|u, _| u < 0.4);
        let colour = texels(|u, _| {
            if u < 0.4 {
                [90.0, 80.0, 60.0]
            } else {
                [0.0; 3]
            }
        });
        let rgba = bake(Painting::cutout(colour, cover), [90, 80, 60], 1, 3);
        assert!(rgba.chunks(4).all(|p| p[3] == 0 || p[3] == 255));
        let covered = rgba.chunks(4).filter(|p| p[3] == 255).count();
        assert_eq!(covered, 102 * SIZE);
        // The texel just beyond the edge is not black.
        let beside = &rgba[(10 * SIZE + 103) * 4..(10 * SIZE + 103) * 4 + 4];
        assert_eq!(beside[3], 0);
        assert!(
            beside[0] > 80 && beside[1] > 70 && beside[2] > 50,
            "{beside:?}"
        );
    }
}
