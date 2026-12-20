//! Text on the overlay: a string of the pixel font (`src/font/mod.rs`) drawn on a [`Canvas`] at
//! any size, alpha-blended over what is there, with a soft shadow under it. It is the one text tool
//! of the game: the equipment screen, the prompts, the hints, the conversation, the title and the
//! menus draw with it. Pure: no GPU, no window and no clock. [`draw_in`] draws a face of the stroke
//! font (`src/font/strokes.rs`) the same way; only the tests use it until B9 chooses a face.
//!
//! **Smooth edges** (`docs/decisions.md` D3: no hard blocks). The font is a grid of pixels, each a few
//! canvas pixels across at the size the screens ask for (about 4). The drawing reads the grid at
//! every canvas pixel with a bilinear filter, so the value rises from 0 in an empty pixel's middle to
//! 1 in a lit one's, and turns it into a coverage with a smoothstep about the value 0.5. A straight
//! edge of the grid lies where the value is 0.5, so it keeps its place and falls from lit to empty
//! over one canvas pixel (at a whole scale and a whole position it falls between two pixels and is
//! crisp), a corner is rounded, and two pixels that touch at a corner are joined by a slanted
//! stroke (see `field`), so a diagonal is a soft slant and never a row of blocks or of beads.
//!
//! **The shadow** is the same grid read a fraction of the scale up and to the left, which puts it
//! down and to the right of the glyphs, with an edge that is softer, in black at less than full
//! strength. It lies under the text and is the same for every screen, so text reads over the dark
//! ravine and the pale forest sky alike.

use glam::Vec2;

use super::shape::smoothstep;
use crate::font::strokes::{self, Face, Pen, Piece, Shape};
use crate::font::{self, ASCENT, Bitmap, GLYPH_HEIGHT};
use crate::pixels::{Canvas, Colour, Rect};

/// The value of the sampled grid at which an edge of ink lies: half way from an empty pixel to a lit
/// one.
const THRESHOLD: f32 = 0.5;
/// The canvas pixels over which the text's edge goes from empty to lit.
const EDGE_PIXELS: f32 = 1.0;
/// The canvas pixels over which the shadow's edge goes from empty to dark.
const SHADOW_EDGE_PIXELS: f32 = 3.0;
/// How far down and to the right the shadow lies, in font pixels: a share of the scale.
const SHADOW_OFFSET: f32 = 0.3;
/// The shadow's strongest alpha, as a share of the text colour's alpha.
const SHADOW_STRENGTH: f32 = 0.7;
/// The smallest scale that draws. Under it a glyph, 9 font pixels high, is under a tenth of a canvas
/// pixel high, so nothing visible is lost, and the grid coordinates that a canvas pixel reads (its
/// distance from the text over the scale) could pass what a whole number holds.
pub const MIN_SCALE: f32 = 0.01;

/// How a string is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    /// The text's colour. Its alpha, from 0 to 255, scales the text and its shadow together.
    pub colour: Colour,
    /// Canvas pixels for each font pixel, about 4 for the text of the screens at the overlay's 720
    /// lines and more for a title. Any size from [`MIN_SCALE`] up draws, whole or not; whole ones
    /// are crispest. A smaller one, or one that is not a finite number, draws nothing.
    pub scale: f32,
}

/// `pixels` font pixels at `scale`, in canvas pixels, rounded.
fn scaled(pixels: i32, scale: f32) -> i32 {
    (pixels as f32 * scale).round() as i32
}

/// The size `text` takes at `scale`, in canvas pixels: its width, and the height of the cell of
/// one line (from the top of the tallest letter to the bottom of the tails), so a layout can centre
/// it.
pub fn size(text: &str, scale: f32) -> (i32, i32) {
    (
        scaled(font::text_width(text), scale),
        scaled(GLYPH_HEIGHT, scale),
    )
}

/// The distance from one line's top to the next's at `scale`, in canvas pixels, for text that wraps.
pub fn line_height(scale: f32) -> i32 {
    scaled(font::LINE_HEIGHT, scale)
}

/// Breaks `text` at its spaces into lines no wider than `width` canvas pixels at `scale`, and never
/// inside a word: a word wider than `width` stays whole on a line of its own. A space where a line
/// breaks is dropped, and a run of spaces counts as one there. Words are put on a line as long as
/// they fit, so a line is the longest that does. No text, or only spaces, gives no line.
pub fn wrap(text: &str, width: i32, scale: f32) -> Vec<&str> {
    wrap_by(text, |line| size(line, scale).0 <= width)
}

/// Breaks `text` into lines in `face` as [`wrap`] does in the pixel font.
pub fn wrap_in<'a>(face: &Face, text: &'a str, width: i32, scale: f32) -> Vec<&'a str> {
    wrap_by(text, |line| size_in(face, line, scale).0 <= width)
}

/// Breaks `text` at its spaces into the longest lines that `fits` lets through, as [`wrap`] says.
fn wrap_by(text: &str, fits: impl Fn(&str) -> bool) -> Vec<&str> {
    let mut lines = Vec::new();
    // The byte range of the line being filled.
    let mut line: Option<(usize, usize)> = None;
    let mut next = 0;
    for word in text.split(' ') {
        let (start, end) = (next, next + word.len());
        next = end + 1;
        if word.is_empty() {
            continue;
        }
        line = Some(match line {
            None => (start, end),
            Some((from, _)) if fits(&text[from..end]) => (from, end),
            Some((from, to)) => {
                lines.push(&text[from..to]);
                (start, end)
            }
        });
    }
    if let Some((from, to)) = line {
        lines.push(&text[from..to]);
    }
    lines
}

/// The grid's value at (`u`, `v`), in font pixels from the grid's top left corner: pixel (i, j)
/// spans i to i + 1 across and j to j + 1 down and has its middle's value, 1 when it is lit and 0
/// when it is not, and between the middles of four pixels the value is their bilinear mix.
///
/// Two lit pixels that touch only at a corner (a diagonal stroke, the corner of an `o`) would meet
/// at a single point, where the bilinear mix is 0.5 and the edge threshold cuts it: the stroke
/// would be a chain of beads. Between their middles the value is raised to a band, so they join
/// by a slanted stroke whose edges lie 0.5 away along each axis. It meets the bilinear mix on
/// the border of the four pixels, so the value stays continuous from one such square to the next.
fn field(grid: &Bitmap, u: f32, v: f32) -> f32 {
    let (u, v) = (u - 0.5, v - 0.5);
    let (left, top) = (u.floor(), v.floor());
    let (across, down) = (u - left, v - top);
    let (left, top) = (left as i32, top as i32);
    let (a, b) = (grid.lit(left, top), grid.lit(left + 1, top));
    let (c, d) = (grid.lit(left, top + 1), grid.lit(left + 1, top + 1));
    let value = |lit: bool| if lit { 1.0 } else { 0.0 };
    let upper = value(a) * (1.0 - across) + value(b) * across;
    let lower = value(c) * (1.0 - across) + value(d) * across;
    let mix = upper * (1.0 - down) + lower * down;
    if a == d && b == c && a != b {
        let off_the_line = if a {
            across - down
        } else {
            across + down - 1.0
        };
        mix.max(1.0 - off_the_line.abs())
    } else {
        mix
    }
}

/// How much of a canvas pixel is ink, from 0 to 1: the grid's value at the pixel's middle through
/// a smoothstep about [`THRESHOLD`] that is `edge` wide on each side.
fn coverage(grid: &Bitmap, u: f32, v: f32, edge: f32) -> f32 {
    smoothstep(THRESHOLD - edge, THRESHOLD + edge, field(grid, u, v))
}

/// The alpha byte of `share` (from 0 to 1) of an alpha of `alpha`.
fn alpha_of(share: f32, alpha: u8) -> u8 {
    (share * f32::from(alpha) + 0.5) as u8
}

/// Draws `text` with the top left corner of its cell at (`x`, `y`) in the canvas's pixels: the cell
/// is [`size`] wide and as high as the tallest letter and the longest tail. Each pixel goes over
/// what the canvas holds by its alpha (`Canvas::blend`), the shadow first and the text on it, and
/// what falls outside the canvas is dropped. A character with no glyph is a space. A scale under
/// [`MIN_SCALE`], or one that is not a finite number, draws nothing. The same arguments always draw
/// the same bytes.
pub fn draw(canvas: &mut Canvas, text: &str, x: i32, y: i32, style: Style) {
    let Style { colour, scale } = style;
    let grid = Bitmap::new(text);
    if grid.width() == 0 || !scale.is_finite() || scale < MIN_SCALE || colour[3] == 0 {
        return;
    }
    let edge = (EDGE_PIXELS * 0.5 / scale).min(0.5);
    let soft = (SHADOW_EDGE_PIXELS * 0.5 / scale).min(0.5);
    // The pixels the text or its shadow can touch: the cell, and as far beyond it as the shadow's
    // offset and the edges reach, at most.
    let reach = f64::from(((0.5 + SHADOW_OFFSET) * scale).ceil()) + 2.0;
    let bounds = canvas.bounds();
    let span = |from: i32, length: f32, limit: i32| {
        let low = (f64::from(from) - reach).floor().max(0.0);
        let high = (f64::from(from) + f64::from(length) + reach)
            .ceil()
            .min(f64::from(limit));
        (low as i32, high as i32)
    };
    let (first_x, last_x) = span(x, grid.width() as f32 * scale, bounds.w);
    let (first_y, last_y) = span(y, GLYPH_HEIGHT as f32 * scale, bounds.h);
    for py in first_y..last_y {
        let v = (py as f32 + 0.5 - y as f32) / scale;
        for px in first_x..last_x {
            let u = (px as f32 + 0.5 - x as f32) / scale;
            let shadow = coverage(&grid, u - SHADOW_OFFSET, v - SHADOW_OFFSET, soft);
            if shadow > 0.0 {
                let alpha = alpha_of(shadow * SHADOW_STRENGTH, colour[3]);
                canvas.blend(px, py, [0, 0, 0, alpha]);
            }
            let ink = coverage(&grid, u, v, edge);
            if ink > 0.0 {
                canvas.blend(
                    px,
                    py,
                    [colour[0], colour[1], colour[2], alpha_of(ink, colour[3])],
                );
            }
        }
    }
}

/// The most a straight piece of a curve strays from the curve, in canvas pixels.
const CURVE_TOLERANCE: f32 = 0.1;
/// The most straight pieces a curve is cut into, however large the scale.
const MOST_PIECES: f32 = 64.0;

/// The size `text` takes at `scale` in `face`, in canvas pixels, as [`size`] gives it for the
/// pixel font: its width from its first ink to its last, and the height of a line's cell.
pub fn size_in(face: &Face, text: &str, scale: f32) -> (i32, i32) {
    (
        (strokes::width(face, text) * scale).round() as i32,
        scaled(GLYPH_HEIGHT, scale),
    )
}

/// A straight piece of a stroke, in the space of the pen that sweeps it (`Pen::to_pen_space`),
/// with what a pixel needs to find its distance to the piece in canvas pixels.
#[derive(Clone, Copy, Debug)]
struct Segment {
    /// The rows of the turn and the stretch that take a point to the pen's space.
    rows: [Vec2; 2],
    /// One over the pen's width and height.
    inverse: Vec2,
    /// The start, and the way to the end, in the pen's space.
    from: Vec2,
    along: Vec2,
    /// One over the squared length of `along`, or 0 for a dot.
    inverse_length: f32,
    /// How fast the pen-space distance grows for each font unit moved straight away from the
    /// piece's side.
    across: f32,
    /// The box of the piece's ink in font units, y up from the baseline.
    low: Vec2,
    high: Vec2,
}

impl Segment {
    fn new(pen: Pen, from: Vec2, to: Vec2) -> Segment {
        let reach = pen.reach();
        let (start, end) = (pen.to_pen_space(from), pen.to_pen_space(to));
        let along = end - start;
        let length = along.length_squared();
        let normal = if length > 0.0 {
            Vec2::new(-along.y, along.x).normalize()
        } else {
            Vec2::X
        };
        let inverse = Vec2::new(1.0 / pen.width, 1.0 / pen.height);
        Segment {
            rows: [
                Vec2::new(pen.cos, pen.sin) * inverse.x,
                Vec2::new(-pen.sin, pen.cos) * inverse.y,
            ],
            inverse,
            from: start,
            along,
            inverse_length: if length > 0.0 { 1.0 / length } else { 0.0 },
            across: pen.stretch(normal),
            low: from.min(to) - reach,
            high: from.max(to) + reach,
        }
    }

    /// The signed distance from the point `at` (font units) to the edge of the piece's ink, in
    /// canvas pixels at `scale`: negative inside. The distance in the pen's space less one half,
    /// over how fast it grows for each canvas pixel moved from the nearest point
    /// (`Pen::stretch` of the way from it, which `off` over `distance` is at an end).
    fn signed(&self, at: Vec2, scale: f32) -> f32 {
        let q = Vec2::new(self.rows[0].dot(at), self.rows[1].dot(at)) - self.from;
        let t = (q.dot(self.along) * self.inverse_length).clamp(0.0, 1.0);
        let off = q - self.along * t;
        let distance = off.length();
        if (t <= 0.0 || t >= 1.0) && distance > 1e-6 {
            (distance - 0.5) * scale * distance / (off * self.inverse).length()
        } else {
            (distance - 0.5) * scale / self.across
        }
    }
}

/// The straight pieces of `pieces` at `scale`: a curve is cut into as many as keep each within
/// [`CURVE_TOLERANCE`] of it.
fn segments(pieces: &[Piece], scale: f32) -> Vec<Segment> {
    let mut segments = Vec::new();
    for piece in pieces {
        match piece.shape {
            Shape::Line([from, to]) => segments.push(Segment::new(piece.pen, from, to)),
            Shape::Quad([from, control, to]) => {
                // A piece of a quadratic curve over a share 1 / n of it strays from its chord by
                // at most the curve's bend over 4 n squared.
                let bend = (from - 2.0 * control + to).length() * scale;
                let count = (bend / (4.0 * CURVE_TOLERANCE))
                    .sqrt()
                    .ceil()
                    .clamp(1.0, MOST_PIECES);
                let at = |t: f32| {
                    let u = 1.0 - t;
                    from * (u * u) + control * (2.0 * u * t) + to * (t * t)
                };
                let mut start = from;
                for step in 1..=count as i32 {
                    let end = if step == count as i32 {
                        to
                    } else {
                        at(step as f32 / count)
                    };
                    segments.push(Segment::new(piece.pen, start, end));
                    start = end;
                }
            }
        }
    }
    segments
}

/// The canvas pixels a region of the drawing covers: a rectangle of the canvas and, for each of
/// its pixels, the least signed distance found so far.
struct Field {
    area: Rect,
    distances: Vec<f32>,
}

impl Field {
    fn new(area: Rect) -> Field {
        Field {
            area,
            distances: vec![f32::INFINITY; (area.w.max(0) * area.h.max(0)) as usize],
        }
    }

    /// Lowers each pixel's distance to that of `segments`, moved by `shift` font units, for the
    /// pixels within `reach` canvas pixels of their ink. A pixel's centre is at font units
    /// ((px + 0.5 - x) / scale, ASCENT - (py + 0.5 - y) / scale) from the line's start.
    fn add(
        &mut self,
        segments: &[Segment],
        origin: (i32, i32),
        scale: f32,
        shift: Vec2,
        reach: f32,
    ) {
        let (x, y) = (i64::from(origin.0), i64::from(origin.1));
        let ascent = ASCENT as f32;
        for segment in segments {
            let (low, high) = (segment.low + shift, segment.high + shift);
            let left = x as f64 + f64::from(low.x * scale - reach);
            let right = x as f64 + f64::from(high.x * scale + reach);
            let top = y as f64 + f64::from((ascent - high.y) * scale - reach);
            let bottom = y as f64 + f64::from((ascent - low.y) * scale + reach);
            let first_x = left.floor().max(f64::from(self.area.x)) as i32;
            let last_x = right.ceil().min(f64::from(self.area.x + self.area.w)) as i32;
            let first_y = top.floor().max(f64::from(self.area.y)) as i32;
            let last_y = bottom.ceil().min(f64::from(self.area.y + self.area.h)) as i32;
            for py in first_y..last_y {
                let v = ascent - ((i64::from(py) - y) as f32 + 0.5) / scale - shift.y;
                let row = ((py - self.area.y) * self.area.w) as usize;
                for px in first_x..last_x {
                    let u = ((i64::from(px) - x) as f32 + 0.5) / scale - shift.x;
                    let distance = segment.signed(Vec2::new(u, v), scale);
                    let slot = &mut self.distances[row + (px - self.area.x) as usize];
                    *slot = slot.min(distance);
                }
            }
        }
    }

    fn at(&self, px: i32, py: i32) -> f32 {
        self.distances[((py - self.area.y) * self.area.w + px - self.area.x) as usize]
    }
}

/// Draws `text` in `face` as [`draw`] draws it in the pixel font: the top left corner of its cell
/// at (`x`, `y`), its first ink at `x`, its shadow under it. Each pixel's ink is how far its
/// centre lies inside the nearest stroke, in canvas pixels, through a ramp one pixel wide, and
/// the shadow's the same field read [`SHADOW_OFFSET`] of the scale up and to the left through a
/// ramp [`SHADOW_EDGE_PIXELS`] wide.
pub fn draw_in(canvas: &mut Canvas, text: &str, x: i32, y: i32, style: Style, face: &Face) {
    let Style { colour, scale } = style;
    if !scale.is_finite() || scale < MIN_SCALE || colour[3] == 0 {
        return;
    }
    let line = strokes::lay_out(face, text);
    let Some(ink) = strokes::ink_of(&line.pieces) else {
        return;
    };
    let shift = Vec2::new(SHADOW_OFFSET, -SHADOW_OFFSET);
    let ink_reach = EDGE_PIXELS * 0.5 + 1.0;
    let shadow_reach = SHADOW_EDGE_PIXELS * 0.5 + 1.0;
    // The pixels the ink or the shadow can touch, within the canvas.
    let ascent = f64::from(ASCENT);
    let scale_wide = f64::from(scale);
    let reach = f64::from(shadow_reach) + f64::from(SHADOW_OFFSET) * scale_wide;
    let bounds = canvas.bounds();
    let left = (f64::from(x) + f64::from(ink.left) * scale_wide - reach)
        .floor()
        .max(0.0);
    let right = (f64::from(x) + f64::from(ink.right) * scale_wide + reach)
        .ceil()
        .min(f64::from(bounds.w));
    let top = (f64::from(y) + (ascent - f64::from(ink.top)) * scale_wide - reach)
        .floor()
        .max(0.0);
    let bottom = (f64::from(y) + (ascent - f64::from(ink.bottom)) * scale_wide + reach)
        .ceil()
        .min(f64::from(bounds.h));
    if left >= right || top >= bottom {
        return;
    }
    let area = Rect {
        x: left as i32,
        y: top as i32,
        w: (right - left) as i32,
        h: (bottom - top) as i32,
    };
    let segments = segments(&line.pieces, scale);
    let mut ink_field = Field::new(area);
    ink_field.add(&segments, (x, y), scale, Vec2::ZERO, ink_reach);
    let mut shadow_field = Field::new(area);
    shadow_field.add(&segments, (x, y), scale, shift, shadow_reach);
    for py in area.y..area.y + area.h {
        for px in area.x..area.x + area.w {
            let shadow = (0.5 - shadow_field.at(px, py) / SHADOW_EDGE_PIXELS).clamp(0.0, 1.0);
            if shadow > 0.0 {
                let alpha = alpha_of(shadow * SHADOW_STRENGTH, colour[3]);
                canvas.blend(px, py, [0, 0, 0, alpha]);
            }
            let ink = (0.5 - ink_field.at(px, py) / EDGE_PIXELS).clamp(0.0, 1.0);
            if ink > 0.0 {
                canvas.blend(
                    px,
                    py,
                    [colour[0], colour[1], colour[2], alpha_of(ink, colour[3])],
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::art::noise::plane;
    use crate::font::GLYPHS;
    use crate::render::PictureSize;
    use crate::ui::hud::METAL;

    const BLACK: Colour = [0, 0, 0, 255];
    const WHITE: Colour = [255, 255, 255, 255];
    const PALE: Colour = [230, 220, 195, 255];

    fn canvas(width: u32, height: u32, ground: Colour) -> Canvas {
        let mut canvas = Canvas::new(PictureSize { width, height });
        canvas.fill(canvas.bounds(), ground);
        canvas
    }

    fn style(colour: Colour, scale: f32) -> Style {
        Style { colour, scale }
    }

    /// `text` in white on an opaque black canvas of 200 x 100, at (`x`, `y`): the shadow is black
    /// and changes nothing there, so a pixel's grey is the text's coverage alone.
    fn ink(text: &str, scale: f32, x: i32, y: i32) -> Canvas {
        let mut canvas = canvas(200, 100, BLACK);
        draw(&mut canvas, text, x, y, style(WHITE, scale));
        canvas
    }

    fn grey(canvas: &Canvas, x: i32, y: i32) -> u8 {
        canvas.pixel(x, y).unwrap()[0]
    }

    /// The bytes of the whole canvas.
    fn bytes(canvas: Canvas) -> Vec<u8> {
        canvas.finish().rgba
    }

    #[test]
    fn a_vertical_stroke_is_crisp_at_a_whole_scale() {
        // The stem of the I is the second column of its three, from row 1 to row 5.
        let stem = Bitmap::new("I");
        assert!(stem.lit(1, 3) && !stem.lit(0, 3) && !stem.lit(2, 3));
        for scale in [2.0, 3.0, 4.0, 6.0] {
            let canvas = ink("I", scale, 10, 10);
            let whole = scale as i32;
            let y = 10 + 3 * whole + whole / 2;
            assert_eq!(
                grey(&canvas, 10 + whole - 1, y),
                0,
                "left of the stem, scale {scale}"
            );
            for x in 10 + whole..10 + 2 * whole {
                assert_eq!(grey(&canvas, x, y), 255, "in the stem, scale {scale}");
            }
            assert_eq!(
                grey(&canvas, 10 + 2 * whole, y),
                0,
                "right of the stem, scale {scale}"
            );
        }
    }

    #[test]
    fn a_diagonal_stroke_has_coverage_between_none_and_all() {
        let canvas = ink("/", 4.0, 10, 10);
        let greys: Vec<u8> = (0..200)
            .flat_map(|x| (0..100).map(move |y| (x, y)))
            .map(|(x, y)| grey(&canvas, x, y))
            .collect();
        let partial = greys.iter().filter(|&&g| g > 0 && g < 255).count();
        assert!(
            partial >= 10,
            "{partial} pixels of the edge are partly covered"
        );
        assert!(greys.contains(&255), "the stroke has a solid middle");
    }

    #[test]
    fn pixels_that_touch_at_a_corner_are_joined_not_beaded() {
        let mut touching = 0;
        for &(character, _) in GLYPHS {
            let grid = Bitmap::new(&character.to_string());
            for j in -1..GLYPH_HEIGHT {
                for i in -1..grid.width() {
                    let (a, b) = (grid.lit(i, j), grid.lit(i + 1, j));
                    let (c, d) = (grid.lit(i, j + 1), grid.lit(i + 1, j + 1));
                    if a == d && b == c && a != b {
                        touching += 1;
                        let at_the_corner = field(&grid, (i + 1) as f32, (j + 1) as f32);
                        assert!(
                            at_the_corner > 0.99,
                            "{character:?} has a bead at ({i}, {j})"
                        );
                    }
                }
            }
        }
        assert!(
            touching > 40,
            "the font has {touching} corners where pixels touch"
        );
    }

    #[test]
    fn the_grid_value_is_continuous_over_the_borders_of_four_pixels() {
        const STEP: f32 = 0.0001;
        let mut worst = 0.0_f32;
        for text in ["x", "/", "Rg", "oO0", "k", "?"] {
            let grid = Bitmap::new(text);
            let across = grid.width();
            for border in -1..across + 1 {
                // The squares of four pixels change at the pixels' middles, 0.5 + a whole number.
                let line = border as f32 + 0.5;
                for step in 0..(GLYPH_HEIGHT * 20 + 40) {
                    let along = step as f32 * 0.05 - 1.0;
                    for (before, after) in [
                        (
                            field(&grid, line - STEP, along),
                            field(&grid, line + STEP, along),
                        ),
                        (
                            field(&grid, along, line - STEP),
                            field(&grid, along, line + STEP),
                        ),
                    ] {
                        worst = worst.max((before - after).abs());
                    }
                }
            }
        }
        assert!(worst < 0.001, "the value jumps by {worst} over a border");
    }

    #[test]
    fn the_same_arguments_draw_the_same_bytes() {
        let draw_once = || {
            let mut canvas = canvas(300, 80, [40, 40, 36, 255]);
            draw(&mut canvas, "Rusted Hatchet", 7, 9, style(PALE, 3.5));
            bytes(canvas)
        };
        assert_eq!(draw_once(), draw_once());
    }

    #[test]
    fn what_falls_outside_the_canvas_is_dropped() {
        // The same text, once whole on a wide canvas and once cut by the left and top edges of a
        // small one that starts at (30, 20) of the wide one: it shows exactly what the wide one
        // shows there.
        let mut wide = canvas(200, 100, [30, 30, 30, 255]);
        draw(&mut wide, "Hide Cap", 24, 14, style(PALE, 4.0));
        let mut cut = canvas(80, 30, [30, 30, 30, 255]);
        draw(&mut cut, "Hide Cap", 24 - 30, 14 - 20, style(PALE, 4.0));
        let mut inked = 0;
        for y in 0..30 {
            for x in 0..80 {
                assert_eq!(cut.pixel(x, y), wide.pixel(x + 30, y + 20), "at ({x}, {y})");
                inked += usize::from(cut.pixel(x, y) != Some([30, 30, 30, 255]));
            }
        }
        assert!(
            inked > 100,
            "the cut canvas shows the text ({inked} pixels)"
        );
        // Far outside, and at the limits of the numbers, nothing is drawn and nothing breaks.
        let before = bytes(canvas(60, 40, [30, 30, 30, 255]));
        for (x, y) in [
            (i32::MIN, 5),
            (5, i32::MIN),
            (i32::MAX, 5),
            (5, i32::MAX),
            (1_000_000, 1_000_000),
            (-1_000_000, -1_000_000),
        ] {
            let mut canvas = canvas(60, 40, [30, 30, 30, 255]);
            draw(&mut canvas, "Hide Cap", x, y, style(PALE, 4.0));
            assert_eq!(bytes(canvas), before, "text at ({x}, {y})");
        }
    }

    #[test]
    fn an_odd_scale_or_colour_draws_nothing_or_something_sane() {
        let before = bytes(canvas(60, 40, [30, 30, 30, 255]));
        // No size, or one under the least that draws: the grid coordinates of a canvas pixel would
        // pass what a whole number holds at 1e-10, and a glyph is under a tenth of a pixel high at
        // 0.0099.
        for scale in [
            0.0,
            -3.0,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            1e-10,
            MIN_SCALE.next_down(),
        ] {
            let mut canvas = canvas(60, 40, [30, 30, 30, 255]);
            draw(&mut canvas, "Hide", 2, 2, style(PALE, scale));
            assert_eq!(bytes(canvas), before, "scale {scale}");
        }
        // The least scale and the ones just over it are drawn without breaking, and show nothing: at
        // a whole position no pixel's middle falls in a glyph a tenth of a pixel high.
        for scale in [MIN_SCALE, MIN_SCALE.next_up(), 0.02] {
            let mut canvas = canvas(60, 40, [30, 30, 30, 255]);
            draw(&mut canvas, "Hi", 2, 2, style(PALE, scale));
            assert_eq!(bytes(canvas), before, "scale {scale}");
        }
        let mut invisible = canvas(60, 40, [30, 30, 30, 255]);
        draw(&mut invisible, "Hide", 2, 2, style([255, 255, 255, 0], 4.0));
        assert_eq!(bytes(invisible), before, "a transparent colour");
        let mut empty = canvas(60, 40, [30, 30, 30, 255]);
        draw(&mut empty, "", 2, 2, style(PALE, 4.0));
        draw(&mut empty, "   ", 2, 2, style(PALE, 4.0));
        assert_eq!(bytes(empty), before, "no text or only spaces");
        // A small scale (a glyph under a pixel high, where a pixel's middle first falls in it) and a
        // huge one both draw, inside the canvas.
        for scale in [0.1, 1.0, 40.0] {
            let mut canvas = canvas(60, 40, [30, 30, 30, 255]);
            draw(&mut canvas, "Hi", 2, 2, style(PALE, scale));
            assert_ne!(bytes(canvas), before, "scale {scale}");
        }
    }

    #[test]
    fn the_shadow_lies_below_and_right_of_the_text_and_is_dimmer() {
        let ground = [128, 128, 128, 255];
        let mut canvas = canvas(100, 80, ground);
        draw(&mut canvas, "I", 20, 20, style(WHITE, 4.0));
        let at = |x, y| canvas.pixel(x, y).unwrap()[0];
        // The stem is x 24 to 28 and the bottom bar y 44 to 48; the middle of the stem is y 34.
        assert_eq!(at(23, 34), 128, "left of the stem, no shadow");
        assert_eq!(at(24, 19), 128, "above the top bar, no shadow");
        let right = at(28, 34);
        let below = at(26, 48);
        assert!(right < 128, "right of the stem: {right}");
        assert!(below < 128, "below the bottom bar: {below}");
        // Dimmer than the black of a full shadow: the darkest it gets is a share of the ground.
        let darkest = (0..100)
            .flat_map(|x| (0..80).map(move |y| (x, y)))
            .filter(|&(x, y)| at(x, y) < 128)
            .map(|(x, y)| at(x, y))
            .min()
            .unwrap();
        assert!(darkest > 0, "the shadow is not black");
        assert!(darkest <= 128 - 60, "but it is dark: {darkest}");
    }

    #[test]
    fn the_colours_alpha_scales_the_text_and_its_shadow() {
        let mut half = canvas(100, 80, BLACK);
        draw(&mut half, "I", 20, 20, style([255, 255, 255, 128], 4.0));
        assert!(grey(&half, 25, 34).abs_diff(128) <= 1, "in the stem");
        let mut grey_ground = canvas(100, 80, [128, 128, 128, 255]);
        let before = grey(&grey_ground, 28, 34);
        draw(
            &mut grey_ground,
            "I",
            20,
            20,
            style([255, 255, 255, 128], 4.0),
        );
        let shadowed = grey(&grey_ground, 28, 34);
        let mut full = canvas(100, 80, [128, 128, 128, 255]);
        draw(&mut full, "I", 20, 20, style([255, 255, 255, 255], 4.0));
        assert!(
            shadowed > grey(&full, 28, 34) && shadowed < before,
            "a half alpha makes a half shadow: {shadowed}, {}",
            grey(&full, 28, 34)
        );
    }

    #[test]
    fn a_bigger_scale_takes_a_bigger_room() {
        let extent = |scale: f32| {
            let canvas = ink("Hi", scale, 8, 8);
            let (mut right, mut bottom) = (0, 0);
            for y in 0..100 {
                for x in 0..200 {
                    if grey(&canvas, x, y) > 127 {
                        right = right.max(x);
                        bottom = bottom.max(y);
                    }
                }
            }
            (right - 8 + 1, bottom - 8 + 1)
        };
        // "Hi" is 7 font pixels wide and its letters 7 rows high.
        assert_eq!(extent(2.0), (14, 14));
        assert_eq!(extent(4.0), (28, 28));
        assert_eq!(extent(6.0), (42, 42));
        assert_eq!(size("Hi", 2.0), (14, 18));
        assert_eq!(size("Hi", 4.0), (28, 36));
        assert_eq!(size("Hi", 6.0), (42, 54));
        assert_eq!(size("Hi", 4.5), (32, 41), "a size that is not whole rounds");
        assert_eq!(size("", 4.0), (0, 36));
        assert_eq!(line_height(4.0), 44);
    }

    #[test]
    fn a_line_that_fits_is_one_line() {
        assert_eq!(wrap("Grave Maul", 1000, 4.0), vec!["Grave Maul"]);
        assert_eq!(
            wrap("Grave Maul", size("Grave Maul", 4.0).0, 4.0),
            vec!["Grave Maul"]
        );
        assert!(wrap("", 100, 4.0).is_empty());
        assert!(wrap("   ", 100, 4.0).is_empty());
    }

    #[test]
    fn a_line_breaks_at_a_space_when_it_is_too_wide() {
        let scale = 4.0;
        let width = size("Rusted", scale).0;
        assert_eq!(
            wrap("Rusted Hatchet", width, scale),
            vec!["Rusted", "Hatchet"]
        );
        // One pixel less and "Rusted" no longer fits either: it stays whole on its line.
        assert_eq!(
            wrap("Rusted Hatchet", width - 1, scale),
            vec!["Rusted", "Hatchet"]
        );
        // Words go on a line while they fit, and no longer.
        let width = size("one two", scale).0;
        let lines = wrap("one two three four five six seven", width, scale);
        assert!(lines.len() > 2, "{lines:?}");
        assert_eq!(lines[0], "one two");
        for line in &lines {
            assert!(size(line, scale).0 <= width, "{line:?} fits");
        }
        for pair in lines.windows(2) {
            let next_word = pair[1].split(' ').next().unwrap();
            let longer = format!("{} {next_word}", pair[0]);
            assert!(size(&longer, scale).0 > width, "{longer:?} does not fit");
        }
        assert_eq!(lines.join(" "), "one two three four five six seven");
    }

    #[test]
    fn a_word_wider_than_the_box_stays_whole_on_its_own_line() {
        let lines = wrap("a Supercalifragilistic b", 40, 4.0);
        assert_eq!(lines, vec!["a", "Supercalifragilistic", "b"]);
        assert_eq!(
            wrap("Supercalifragilistic", 1, 4.0),
            vec!["Supercalifragilistic"]
        );
    }

    #[test]
    fn spaces_at_a_break_are_dropped_and_those_inside_a_line_stay() {
        let lines = wrap("  one   two  three ", size("one   two", 4.0).0, 4.0);
        assert_eq!(lines, vec!["one   two", "three"]);
    }

    /// A dark mottled metal of the HUD's tone, for the sheet.
    fn metal(canvas: &mut Canvas, area: Rect) {
        let base = [(METAL >> 16) & 255, (METAL >> 8) & 255, METAL & 255];
        for y in area.y..area.y + area.h {
            for x in area.x..area.x + area.w {
                let blotch = plane::fractal(7, x as f32 * 0.06, y as f32 * 0.06, 4, 0.5);
                let fleck = plane::value(9, x as f32 * 0.5, y as f32 * 0.5);
                let light = 1.0 + 1.6 * (blotch - 0.5) + 0.3 * (fleck - 0.5);
                let colour = base.map(|c| (c as f32 * light).clamp(0.0, 255.0) as u8);
                canvas.set(x, y, [colour[0], colour[1], colour[2], 255]);
            }
        }
    }

    /// Every glyph, then sample strings at the scales the screens use over the HUD's dark metal and
    /// over the palest ground the cue can have (the forest sky), then every string the game shows,
    /// in `target/shots/text-sheet.png`, to look at. The sheet is as tall as its lines need, since
    /// text drawn past the canvas's edge is dropped without a word, and a string too wide for its
    /// panel is broken into lines.
    #[test]
    fn the_text_sheet_is_drawn_to_target_shots() {
        const GLYPH_LINES: [&str; 3] = [
            "ABCDEFGHIJKLMNOPQRSTUVWXYZ",
            "abcdefghijklmnopqrstuvwxyz",
            "0123456789 .,:;/'!?()-",
        ];
        const SAMPLES: [&str; 5] = [
            "The mist lets you walk.",
            "Take it, open your pack: 18/14!",
            "Up the cleft (north?) - yes.",
            "Il1 O0 oae ceo nhr uv rn m",
            "Hello, I am Ilsa; fill it?",
        ];
        const SCALES: [f32; 3] = [3.0, 4.0, 6.0];
        // The width of a panel, and of the lines in it: 20 pixels in from each side.
        const PANEL: i32 = 700;
        const LINE_WIDTH: i32 = PANEL - 40;
        // The lines of a panel, top to bottom, each with its scale and its row in the panel: every
        // string the game shows at each scale and, at the scales under 6, the samples besides.
        let mut rows: Vec<(f32, &str, i32)> = Vec::new();
        let mut next = 10;
        for scale in SCALES {
            let mut strings = crate::game::texts::ALL.to_vec();
            if scale < 6.0 {
                strings.extend(SAMPLES);
            }
            for text in strings {
                for line in wrap(text, LINE_WIDTH, scale) {
                    rows.push((scale, line, next));
                    next += size(line, scale).1 + 8;
                }
            }
            next += 14;
        }
        // The glyph lines take 70 pixels each at scale 6 and 36 at scale 3, under a margin of 10.
        let top = 10 + GLYPH_LINES.len() as i32 * (70 + 36) + 10;
        let (width, height) = (2 * PANEL as u32, (top + next + 10) as u32);
        let mut sheet = canvas(width, height, [14, 14, 12, 255]);
        let mut y = 10;
        for line in GLYPH_LINES {
            draw(&mut sheet, line, 20, y, style(PALE, 6.0));
            y += 70;
        }
        for line in GLYPH_LINES {
            draw(&mut sheet, line, 20, y, style(PALE, 3.0));
            y += 36;
        }
        assert_eq!(y + 10, top, "the glyph lines end where the panels start");
        // The panels: the metal on the left, the forest sky on the right.
        let panel_height = height as i32 - top;
        let metal_area = Rect {
            x: 0,
            y: top,
            w: PANEL,
            h: panel_height,
        };
        metal(&mut sheet, metal_area);
        let sky_area = Rect {
            x: PANEL,
            y: top,
            w: PANEL,
            h: panel_height,
        };
        sheet.fill(sky_area, [0x69, 0x71, 0x78, 255]);
        for left in [20, PANEL + 20] {
            for &(scale, line, row) in &rows {
                draw(&mut sheet, line, left, top + row, style(PALE, scale));
            }
        }
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/shots");
        std::fs::create_dir_all(&folder).unwrap();
        let image = sheet.finish();
        crate::headless::write_png(&folder.join("text-sheet.png"), width, height, &image.rgba)
            .unwrap();
    }

    /// The scales the stroke font is checked at: the model viewer's least to past a title's.
    const STROKE_SCALES: [f32; 9] = [2.25, 2.5, 3.0, 3.3, 4.0, 4.5, 5.25, 6.0, 8.0];

    /// `text` in `face`, white on an opaque black canvas, its cell's corner at (10, 10).
    fn stroke_ink(face: &Face, text: &str, scale: f32, width: u32, height: u32) -> Canvas {
        let mut canvas = canvas(width, height, BLACK);
        draw_in(&mut canvas, text, 10, 10, style(WHITE, scale), face);
        canvas
    }

    /// The canvas point of the font point `at` of a line drawn at (10, 10).
    fn on_canvas(at: Vec2, scale: f32) -> Vec2 {
        Vec2::new(10.0 + at.x * scale, 10.0 + (ASCENT as f32 - at.y) * scale)
    }

    /// The straight pieces of `text`'s layout in `face` that run along `axis` (0 across, 1 up),
    /// swept by the face's `pen`, as (start, end) in font units.
    fn straight(face: &Face, text: &str, pen: Pen, axis: usize) -> Vec<(Vec2, Vec2)> {
        strokes::lay_out(face, text)
            .pieces
            .iter()
            .filter_map(|piece| match piece.shape {
                Shape::Line([a, b]) if piece.pen == pen && a[1 - axis] == b[1 - axis] => {
                    Some((a.min(b), a.max(b)))
                }
                _ => None,
            })
            .filter(|(a, b)| b[axis] - a[axis] > 1.5)
            .collect()
    }

    /// The greys of the canvas along a line of pixels through `at` (a canvas point), across
    /// `axis`'s other one: a row when `axis` is 1, a column when it is 0, `span` pixels each way.
    /// Only the run of inked pixels round `at` is kept, so a stroke beside it is not counted.
    fn scan(canvas: &Canvas, at: Vec2, axis: usize, span: i32) -> Vec<u8> {
        let (x, y) = (at.x.floor() as i32, at.y.floor() as i32);
        let greys: Vec<u8> = (-span..=span)
            .map(|step| {
                if axis == 1 {
                    grey(canvas, x + step, y)
                } else {
                    grey(canvas, x, y + step)
                }
            })
            .collect();
        let centre = span as usize;
        let start = greys[..centre]
            .iter()
            .rposition(|&g| g == 0)
            .map_or(0, |i| i + 1);
        let end = greys[centre..]
            .iter()
            .position(|&g| g == 0)
            .map_or(greys.len(), |i| centre + i);
        greys[start..end].to_vec()
    }

    /// The pixels of each edge of the one stroke a scan crosses: from the last empty pixel to the
    /// first full one (or the peak, for a stroke too thin to be full anywhere), on each side.
    fn edges(greys: &[u8]) -> (usize, usize) {
        let first = greys.iter().position(|&g| g > 0).unwrap();
        let last = greys.iter().rposition(|&g| g > 0).unwrap();
        let peak = *greys.iter().max().unwrap();
        let top = greys.iter().position(|&g| g == peak).unwrap();
        let end = greys.iter().rposition(|&g| g == peak).unwrap();
        let rising = greys[first..top].len();
        let falling = greys[end + 1..=last].len();
        (rising, falling)
    }

    /// A stem at least 2 pixels wide is full along its middle, and every stroke, holds across it
    /// the ink of its width, with edges that go from empty to full over one or two pixels.
    #[test]
    fn a_stroke_holds_the_ink_of_its_width_with_edges_of_one_or_two_pixels() {
        for face in &strokes::FACES {
            // The stems and bars of H, l and E, and the thin stems of the N.
            for scale in STROKE_SCALES {
                for (text, pen, axis) in [
                    ("HlE", face.main, 1),
                    ("HlE", face.main, 0),
                    ("N", face.thin, 1),
                ] {
                    let canvas = stroke_ink(face, text, scale, 400, 140);
                    let pieces = straight(face, text, pen, axis);
                    assert!(!pieces.is_empty(), "{} {scale}: {pen:?} {axis}", face.name);
                    // The stroke's width across its run, in canvas pixels.
                    let width = 2.0 * pen.reach()[1 - axis] * scale;
                    for (a, b) in pieces {
                        // A point away from the serifs and the joins: a quarter of the way up
                        // a main stem (under the bar of an H), half way along the rest.
                        let share = if text != "N" && axis == 1 { 0.25 } else { 0.5 };
                        let middle = on_canvas(a + (b - a) * share, scale);
                        let greys = scan(&canvas, middle, axis, (width as i32) + 4);
                        let what = format!("{} at {scale}, {pen:?} {axis}, {a} {b}", face.name);
                        let ink: f32 = greys.iter().map(|&g| f32::from(g) / 255.0).sum();
                        assert!(
                            (ink - width).abs() <= 0.3,
                            "{what}: {ink} for {width}: {greys:?} at {middle}"
                        );
                        let (rising, falling) = edges(&greys);
                        assert!(rising <= 2 && falling <= 2, "{what}: {greys:?}");
                        if width >= 2.0 {
                            assert_eq!(
                                *greys.iter().max().unwrap(),
                                255,
                                "{what}: full along its middle"
                            );
                        }
                        // A stem at least 2 pixels wide is full down the whole of its middle,
                        // where a bar, an arm or a serif joins it included.
                        if text != "N" && axis == 1 && width >= 2.0 {
                            let column = on_canvas(a, scale).x.floor() as i32;
                            let (top, bottom) = (
                                on_canvas(b - Vec2::Y * 0.6, scale).y,
                                on_canvas(a + Vec2::Y * 0.6, scale).y,
                            );
                            for row in top.ceil() as i32..bottom.floor() as i32 {
                                assert_eq!(grey(&canvas, column, row), 255, "{what}: row {row}");
                            }
                        }
                    }
                }
            }
        }
    }

    /// The drawn ink follows every stroke of every glyph, joins included, at every scale: the
    /// pixel under each point of a stroke's centreline is inked at least as deep as the pen's
    /// least thickness allows when the pixel's centre is 0.71 pixel off the line. Since the ink
    /// is the least distance to any stroke, two strokes cannot leave a gap or a bead where they
    /// meet; this checks the drawing keeps that (no stroke cut by the box it is drawn in).
    #[test]
    fn the_drawn_ink_follows_every_stroke_joins_included() {
        for face in &strokes::FACES {
            for glyph in strokes::GLYPHS
                .iter()
                .filter(|glyph| glyph.character != ' ')
            {
                let text = glyph.character.to_string();
                let pieces = strokes::lay_out(face, &text).pieces;
                for scale in STROKE_SCALES {
                    let canvas = stroke_ink(face, &text, scale, 120, 110);
                    for piece in &pieces {
                        let least = piece.pen.width.min(piece.pen.height) * scale;
                        let wanted = (least * 0.5 - 0.71 - CURVE_TOLERANCE).min(1.0);
                        for step in 0..=40 {
                            let t = step as f32 / 40.0;
                            let at = match piece.shape {
                                Shape::Line([a, b]) => a + (b - a) * t,
                                Shape::Quad([a, c, b]) => {
                                    let u = 1.0 - t;
                                    a * (u * u) + c * (2.0 * u * t) + b * (t * t)
                                }
                            };
                            let pixel = on_canvas(at, scale);
                            let ink = grey(&canvas, pixel.x as i32, pixel.y as i32);
                            assert!(
                                f32::from(ink) / 255.0 >= wanted - 0.01 && ink > 0,
                                "{} {:?} at {scale}: {ink} at {at}",
                                face.name,
                                glyph.character
                            );
                        }
                    }
                }
            }
        }
    }

    /// The canvas pixels over which the ink goes from full to none, walking from `start` (font
    /// units) along `way` (a unit direction) through the field of `text`'s strokes: from the last
    /// point that is full to the first that is empty, or from the deepest point when the stroke is
    /// too thin to be full.
    fn ramp(face: &Face, text: &str, start: Vec2, way: Vec2, scale: f32) -> f32 {
        let segments = segments(&strokes::lay_out(face, text).pieces, scale);
        let ink = |pixels: f32| {
            let at = start + way * (pixels / scale);
            let distance = segments
                .iter()
                .map(|segment| segment.signed(at, scale))
                .fold(f32::INFINITY, f32::min);
            (0.5 - distance).clamp(0.0, 1.0)
        };
        let steps: Vec<f32> = (0..=600).map(|i| i as f32 * 0.01).collect();
        // Only the stroke `start` is in counts: the walk stops where it first finds no ink.
        let first_empty = steps.iter().position(|&s| ink(s) <= 0.0).unwrap();
        let inside = &steps[..first_empty];
        let deepest = inside.iter().map(|&s| ink(s)).fold(0.0, f32::max);
        let last_full = inside.iter().rposition(|&s| ink(s) >= deepest).unwrap();
        steps[first_empty] - steps[last_full]
    }

    /// Each edge goes from full to none over one or two canvas pixels across a diagonal, round
    /// the side of a bowl, past the round end of a stroke and out of a dot, as it does across a
    /// stem. Where the pen is small and its end sharply curved, the first-order distance makes
    /// the ramp a little short of a pixel (0.89 at the end of the slash at 2.25), which still
    /// leaves no more than one pixel between empty and full: the bound is 0.75.
    #[test]
    fn every_kind_of_edge_falls_over_one_or_two_pixels() {
        for face in &strokes::FACES {
            let pieces = |text: &str| strokes::lay_out(face, text).pieces;
            // The thick diagonal of the A, from its middle across.
            let Shape::Line([top, foot]) = pieces("A")[1].shape else {
                panic!("the A's second stroke is a line")
            };
            let along = (foot - top).normalize();
            let diagonal = ((top + foot) * 0.5, Vec2::new(along.y, -along.x));
            // The O's right side, from where its centreline is furthest right.
            let o = strokes::lay_out(face, "O");
            let side = (Vec2::new(o.width - face.main.reach().x, 3.3), Vec2::X);
            // Past the upper end of the slash, along it.
            let Shape::Line([low, high]) = pieces("/")[0].shape else {
                panic!("the slash is a line")
            };
            let end = (high, (high - low).normalize());
            // Out of the full stop.
            let Shape::Line([dot, _]) = pieces(".")[0].shape else {
                panic!("the full stop is a dot")
            };
            let out = (dot, Vec2::new(0.6, 0.8));
            for scale in STROKE_SCALES {
                for (text, (start, way)) in [("A", diagonal), ("O", side), ("/", end), (".", out)] {
                    let width = ramp(face, text, start, way, scale);
                    assert!(
                        (0.75..=2.0).contains(&width),
                        "{} {text:?} at {scale}: {width}",
                        face.name
                    );
                }
            }
        }
    }

    /// Glyphs that could be taken for each other differ: I, l and 1, and O and 0, in at least 8 %
    /// of the pixels that either inks at scale 4, and every other pair in at least 2 %.
    #[test]
    fn every_two_glyphs_differ_at_scale_4() {
        const CLOSE: [(char, char); 4] = [('I', 'l'), ('I', '1'), ('l', '1'), ('O', '0')];
        for face in &strokes::FACES {
            let inked: Vec<(char, Vec<bool>)> = strokes::GLYPHS
                .iter()
                .filter(|glyph| glyph.character != ' ')
                .map(|glyph| {
                    let canvas = stroke_ink(face, &glyph.character.to_string(), 4.0, 60, 60);
                    let pixels = bytes(canvas).chunks(4).map(|rgba| rgba[0] > 127).collect();
                    (glyph.character, pixels)
                })
                .collect();
            for (i, (a, first)) in inked.iter().enumerate() {
                for (b, second) in &inked[i + 1..] {
                    let union = first.iter().zip(second).filter(|(x, y)| **x || **y).count();
                    let differ = first.iter().zip(second).filter(|(x, y)| x != y).count();
                    let share = differ as f32 / union as f32;
                    let close = CLOSE.contains(&(*a, *b)) || CLOSE.contains(&(*b, *a));
                    let least = if close { 0.08 } else { 0.02 };
                    assert!(
                        share >= least,
                        "{}: {a:?} and {b:?} differ in {share}",
                        face.name
                    );
                }
            }
        }
    }

    #[test]
    fn the_stroke_font_draws_the_same_bytes_cuts_at_the_edges_and_skips_what_cannot_draw() {
        let face = &strokes::BOOK;
        let draw_once = || {
            let mut canvas = canvas(300, 80, [40, 40, 36, 255]);
            draw_in(&mut canvas, "Rusted Hatchet", 7, 9, style(PALE, 3.5), face);
            bytes(canvas)
        };
        assert_eq!(draw_once(), draw_once());
        // Cut by the left and top edges of a small canvas, the text shows what the wide one does.
        let mut wide = canvas(200, 100, [30, 30, 30, 255]);
        draw_in(&mut wide, "Hide Cap", 24, 14, style(PALE, 4.0), face);
        let mut cut = canvas(80, 30, [30, 30, 30, 255]);
        draw_in(
            &mut cut,
            "Hide Cap",
            24 - 30,
            14 - 20,
            style(PALE, 4.0),
            face,
        );
        let mut inked = 0;
        for y in 0..30 {
            for x in 0..80 {
                assert_eq!(cut.pixel(x, y), wide.pixel(x + 30, y + 20), "at ({x}, {y})");
                inked += usize::from(cut.pixel(x, y) != Some([30, 30, 30, 255]));
            }
        }
        assert!(
            inked > 100,
            "the cut canvas shows the text ({inked} pixels)"
        );
        let before = bytes(canvas(60, 40, [30, 30, 30, 255]));
        for (x, y) in [
            (i32::MIN, 5),
            (5, i32::MIN),
            (i32::MAX, 5),
            (5, i32::MAX),
            (1_000_000, 1_000_000),
            (-1_000_000, -1_000_000),
        ] {
            let mut canvas = canvas(60, 40, [30, 30, 30, 255]);
            draw_in(&mut canvas, "Hide Cap", x, y, style(PALE, 4.0), face);
            assert_eq!(bytes(canvas), before, "text at ({x}, {y})");
        }
        for scale in [
            0.0,
            -3.0,
            f32::NAN,
            f32::INFINITY,
            1e-10,
            MIN_SCALE.next_down(),
        ] {
            let mut canvas = canvas(60, 40, [30, 30, 30, 255]);
            draw_in(&mut canvas, "Hide", 2, 2, style(PALE, scale), face);
            assert_eq!(bytes(canvas), before, "scale {scale}");
        }
        let mut nothing = canvas(60, 40, [30, 30, 30, 255]);
        draw_in(
            &mut nothing,
            "Hide",
            2,
            2,
            style([255, 255, 255, 0], 4.0),
            face,
        );
        draw_in(&mut nothing, "", 2, 2, style(PALE, 4.0), face);
        draw_in(&mut nothing, "   ", 2, 2, style(PALE, 4.0), face);
        assert_eq!(bytes(nothing), before, "no colour, no text or only spaces");
        for scale in [1.0, 40.0] {
            let mut canvas = canvas(60, 40, [30, 30, 30, 255]);
            draw_in(&mut canvas, "Hi", 2, 2, style(PALE, scale), face);
            assert_ne!(bytes(canvas), before, "scale {scale}");
        }
    }

    #[test]
    fn the_stroke_fonts_shadow_lies_below_and_right_and_its_alpha_follows_the_colour() {
        let face = &strokes::BOOK;
        let ground = [128, 128, 128, 255];
        let mut full = canvas(100, 80, ground);
        draw_in(&mut full, "I", 20, 20, style(WHITE, 4.0), face);
        let stem = straight(face, "I", face.main, 1)[0];
        let middle =
            on_canvas((stem.0 + stem.1) * 0.5, 4.0) - Vec2::splat(10.0) + Vec2::splat(20.0);
        let half = face.main.reach().x * 4.0;
        let (x, y) = (middle.x, middle.y as i32);
        let at = |canvas: &Canvas, x: f32| canvas.pixel(x.floor() as i32, y).unwrap()[0];
        assert_eq!(
            at(&full, x - half - 2.0),
            128,
            "left of the stem, no shadow"
        );
        let right = at(&full, x + half + 1.0);
        assert!(right < 128, "right of the stem: {right}");
        let mut faint = canvas(100, 80, ground);
        draw_in(
            &mut faint,
            "I",
            20,
            20,
            style([255, 255, 255, 128], 4.0),
            face,
        );
        let shadowed = at(&faint, x + half + 1.0);
        assert!(
            shadowed > right && shadowed < 128,
            "a half alpha, a half shadow: {shadowed}"
        );
        let mut dark = canvas(100, 80, BLACK);
        draw_in(
            &mut dark,
            "I",
            20,
            20,
            style([255, 255, 255, 128], 4.0),
            face,
        );
        assert!(at(&dark, x).abs_diff(128) <= 1, "a half alpha in the stem");
    }

    /// The cost of every text of the equipment screen, in the pixel font and in each face of the
    /// stroke font, at 1280 x 720 and 1707 x 720; each face's is to stay under 5 ms. A timing, so
    /// ignored by default: run it with
    /// `mise exec -- cargo test --release text_cost -- --ignored --nocapture`.
    #[test]
    #[ignore = "a timing, for a release build"]
    fn text_cost() {
        use std::time::Instant;
        const ROUNDS: usize = 41;
        let strings: Vec<&str> = crate::game::texts::ALL
            .iter()
            .copied()
            .chain(["88.8 / 18.0"])
            .collect();
        for (width, height) in [(1280, 720), (1707, 720)] {
            let size = PictureSize { width, height };
            let scale = crate::ui::equipment::layout(size).text_scale();
            let mut costs = Vec::new();
            static FACES: [Face; strokes::FACES.len()] = strokes::FACES;
            let fonts = [Font::Pixel]
                .into_iter()
                .chain(FACES.iter().map(Font::Stroke));
            for font in fonts {
                let mut canvas = Canvas::new(size);
                // The median of the rounds, so a pause of the machine does not count.
                let mut rounds: Vec<f64> = (0..ROUNDS)
                    .map(|_| {
                        let start = Instant::now();
                        for (i, text) in strings.iter().enumerate() {
                            let (x, y) = (40 + (i as i32 % 2) * 600, 20 + (i as i32 / 2) * 70);
                            font.draw(&mut canvas, text, x, y, style(PALE, scale));
                        }
                        start.elapsed().as_secs_f64() * 1000.0
                    })
                    .collect();
                rounds.sort_by(f64::total_cmp);
                let millis = rounds[rounds.len() / 2];
                println!("{} at {width} x {height}: {millis:.2} ms", font.name());
                costs.push(millis);
            }
            for cost in &costs[1..] {
                assert!(*cost < 5.0, "a face of the stroke font takes {cost} ms");
            }
        }
    }

    /// A font the faces' sheet draws: the pixel font or a face of the stroke font.
    #[derive(Clone, Copy)]
    enum Font {
        Pixel,
        Stroke(&'static Face),
    }

    impl Font {
        fn name(self) -> &'static str {
            match self {
                Font::Pixel => "Pixel",
                Font::Stroke(face) => face.name,
            }
        }

        fn draw(self, canvas: &mut Canvas, text: &str, x: i32, y: i32, style: Style) {
            match self {
                Font::Pixel => draw(canvas, text, x, y, style),
                Font::Stroke(face) => draw_in(canvas, text, x, y, style, face),
            }
        }

        fn wrap(self, text: &str, width: i32, scale: f32) -> Vec<&str> {
            match self {
                Font::Pixel => wrap(text, width, scale),
                Font::Stroke(face) => wrap_in(face, text, width, scale),
            }
        }
    }

    /// For each candidate face and for the pixel font beside them, in a column of its own: its
    /// name, every glyph, then every string the game shows and the samples of the text sheet at
    /// the scales the screens use, over the HUD's dark metal and then over the forest sky, in
    /// `target/shots/font-faces.png`, to choose a face from.
    #[test]
    fn font_faces_are_drawn_side_by_side_to_target_shots() {
        const GLYPH_LINES: [&str; 6] = [
            "ABCDEFGHIJKLM",
            "NOPQRSTUVWXYZ",
            "abcdefghijklm",
            "nopqrstuvwxyz",
            "0123456789",
            ".,:;/'!?()-",
        ];
        const SAMPLES: [&str; 5] = [
            "The mist lets you walk.",
            "Take it, open your pack: 18/14!",
            "Up the cleft (north?) - yes.",
            "Il1 O0 oae ceo nhr uv rn m",
            "Hello, I am Ilsa; fill it?",
        ];
        const SCALES: [f32; 4] = [2.5, 3.0, 4.0, 6.0];
        const COLUMN: i32 = 760;
        const LINE_WIDTH: i32 = COLUMN - 40;
        static STROKE_FACES: [Face; strokes::FACES.len()] = strokes::FACES;
        let fonts: Vec<Font> = STROKE_FACES
            .iter()
            .map(Font::Stroke)
            .chain([Font::Pixel])
            .collect();
        // The rows of a column, as (scale, text, top): the name, the glyphs at 6 and at 3, then
        // the strings at each scale once over the metal and once over the sky.
        let rows_of = |font: Font| {
            let mut rows: Vec<(f32, &str, i32)> = Vec::new();
            let mut next = 10;
            for scale in [6.0, 3.0] {
                for line in GLYPH_LINES {
                    for part in font.wrap(line, LINE_WIDTH, scale) {
                        rows.push((scale, part, next));
                        next += line_height(scale);
                    }
                }
                next += 10;
            }
            let glyphs_end = next;
            let mut panel = Vec::new();
            let mut down = 10;
            for scale in SCALES {
                for text in crate::game::texts::ALL.iter().chain(&SAMPLES) {
                    for part in font.wrap(text, LINE_WIDTH, scale) {
                        panel.push((scale, part, down));
                        down += line_height(scale);
                    }
                }
                down += 14;
            }
            (rows, glyphs_end, panel, down)
        };
        let columns: Vec<_> = fonts.iter().map(|&font| (font, rows_of(font))).collect();
        let head = 60;
        let glyphs_end = columns.iter().map(|(_, c)| c.1).max().unwrap();
        let panel_height = columns.iter().map(|(_, c)| c.3).max().unwrap();
        let width = (COLUMN * fonts.len() as i32) as u32;
        let height = (head + glyphs_end + 2 * panel_height) as u32;
        let mut sheet = canvas(width, height, [14, 14, 12, 255]);
        let metal_area = Rect {
            x: 0,
            y: head + glyphs_end,
            w: width as i32,
            h: panel_height,
        };
        metal(&mut sheet, metal_area);
        let sky_area = Rect {
            y: head + glyphs_end + panel_height,
            ..metal_area
        };
        sheet.fill(sky_area, [0x69, 0x71, 0x78, 255]);
        for (index, (font, (rows, _, panel, _))) in columns.iter().enumerate() {
            let left = index as i32 * COLUMN + 20;
            Font::Pixel.draw(&mut sheet, font.name(), left, 14, style(WHITE, 4.0));
            for &(scale, text, top) in rows {
                font.draw(&mut sheet, text, left, head + top, style(PALE, scale));
            }
            for area in [metal_area, sky_area] {
                for &(scale, text, top) in panel {
                    font.draw(&mut sheet, text, left, area.y + top, style(PALE, scale));
                }
            }
        }
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/shots");
        std::fs::create_dir_all(&folder).unwrap();
        let image = sheet.finish();
        crate::headless::write_png(&folder.join("font-faces.png"), width, height, &image.rgba)
            .unwrap();
    }
}
