//! How a layout drawn for one size of overlay is put on another ([`Fit`]). Pure.

use glam::Vec2;

use super::equipment::DESIGN;
use crate::pixels::Rect;
use crate::render::PictureSize;

/// The design of 1280 x 720 scaled whole to fit an overlay: by the height at 16:9 and wider, by the
/// width in a narrower window, and across the middle either way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Fit {
    /// Canvas pixels for each pixel of the design.
    pub scale: f32,
    /// Where the design's top left corner lies on the overlay, in its pixels.
    origin: Vec2,
}

impl Fit {
    /// The design in the middle of an overlay of `size`: what a screen of its own wants.
    pub fn middle(size: PictureSize) -> Fit {
        Fit::at(size, 0.5)
    }

    /// The design against the foot of an overlay of `size`, so what it puts near the foot of the
    /// view stays there in a tall window.
    pub fn foot(size: PictureSize) -> Fit {
        Fit::at(size, 1.0)
    }

    /// The design with `down` of the height it leaves above it.
    fn at(size: PictureSize, down: f32) -> Fit {
        let (width, height) = (size.width as f32, size.height as f32);
        let scale = (height / DESIGN.1).min(width / DESIGN.0);
        Fit {
            scale,
            origin: Vec2::new(
                (width - DESIGN.0 * scale) / 2.0,
                (height - DESIGN.1 * scale) * down,
            ),
        }
    }

    /// The box `[left, top, width, height]` of the design, in the overlay's pixels. Each edge is
    /// rounded on its own, so two boxes that touch in the design still touch.
    pub fn place(&self, [x, y, w, h]: [f32; 4]) -> Rect {
        let left = (self.origin.x + x * self.scale).round() as i32;
        let top = (self.origin.y + y * self.scale).round() as i32;
        let right = (self.origin.x + (x + w) * self.scale).round() as i32;
        let bottom = (self.origin.y + (y + h) * self.scale).round() as i32;
        Rect {
            x: left,
            y: top,
            w: right - left,
            h: bottom - top,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOX: [f32; 4] = [320.0, 540.0, 640.0, 180.0];

    #[test]
    fn the_design_fits_whole_across_the_middle_and_in_the_middle_or_against_the_foot() {
        let rect = |x, y, w, h| Rect { x, y, w, h };
        for (width, height, middle, foot) in [
            (
                1280,
                720,
                rect(320, 540, 640, 180),
                rect(320, 540, 640, 180),
            ),
            (
                1680,
                720,
                rect(520, 540, 640, 180),
                rect(520, 540, 640, 180),
            ),
            (640, 720, rect(160, 450, 320, 90), rect(160, 630, 320, 90)),
            (
                2560,
                1440,
                rect(640, 1080, 1280, 360),
                rect(640, 1080, 1280, 360),
            ),
        ] {
            let size = PictureSize { width, height };
            assert_eq!(Fit::middle(size).place(BOX), middle, "{width} x {height}");
            assert_eq!(Fit::foot(size).place(BOX), foot, "{width} x {height}");
        }
    }
}
