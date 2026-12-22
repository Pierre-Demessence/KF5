//! The textures, painted by code: nineteen tiles of 256 x 256 texels that repeat with no seam, and
//! the `--textures` sheet that shows them with the sprites of [`super::sprites`].
//! `docs/design/look.md` lists each tile with the colour it averages to; [`super::mips`] makes
//! their mip levels.
//!
//! A tile is noise mapped through a colour ramp, softened by a wrap-around blur, pulled to its
//! palette mean and dithered into bytes ([`super::paint::bake`]). Each has a fixed seed of its own,
//! so `--seed` never changes a texture and every run draws the same bytes. Values are `Rgba8`
//! display values with straight (not premultiplied) alpha and no sRGB step (D3).

use std::thread;

use super::noise::{GRADIENTS, hash, scramble, unit};
use super::paint::{
    self, Grid, Painting, Ramp, SIZE as TILE, bake, hex, smoothstep, stretch, texels,
};
use super::sprites::SpriteId;

/// Width and height of every tiling texture, in texels.
pub const SIZE: u32 = TILE as u32;

/// The seed every texture's own seed comes from.
const TEXTURE_SEED: u32 = 0x4b46_3500;

/// A picture: `Rgba8` display values, straight alpha, row by row from the top.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Texture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Texture {
    /// The pixel at column `x`, row `y` (0 is the top row), as `[r, g, b, a]`.
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let at = (y as usize * self.width as usize + x as usize) * 4;
        [
            self.rgba[at],
            self.rgba[at + 1],
            self.rgba[at + 2],
            self.rgba[at + 3],
        ]
    }
}

/// The tiling textures, in the order of the GPU's texture array and of the `--textures` sheet: a
/// texture's [`layer`](TextureId::layer) is its place here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextureId {
    RavineCliffRock,
    RavineGround,
    RedDirt,
    MossRock,
    ForestFloor,
    PathDirt,
    Bark,
    /// A cut-out: long hanging strands of the weeping tree.
    WeepingLeafStrands,
    /// A cut-out: clusters of leaves.
    LeafCard,
    StatueStone,
    CarvedStone,
    Wood,
    RustedIron,
    Leather,
    Cloth,
    Fungus,
    PaleSkin,
    StormClouds,
    PaleClouds,
}

impl TextureId {
    /// Every texture, in layer order.
    pub const ALL: [TextureId; 19] = [
        TextureId::RavineCliffRock,
        TextureId::RavineGround,
        TextureId::RedDirt,
        TextureId::MossRock,
        TextureId::ForestFloor,
        TextureId::PathDirt,
        TextureId::Bark,
        TextureId::WeepingLeafStrands,
        TextureId::LeafCard,
        TextureId::StatueStone,
        TextureId::CarvedStone,
        TextureId::Wood,
        TextureId::RustedIron,
        TextureId::Leather,
        TextureId::Cloth,
        TextureId::Fungus,
        TextureId::PaleSkin,
        TextureId::StormClouds,
        TextureId::PaleClouds,
    ];

    /// How many textures there are: the layers of the texture array.
    pub const COUNT: usize = Self::ALL.len();

    /// The texture's place in the array, 0 to `COUNT - 1`.
    pub fn layer(self) -> u32 {
        self as u32
    }

    /// Lower case words, as `docs/design/look.md` and the `--textures` output write it.
    pub fn name(self) -> &'static str {
        match self {
            TextureId::RavineCliffRock => "ravine cliff rock",
            TextureId::RavineGround => "ravine ground",
            TextureId::RedDirt => "red dirt",
            TextureId::MossRock => "moss rock",
            TextureId::ForestFloor => "forest floor",
            TextureId::PathDirt => "path dirt",
            TextureId::Bark => "bark",
            TextureId::WeepingLeafStrands => "weeping leaf strands",
            TextureId::LeafCard => "leaf card",
            TextureId::StatueStone => "statue stone",
            TextureId::CarvedStone => "carved stone",
            TextureId::Wood => "wood",
            TextureId::RustedIron => "rusted iron",
            TextureId::Leather => "leather",
            TextureId::Cloth => "cloth",
            TextureId::Fungus => "fungus",
            TextureId::PaleSkin => "pale skin",
            TextureId::StormClouds => "storm clouds",
            TextureId::PaleClouds => "pale clouds",
        }
    }

    /// Whether the texture has transparent texels (alpha 0 or 255, never between) that the
    /// renderer alpha-tests at one half. A cut-out's colour under its transparent part is the
    /// colour of the solid texels beside it.
    pub fn is_cutout(self) -> bool {
        matches!(self, TextureId::WeepingLeafStrands | TextureId::LeafCard)
    }

    /// The colour the texture averages to, in display values before light and fog (over the
    /// solid texels, for a cut-out). `docs/design/look.md` lists the same colours, and a test
    /// keeps the two together.
    pub fn palette(self) -> [u8; 3] {
        match self {
            TextureId::RavineCliffRock => [0x1c, 0x1e, 0x18],
            TextureId::RavineGround => [0x2a, 0x2b, 0x20],
            TextureId::RedDirt => [0x40, 0x21, 0x0e],
            TextureId::MossRock => [0x50, 0x55, 0x4f],
            TextureId::ForestFloor => [0x31, 0x2f, 0x25],
            TextureId::PathDirt => [0x3b, 0x32, 0x26],
            TextureId::Bark => [0x2a, 0x22, 0x15],
            TextureId::WeepingLeafStrands => [0x4f, 0x4c, 0x40],
            TextureId::LeafCard => [0x4a, 0x4a, 0x3c],
            TextureId::StatueStone => [0x5a, 0x5f, 0x68],
            TextureId::CarvedStone => [0x40, 0x3f, 0x3a],
            TextureId::Wood => [0x3a, 0x2a, 0x1a],
            TextureId::RustedIron => [0x3a, 0x2e, 0x26],
            TextureId::Leather => [0x3b, 0x2a, 0x1e],
            TextureId::Cloth => [0x3a, 0x38, 0x2f],
            TextureId::Fungus => [0x3c, 0x3a, 0x2c],
            TextureId::PaleSkin => [0x6e, 0x66, 0x5c],
            TextureId::StormClouds => [0x44, 0x44, 0x42],
            TextureId::PaleClouds => [0x5d, 0x6a, 0x74],
        }
    }

    /// Paints the texture: `SIZE` x `SIZE`, tiling in both directions, the same bytes every time.
    pub fn generate(self) -> Texture {
        let seed = scramble(TEXTURE_SEED ^ self.layer().wrapping_mul(0x9e37_79b1));
        let (painting, soften) = match self {
            TextureId::RavineCliffRock => (ravine_cliff_rock(seed), 1),
            TextureId::RavineGround => (ravine_ground(seed), 1),
            TextureId::RedDirt => (red_dirt(seed), 1),
            TextureId::MossRock => (moss_rock(seed), 1),
            TextureId::ForestFloor => (forest_floor(seed), 1),
            TextureId::PathDirt => (path_dirt(seed), 1),
            TextureId::Bark => (bark(seed), 1),
            TextureId::WeepingLeafStrands => (weeping_leaf_strands(seed), 1),
            TextureId::LeafCard => (leaf_card(seed), 1),
            TextureId::StatueStone => (statue_stone(seed), 1),
            TextureId::CarvedStone => (carved_stone(seed), 1),
            TextureId::Wood => (wood(seed), 1),
            TextureId::RustedIron => (rusted_iron(seed), 2),
            TextureId::Leather => (leather(seed), 1),
            TextureId::Cloth => (cloth(seed), 1),
            TextureId::Fungus => (fungus(seed), 1),
            TextureId::PaleSkin => (pale_skin(seed), 1),
            TextureId::StormClouds => (storm_clouds(seed), 2),
            TextureId::PaleClouds => (pale_clouds(seed), 2),
        };
        Texture {
            width: SIZE,
            height: SIZE,
            rgba: bake(painting, self.palette(), soften, seed ^ 0xd17e_5eed),
        }
    }
}

/// Every texture, in layer order. The textures are independent, so they are painted on one thread
/// each; the result does not depend on the order the threads finish in.
pub fn generate_all() -> Vec<Texture> {
    thread::scope(|scope| {
        let threads: Vec<_> = TextureId::ALL
            .iter()
            .map(|id| scope.spawn(move || id.generate()))
            .collect();
        threads
            .into_iter()
            .map(|thread| thread.join().expect("a texture thread panicked"))
            .collect()
    })
}

/// Every texture, painted once for all the tests of the art code.
#[cfg(test)]
pub(crate) fn painted() -> &'static [Texture] {
    static PAINTED: std::sync::OnceLock<Vec<Texture>> = std::sync::OnceLock::new();
    PAINTED.get_or_init(generate_all)
}

/// How many textures the `--textures` sheet has in a row.
pub const SHEET_COLUMNS: u32 = 5;
/// How many rows the `--textures` sheet has: a cell for each texture and one for the sprites.
pub const SHEET_ROWS: u32 = 4;
/// The width of the `--textures` sheet in pixels.
pub const SHEET_WIDTH: u32 = SHEET_COLUMNS * SIZE;
/// The height of the `--textures` sheet in pixels.
pub const SHEET_HEIGHT: u32 = SHEET_ROWS * SIZE;

const _: () = assert!(TextureId::COUNT < (SHEET_COLUMNS * SHEET_ROWS) as usize);

/// What the sheet shows behind the transparent part of a cut-out or a sprite.
const SHEET_BACKGROUND: [u8; 3] = [0x80, 0x80, 0x80];

/// Lays `texture` over the grey of the sheet's background, by its alpha.
fn over_background(texture: &Texture) -> Texture {
    let mut rgba = Vec::with_capacity(texture.rgba.len());
    for p in texture.rgba.as_chunks::<4>().0 {
        let a = u32::from(p[3]);
        for ch in 0..3 {
            let mixed = u32::from(p[ch]) * a + u32::from(SHEET_BACKGROUND[ch]) * (255 - a);
            rgba.push(((mixed + 127) / 255) as u8);
        }
        rgba.push(255);
    }
    Texture {
        width: texture.width,
        height: texture.height,
        rgba,
    }
}

/// Copies `from` into `into` with its top-left corner at `(left, top)`.
fn blit(into: &mut Texture, from: &Texture, left: u32, top: u32) {
    for y in 0..from.height {
        let source = (y * from.width) as usize * 4;
        let target = ((top + y) * into.width + left) as usize * 4;
        let row = from.width as usize * 4;
        into.rgba[target..target + row].copy_from_slice(&from.rgba[source..source + row]);
    }
}

/// The `--textures` picture, `SHEET_WIDTH` x `SHEET_HEIGHT`: the tiling textures in layer order,
/// left to right and top to bottom, each in a cell of `SIZE` x `SIZE`; then, in the next cell, the
/// four sprites side by side at their own size. Cut-outs and sprites lie over mid grey (`#808080`)
/// so their transparent part shows. The same bytes every time.
pub fn sheet() -> Texture {
    sheet_from(&generate_all())
}

/// [`sheet`] of textures that are already painted, one per layer.
fn sheet_from(textures: &[Texture]) -> Texture {
    assert_eq!(textures.len(), TextureId::COUNT);
    let mut sheet = Texture {
        width: SHEET_WIDTH,
        height: SHEET_HEIGHT,
        rgba: vec![0; (SHEET_WIDTH * SHEET_HEIGHT) as usize * 4],
    };
    let cell = |n: usize| {
        (
            (n as u32 % SHEET_COLUMNS) * SIZE,
            (n as u32 / SHEET_COLUMNS) * SIZE,
        )
    };
    for (layer, texture) in textures.iter().enumerate() {
        let (left, top) = cell(layer);
        blit(&mut sheet, &over_background(texture), left, top);
    }

    let (left, top) = cell(TextureId::COUNT);
    let backdrop = over_background(&Texture {
        width: SIZE,
        height: SIZE,
        rgba: vec![0; (SIZE * SIZE) as usize * 4],
    });
    blit(&mut sheet, &backdrop, left, top);
    let sprites = SpriteId::ALL.map(SpriteId::generate);
    let gap = 8;
    let row_width: u32 =
        sprites.iter().map(|s| s.width).sum::<u32>() + gap * (sprites.len() as u32 - 1);
    let mut at = left + (SIZE - row_width) / 2;
    for sprite in &sprites {
        blit(
            &mut sheet,
            &over_background(sprite),
            at,
            top + (SIZE - sprite.height) / 2,
        );
        at += sprite.width + gap;
    }
    sheet
}

// The recipes. Each paints one tile from its own seed. A `Grid` cuts the tile into lattice cells
// (`Grid::new(4)` has four across, the big soft shapes; `Grid::new(32)` has fine grain;
// `Grid::stretched(20, 3)` has long vertical streaks) and keeps the noise tiling. Colours are
// display values, and the tile's mean is set to its palette entry afterwards, so a ramp gives
// the variation and hue, not the average.

/// A seed for the `k`-th noise of a recipe, unrelated to the others.
fn sub(seed: u32, k: u32) -> u32 {
    scramble(seed ^ k.wrapping_mul(0x85eb_ca77))
}

/// How steeply `height` falls toward the upper left at `(u, v)`, over a texel and a half: light from
/// there makes a rise pale and a fall dark.
fn slope(height: impl Fn(f32, f32) -> f32, u: f32, v: f32) -> f32 {
    const STEP: f32 = 1.5 / TILE as f32;
    height(u, v) - height(u - STEP, v - STEP)
}

/// Dark blue-grey rock in leaning slabs and chips, streaked along the lean and split by cracks.
/// It is painted as a height lit from the upper left, so an edge has a pale crest or a dark side.
fn ravine_cliff_rock(s: u32) -> Painting {
    let drift = Grid::new(5);
    let slabs = Grid::stretched(8, 5).leaning(1);
    let chips = Grid::stretched(17, 19).leaning(1);
    let streaks = Grid::stretched(28, 16).leaning(1);
    let cracks = Grid::stretched(6, 9);
    let broad = Grid::new(3);
    let grain = Grid::new(56);
    let ramp = Ramp::new(&[
        (0.0, 0x080a07),
        (0.3, 0x141611),
        (0.55, 0x1f221e),
        (0.8, 0x31373a),
        (1.0, 0x4c5757),
    ]);
    let height = |u: f32, v: f32| {
        let (wu, wv) = drift.warp(sub(s, 1), u, v, 0.22);
        let slab = unit(slabs.cellular(sub(s, 2), wu, wv).id);
        let chip = unit(chips.cellular(sub(s, 3), wu, wv).id);
        let streak = stretch(streaks.fractal(sub(s, 4), wu, wv, 3, 0.6), 2.4);
        let crack = smoothstep(0.80, 0.98, cracks.ridged(sub(s, 7), wu, wv, 3, 0.5));
        0.35 * slab + 0.5 * chip + 0.26 * streak - 0.45 * crack
    };
    Painting::opaque(texels(|u, v| {
        // The wide patches stay faint: they are what shows the tile's repeat from far away.
        let patch = stretch(broad.fractal(sub(s, 5), u, v, 4, 0.55), 2.4);
        let fine = stretch(grain.fractal(sub(s, 6), u, v, 2, 0.6), 2.0);
        ramp.at(0.5 * height(u, v) + 0.78 * slope(height, u, v) + 0.16 * patch + 0.5 * fine - 0.12)
    }))
}

/// Dark grey-olive stone broken into small flakes, the raised ones pale, in faint wide patches.
fn ravine_ground(s: u32) -> Painting {
    let drift = Grid::new(6);
    let flakes = Grid::stretched(17, 22).leaning(1);
    let chips = Grid::new(38);
    let rough = Grid::new(18);
    let broad = Grid::new(4);
    let ramp = Ramp::new(&[
        (0.0, 0x10110b),
        (0.35, 0x20221a),
        (0.6, 0x2f3126),
        (0.85, 0x484b40),
        (1.0, 0x5c6054),
    ]);
    let height = |u: f32, v: f32| {
        let (wu, wv) = drift.warp(sub(s, 1), u, v, 0.12);
        let flake = unit(flakes.cellular(sub(s, 2), wu, wv).id);
        let chip = unit(chips.cellular(sub(s, 3), wu, wv).id);
        let bump = stretch(rough.fractal(sub(s, 4), wu, wv, 4, 0.65), 2.4);
        0.46 * flake + 0.30 * chip + 0.24 * bump
    };
    Painting::opaque(texels(|u, v| {
        let patch = stretch(broad.fractal(sub(s, 5), u, v, 4, 0.5), 2.2);
        ramp.at(0.7 * height(u, v) + 0.55 * slope(height, u, v) + 0.22 * patch)
    }))
}

/// The red-brown stained patch of ground: matted fibres that curl, each with a lit and a dark side.
fn red_dirt(s: u32) -> Painting {
    let drift = Grid::new(9);
    let fibres = Grid::stretched(30, 19).leaning(1);
    let tufts = Grid::new(12);
    let blotches = Grid::new(5);
    let grain = Grid::new(60);
    let ramp = Ramp::new(&[
        (0.0, 0x170a05),
        (0.35, 0x301709),
        (0.6, 0x43220e),
        (0.85, 0x683616),
        (1.0, 0x864a22),
    ]);
    let height = |u: f32, v: f32| {
        let (wu, wv) = drift.warp(sub(s, 4), u, v, 0.8);
        0.6 * stretch(fibres.fractal(sub(s, 1), wu, wv, 2, 0.6), 2.4)
            + 0.4 * stretch(tufts.fractal(sub(s, 5), wu, wv, 3, 0.6), 2.4)
    };
    Painting::opaque(texels(|u, v| {
        let blotch = stretch(blotches.fractal(sub(s, 2), u, v, 4, 0.55), 2.2);
        let fine = grain.value(sub(s, 3), u, v);
        ramp.at(0.55 * height(u, v) + 0.35 * slope(height, u, v) + 0.24 * blotch + 0.18 * fine)
    }))
}

/// Grey rock under grey-green moss in wide patches, speckled with tufts and pale lichen, with dark
/// crevices.
fn moss_rock(s: u32) -> Painting {
    let patches = Grid::new(3);
    let drift = Grid::new(8);
    let rock = Grid::stretched(13, 10);
    let tufts = Grid::stretched(34, 22);
    let lichen = Grid::new(34);
    let clumps = Grid::new(7);
    let crevices = Grid::new(6);
    let stone = Ramp::new(&[(0.0, 0x33383a), (0.5, 0x565c5d), (1.0, 0x858c8c)]);
    let moss = Ramp::new(&[(0.0, 0x2c392a), (0.5, 0x4d5b45), (1.0, 0x7c8b70)]);
    let height = |u: f32, v: f32| {
        let (wu, wv) = drift.warp(sub(s, 7), u, v, 0.3);
        0.6 * stretch(rock.fractal(sub(s, 2), wu, wv, 4, 0.65), 2.6)
            + 0.4 * stretch(tufts.fractal(sub(s, 5), wu, wv, 2, 0.6), 2.4)
    };
    Painting::opaque(texels(|u, v| {
        let wide = smoothstep(0.35, 0.65, patches.warped(sub(s, 1), u, v, 4, 0.8));
        let grain = 0.1 + 0.8 * height(u, v) + 0.6 * slope(height, u, v);
        let crevice = smoothstep(0.78, 0.96, crevices.ridged(sub(s, 3), u, v, 3, 0.5));
        let base = paint::mix(stone.at(grain), moss.at(grain), wide);
        // The lichen grows in clumps, so its flecks thicken and thin over the rock.
        let clump = smoothstep(0.46, 0.64, clumps.fractal(sub(s, 6), u, v, 3, 0.5));
        let fleck = smoothstep(0.54, 0.70, lichen.fractal(sub(s, 4), u, v, 3, 0.6));
        let lit = paint::mix(base, hex(0xa2b0a4), 0.7 * fleck * clump);
        let dark = 1.0 - 0.35 * crevice * (1.0 - wide * 0.5);
        lit.map(|c| c * dark)
    }))
}

/// Dark olive and ochre leaf litter: small leaves, each of a tone of its own with a dark rim,
/// some lying over the others, in lit and shaded patches.
fn forest_floor(s: u32) -> Painting {
    let curl = Grid::new(30);
    let under = Grid::stretched(46, 30).leaning(-1);
    let over = Grid::stretched(19, 31).leaning(1);
    let patches = Grid::new(4);
    let fine = Grid::new(64);
    let ramp = Ramp::new(&[
        (0.0, 0x100f08),
        (0.35, 0x272517),
        (0.6, 0x3c3822),
        (0.85, 0x5c5029),
        (1.0, 0x796632),
    ]);
    Painting::opaque(texels(|u, v| {
        let (wu, wv) = curl.warp(sub(s, 5), u, v, 0.45);
        let low = under.cellular(sub(s, 1), wu, wv);
        let top = over.cellular(sub(s, 4), wu, wv);
        // Two in five of the upper leaves are there, and the lower ones show between them.
        let (tone, rim) = if unit(scramble(top.id)) < 0.4 && top.f1 < 0.46 {
            (
                0.2 + 0.65 * unit(top.id),
                1.0 - smoothstep(0.32, 0.46, top.f1),
            )
        } else {
            (0.85 * unit(low.id), smoothstep(0.0, 0.3, low.edge()))
        };
        let lit = stretch(patches.fractal(sub(s, 2), u, v, 4, 0.55), 2.2);
        let t = 0.5 * tone + 0.28 * lit + 0.22 * fine.value(sub(s, 3), u, v);
        ramp.at(t).map(|c| c * (0.45 + 0.55 * rim))
    }))
}

/// A worn, browner path: trodden earth with fine grit and small pebbles, smoother than the ground
/// beside it.
fn path_dirt(s: u32) -> Painting {
    let broad = Grid::new(4);
    let earth = Grid::new(14);
    let grit = Grid::new(52);
    let pebbles = Grid::new(30);
    let ramp = Ramp::new(&[
        (0.0, 0x1a140d),
        (0.35, 0x2f271c),
        (0.6, 0x40372a),
        (0.85, 0x5f5140),
        (1.0, 0x77674f),
    ]);
    let height = |u: f32, v: f32| {
        let stone = pebbles.cellular(sub(s, 4), u, v);
        let pebble = if unit(stone.id) > 0.82 {
            1.0 - smoothstep(0.12, 0.4, stone.f1)
        } else {
            0.0
        };
        0.5 * stretch(earth.fractal(sub(s, 2), u, v, 4, 0.65), 2.6)
            + 0.25 * stretch(grit.fractal(sub(s, 3), u, v, 2, 0.6), 2.0)
            + 0.24 * pebble
    };
    Painting::opaque(texels(|u, v| {
        let patch = stretch(broad.fractal(sub(s, 1), u, v, 4, 0.55), 2.0);
        ramp.at(0.62 * height(u, v) + 0.5 * slope(height, u, v) + 0.28 * patch + 0.05)
    }))
}

/// Dark brown bark with vertical furrows and darker blotches.
fn bark(s: u32) -> Painting {
    let ridges = Grid::stretched(14, 3);
    let body = Grid::stretched(10, 2);
    let blotches = Grid::new(6);
    let ramp = Ramp::new(&[(0.0, 0x100c06), (0.5, 0x2a2215), (1.0, 0x4a3b24)]);
    Painting::opaque(texels(|u, v| {
        let furrow = 1.0 - ridges.ridged(sub(s, 1), u, v, 3, 0.5);
        let t =
            0.5 * stretch(body.fractal(sub(s, 2), u, v, 4, 0.5), 3.2) + 0.35 * stretch(furrow, 2.6);
        let lichen = smoothstep(0.56, 0.72, blotches.fractal(sub(s, 3), u, v, 4, 0.5));
        ramp.at(0.15 + t * 0.85 - 0.25 * lichen)
    }))
}

/// The first `share` of the texels by the value of `field`, from the highest down: a coverage
/// that always has that share, however the noise falls.
fn cover_top_share(field: &[f32], share: f32) -> Vec<bool> {
    let mut sorted = field.to_vec();
    sorted.sort_by(|a, b| b.total_cmp(a));
    let threshold = sorted[((sorted.len() as f32 * share) as usize).min(sorted.len() - 1)];
    field.iter().map(|&f| f > threshold).collect()
}

/// Long olive-grey strands that hang straight down, as a cut-out.
fn weeping_leaf_strands(s: u32) -> Painting {
    let strands = Grid::stretched(30, 2);
    let hair = Grid::stretched(58, 3);
    let shade = Grid::stretched(14, 4);
    let ramp = Ramp::new(&[(0.0, 0x3a382c), (0.5, 0x4f4c40), (1.0, 0x6a6650)]);
    let field = texels(|u, v| {
        let sway = strands.warped(sub(s, 1), u, v, 2, 0.35);
        let thin = hair.fractal(sub(s, 2), u, v, 2, 0.5);
        0.6 * sway + 0.4 * thin
    });
    let cover = cover_top_share(&field, 0.42);
    let colour = texels(|u, v| {
        let t = stretch(shade.fractal(sub(s, 3), u, v, 3, 0.5), 3.0);
        ramp.at(0.15 + 0.7 * t)
    });
    Painting::cutout(colour, cover)
}

/// Clusters of olive leaves, scattered with overlap, as a cut-out. A leaf lies along one of the
/// first eight gradient directions, the axes every 22.5 degrees from 0 to 157.5.
fn leaf_card(s: u32) -> Painting {
    const LEAVES: i32 = 120;
    let size = TILE as i32;
    let ramp = Ramp::new(&[(0.0, 0x34382a), (0.5, 0x4a4a3c), (1.0, 0x6c6c52)]);
    let mut colour = vec![hex(0x4a4a3c); TILE * TILE];
    let mut cover = vec![false; TILE * TILE];
    for n in 0..LEAVES {
        let h = hash(sub(s, 1), n, 0);
        let centre = [
            unit(h) * TILE as f32,
            unit(scramble(h ^ 0x1111_1111)) * TILE as f32,
        ];
        let axis = GRADIENTS[(scramble(h ^ 0x2222_2222) >> 29) as usize];
        let half_length = 12.0 + 9.0 * unit(scramble(h ^ 0x3333_3333));
        let half_width = half_length * (0.34 + 0.1 * unit(scramble(h ^ 0x4444_4444)));
        let tone = unit(scramble(h ^ 0x5555_5555));
        let reach = half_length.ceil() as i32 + 1;
        for dy in -reach..=reach {
            for dx in -reach..=reach {
                let (px, py) = (centre[0].round() as i32 + dx, centre[1].round() as i32 + dy);
                let (rx, ry) = (px as f32 - centre[0], py as f32 - centre[1]);
                // Along the leaf and across it.
                let along = (rx * axis[0] + ry * axis[1]) / half_length;
                let across = rx * -axis[1] + ry * axis[0];
                if along.abs() >= 1.0 || across.abs() >= half_width * (1.0 - along * along) {
                    continue;
                }
                let rib = 1.0 - smoothstep(0.0, 1.6, across.abs());
                let at = (py.rem_euclid(size) * size + px.rem_euclid(size)) as usize;
                colour[at] = ramp.at(0.2 + 0.45 * tone + 0.15 * rib + 0.1 * (1.0 - along.abs()));
                cover[at] = true;
            }
        }
    }
    Painting::cutout(colour, cover)
}

/// Blue-grey weathered stone with pale and dark patches and faint vertical stains.
fn statue_stone(s: u32) -> Painting {
    let broad = Grid::new(4);
    let stains = Grid::stretched(16, 3);
    let mid = Grid::new(11);
    let grain = Grid::new(40);
    let cracks = Grid::new(7);
    let ramp = Ramp::new(&[(0.0, 0x3c414a), (0.5, 0x5a5f68), (1.0, 0x848b95)]);
    Painting::opaque(texels(|u, v| {
        let t = 0.4 * stretch(broad.fractal(sub(s, 1), u, v, 5, 0.5), 3.0)
            + 0.3 * stretch(mid.fractal(sub(s, 3), u, v, 4, 0.5), 3.0)
            + 0.1 * stretch(stains.fractal(sub(s, 2), u, v, 3, 0.5), 3.0)
            + 0.2 * stretch(grain.fractal(sub(s, 5), u, v, 3, 0.5), 3.0);
        let crack = smoothstep(0.80, 0.97, cracks.ridged(sub(s, 4), u, v, 2, 0.5));
        ramp.at(t - 0.18 * crack)
    }))
}

/// Dull warm-grey blocks in four courses, with soft joint lines.
fn carved_stone(s: u32) -> Painting {
    const COURSES: i32 = 4;
    const HEIGHT: f32 = TILE as f32 / COURSES as f32;
    let weather = Grid::new(6);
    let fine = Grid::new(30);
    let ramp = Ramp::new(&[(0.0, 0x2d2b27), (0.5, 0x413f39), (1.0, 0x5e5a50)]);
    // The vertical joints of each course: three, 70 to 100 texels apart, the first 8 to 48 texels
    // from the left edge, so no joint falls on the seam and no block is a sliver.
    let joints: Vec<[f32; 3]> = (0..COURSES)
        .map(|course| {
            let mut at = [8.0 + unit(hash(sub(s, 1), course, 0)) * 40.0, 0.0, 0.0];
            for j in 1..3 {
                at[j] = at[j - 1] + 70.0 + unit(hash(sub(s, 1), course, j as i32)) * 30.0;
            }
            at
        })
        .collect();
    let width = TILE as f32;
    Painting::opaque(texels(|u, v| {
        let (x, y) = (u * width, v * width);
        // Courses start half a course down, so the horizontal joints miss the seam too.
        let down = (y + HEIGHT / 2.0) % width;
        let course = (down / HEIGHT) as usize;
        let to_horizontal = {
            let within = down % HEIGHT;
            within.min(HEIGHT - within)
        };
        let row = &joints[course];
        let to_vertical = row
            .iter()
            .map(|j| {
                let d = (x - j).abs();
                d.min(width - d)
            })
            .fold(f32::MAX, f32::min);
        let block = row.iter().filter(|&&j| j <= x).count() % 3;
        let joint = 1.0 - smoothstep(0.0, 6.0, to_horizontal.min(to_vertical));
        let tone = unit(hash(sub(s, 2), course as i32, block as i32));
        let t = 0.35 * tone
            + 0.4 * stretch(weather.fractal(sub(s, 3), u, v, 4, 0.5), 3.0)
            + 0.25 * fine.value(sub(s, 4), u, v);
        ramp.at(t).map(|c| c * (1.0 - 0.42 * joint))
    }))
}

/// Dark weathered wood with grain that runs up and down the tile.
fn wood(s: u32) -> Painting {
    let sway = Grid::stretched(3, 2);
    let fibres = Grid::stretched(60, 4);
    let blotches = Grid::new(5);
    let ramp = Ramp::new(&[(0.0, 0x1e140b), (0.5, 0x3a2a1a), (1.0, 0x5a4026)]);
    Painting::opaque(texels(|u, v| {
        // Rings wander as they run down; the whole number of rings keeps the tile wrapping.
        let q = u * 9.0 + 2.5 * (sway.fractal(sub(s, 1), u, v, 3, 0.5) - 0.5);
        let ring = 1.0 - (2.0 * (q - q.floor()) - 1.0).abs();
        let t = 0.4 * smoothstep(0.2, 0.95, ring)
            + 0.3 * stretch(fibres.fractal(sub(s, 2), u, v, 3, 0.5), 3.0)
            + 0.3 * stretch(blotches.fractal(sub(s, 3), u, v, 4, 0.5), 3.0);
        ramp.at(t)
    }))
}

/// Dark brown-grey iron with wide rust-red stains and runs.
fn rusted_iron(s: u32) -> Painting {
    let stains = Grid::new(4);
    let runs = Grid::stretched(14, 2);
    let pits = Grid::new(30);
    let metal = Ramp::new(&[(0.0, 0x27231f), (1.0, 0x433e3a)]);
    let rust = Ramp::new(&[(0.0, 0x46281c), (1.0, 0x6e4228)]);
    Painting::opaque(texels(|u, v| {
        let wide = stains.warped(sub(s, 1), u, v, 4, 1.2);
        let streak = runs.fractal(sub(s, 2), u, v, 3, 0.5);
        let amount = smoothstep(0.46, 0.74, 0.65 * wide + 0.35 * streak);
        let grain = stretch(pits.fractal(sub(s, 3), u, v, 4, 0.5), 2.2);
        paint::mix(metal.at(grain), rust.at(grain), amount * 0.8)
    }))
}

/// Dark brown leather with soft creases and a faint pebbled grain.
fn leather(s: u32) -> Painting {
    let broad = Grid::new(3);
    let creases = Grid::new(5);
    let pebbles = Grid::new(44);
    let ramp = Ramp::new(&[(0.0, 0x20150e), (0.5, 0x3b2a1e), (1.0, 0x5c4331)]);
    Painting::opaque(texels(|u, v| {
        let crease = smoothstep(0.55, 0.9, creases.ridged(sub(s, 1), u, v, 3, 0.5));
        let grain = smoothstep(0.0, 0.7, pebbles.cellular(sub(s, 2), u, v).f1);
        let t = 0.55 * stretch(broad.fractal(sub(s, 3), u, v, 4, 0.5), 3.0) + 0.25 * grain + 0.2;
        ramp.at(t - 0.3 * crease)
    }))
}

/// Dull grey-brown cloth, a plain weave seen very softly.
fn cloth(s: u32) -> Painting {
    const THREADS: f32 = 32.0;
    let slubs = Grid::new(5);
    let fibres = Grid::stretched(70, 40);
    let ramp = Ramp::new(&[(0.0, 0x24231d), (0.5, 0x3a382f), (1.0, 0x55523f)]);
    Painting::opaque(texels(|u, v| {
        let (tx, ty) = (u * THREADS, v * THREADS);
        let (ix, iy) = (tx.floor(), ty.floor());
        let (fx, fy) = (tx - ix, ty - iy);
        // Over and under: one thread of each crossing shows, round across its width.
        let bump = |f: f32| 1.0 - (2.0 * f - 1.0) * (2.0 * f - 1.0);
        let weave = if (ix as i32 + iy as i32) % 2 == 0 {
            bump(fy)
        } else {
            bump(fx)
        };
        let thread = unit(hash(sub(s, 1), ix as i32, iy as i32));
        let t = 0.3 * weave
            + 0.2 * thread
            + 0.3 * stretch(slubs.fractal(sub(s, 2), u, v, 4, 0.5), 3.0)
            + 0.2 * fibres.value(sub(s, 3), u, v);
        ramp.at(t)
    }))
}

/// Mottled dark red-brown and olive skin of a plant-like creature, with pores and pale veins.
fn fungus(s: u32) -> Painting {
    let blotches = Grid::new(5);
    let pores = Grid::new(22);
    let veins = Grid::new(8);
    let olive = Ramp::new(&[(0.0, 0x2a2c20), (1.0, 0x484a34)]);
    let red = Ramp::new(&[(0.0, 0x32231c), (1.0, 0x50382c)]);
    Painting::opaque(texels(|u, v| {
        let patch = smoothstep(0.30, 0.70, blotches.warped(sub(s, 1), u, v, 4, 1.0));
        let tone = stretch(blotches.fractal(sub(s, 2), u, v, 3, 0.5), 2.6);
        let base = paint::mix(olive.at(tone), red.at(tone), patch * 0.85);
        let pore = 1.0 - smoothstep(0.0, 0.3, pores.cellular(sub(s, 3), u, v).f1);
        let vein = smoothstep(0.78, 0.95, veins.ridged(sub(s, 4), u, v, 2, 0.5));
        let lit = paint::mix(base, hex(0x62613f), 0.25 * vein);
        lit.map(|c| c * (1.0 - 0.18 * pore))
    }))
}

/// Pale grey-beige skin with faint blue-grey veins, for a worm.
fn pale_skin(s: u32) -> Painting {
    let mottle = Grid::new(4);
    let flush = Grid::new(3);
    let veins = Grid::new(5);
    let drift = Grid::new(3);
    let ramp = Ramp::new(&[(0.0, 0x5a544c), (0.5, 0x6e665c), (1.0, 0x8a8174)]);
    Painting::opaque(texels(|u, v| {
        let t = stretch(mottle.fractal(sub(s, 1), u, v, 5, 0.5), 2.5);
        let flushed = smoothstep(0.45, 0.65, flush.fractal(sub(s, 2), u, v, 3, 0.5));
        let base = paint::mix(ramp.at(t), hex(0x80665c), 0.25 * flushed);
        // Thin veins: the lines where a noise crosses its middle value, drifting a little.
        let (wu, wv) = drift.warp(sub(s, 4), u, v, 0.6);
        let crossing = (veins.fractal(sub(s, 3), wu, wv, 2, 0.5) - 0.5).abs();
        let vein = 1.0 - smoothstep(0.0, 0.03, crossing);
        paint::mix(base, hex(0x586068), 0.5 * vein)
    }))
}

/// Dark grey-brown storm cloud in long streaks, for the sky dome.
fn storm_clouds(s: u32) -> Painting {
    let bands = Grid::stretched(2, 6).leaning(1);
    let wisps = Grid::stretched(4, 12).leaning(1);
    let ramp = Ramp::new(&[(0.0, 0x262524), (0.5, 0x444442), (1.0, 0x6a6a66)]);
    Painting::opaque(texels(|u, v| {
        let t = 0.7 * bands.warped(sub(s, 1), u, v, 5, 1.0)
            + 0.3 * wisps.fractal(sub(s, 2), u, v, 4, 0.5);
        ramp.at(stretch(t, 3.2))
    }))
}

/// Pale cool grey-blue cloud with soft billows.
fn pale_clouds(s: u32) -> Painting {
    let billows = Grid::new(3);
    let ramp = Ramp::new(&[(0.0, 0x4c5a66), (0.5, 0x5d6a74), (1.0, 0x8a979f)]);
    Painting::opaque(texels(|u, v| {
        ramp.at(stretch(billows.warped(sub(s, 1), u, v, 5, 0.8), 3.0))
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::art::noise::plane;

    /// The most a seam may differ, as a multiple of the most contrasting pair of neighbouring
    /// columns (or rows) next to it. A seam that is only the tile's edge, with the texture
    /// carrying on across it, lands among its neighbours: the worst of our nineteen is 1.15, and
    /// the rest are 1.03 or less. A seam that is a break adds a step to the grain. In the textures
    /// with a soft grain a step of 3 levels, which no eye sees, gives 1.7 or more; the strong grain
    /// of the cliff, the moss and the forest floor hides one that small (1.1 to 1.3), and a step of 8
    /// levels gives 2.3 or more in every texture. 1.5 sits between: 30% above the worst tile, and
    /// below those.
    const MAX_SEAM_RATIO: f64 = 1.5;

    fn texture(id: TextureId) -> &'static Texture {
        &painted()[id.layer() as usize]
    }

    /// How many pairs of neighbouring columns (or rows) on each side of a seam it is compared with.
    const NEAR: usize = 4;

    /// The fewest pairs of solid texels a pair of columns (or rows) needs to say anything.
    const MIN_PAIRS: usize = 16;

    /// The tile rule, as two ratios: the worst over the colour channels for the seam between the
    /// last column and the first, and for the seam between the last row and the first. A seam's
    /// mean absolute difference is divided by the largest mean absolute difference of the `NEAR`
    /// pairs of neighbouring columns (or rows) on each side of it. The reference is the most
    /// contrasting of the neighbours, not their average, because a texture's grain varies from
    /// column to column: a strand's edge or a lattice line makes some pairs twice as contrasting
    /// as the tile's mean, and the seam is as likely as any column to be one of them. Only pairs
    /// of two solid texels (alpha 128 or more) count, so a cut-out's empty part does not decide.
    fn seam_ratios(texture: &Texture) -> (f64, f64) {
        let (width, height) = (texture.width as usize, texture.height as usize);
        let solid = |x: usize, y: usize| texture.pixel(x as u32, y as u32)[3] >= 128;
        let (mut columns, mut rows) = (0.0f64, 0.0f64);
        for channel in 0..3 {
            for along_x in [true, false] {
                let (lines, length) = if along_x {
                    (height, width)
                } else {
                    (width, height)
                };
                // The mean absolute difference between column `a` and column `a + 1` (wrapping),
                // over the rows where both are solid; none when too few are.
                let difference = |a: usize| {
                    let b = (a + 1) % length;
                    let (mut sum, mut count) = (0.0, 0usize);
                    for line in 0..lines {
                        let ((ax, ay), (bx, by)) = if along_x {
                            ((a, line), (b, line))
                        } else {
                            ((line, a), (line, b))
                        };
                        if solid(ax, ay) && solid(bx, by) {
                            let p = f64::from(texture.pixel(ax as u32, ay as u32)[channel]);
                            let q = f64::from(texture.pixel(bx as u32, by as u32)[channel]);
                            sum += (p - q).abs();
                            count += 1;
                        }
                    }
                    (count >= MIN_PAIRS).then(|| sum / count as f64)
                };
                let seam = difference(length - 1).expect("the seam has solid pairs to compare");
                let near = (length - 1 - NEAR..length - 1)
                    .chain(0..NEAR)
                    .filter_map(difference)
                    .fold(0.0, f64::max);
                assert!(near > 0.0, "no solid pairs beside the seam to compare");
                let ratio = seam / near;
                if along_x {
                    columns = columns.max(ratio);
                } else {
                    rows = rows.max(ratio);
                }
            }
        }
        (columns, rows)
    }

    /// The larger of the two [`seam_ratios`].
    fn worst_seam_ratio(texture: &Texture) -> f64 {
        let (columns, rows) = seam_ratios(texture);
        columns.max(rows)
    }

    /// The mean colour over the texels with alpha 128 or more.
    fn solid_mean(texture: &Texture) -> [f64; 3] {
        let mut sum = [0.0; 3];
        let mut count = 0.0;
        for p in texture
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[3] >= 128)
        {
            for ch in 0..3 {
                sum[ch] += f64::from(p[ch]);
            }
            count += 1.0;
        }
        sum.map(|s| s / count)
    }

    fn luminance(rgb: [f64; 3]) -> f64 {
        0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]
    }

    /// The rows of the textures table of `docs/design/look.md`: layer, name, palette entry.
    fn look_table() -> Vec<(u32, String, [u8; 3])> {
        let doc = include_str!("../../docs/design/look.md");
        let section = doc
            .split("\n## ")
            .find(|part| part.starts_with("Textures"))
            .expect("a Textures section");
        section
            .lines()
            .filter(|line| line.starts_with('|'))
            .filter_map(|line| {
                let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
                // The header and the rule under it have no layer number.
                let layer = cells.first()?.parse().ok()?;
                let hex = cells.get(2)?.trim_matches('`').strip_prefix('#')?;
                let rgb = u32::from_str_radix(hex, 16).ok()?;
                let colour = [(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8];
                Some((layer, cells[1].to_owned(), colour))
            })
            .collect()
    }

    #[test]
    fn the_layers_are_in_the_fixed_order() {
        let names = [
            "ravine cliff rock",
            "ravine ground",
            "red dirt",
            "moss rock",
            "forest floor",
            "path dirt",
            "bark",
            "weeping leaf strands",
            "leaf card",
            "statue stone",
            "carved stone",
            "wood",
            "rusted iron",
            "leather",
            "cloth",
            "fungus",
            "pale skin",
            "storm clouds",
            "pale clouds",
        ];
        assert_eq!(TextureId::COUNT, 19);
        assert_eq!(TextureId::ALL.len(), 19);
        for (layer, id) in TextureId::ALL.iter().enumerate() {
            assert_eq!(id.layer() as usize, layer, "{id:?}");
            assert_eq!(id.name(), names[layer]);
            assert!(
                id.name()
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c == ' ')
            );
        }
        assert_eq!(TextureId::RavineCliffRock.layer(), 0);
        assert_eq!(TextureId::WeepingLeafStrands.layer(), 7);
        assert_eq!(TextureId::LeafCard.layer(), 8);
        assert_eq!(TextureId::PaleClouds.layer(), 18);
    }

    #[test]
    fn only_the_strands_and_the_leaf_card_are_cutouts() {
        let cutouts: Vec<u32> = TextureId::ALL
            .iter()
            .filter(|id| id.is_cutout())
            .map(|id| id.layer())
            .collect();
        assert_eq!(cutouts, [7, 8]);
    }

    #[test]
    fn every_texture_is_256_square_and_has_all_its_bytes() {
        assert_eq!(painted().len(), TextureId::COUNT);
        for (id, t) in TextureId::ALL.iter().zip(painted()) {
            assert_eq!((t.width, t.height), (256, 256), "{}", id.name());
            assert_eq!(t.rgba.len(), 256 * 256 * 4, "{}", id.name());
        }
    }

    // The three tests below compare with `assert!` and not `assert_eq!`, which would print every
    // byte of both textures and not say which one differs.

    #[test]
    fn painting_twice_gives_the_same_bytes() {
        let again = generate_all();
        for (id, (first, second)) in TextureId::ALL.iter().zip(painted().iter().zip(&again)) {
            assert!(first == second, "{}", id.name());
        }
    }

    #[test]
    fn painting_on_threads_gives_the_bytes_of_painting_in_a_row() {
        // Four of the nineteen, one a cut-out, painted one after the other on this thread; the
        // threads of `generate_all` painted all of them. A dev build paints the nineteen in
        // about 3 s on one thread, so the four keep the test short.
        for id in [
            TextureId::RavineCliffRock,
            TextureId::WeepingLeafStrands,
            TextureId::CarvedStone,
            TextureId::PaleClouds,
        ] {
            assert!(&id.generate() == texture(id), "{}", id.name());
        }
    }

    #[test]
    fn no_two_textures_are_alike() {
        for (i, a) in TextureId::ALL.iter().enumerate() {
            for b in &TextureId::ALL[i + 1..] {
                assert!(
                    texture(*a).rgba != texture(*b).rgba,
                    "{} and {} are the same",
                    a.name(),
                    b.name()
                );
            }
        }
    }

    #[test]
    fn every_texture_tiles() {
        for id in TextureId::ALL {
            let ratio = worst_seam_ratio(texture(id));
            assert!(
                ratio <= MAX_SEAM_RATIO,
                "{}: its seam differs {ratio:.2} times a neighbouring pair",
                id.name()
            );
        }
    }

    #[test]
    fn the_seam_check_recognises_a_texture_that_does_not_tile() {
        // A ramp from dark to bright: its last column is far from its first.
        let mut rgba = Vec::new();
        for y in 0..SIZE {
            for x in 0..SIZE {
                let v = ((x + y) / 2) as u8;
                rgba.extend([v, v, v, 255]);
            }
        }
        let ramp = Texture {
            width: SIZE,
            height: SIZE,
            rgba,
        };
        assert!(worst_seam_ratio(&ramp) > 20.0);

        // Noise of the plane, cut to a tile, does not repeat either.
        let mut rgba = Vec::new();
        for y in 0..SIZE {
            for x in 0..SIZE {
                let n = plane::fractal(5, x as f32 / 20.0, y as f32 / 20.0, 4, 0.5);
                rgba.extend([(n * 255.0) as u8; 3]);
                rgba.push(255);
            }
        }
        let cut = Texture {
            width: SIZE,
            height: SIZE,
            rgba,
        };
        assert!(worst_seam_ratio(&cut) > 3.0, "{}", worst_seam_ratio(&cut));
    }

    /// The texture with one half brighter by `levels` of 255 in every colour channel: the left
    /// half (all rows of the columns 0 to 127) or the top half (all columns of the rows 0 to 127).
    /// That puts a step at one seam, and one in the middle that the rule does not look at.
    fn with_a_step(id: TextureId, levels: u8, in_the_rows: bool) -> Texture {
        let size = SIZE as usize;
        let mut stepped = texture(id).clone();
        for y in 0..size {
            for x in 0..size {
                if (if in_the_rows { y } else { x }) < size / 2 {
                    for ch in 0..3 {
                        stepped.rgba[(y * size + x) * 4 + ch] += levels;
                    }
                }
            }
        }
        stepped
    }

    #[test]
    fn the_seam_check_sees_a_step_of_three_levels_between_the_columns_in_a_real_texture() {
        // No eye sees such a step, and the rule must, in a texture with a soft grain.
        for id in [
            TextureId::RedDirt,
            TextureId::WeepingLeafStrands,
            TextureId::PaleClouds,
        ] {
            let (columns, rows) = seam_ratios(&with_a_step(id, 3, false));
            assert!(columns > MAX_SEAM_RATIO, "{}: {columns:.2}", id.name());
            assert!(rows <= MAX_SEAM_RATIO, "{}: {rows:.2}", id.name());
        }
    }

    #[test]
    fn the_seam_check_sees_a_step_of_three_levels_between_the_rows_in_a_real_texture() {
        // No eye sees such a step, and the rule must, in a texture with a soft grain.
        for id in [
            TextureId::RedDirt,
            TextureId::WeepingLeafStrands,
            TextureId::PaleClouds,
        ] {
            let (columns, rows) = seam_ratios(&with_a_step(id, 3, true));
            assert!(rows > MAX_SEAM_RATIO, "{}: {rows:.2}", id.name());
            assert!(columns <= MAX_SEAM_RATIO, "{}: {columns:.2}", id.name());
        }
    }

    #[test]
    fn the_seam_check_sees_a_step_of_eight_levels_in_every_texture() {
        // A strong grain hides a step of three, from the rule as from the eye, but not this one.
        for id in TextureId::ALL {
            let columns = seam_ratios(&with_a_step(id, 8, false)).0;
            let rows = seam_ratios(&with_a_step(id, 8, true)).1;
            let least = columns.min(rows);
            assert!(least > MAX_SEAM_RATIO, "{}: {least:.2}", id.name());
        }
    }

    /// How much of a tile's look is finer than about 8 texels: the mean distance of a texel's
    /// luminance from the average of the 9 x 9 texels round it, as a share of the tile's mean.
    fn fine_contrast(texture: &Texture) -> f64 {
        let size = SIZE as i32;
        let at = |x: i32, y: i32| {
            let p = texture.pixel(x.rem_euclid(size) as u32, y.rem_euclid(size) as u32);
            luminance([p[0], p[1], p[2]].map(f64::from))
        };
        let (mut apart, mut total) = (0.0, 0.0);
        for y in 0..size {
            for x in 0..size {
                let mut round = 0.0;
                for dy in -4..=4 {
                    for dx in -4..=4 {
                        round += at(x + dx, y + dy);
                    }
                }
                apart += (at(x, y) - round / 81.0).abs();
                total += at(x, y);
            }
        }
        apart / total
    }

    #[test]
    fn the_ground_and_the_cliffs_have_fine_detail() {
        // A texel of the ground is 1.6 to 4.7 cm and covers several pixels up close, so a tile with
        // nothing finer than 8 texels shows as soft blobs, and smears at a grazing angle: ground
        // like that measures 0.016 to 0.028. Each row says what the texture measures.
        for (id, least) in [
            (TextureId::RavineCliffRock, 0.08), // 0.132
            (TextureId::RavineGround, 0.04),    // 0.069
            (TextureId::RedDirt, 0.05),         // 0.081
            (TextureId::MossRock, 0.04),        // 0.058
            (TextureId::ForestFloor, 0.07),     // 0.102
            (TextureId::PathDirt, 0.04),        // 0.054
        ] {
            let contrast = fine_contrast(texture(id));
            assert!(contrast > least, "{}: {contrast:.3}", id.name());
        }
    }

    #[test]
    fn every_mean_colour_is_the_palette_entry_of_the_code() {
        for id in TextureId::ALL {
            let mean = solid_mean(texture(id));
            for (ch, (got, entry)) in mean.into_iter().zip(id.palette()).enumerate() {
                let want = f64::from(entry);
                assert!(
                    (got - want).abs() <= 1.0,
                    "{}: channel {ch} averages {got:.2}, its entry is {want}",
                    id.name()
                );
            }
        }
    }

    #[test]
    fn the_look_doc_lists_every_texture_in_layer_order_with_its_name() {
        let rows = look_table();
        assert_eq!(rows.len(), TextureId::COUNT, "{rows:?}");
        for (row, id) in rows.iter().zip(TextureId::ALL) {
            assert_eq!(row.0, id.layer(), "{}", id.name());
            assert_eq!(row.1, id.name());
        }
    }

    #[test]
    fn the_palette_of_the_code_is_the_table_of_the_look_doc() {
        for (row, id) in look_table().iter().zip(TextureId::ALL) {
            assert_eq!(row.2, id.palette(), "{}", id.name());
        }
    }

    #[test]
    fn every_mean_colour_is_within_12_per_channel_of_its_row_in_the_look_doc() {
        for (row, id) in look_table().iter().zip(TextureId::ALL) {
            let mean = solid_mean(texture(id));
            for (ch, (got, entry)) in mean.into_iter().zip(row.2).enumerate() {
                assert!(
                    (got - f64::from(entry)).abs() <= 12.0,
                    "{}: channel {ch} averages {got:.1}, the doc says {entry}",
                    id.name()
                );
            }
        }
    }

    #[test]
    fn the_palette_is_dark_and_muted() {
        for id in TextureId::ALL {
            let [r, g, b] = id.palette().map(f64::from);
            let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
            assert!(luminance([r, g, b]) < 115.0, "{}", id.name());
            // The red dirt is the most coloured entry, at 0.78: a stain, and still brown.
            assert!((hi - lo) / hi < 0.85, "{} is too saturated", id.name());
        }
    }

    #[test]
    fn cutouts_have_alpha_0_or_255_and_cover_25_to_75_percent() {
        for id in TextureId::ALL.into_iter().filter(|id| id.is_cutout()) {
            let alpha: Vec<u8> = texture(id)
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| p[3])
                .collect();
            assert!(alpha.iter().all(|&a| a == 0 || a == 255), "{}", id.name());
            let share = alpha.iter().filter(|&&a| a == 255).count() as f64 / alpha.len() as f64;
            assert!((0.25..=0.75).contains(&share), "{}: {share:.2}", id.name());
        }
    }

    #[test]
    fn every_other_texture_is_fully_opaque() {
        for id in TextureId::ALL.into_iter().filter(|id| !id.is_cutout()) {
            assert!(
                texture(id)
                    .rgba
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .all(|p| p[3] == 255),
                "{}",
                id.name()
            );
        }
    }

    #[test]
    fn a_cutouts_empty_part_keeps_the_colour_of_the_solid_part() {
        for id in TextureId::ALL.into_iter().filter(|id| id.is_cutout()) {
            let t = texture(id);
            let solid = luminance(solid_mean(t));
            let mut empty = 0usize;
            for p in t.rgba.as_chunks::<4>().0.iter().filter(|p| p[3] == 0) {
                let l = luminance([p[0], p[1], p[2]].map(f64::from));
                assert!(
                    l > 0.5 * solid,
                    "{}: a transparent texel has luminance {l:.1}, the solid mean is {solid:.1}",
                    id.name()
                );
                empty += 1;
            }
            assert!(empty > 0, "{}", id.name());
        }
    }

    #[test]
    fn the_sheet_has_the_textures_in_layer_order_and_the_sprites_after_them() {
        let sheet = sheet_from(painted());
        assert_eq!((sheet.width, sheet.height), (SHEET_WIDTH, SHEET_HEIGHT));
        assert_eq!((SHEET_WIDTH, SHEET_HEIGHT), (1280, 1024));
        assert_eq!(sheet.rgba.len(), 1280 * 1024 * 4);
        assert!(
            sheet.rgba.as_chunks::<4>().0.iter().all(|p| p[3] == 255),
            "opaque"
        );
        let cell_pixel = |layer: u32, x: u32, y: u32| {
            sheet.pixel(
                (layer % SHEET_COLUMNS) * SIZE + x,
                (layer / SHEET_COLUMNS) * SIZE + y,
            )
        };
        for id in TextureId::ALL {
            let t = texture(id);
            for (x, y) in [(0, 0), (255, 0), (0, 255), (255, 255), (100, 37), (17, 200)] {
                let [r, g, b, a] = t.pixel(x, y);
                let want = if a == 255 {
                    [r, g, b, 255]
                } else {
                    [0x80, 0x80, 0x80, 255]
                };
                assert_eq!(cell_pixel(id.layer(), x, y), want, "{} {x} {y}", id.name());
            }
        }
        // The cell after the last texture holds the sprites on the same grey.
        let layer = TextureId::COUNT as u32;
        assert_eq!(cell_pixel(layer, 0, 0), [0x80, 0x80, 0x80, 255]);
        let lit = (0..SIZE)
            .flat_map(|y| (0..SIZE).map(move |x| (x, y)))
            .filter(|&(x, y)| cell_pixel(layer, x, y) != [0x80, 0x80, 0x80, 255])
            .count();
        assert!(lit > 100, "{lit}");
    }
}
