//! Text on the overlay: a string of the pixel font (`src/font.rs`) drawn on a [`Canvas`] at any size,
//! alpha-blended over what is there, with a soft shadow under it. It is the one text tool of the game:
//! the equipment screen, the prompts, the hints, the conversation, the title and the menus draw with
//! it. Pure: no GPU, no window and no clock.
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

use super::shape::smoothstep;
use crate::font::{self, Bitmap, GLYPH_HEIGHT};
use crate::pixels::{Canvas, Colour};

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
    let fits = |line: &str| size(line, scale).0 <= width;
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

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::art::noise::plane;
    use crate::font::GLYPHS;
    use crate::pixels::Rect;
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
}
