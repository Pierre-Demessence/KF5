//! The three sprites: small glows for the billboards of the world, painted by code like the tiles
//! of [`super::textures`]. Each is 64 x 64 texels or fewer, white or warm light that is brightest
//! at the centre and fully transparent at the edge. `docs/design/look.md` describes them.

use super::paint::{self, Rgb, hex, smoothstep};
use super::textures::Texture;

/// The small textures that are not tiles: soft glows for the billboards of the world.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SpriteId {
    /// A drifting speck: round and white with a faint halo.
    Mote,
    /// A torch's flame: a glowing teardrop with a warm core.
    Flame,
    /// A small bright point.
    Spark,
}

impl SpriteId {
    pub const ALL: [SpriteId; 3] = [SpriteId::Mote, SpriteId::Flame, SpriteId::Spark];

    /// Lower case, as the `--textures` output writes it.
    pub fn name(self) -> &'static str {
        match self {
            SpriteId::Mote => "mote",
            SpriteId::Flame => "flame",
            SpriteId::Spark => "spark",
        }
    }

    /// Paints the sprite, 64 x 64 texels or fewer: white or warm light that is brightest at the
    /// centre and fully transparent at the edge, with straight alpha. Meant for additive or
    /// alpha blending, so its colour is never dark.
    pub fn generate(self) -> Texture {
        match self {
            SpriteId::Mote => sprite(64, |x, y| {
                let r = (x * x + y * y).sqrt();
                let core = 1.0 - smoothstep(0.07, 0.30, r);
                let halo = 0.22 * squared(1.0 - smoothstep(0.0, 1.0, r));
                ([255.0, 255.0, 255.0], core + halo * (1.0 - core))
            }),
            SpriteId::Flame => sprite(64, |x, y| {
                // A teardrop: a round foot at (0, 0.06) and a thin tip at (0, -0.7), `d` is the
                // distance outside its edge (negative inside).
                let d = teardrop_distance(x.abs(), 0.06 - y, 0.40, 0.04, 0.76);
                let r = (x * x + y * y).sqrt();
                let halo = 0.2 * squared(1.0 - smoothstep(0.0, 1.0, r));
                let glow = 0.35 * (1.0 - smoothstep(0.0, 0.5, d));
                let body = 1.0 - smoothstep(-0.14, 0.08, d);
                let heat = 1.0 - smoothstep(-0.34, -0.1, d);
                let colour = paint::mix(hex(0x9a4d1c), hex(0xd3a260), heat);
                // The glow reaches farther than the sprite's border above the tip, so a window
                // closes everything before the border (r is 0.98 or more there).
                let window = 1.0 - smoothstep(0.6, 0.95, r);
                (colour, body.max(glow).max(halo) * window)
            }),
            SpriteId::Spark => sprite(32, |x, y| {
                let r = (x * x + y * y).sqrt();
                let core = 1.0 - smoothstep(0.04, 0.26, r);
                let halo = 0.5 * squared(1.0 - smoothstep(0.0, 1.0, r));
                ([255.0, 244.0, 214.0], core + halo * (1.0 - core))
            }),
        }
    }
}

/// `x` times itself, the fall-off of a halo. A product and not `powi`, so that the art code uses
/// only operations that are exactly rounded (`AGENTS.md`, Invariants).
fn squared(x: f32) -> f32 {
    x * x
}

/// The signed distance from `(x, y)` (right of the axis, `y` up) to the outline of a teardrop: a
/// circle of radius `foot` at the origin joined by straight sides to a circle of radius `tip` at
/// `(0, length)`. Negative inside. Only `sqrt` and arithmetic, so it is exact everywhere.
fn teardrop_distance(x: f32, y: f32, foot: f32, tip: f32, length: f32) -> f32 {
    let slope = (foot - tip) / length;
    let side = (1.0 - slope * slope).sqrt();
    let along = -slope * x + side * y;
    if along < 0.0 {
        (x * x + y * y).sqrt() - foot
    } else if along > side * length {
        (x * x + (y - length) * (y - length)).sqrt() - tip
    } else {
        side * x + slope * y - foot
    }
}

/// A square sprite of `size` texels from `light`, which takes the position from the centre (each
/// of `x` and `y` from -1 to 1, `y` down) and gives a colour and an alpha from 0 to 1.
fn sprite(size: u32, light: impl Fn(f32, f32) -> (Rgb, f32)) -> Texture {
    let mut rgba = Vec::with_capacity(size as usize * size as usize * 4);
    for row in 0..size {
        for column in 0..size {
            let x = (column as f32 + 0.5) / size as f32 * 2.0 - 1.0;
            let y = (row as f32 + 0.5) / size as f32 * 2.0 - 1.0;
            let (colour, alpha) = light(x, y);
            rgba.extend(colour.map(|c| c.round().clamp(0.0, 255.0) as u8));
            rgba.push((alpha * 255.0).round().clamp(0.0, 255.0) as u8);
        }
    }
    Texture {
        width: size,
        height: size,
        rgba,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sprites_are_small_bright_at_the_centre_and_clear_at_the_edge() {
        for id in SpriteId::ALL {
            let s = id.generate();
            assert!(s.width == s.height && s.width <= 64, "{}", id.name());
            assert_eq!(s.rgba.len(), (s.width * s.height * 4) as usize);
            let alpha = |x: u32, y: u32| s.pixel(x, y)[3];
            let (c, d) = (s.width / 2, s.width / 2 - 1);
            let centre = alpha(c, c)
                .max(alpha(d, d))
                .max(alpha(c, d))
                .max(alpha(d, c));
            let brightest = s
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| p[3])
                .max()
                .unwrap();
            assert_eq!(centre, 255, "{}", id.name());
            assert_eq!(brightest, centre, "{}", id.name());
            for i in 0..s.width {
                for (x, y) in [(i, 0), (i, s.width - 1), (0, i), (s.width - 1, i)] {
                    assert_eq!(alpha(x, y), 0, "{} at {x} {y}", id.name());
                }
            }
            // Light never dark: it adds to what is behind it.
            for p in s.rgba.as_chunks::<4>().0.iter().filter(|p| p[3] > 0) {
                assert!(p[0].max(p[1]).max(p[2]) >= 150, "{}: {p:?}", id.name());
            }
        }
    }

    #[test]
    fn the_flame_has_the_warm_core_of_the_reference_and_the_others_are_white() {
        let flame = SpriteId::Flame.generate();
        let core = flame.pixel(flame.width / 2, flame.height / 2);
        for (got, want) in core.iter().zip([0xd3u8, 0xa2, 0x60]) {
            assert!(got.abs_diff(want) <= 6, "{core:?}");
        }
        let mote = SpriteId::Mote.generate();
        assert_eq!(&mote.pixel(32, 32)[..3], [255, 255, 255]);
        let spark = SpriteId::Spark.generate();
        let p = spark.pixel(16, 16);
        assert!(
            p[0] > 240 && p[1] > 230 && p[2] > 190 && p[0] > p[2],
            "{p:?}"
        );
    }

    #[test]
    fn a_teardrop_is_a_circle_that_tapers_to_a_tip() {
        // On the axis: -foot at the middle of the foot, tip radius beyond the tip.
        assert!((teardrop_distance(0.0, 0.0, 0.4, 0.04, 0.76) + 0.4).abs() < 1e-6);
        assert!((teardrop_distance(0.5, 0.0, 0.4, 0.04, 0.76) - 0.1).abs() < 1e-6);
        assert!((teardrop_distance(0.0, 0.86, 0.4, 0.04, 0.76) - 0.06).abs() < 1e-6);
        // Narrower toward the tip: the edge is nearer the axis higher up.
        let half_width = |y: f32| {
            let mut x = 0.0;
            while teardrop_distance(x, y, 0.4, 0.04, 0.76) < 0.0 {
                x += 0.001;
            }
            x
        };
        assert!(half_width(0.0) > half_width(0.4) && half_width(0.4) > half_width(0.7));
    }
}
