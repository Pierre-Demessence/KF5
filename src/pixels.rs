//! The image the overlay draws on: an RGBA canvas on the CPU, non-premultiplied, that the HUD, the
//! screens and the text share. The image is sized by the picture rule at [`OVERLAY_LINES`] lines
//! whatever the 3D picture's lines (`docs/technical/rendering.md`). Pure: no GPU.

use crate::render::{OverlayImage, PictureSize};

/// The lines of the overlay image: at 16:9 it is 1280 x 720 whatever the window's size, and in
/// other shapes it keeps its height and takes the width that fits.
pub const OVERLAY_LINES: u32 = 720;

/// A colour as non-premultiplied RGBA.
pub type Colour = [u8; 4];

/// A box in signed image pixels; it can reach outside the image.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn contains(&self, x: i32, y: i32) -> bool {
        (self.x..self.x + self.w).contains(&x) && (self.y..self.y + self.h).contains(&y)
    }

    pub fn inset(&self, by: i32) -> Rect {
        Rect {
            x: self.x + by,
            y: self.y + by,
            w: self.w - 2 * by,
            h: self.h - 2 * by,
        }
    }
}

/// The image being drawn: it starts transparent, and pixels outside it are dropped.
#[derive(Clone)]
pub struct Canvas {
    size: PictureSize,
    width: i32,
    height: i32,
    rgba: Vec<u8>,
}

impl Canvas {
    /// A transparent canvas of `size`.
    pub fn new(size: PictureSize) -> Self {
        Self {
            size,
            width: size.width as i32,
            height: size.height as i32,
            rgba: vec![0; size.width as usize * size.height as usize * 4],
        }
    }

    pub fn bounds(&self) -> Rect {
        Rect {
            x: 0,
            y: 0,
            w: self.width,
            h: self.height,
        }
    }

    /// Replaces the pixel, alpha included.
    pub fn set(&mut self, x: i32, y: i32, colour: Colour) {
        if let Some(at) = self.index(x, y) {
            self.rgba[at..at + 4].copy_from_slice(&colour);
        }
    }

    /// Lays `colour` over the pixel by its alpha: opaque replaces the pixel, transparent leaves
    /// it, and in between the two mix, the pixel's own alpha included.
    pub fn blend(&mut self, x: i32, y: i32, colour: Colour) {
        if let Some(at) = self.index(x, y) {
            let below = [
                self.rgba[at],
                self.rgba[at + 1],
                self.rgba[at + 2],
                self.rgba[at + 3],
            ];
            self.rgba[at..at + 4].copy_from_slice(&over(colour, below));
        }
    }

    /// Replaces the pixels of `rect`, alpha included.
    pub fn fill(&mut self, rect: Rect, colour: Colour) {
        for y in rect.y.max(0)..(rect.y + rect.h).min(self.height) {
            for x in rect.x.max(0)..(rect.x + rect.w).min(self.width) {
                self.set(x, y, colour);
            }
        }
    }

    /// Lays `colour` over the pixels of `rect` by its alpha (see [`Canvas::blend`]).
    pub fn fill_blend(&mut self, rect: Rect, colour: Colour) {
        for y in rect.y.max(0)..(rect.y + rect.h).min(self.height) {
            for x in rect.x.max(0)..(rect.x + rect.w).min(self.width) {
                self.blend(x, y, colour);
            }
        }
    }

    /// Lays a straight-alpha RGBA image of `width` columns over the canvas with its top left
    /// corner at `(x, y)`: its rows follow one another, top row first, so its height is the bytes
    /// over `width * 4`. Each pixel goes over the canvas's by its alpha, as [`Canvas::blend`] does
    /// (a fully transparent one leaves the canvas as it is), and what falls outside is dropped.
    pub fn draw_rgba(&mut self, x: i32, y: i32, width: u32, rgba: &[u8]) {
        let width = width as usize;
        if width == 0 {
            return;
        }
        debug_assert_eq!(rgba.len() % (width * 4), 0, "the image is whole rows");
        // The columns of an image row that land inside the canvas: `from..to`.
        let from = (-i64::from(x)).clamp(0, width as i64) as usize;
        let to = (i64::from(self.width) - i64::from(x)).clamp(0, width as i64) as usize;
        if from >= to {
            return;
        }
        let canvas_width = self.width as usize;
        for (row, source) in rgba.chunks_exact(width * 4).enumerate() {
            let at_y = i64::from(y) + row as i64;
            if !(0..i64::from(self.height)).contains(&at_y) {
                continue;
            }
            let start = (at_y as usize * canvas_width + (i64::from(x) + from as i64) as usize) * 4;
            let (above, _) = source[from * 4..to * 4].as_chunks::<4>();
            let (below, _) = self.rgba[start..start + (to - from) * 4].as_chunks_mut::<4>();
            for (above, below) in above.iter().zip(below) {
                match above[3] {
                    0 => {}
                    255 => *below = *above,
                    _ => *below = over(*above, *below),
                }
            }
        }
    }

    /// The pixel's colour, alpha included, or `None` outside the image.
    pub fn pixel(&self, x: i32, y: i32) -> Option<Colour> {
        self.index(x, y).map(|at| {
            [
                self.rgba[at],
                self.rgba[at + 1],
                self.rgba[at + 2],
                self.rgba[at + 3],
            ]
        })
    }

    /// The finished image.
    pub fn finish(self) -> OverlayImage {
        OverlayImage {
            size: self.size,
            rgba: self.rgba,
        }
    }

    /// The offset of the pixel's first byte, or `None` outside the image.
    fn index(&self, x: i32, y: i32) -> Option<usize> {
        ((0..self.width).contains(&x) && (0..self.height).contains(&y))
            .then(|| (y as usize * self.width as usize + x as usize) * 4)
    }
}

/// `above` laid over `below`, both non-premultiplied: the result's alpha is
/// `a + b * (1 - a)` and its colour is the two colours weighted by their share of that alpha.
fn over(above: Colour, below: Colour) -> Colour {
    let (a, b) = (u32::from(above[3]), u32::from(below[3]));
    // The result's alpha, scaled by 255 * 255 so the colour below divides exactly.
    let alpha = a * 255 + b * (255 - a);
    if alpha == 0 {
        return [0; 4];
    }
    let channel = |top: u8, bottom: u8| {
        let mixed = u32::from(top) * a * 255 + u32::from(bottom) * b * (255 - a);
        ((mixed + alpha / 2) / alpha) as u8
    };
    [
        channel(above[0], below[0]),
        channel(above[1], below[1]),
        channel(above[2], below[2]),
        ((alpha + 127) / 255) as u8,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Colour = [255, 0, 0, 255];
    const BLUE: Colour = [0, 0, 255, 255];

    fn canvas(width: u32, height: u32) -> Canvas {
        Canvas::new(PictureSize { width, height })
    }

    fn pixel(canvas: &Canvas, x: i32, y: i32) -> Colour {
        let at = canvas.index(x, y).expect("inside the canvas");
        canvas.rgba[at..at + 4].try_into().unwrap()
    }

    #[test]
    fn a_new_canvas_is_transparent_and_finishes_into_an_image_of_its_size() {
        let canvas = canvas(5, 3);
        assert_eq!(
            canvas.bounds(),
            Rect {
                x: 0,
                y: 0,
                w: 5,
                h: 3
            }
        );
        let image = canvas.finish();
        assert_eq!(
            image.size,
            PictureSize {
                width: 5,
                height: 3
            }
        );
        assert_eq!(image.rgba, vec![0; 5 * 3 * 4]);
    }

    #[test]
    fn set_replaces_a_pixel_and_drops_one_outside() {
        let mut canvas = canvas(4, 4);
        canvas.set(1, 2, [1, 2, 3, 4]);
        assert_eq!(pixel(&canvas, 1, 2), [1, 2, 3, 4]);
        canvas.set(-1, 0, RED);
        canvas.set(0, -1, RED);
        canvas.set(4, 0, RED);
        canvas.set(0, 4, RED);
        assert_eq!(canvas.finish().rgba.iter().filter(|b| **b != 0).count(), 4);
    }

    #[test]
    fn fill_replaces_the_pixels_of_the_rect_and_clips_it_to_the_canvas() {
        let mut canvas = canvas(6, 4);
        canvas.fill(
            Rect {
                x: 4,
                y: 2,
                w: 10,
                h: 10,
            },
            RED,
        );
        for (x, y) in [(4, 2), (5, 2), (4, 3), (5, 3)] {
            assert_eq!(pixel(&canvas, x, y), RED, "{x} {y}");
        }
        assert_eq!(pixel(&canvas, 3, 3), [0; 4]);
        assert_eq!(pixel(&canvas, 4, 1), [0; 4]);
        canvas.fill(
            Rect {
                x: -5,
                y: -5,
                w: 6,
                h: 6,
            },
            BLUE,
        );
        assert_eq!(pixel(&canvas, 0, 0), BLUE);
        assert_eq!(pixel(&canvas, 1, 1), [0; 4]);
        canvas.fill(
            Rect {
                x: 100,
                y: 100,
                w: 5,
                h: 5,
            },
            RED,
        );
    }

    #[test]
    fn an_opaque_colour_blended_over_anything_replaces_it() {
        let mut canvas = canvas(2, 1);
        canvas.set(0, 0, BLUE);
        canvas.blend(0, 0, RED);
        assert_eq!(pixel(&canvas, 0, 0), RED);
        canvas.set(1, 0, [10, 20, 30, 40]);
        canvas.blend(1, 0, RED);
        assert_eq!(pixel(&canvas, 1, 0), RED);
    }

    #[test]
    fn a_transparent_colour_blended_over_a_pixel_leaves_it() {
        let mut canvas = canvas(2, 1);
        canvas.set(0, 0, BLUE);
        canvas.blend(0, 0, [255, 255, 255, 0]);
        assert_eq!(pixel(&canvas, 0, 0), BLUE);
        canvas.blend(1, 0, [255, 255, 255, 0]);
        assert_eq!(
            pixel(&canvas, 1, 0),
            [0; 4],
            "a transparent pixel stays transparent"
        );
    }

    #[test]
    fn half_red_over_opaque_blue_mixes_the_two_and_stays_opaque() {
        let mut canvas = canvas(1, 1);
        canvas.set(0, 0, BLUE);
        canvas.blend(0, 0, [255, 0, 0, 128]);
        // 255 * 128 / 255 = 128 of red and 255 * 127 / 255 = 127 of blue.
        assert_eq!(pixel(&canvas, 0, 0), [128, 0, 127, 255]);
    }

    #[test]
    fn a_translucent_colour_over_a_transparent_pixel_keeps_its_colour_and_its_alpha() {
        let mut canvas = canvas(1, 1);
        canvas.blend(0, 0, [200, 100, 50, 128]);
        assert_eq!(pixel(&canvas, 0, 0), [200, 100, 50, 128]);
    }

    #[test]
    fn two_translucent_layers_add_their_alpha_as_one_minus_the_product_of_what_lets_through() {
        let mut canvas = canvas(1, 1);
        canvas.blend(0, 0, [255, 0, 0, 128]);
        canvas.blend(0, 0, [255, 0, 0, 128]);
        // 255 * (1 - (127 / 255)^2) = 191.5.
        assert_eq!(pixel(&canvas, 0, 0), [255, 0, 0, 192]);
        // Blue below a translucent red keeps its share of the colour.
        let mut canvas = canvas_with(BLUE);
        canvas.blend(0, 0, [255, 0, 0, 64]);
        let [r, g, b, a] = pixel(&canvas, 0, 0);
        assert_eq!((g, a), (0, 255));
        assert!(
            (i32::from(r) - 64).abs() <= 1 && (i32::from(b) - 191).abs() <= 1,
            "{r} {b}"
        );
    }

    fn canvas_with(colour: Colour) -> Canvas {
        let mut canvas = canvas(1, 1);
        canvas.set(0, 0, colour);
        canvas
    }

    #[test]
    fn blending_over_an_opaque_pixel_rounds_to_the_nearest_level() {
        for alpha in [0u8, 1, 127, 128, 254, 255] {
            for channel in [0u8, 1, 100, 255] {
                // The result stays opaque and each channel is the share of the colour above.
                let mixed = over([channel, 0, 0, alpha], [0, 0, 0, 255]);
                let expected = f64::from(channel) * f64::from(alpha) / 255.0;
                assert_eq!(mixed[3], 255);
                assert!(
                    (f64::from(mixed[0]) - expected).abs() <= 0.51,
                    "{channel} at {alpha}: {}",
                    mixed[0]
                );
            }
        }
    }

    #[test]
    fn fill_blend_mixes_the_pixels_of_the_rect_and_leaves_the_rest() {
        let mut canvas = canvas(4, 2);
        canvas.fill(canvas.bounds(), BLUE);
        canvas.fill_blend(
            Rect {
                x: 2,
                y: 0,
                w: 10,
                h: 1,
            },
            [255, 0, 0, 128],
        );
        assert_eq!(pixel(&canvas, 2, 0), [128, 0, 127, 255]);
        assert_eq!(pixel(&canvas, 3, 0), [128, 0, 127, 255]);
        assert_eq!(pixel(&canvas, 1, 0), BLUE);
        assert_eq!(pixel(&canvas, 2, 1), BLUE);
    }

    /// A 3 x 2 image holding every kind of alpha: opaque, transparent, translucent.
    const IMAGE: [u8; 24] = [
        255, 0, 0, 255, 0, 255, 0, 0, 0, 0, 255, 128, //
        0, 0, 255, 255, 255, 0, 0, 128, 9, 9, 9, 0,
    ];

    /// The same image laid pixel by pixel with `blend`, the slow way `draw_rgba` must agree with.
    fn blended_by_hand(mut canvas: Canvas, x: i32, y: i32) -> Canvas {
        for (i, pixel) in IMAGE.chunks(4).enumerate() {
            let at = (x + (i % 3) as i32, y + (i / 3) as i32);
            canvas.blend(at.0, at.1, [pixel[0], pixel[1], pixel[2], pixel[3]]);
        }
        canvas
    }

    fn backdrop() -> Canvas {
        let mut canvas = canvas(5, 4);
        canvas.fill(canvas.bounds(), [10, 20, 30, 255]);
        canvas
    }

    #[test]
    fn draw_rgba_copies_opaque_pixels_skips_transparent_ones_and_blends_the_rest() {
        let mut canvas = backdrop();
        canvas.draw_rgba(1, 1, 3, &IMAGE);
        assert_eq!(pixel(&canvas, 1, 1), RED, "opaque replaces");
        assert_eq!(
            pixel(&canvas, 2, 1),
            [10, 20, 30, 255],
            "transparent leaves"
        );
        assert_ne!(pixel(&canvas, 3, 1), [10, 20, 30, 255], "translucent mixes");
        assert_eq!(pixel(&canvas, 0, 0), [10, 20, 30, 255], "outside the image");
        let by_hand = blended_by_hand(backdrop(), 1, 1);
        assert_eq!(canvas.finish().rgba, by_hand.finish().rgba);
    }

    #[test]
    fn draw_rgba_over_a_transparent_canvas_keeps_the_images_bytes() {
        let mut canvas = canvas(3, 2);
        canvas.draw_rgba(0, 0, 3, &IMAGE);
        let mut expected = IMAGE;
        // A transparent pixel stays the canvas's own transparent black.
        expected[20..24].copy_from_slice(&[0; 4]);
        expected[4..8].copy_from_slice(&[0; 4]);
        assert_eq!(canvas.finish().rgba, expected);
    }

    #[test]
    fn draw_rgba_drops_what_falls_outside_the_canvas_on_every_side() {
        for (x, y) in [
            (-1, -1),
            (-2, 0),
            (3, 2),
            (4, 3),
            (0, 3),
            (4, 0),
            (-9, 1),
            (1, 9),
            (7, 7),
            (-3, -2),
        ] {
            let mut canvas = backdrop();
            canvas.draw_rgba(x, y, 3, &IMAGE);
            let by_hand = blended_by_hand(backdrop(), x, y);
            assert_eq!(
                canvas.finish().rgba,
                by_hand.finish().rgba,
                "image at {x}, {y}"
            );
        }
        // Far away, where the arithmetic of a corner could overflow, nothing is drawn.
        for (x, y) in [(i32::MAX, 0), (i32::MIN, 0), (0, i32::MAX), (0, i32::MIN)] {
            let mut canvas = backdrop();
            canvas.draw_rgba(x, y, 3, &IMAGE);
            assert_eq!(canvas.finish().rgba, backdrop().finish().rgba, "{x} {y}");
        }
    }

    #[test]
    fn draw_rgba_of_an_empty_image_does_nothing() {
        let mut canvas = backdrop();
        canvas.draw_rgba(0, 0, 0, &[]);
        canvas.draw_rgba(0, 0, 3, &[]);
        assert_eq!(canvas.finish().rgba, backdrop().finish().rgba);
    }

    #[test]
    fn pixel_reads_the_colour_and_none_outside() {
        let mut canvas = canvas(3, 2);
        canvas.set(2, 1, [1, 2, 3, 4]);
        assert_eq!(canvas.pixel(2, 1), Some([1, 2, 3, 4]));
        assert_eq!(canvas.pixel(0, 0), Some([0; 4]));
        for (x, y) in [(-1, 0), (0, -1), (3, 0), (0, 2)] {
            assert_eq!(canvas.pixel(x, y), None, "{x} {y}");
        }
    }

    #[test]
    fn a_rect_knows_what_it_contains_and_insets_from_every_side() {
        let rect = Rect {
            x: 2,
            y: 3,
            w: 4,
            h: 5,
        };
        assert!(rect.contains(2, 3) && rect.contains(5, 7));
        assert!(!rect.contains(6, 3) && !rect.contains(2, 8) && !rect.contains(1, 3));
        assert_eq!(
            rect.inset(1),
            Rect {
                x: 3,
                y: 4,
                w: 2,
                h: 3
            }
        );
    }

    #[test]
    fn the_overlay_has_720_lines() {
        assert_eq!(OVERLAY_LINES, 720);
        let size = PictureSize::new((1920, 1080), OVERLAY_LINES);
        assert_eq!((size.width, size.height), (1280, 720));
    }
}
