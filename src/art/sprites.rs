//! The four sprites: small glows for the billboards of the world, painted by code like the tiles
//! of [`super::textures`]. Each is 64 x 64 texels or fewer, white or warm light that is brightest
//! at the centre (a tongue of fire at its foot) and fully transparent at the edge.
//! `docs/design/look.md` describes them.

use super::paint::{self, Rgb, hex, smoothstep};
use super::textures::Texture;

/// The small textures that are not tiles: soft glows for the billboards of the world.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SpriteId {
    /// A drifting speck: round and white with a faint halo.
    Mote,
    /// One tongue of fire: a soft teardrop, white-hot in its round foot and fading toward its
    /// tip. The renderer sends up many of them from each fire.
    Flame,
    /// A flame's halo: a soft oval of light, white for the light's colour to tint.
    Glow,
    /// A small bright point.
    Spark,
}

/// Where the middle of a tongue's round foot is, in half-sizes of its sprite below the sprite's
/// centre: the renderer puts it where the tongue leaves the fire.
pub const TONGUE_FOOT: f32 = 0.45;

/// The halo's oval: its reach to each side and up and down, in half-sizes of its sprite.
pub const GLOW_WIDE: f32 = 0.95;
const GLOW_HIGH: f32 = 0.8;
const GLOW_LOW: f32 = 0.6;

impl SpriteId {
    /// In the order they are drawn: motes, then each fire's halo under its tongues, then sparks.
    pub const ALL: [SpriteId; 4] = [
        SpriteId::Mote,
        SpriteId::Glow,
        SpriteId::Flame,
        SpriteId::Spark,
    ];

    /// Lower case, as the `--textures` output writes it.
    pub fn name(self) -> &'static str {
        match self {
            SpriteId::Mote => "mote",
            SpriteId::Flame => "flame",
            SpriteId::Glow => "glow",
            SpriteId::Spark => "spark",
        }
    }

    /// Paints the sprite, 64 x 64 texels or fewer: white or warm light that is brightest at the
    /// centre (a tongue at its foot) and fully transparent at the edge, with straight alpha. Meant
    /// for additive or alpha blending, so its colour is never dark.
    pub fn generate(self) -> Texture {
        match self {
            SpriteId::Mote => sprite(64, |x, y| {
                let r = (x * x + y * y).sqrt();
                let core = 1.0 - smoothstep(0.07, 0.30, r);
                let halo = 0.22 * squared(1.0 - smoothstep(0.0, 1.0, r));
                ([255.0, 255.0, 255.0], core + halo * (1.0 - core))
            }),
            SpriteId::Flame => sprite(64, |x, y| {
                // One tongue of fire: a soft teardrop, a round foot low in the sprite and a tip
                // near its top, white-hot in its foot and fading as it rises.
                let up = TONGUE_FOOT - y;
                let d = teardrop_distance(x.abs(), up, 0.36, 0.03, 1.05);
                let body = 1.0 - smoothstep(-0.3, 0.06, d);
                let fade = 1.0 - smoothstep(0.2, 1.2, up);
                let heat = 1.0 - smoothstep(-0.36, -0.05, d);
                let colour = paint::mix(hex(0xffb060), hex(0xfff0d0), heat);
                (colour, body * (0.35 + 0.65 * fade))
            }),
            SpriteId::Glow => sprite(64, |x, y| {
                // Shorter below its middle, so that round a fire on the ground it ends before the
                // ground does and no straight edge shows where the ground cuts it.
                let down = if y > 0.0 { GLOW_LOW } else { GLOW_HIGH };
                let e = (squared(x / GLOW_WIDE) + squared(y / down)).sqrt();
                let fall = (1.0 - e).max(0.0);
                // Falls off fast from the middle, so that no edge shows: the air nearest the fire
                // glows, not a ball round it.
                let alpha = (squared(fall) * 1.1).min(1.0);
                ([255.0, 255.0, 255.0], alpha)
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
            // A tongue is brightest in its foot, low in the sprite; the others at the centre.
            let c = if id == SpriteId::Flame {
                texel_of(TONGUE_FOOT, s.width)
            } else {
                s.width / 2
            };
            let d = c - 1;
            let brightest_near = |row: u32| {
                alpha(s.width / 2, row)
                    .max(alpha(s.width / 2 - 1, row))
                    .max(alpha(s.width / 2, row + 1))
                    .max(alpha(s.width / 2 - 1, row + 1))
            };
            let centre = brightest_near(d);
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

    /// The texel, across or down, of a place in half-sizes from the sprite's centre (`y` down).
    fn texel_of(y: f32, size: u32) -> u32 {
        ((y + 1.0) / 2.0 * size as f32) as u32
    }

    #[test]
    fn a_tongue_narrows_and_fades_from_its_white_hot_foot_to_its_tip() {
        let tongue = SpriteId::Flame.generate();
        let size = tongue.width;
        let foot = texel_of(TONGUE_FOOT, size);
        // How wide it is where it is at least half covered, and how strong in its middle, by row.
        let wide = |row: u32| {
            (0..size)
                .filter(|&x| tongue.pixel(x, row)[3] >= 128)
                .count()
        };
        let strong = |row: u32| tongue.pixel(size / 2, row)[3];
        let (low, middle, high) = (foot, foot - size / 4, foot - size / 2);
        // How far across any of it shows, by row: the tip is thin and faint, under half cover.
        let shows = |row: u32| (0..size).filter(|&x| tongue.pixel(x, row)[3] > 0).count();
        assert!(
            shows(low) > shows(middle) && shows(middle) > shows(high) && shows(high) > 0,
            "{} {} {}",
            shows(low),
            shows(middle),
            shows(high)
        );
        assert!(wide(low) > wide(middle));
        assert!(strong(low) > strong(middle) && strong(middle) > strong(high));
        assert!(strong(high) > 0, "the tip still shows");
        // Half again as tall as it is wide: a tongue, not a ball.
        let rows = (0..size).filter(|&row| wide(row) > 0).count();
        assert!(2 * rows > 3 * wide(low), "{rows} rows, {} wide", wide(low));
        // White-hot in its foot, more orange at its edge, for the renderer's tint to warm.
        let hot = tongue.pixel(size / 2, foot);
        assert!(hot[0] == 255 && hot[1] > 0xe0 && hot[2] > 0xb8, "{hot:?}");
        let edge = (size / 2..size)
            .find(|&x| tongue.pixel(x, foot)[3] < 64)
            .unwrap();
        let side = tongue.pixel(edge, foot);
        assert!(side[2] + 0x30 < hot[2], "{side:?} beside {hot:?}");
    }

    #[test]
    fn the_glow_is_a_white_oval_wider_than_tall_and_the_mote_white_and_the_spark_warm() {
        let glow = SpriteId::Glow.generate();
        assert_eq!(&glow.pixel(32, 32)[..3], [255, 255, 255]);
        let reach = |step: &dyn Fn(u32) -> (u32, u32)| {
            (0..32)
                .take_while(|&k| glow.pixel(step(k).0, step(k).1)[3] > 0)
                .count()
        };
        let (across, down) = (reach(&|k| (32 + k, 32)), reach(&|k| (32, 32 + k)));
        assert!(
            across as f32 > 1.4 * down as f32,
            "{across} across, {down} down"
        );
        // It falls off from the middle all the way out, fast, with no flat top: half way out it
        // is faint already, so no edge reads as the rim of a ball.
        let alphas: Vec<u8> = (0..across as u32)
            .map(|k| glow.pixel(32 + k, 32)[3])
            .collect();
        assert!(alphas.windows(2).all(|w| w[1] <= w[0]), "{alphas:?}");
        assert!(
            alphas[across / 2] < 100 && alphas[across / 2] > 30,
            "{alphas:?}"
        );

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
