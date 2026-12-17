//! The mip levels of a texture: the picture again at half the size, a quarter and so on down to one
//! texel, so a far surface is smooth and not a shimmer of single texels. Made by code, so every
//! machine gets the same bytes and a test can look at each level. [`mip_chain`] is for tiles and
//! cut-outs, [`glow_chain`] for the soft sprites.

use super::textures::Texture;

/// The alpha byte from which the renderer's alpha test keeps a texel: one half, rounded.
const SOLID: u8 = 128;

/// The most a level's alpha is multiplied by to keep its coverage.
const MAX_GAIN: f32 = 4.0;

/// How many times the gain's search halves its range: far finer than a byte of alpha.
const GAIN_STEPS: u32 = 24;

/// A float image of one mip level: the colour weighted by alpha, the alpha, and the plain average
/// colour (for a block that has no alpha at all).
struct Level {
    width: usize,
    height: usize,
    weighted: Vec<[f32; 3]>,
    alpha: Vec<f32>,
    plain: Vec<[f32; 3]>,
}

impl Level {
    fn of(texture: &Texture) -> Self {
        let (width, height) = (texture.width as usize, texture.height as usize);
        let mut level = Level {
            width,
            height,
            weighted: Vec::with_capacity(width * height),
            alpha: Vec::with_capacity(width * height),
            plain: Vec::with_capacity(width * height),
        };
        for p in texture.rgba.as_chunks::<4>().0 {
            let colour = [f32::from(p[0]), f32::from(p[1]), f32::from(p[2])];
            let alpha = f32::from(p[3]) / 255.0;
            level.weighted.push(colour.map(|c| c * alpha));
            level.alpha.push(alpha);
            level.plain.push(colour);
        }
        level
    }

    /// The level half as wide and as high (at least 1): each texel is the average of the block of
    /// texels it covers, and the colour average is weighted by alpha.
    fn halved(&self) -> Level {
        let (width, height) = ((self.width / 2).max(1), (self.height / 2).max(1));
        let mut next = Level {
            width,
            height,
            weighted: Vec::with_capacity(width * height),
            alpha: Vec::with_capacity(width * height),
            plain: Vec::with_capacity(width * height),
        };
        for y in 0..height {
            for x in 0..width {
                let mut weighted = [0.0; 3];
                let mut plain = [0.0; 3];
                let mut alpha = 0.0;
                let mut count = 0.0;
                for sy in (2 * y)..(2 * y + 2).min(self.height) {
                    for sx in (2 * x)..(2 * x + 2).min(self.width) {
                        let at = sy * self.width + sx;
                        for ch in 0..3 {
                            weighted[ch] += self.weighted[at][ch];
                            plain[ch] += self.plain[at][ch];
                        }
                        alpha += self.alpha[at];
                        count += 1.0;
                    }
                }
                next.weighted.push(weighted.map(|w| w / count));
                next.plain.push(plain.map(|p| p / count));
                next.alpha.push(alpha / count);
            }
        }
        next
    }

    /// How many texels the alpha test keeps once their alpha is multiplied by `gain` and rounded
    /// to a byte.
    fn solid(&self, gain: f32) -> usize {
        self.alpha
            .iter()
            .filter(|&&alpha| byte(alpha * gain) >= SOLID)
            .count()
    }

    /// The gain, from 1 up to `MAX_GAIN`, that brings [`solid`](Self::solid) as close as it can
    /// get to `target`. The count only grows with the gain, so a level that has enough solid
    /// texels keeps 1; the others search for the first gain that reaches the target, halving the
    /// range that holds it, and keep the nearer end.
    fn gain_for(&self, target: usize) -> f32 {
        if self.solid(1.0) >= target {
            return 1.0;
        }
        if self.solid(MAX_GAIN) < target {
            return MAX_GAIN;
        }
        // `below` stays short of the target and `above` reaches it.
        let (mut below, mut above) = (1.0, MAX_GAIN);
        for _ in 0..GAIN_STEPS {
            let middle = (below + above) * 0.5;
            if self.solid(middle) < target {
                below = middle;
            } else {
                above = middle;
            }
        }
        if target - self.solid(below) <= self.solid(above) - target {
            below
        } else {
            above
        }
    }

    /// The level as bytes, its alpha multiplied by `gain`. The colour does not depend on the gain:
    /// it is the weighted colour over the alpha as it was averaged.
    fn texture(&self, gain: f32) -> Texture {
        let mut rgba = Vec::with_capacity(self.width * self.height * 4);
        for at in 0..self.width * self.height {
            let alpha = self.alpha[at];
            // Straight colour is the weighted colour over the alpha; with no alpha the colour
            // beneath stays the plain average, so a bled edge stays bled in the small levels.
            let colour = if alpha > 1e-6 {
                self.weighted[at].map(|w| w / alpha)
            } else {
                self.plain[at]
            };
            rgba.extend(colour.map(|c| c.round().clamp(0.0, 255.0) as u8));
            rgba.push(byte(alpha * gain));
        }
        Texture {
            width: self.width as u32,
            height: self.height as u32,
            rgba,
        }
    }
}

/// A value from 0 to 1 as a byte; a larger one stays 255.
fn byte(unit: f32) -> u8 {
    (unit * 255.0).round().clamp(0.0, 255.0) as u8
}

/// The mip levels of a texture: the texture itself, then each level half as wide and as high
/// (at least 1) down to 1 x 1. A level averages the block of texels it covers. The colour is
/// weighted by alpha, so a cut-out's transparent part does not darken its edge, and every level is
/// rounded from the level-0 average, so the mean colour does not drift down the chain.
///
/// The alpha of a texture that has any texel under 255 is scaled so that a cut-out keeps its
/// shape. The renderer alpha-tests a cut-out at one half, and the plain average of a thin shape
/// falls under one half, so the strands would melt away with distance. Each level's alpha takes a
/// gain of 1 to 4, found so that its share of texels at one half or more is as close as it can
/// get to level 0's. The gain touches the stored alpha only, never the colour, and a texture
/// without transparent texels has the plain average at every level.
pub fn mip_chain(texture: &Texture) -> Vec<Texture> {
    let mut chain = vec![texture.clone()];
    let mut level = Level::of(texture);
    let share = level
        .alpha
        .iter()
        .any(|&alpha| alpha < 1.0)
        .then(|| level.solid(1.0) as f32 / level.alpha.len() as f32);
    while level.width > 1 || level.height > 1 {
        level = level.halved();
        let gain = match share {
            Some(share) => level.gain_for((share * level.alpha.len() as f32).round() as usize),
            None => 1.0,
        };
        chain.push(level.texture(gain));
    }
    chain
}

/// The mip levels of a sprite, a soft glow that is blended and not alpha-tested: the sprite itself,
/// then each level half as wide and as high (at least 1) down to 1 x 1, each texel the average of
/// the block it covers with the colour weighted by alpha. The alpha is the plain average and is
/// never scaled, unlike [`mip_chain`]'s: a glow that grew solid with distance would not be a glow.
pub fn glow_chain(texture: &Texture) -> Vec<Texture> {
    let mut chain = vec![texture.clone()];
    let mut level = Level::of(texture);
    while level.width > 1 || level.height > 1 {
        level = level.halved();
        chain.push(level.texture(1.0));
    }
    chain
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::art::sprites::SpriteId;
    use crate::art::textures::{TextureId, painted};

    fn texture(id: TextureId) -> &'static Texture {
        &painted()[id.layer() as usize]
    }

    /// The share of the texels that the alpha test keeps.
    fn solid_share(texture: &Texture) -> f64 {
        let solid = texture
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[3] >= SOLID)
            .count();
        solid as f64 / (texture.rgba.len() / 4) as f64
    }

    /// The mean colour weighted by alpha, and the mean alpha in levels from 0 to 255.
    fn weighted_mean(texture: &Texture) -> ([f64; 3], f64) {
        let (mut sum, mut weight, mut alpha) = ([0.0; 3], 0.0, 0.0);
        for p in texture.rgba.as_chunks::<4>().0 {
            let a = f64::from(p[3]);
            for ch in 0..3 {
                sum[ch] += f64::from(p[ch]) * a;
            }
            weight += a;
            alpha += a;
        }
        let count = (texture.rgba.len() / 4) as f64;
        (sum.map(|s| s / weight), alpha / count)
    }

    #[test]
    fn a_mip_chain_halves_each_side_down_to_one_texel_and_keeps_the_mean_colour() {
        for id in [
            TextureId::Bark,
            TextureId::StatueStone,
            TextureId::WeepingLeafStrands,
            TextureId::LeafCard,
            TextureId::StormClouds,
        ] {
            let base = texture(id);
            let chain = mip_chain(base);
            assert_eq!(chain.len(), 9, "{}", id.name());
            assert!(&chain[0] == base, "{}", id.name());
            let (colour, alpha) = weighted_mean(base);
            for (level, t) in chain.iter().enumerate() {
                assert_eq!((t.width, t.height), (256 >> level, 256 >> level));
                assert_eq!(t.rgba.len(), (t.width * t.height * 4) as usize);
                let (c, a) = weighted_mean(t);
                for ch in 0..3 {
                    assert!(
                        (c[ch] - colour[ch]).abs() <= 2.0,
                        "{} level {level}: channel {ch} is {:.2}, level 0 has {:.2}",
                        id.name(),
                        c[ch],
                        colour[ch]
                    );
                }
                // A cut-out's alpha rises on purpose, to keep its shape.
                if !id.is_cutout() {
                    assert!((a - alpha).abs() <= 2.0, "{} level {level}", id.name());
                }
            }
            let last = chain.last().unwrap();
            assert_eq!((last.width, last.height), (1, 1));
        }
    }

    #[test]
    fn a_mip_chain_ends_at_one_texel_whatever_the_size() {
        for (width, height) in [(1, 1), (2, 1), (1, 7), (5, 3), (64, 4)] {
            let t = Texture {
                width,
                height,
                rgba: [90, 60, 30, 255].repeat((width * height) as usize),
            };
            let chain = mip_chain(&t);
            let last = chain.last().unwrap();
            assert_eq!((last.width, last.height), (1, 1), "{width}x{height}");
            assert_eq!(last.pixel(0, 0), [90, 60, 30, 255], "{width}x{height}");
            for pair in chain.windows(2) {
                assert_eq!(pair[1].width, (pair[0].width / 2).max(1));
                assert_eq!(pair[1].height, (pair[0].height / 2).max(1));
            }
        }
    }

    #[test]
    fn mip_levels_weight_colour_by_alpha() {
        // Red on the left, empty black on the right: the small level is red, half as solid,
        // not dark red.
        let t = Texture {
            width: 2,
            height: 1,
            rgba: vec![255, 0, 0, 255, 0, 0, 0, 0],
        };
        let chain = mip_chain(&t);
        assert_eq!(chain[1].pixel(0, 0), [255, 0, 0, 128]);
        // With no alpha anywhere, the colour is the plain average, so a bled edge stays bled.
        let t = Texture {
            width: 2,
            height: 2,
            rgba: [10, 20, 30, 0].repeat(4),
        };
        assert_eq!(mip_chain(&t)[1].pixel(0, 0), [10, 20, 30, 0]);
    }

    /// The `channel` of the texel at `(x, y)` of level `n`, by the definition of the plain
    /// average: the mean of the block of `2^n` x `2^n` texels of level 0 that it covers, rounded.
    fn block_mean(texture: &Texture, n: u32, (x, y): (u32, u32), channel: usize) -> u8 {
        let side = 1u32 << n;
        let mut sum = 0u32;
        for block_y in 0..side {
            for block_x in 0..side {
                sum += u32::from(texture.pixel(x * side + block_x, y * side + block_y)[channel]);
            }
        }
        (f64::from(sum) / f64::from(side * side)).round() as u8
    }

    #[test]
    fn an_opaque_texture_has_the_plain_average_at_every_level() {
        // By hand: four texels average to the middle of each channel.
        let t = Texture {
            width: 2,
            height: 2,
            rgba: vec![
                10, 20, 30, 255, 20, 40, 60, 255, 30, 60, 90, 255, 40, 80, 120, 255,
            ],
        };
        assert_eq!(mip_chain(&t)[1].pixel(0, 0), [25, 50, 75, 255]);

        // On a real texture, every texel of every level is the rounded mean of its block.
        let base = texture(TextureId::Bark);
        for (n, level) in mip_chain(base).iter().enumerate().skip(1) {
            for y in 0..level.height {
                for x in 0..level.width {
                    let got = level.pixel(x, y);
                    for (ch, &got) in got[..3].iter().enumerate() {
                        let want = block_mean(base, n as u32, (x, y), ch);
                        assert_eq!(got, want, "level {n} at {x} {y} channel {ch}");
                    }
                    assert_eq!(level.pixel(x, y)[3], 255, "level {n} at {x} {y}");
                }
            }
        }
    }

    #[test]
    fn a_cutout_keeps_its_share_of_solid_texels_down_the_chain() {
        for id in [TextureId::WeepingLeafStrands, TextureId::LeafCard] {
            let base = texture(id);
            let chain = mip_chain(base);
            let want = solid_share(base);
            // Down to 16 x 16, where a share is still told to within a few texels. The two finest
            // levels have few alphas (quarters, sixteenths), and the blocks that are half covered
            // all sit on the threshold together, so no gain brings the strands nearer than 9 and
            // 5 points: those two get 10.
            for (n, level) in chain.iter().enumerate().take(5) {
                let room = if n == 1 || n == 2 { 0.10 } else { 0.05 };
                let share = solid_share(level);
                assert!(
                    (share - want).abs() <= room,
                    "{} level {n}: {:.1}% of the texels are solid, level 0 has {:.1}%",
                    id.name(),
                    share * 100.0,
                    want * 100.0
                );
            }
        }
    }

    #[test]
    fn without_the_gain_a_cutout_thins_out() {
        // The plain average of a strand falls under one half, which is why the gain exists: at
        // 8 x 8 only a fifth of the texels would be kept, against two fifths of the tile.
        let base = texture(TextureId::WeepingLeafStrands);
        let mut level = Level::of(base);
        for _ in 0..5 {
            level = level.halved();
        }
        let plain = solid_share(&level.texture(1.0));
        let kept = solid_share(&mip_chain(base)[5]);
        assert!(
            solid_share(base) - plain > 0.15 && kept - plain > 0.15,
            "plain {plain:.2}, with the gain {kept:.2}"
        );
    }

    #[test]
    fn the_gain_raises_the_alpha_and_leaves_the_colour_alone() {
        // 8 x 8: four blocks of 4 x 4 texels with 7, 6, 2 and 1 solid red texels, 16 of the 64.
        let mut rgba = Vec::new();
        for y in 0..8usize {
            for x in 0..8usize {
                let block = (y / 4) * 2 + x / 4;
                let nth = (y % 4) * 4 + x % 4;
                let solid = nth < [7, 6, 2, 1][block];
                rgba.extend(if solid {
                    [200, 0, 0, 255]
                } else {
                    [0, 0, 0, 0]
                });
            }
        }
        let t = Texture {
            width: 8,
            height: 8,
            rgba,
        };
        let chain = mip_chain(&t);
        // Level 2 has a texel for each block, and a quarter of four texels is one. The plain
        // average, 7/16 of 255, is just short of the alpha test, so the gain is 8/7: the
        // largest block is then at one half, and the others are scaled with it.
        let level = &chain[2];
        assert_eq!((level.width, level.height), (2, 2));
        let alpha: Vec<u8> = level.rgba.as_chunks::<4>().0.iter().map(|p| p[3]).collect();
        assert_eq!(alpha, [128, 109, 36, 18]);
        for p in level.rgba.as_chunks::<4>().0 {
            assert_eq!(p[..3], [200, 0, 0]);
        }
        // A quarter of one texel rounds to none, so the last level needs no gain.
        assert_eq!(chain[3].pixel(0, 0), [200, 0, 0, 64]);
    }

    #[test]
    fn a_glow_chain_keeps_the_mean_alpha_and_never_scales_it() {
        for id in SpriteId::ALL {
            let base = id.generate();
            let chain = glow_chain(&base);
            assert_eq!(
                chain.len(),
                base.width.ilog2() as usize + 1,
                "{}",
                id.name()
            );
            assert!(chain[0] == base, "{}", id.name());
            let (colour, alpha) = weighted_mean(&base);
            for (level, t) in chain.iter().enumerate() {
                let side = (base.width >> level).max(1);
                assert_eq!((t.width, t.height), (side, side), "{} {level}", id.name());
                let (c, a) = weighted_mean(t);
                assert!(
                    (a - alpha).abs() <= 1.0,
                    "{} level {level}: mean alpha {a:.2}, level 0 has {alpha:.2}",
                    id.name()
                );
                for ch in 0..3 {
                    assert!(
                        (c[ch] - colour[ch]).abs() <= 2.0,
                        "{} level {level} channel {ch}",
                        id.name()
                    );
                }
            }
            let last = chain.last().unwrap();
            assert_eq!((last.width, last.height), (1, 1));
        }
    }
}
