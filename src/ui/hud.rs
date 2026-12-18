//! The head-up display, drawn on the CPU overlay at the top left of the picture as
//! `docs/design/references/target-look.md` lays it out (the user's own screenshots): a round metal
//! ring holding the fire orb, an open arc round the ring's left side, a metal bracket to its right
//! holding two long bars (red above blue), and under them a small bar with a black bead at its
//! left end. The HUD has no text.
//!
//! The orb is health and fills from the bottom up; the bars fill from the left: the red one is the
//! swing bar, the blue one the spell bar and the small one the breath; the arc is magic and fills
//! from its lower end round the left. In M1 the game passes 0 for the spell bar, the arc and the
//! breath, so they are drawn drained (`docs/design/gameplay.md`, "The bars").
//!
//! [`Hud::new`] does the costly work once: it paints the metal, the rims and the fire into two
//! pictures at the same time, the HUD with every live part empty and with every live part full,
//! and keeps the empty one with a list of the pixels that differ (their *cells*) and how far along
//! its part each lies. [`Hud::draw`] then copies the empty picture and mixes the few thousand
//! cells the state fills, so a redraw takes well under a millisecond: it happens whenever the red
//! bar moves by a pixel, up to 80 times a second while the player runs.

mod geometry;
mod paint;

use crate::pixels::{Canvas, OVERLAY_LINES, Rect};
use crate::render::{OverlayImage, PictureSize};

/// The ring and the bracket's metal, base tone: `#2d2724`, the ring's colour in the HUD bullet of
/// `docs/design/references/target-look.md`. The pictures' metal is mottled: lit flecks rise toward
/// a cool grey green (`#434f46` in `09-ravine-monster.png`) and worn recesses fall toward black, so
/// this is the tone the worn patches are made round.
pub const METAL: u32 = 0x2d2724;
/// The gold-brown of the rim lines and the frame of the bars: `#544b36`, the divider between the red
/// and blue bars of `01-forest-mist.png`.
pub const GOLD: u32 = 0x544b36;
/// The red bar's filled part, at its brightest row: a burnt orange red, brighter than the `#501f09`
/// of the HUD bullet of `target-look.md`. Against the one empty colour below that reference red
/// scores 5.2 with the `color-pairs` script once the bar's shading is averaged, short of the 10
/// that AC22 asks for; this one scores 11.5.
pub const RED_FILLED: u32 = 0x88350f;
/// The blue bar's filled part: `#27384c`, the HUD bullet of `target-look.md`.
pub const BLUE_FILLED: u32 = 0x27384c;
/// The arc's filled part: blue-violet. The channel of `09-ravine-monster.png` measures `#2e3a4e` at
/// the left of the ring and turns toward `#46476a` at its lower end; this is the tone between.
pub const ARC_FILLED: u32 = 0x36406a;
/// The small bar's filled part: the blue bar's (the breath, under water). No picture shows it
/// filled: the three pictures that show the HUD all hold their breath.
pub const BREATH_FILLED: u32 = BLUE_FILLED;
/// The empty part of every gauge, the two bars, the small bar and the arc alike: a dull maroon grey,
/// the reference's drained red (`#3d2020`, the HUD bullet of `target-look.md`) a little darker. The
/// gauges are told apart by their filled colours and never by their empty ones.
pub const GAUGE_EMPTY: u32 = 0x3a2020;
/// The orb's fire at its centre: `#be5525`, the HUD bullet of `target-look.md`.
pub const ORB_FIRE: u32 = 0xbe5525;
/// The orb's dark glass where it is empty: `#3b2521`, the mean of the top tenth of the empty orb of
/// `02-ravine-torches.png`.
pub const ORB_GLASS: u32 = 0x3b2521;
/// The bead's black: the body of the sphere at the left end of the small bar.
pub const BEAD_BLACK: u32 = 0x0c0d0d;

/// The pairs of colours that carry meaning and must be told apart (AC22): what a part shows when
/// it is full against what it shows when it is drained. Their scores in the `color-pairs` script,
/// which says whether the user's colour vision can tell them apart, are in the test that pins them.
pub const PAIRS: [(&str, u32, u32); 5] = [
    ("red bar", RED_FILLED, GAUGE_EMPTY),
    ("blue bar", BLUE_FILLED, GAUGE_EMPTY),
    ("arc", ARC_FILLED, GAUGE_EMPTY),
    ("small bar", BREATH_FILLED, GAUGE_EMPTY),
    ("orb", ORB_FIRE, ORB_GLASS),
];

/// How much of each part is full, from 0 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HudState {
    /// The orb, from the bottom up.
    pub health: f32,
    /// The red bar, from the left: the swing bar.
    pub swing: f32,
    /// The arc round the ring, from its lower end round the left: magic points.
    pub magic: f32,
    /// The blue bar, from the left: the spell bar.
    pub spell: f32,
    /// The small bar, from the left: the breath under water.
    pub breath: f32,
}

/// The steps a value is held to: two states that draw the same pixels compare equal, and the
/// window, which redraws the overlay only when the state changed, does not redraw for a change no
/// pixel shows (a bar of 250 pixels moves by half a pixel at most per step).
const STEPS: f32 = 512.0;

impl HudState {
    /// A state from the five values, each held to 0 to 1 and rounded to a multiple of 1/512; a value
    /// that is not a number counts as 0.
    pub fn new(health: f32, swing: f32, magic: f32, spell: f32, breath: f32) -> HudState {
        let steady = |value: f32| {
            if value.is_nan() {
                0.0
            } else {
                (value.clamp(0.0, 1.0) * STEPS).round() / STEPS
            }
        };
        HudState {
            health: steady(health),
            swing: steady(swing),
            magic: steady(magic),
            spell: steady(spell),
            breath: steady(breath),
        }
    }
}

/// The boxes of the HUD in canvas pixels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HudLayout {
    /// Everything the HUD draws lies inside it.
    pub whole: Rect,
    /// The ring: its outer ellipse, which the arc runs round.
    pub ring: Rect,
    /// The orb: the ellipse of fire and glass.
    pub orb: Rect,
    /// The frame that holds the two bars.
    pub bars: Rect,
    /// The red bar's well, inside the frame, which a value of 1 fills from side to side.
    pub red_bar: Rect,
    /// The blue bar's well, under the red one with the frame's divider between.
    pub blue_bar: Rect,
    /// The small bar, with its outline.
    pub small_bar: Rect,
    /// The bead.
    pub bead: Rect,
}

/// The boxes of the table "HUD element" in the layout section of
/// `docs/design/references/target-look.md`, as fractions of the picture's width (x) and height
/// (y): the left and right edges, then the top and bottom.
const WHOLE_BOX: [f64; 4] = [0.032, 0.372, 0.042, 0.229];
const RING_BOX: [f64; 4] = [0.032, 0.177, 0.042, 0.229];
const ORB_BOX: [f64; 4] = [0.068, 0.142, 0.072, 0.181];
const BARS_BOX: [f64; 4] = [0.162, 0.363, 0.074, 0.127];
const SMALL_BAR_BOX: [f64; 4] = [0.198, 0.291, 0.141, 0.154];
const BEAD_BOX: [f64; 4] = [0.172, 0.189, 0.144, 0.172];

/// The width of the picture the table is measured on, in the pixels of an overlay of
/// [`OVERLAY_LINES`] lines at 16:9.
const TABLE_WIDTH: f64 = 1280.0;

/// The HUD's boxes for an overlay of `size`: the table's boxes as pixels of a 1280 x 720 overlay,
/// scaled by the height over 720. In a wider or narrower shape the HUD keeps its size and its top
/// left corner (the overlay keeps its height, and the boxes are not stretched).
pub fn layout(size: PictureSize) -> HudLayout {
    let scale = f64::from(size.height) / f64::from(OVERLAY_LINES);
    let (across, down) = (TABLE_WIDTH * scale, f64::from(OVERLAY_LINES) * scale);
    let rect = |[left, right, top, bottom]: [f64; 4]| {
        let (left, right) = ((left * across).round(), (right * across).round());
        let (top, bottom) = ((top * down).round(), (bottom * down).round());
        Rect {
            x: left as i32,
            y: top as i32,
            w: (right - left) as i32,
            h: (bottom - top) as i32,
        }
    };
    let bars = rect(BARS_BOX);
    // The frame's lines and the divider between the bars are each about 2 pixels at 720 lines.
    let frame = ((2.0 * scale).round() as i32).max(1);
    let inner = bars.inset(frame);
    let bar_height = ((inner.h - frame) / 2).max(0);
    let red_bar = Rect {
        h: bar_height,
        w: inner.w.max(0),
        ..inner
    };
    let blue_bar = Rect {
        y: inner.y + bar_height + frame,
        h: (inner.h - bar_height - frame).max(0),
        ..red_bar
    };
    HudLayout {
        whole: rect(WHOLE_BOX),
        ring: rect(RING_BOX),
        orb: rect(ORB_BOX),
        bars,
        red_bar,
        blue_bar,
        small_bar: rect(SMALL_BAR_BOX),
        bead: rect(BEAD_BOX),
    }
}

/// The HUD, painted once for one overlay size.
pub struct Hud {
    size: PictureSize,
    layout: HudLayout,
    baked: paint::Baked,
}

impl Hud {
    /// Paints everything that never changes (the metal, the ring, the bracket, the fire's pattern)
    /// for an overlay of `size`.
    pub fn new(size: PictureSize) -> Hud {
        let layout = layout(size);
        let scale = size.height as f32 / OVERLAY_LINES as f32;
        let baked = paint::bake(&layout, scale);
        Hud {
            size,
            layout,
            baked,
        }
    }

    /// The size of the overlay this HUD was made for.
    pub fn size(&self) -> PictureSize {
        self.size
    }

    /// The boxes of this HUD, in the pixels of the overlay it was made for.
    pub fn layout(&self) -> &HudLayout {
        &self.layout
    }

    /// Paints the HUD over `canvas`, which was made for the size this HUD was: the empty picture,
    /// then each live part with the share of it that `state` fills.
    pub fn draw(&self, canvas: &mut Canvas, state: &HudState) {
        let whole = self.layout.whole;
        if whole.w <= 0 || whole.h <= 0 {
            return;
        }
        canvas.draw_rgba(whole.x, whole.y, whole.w as u32, &self.baked.image);
        let values = [
            (paint::ORB, state.health),
            (paint::RED, state.swing),
            (paint::BLUE, state.spell),
            (paint::ARC, state.magic),
            (paint::BREATH, state.breath),
        ];
        for (part, value) in values {
            if value > 0.0 {
                self.fill(canvas, part, value);
            }
        }
    }

    /// A transparent overlay image of `size` with the HUD drawn on it.
    pub fn overlay(&self, state: &HudState) -> OverlayImage {
        let mut canvas = Canvas::new(self.size);
        self.draw(&mut canvas, state);
        canvas.finish()
    }

    /// Mixes the cells of one live part toward their full colour as far as `value` reaches.
    fn fill(&self, canvas: &mut Canvas, part: usize, value: f32) {
        let whole = self.layout.whole;
        let width = whole.w as usize;
        let live = &self.baked.live[part];
        for cell in &live.cells {
            let weight = live.weight(value, cell.at);
            if weight <= 0.0 {
                continue;
            }
            let index = cell.index as usize;
            let empty = &self.baked.image[index * 4..index * 4 + 3];
            let mix = |from: u8, to: u8| {
                (f32::from(from) + (f32::from(to) - f32::from(from)) * weight + 0.5) as u8
            };
            canvas.set(
                whole.x + (index % width) as i32,
                whole.y + (index / width) as i32,
                [
                    mix(empty[0], cell.full[0]),
                    mix(empty[1], cell.full[1]),
                    mix(empty[2], cell.full[2]),
                    255,
                ],
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::geometry::{Geometry, U_GROOVE, U_PATH};
    use super::paint::drained_profile;
    use super::*;
    use glam::Vec2;
    use std::ops::Range;
    use std::path::Path;
    use std::sync::OnceLock;
    use std::time::{Duration, Instant};

    fn size(width: u32, height: u32) -> PictureSize {
        PictureSize { width, height }
    }

    /// The HUD at 1280 x 720, painted once for every test of the file.
    fn standard() -> &'static Hud {
        static HUD: OnceLock<Hud> = OnceLock::new();
        HUD.get_or_init(|| Hud::new(size(1280, 720)))
    }

    /// The HUD at 1920 x 1080, where every box is one and a half times the size.
    fn large() -> &'static Hud {
        static HUD: OnceLock<Hud> = OnceLock::new();
        HUD.get_or_init(|| Hud::new(size(1920, 1080)))
    }

    fn scale_of(hud: &Hud) -> f32 {
        hud.size.height as f32 / OVERLAY_LINES as f32
    }

    /// A state with one value set and the others at 0.
    fn health(value: f32) -> HudState {
        HudState::new(value, 0.0, 0.0, 0.0, 0.0)
    }

    fn swing(value: f32) -> HudState {
        HudState::new(0.0, value, 0.0, 0.0, 0.0)
    }

    fn magic(value: f32) -> HudState {
        HudState::new(0.0, 0.0, value, 0.0, 0.0)
    }

    fn spell(value: f32) -> HudState {
        HudState::new(0.0, 0.0, 0.0, value, 0.0)
    }

    fn breath(value: f32) -> HudState {
        HudState::new(0.0, 0.0, 0.0, 0.0, value)
    }

    /// One of the five functions above.
    type StateOf = fn(f32) -> HudState;

    fn pixel_at(image: &OverlayImage, x: i32, y: i32) -> [u8; 4] {
        let at = (y as usize * image.size.width as usize + x as usize) * 4;
        [
            image.rgba[at],
            image.rgba[at + 1],
            image.rgba[at + 2],
            image.rgba[at + 3],
        ]
    }

    /// The squared distance between the colours of two pixels.
    fn distance(a: [u8; 4], b: [u8; 4]) -> i32 {
        (0..3)
            .map(|channel| (i32::from(a[channel]) - i32::from(b[channel])).pow(2))
            .sum()
    }

    /// The boxes of the table "HUD element" in the section "Layout boxes" of
    /// `docs/design/references/target-look.md`, read from the document, as fractions of the
    /// picture's width and height at 16:9: for each of the six elements the layout draws, its left
    /// and right edges, then its top and bottom. A test that compares the layout with these fails
    /// when the document and the code differ.
    fn table() -> [(&'static str, [f64; 4]); 6] {
        let doc = include_str!("../../docs/design/references/target-look.md");
        let section = doc
            .split("\n## ")
            .find(|part| part.starts_with("Layout boxes"))
            .expect("a Layout boxes section in target-look.md");
        let rows: Vec<Vec<&str>> = section
            .lines()
            .skip_while(|line| !line.starts_with("| HUD element"))
            .take_while(|line| line.starts_with('|'))
            .skip(2)
            .map(|line| line.trim_matches('|').split('|').map(str::trim).collect())
            .collect();
        let range = |cell: &str| -> (f64, f64) {
            let (from, to) = cell.split_once(" to ").expect("a range `a to b`");
            (
                from.parse().expect("a number"),
                to.parse().expect("a number"),
            )
        };
        let edges = |prefix: &str| -> [f64; 4] {
            let row = rows
                .iter()
                .find(|row| row[0].starts_with(prefix))
                .unwrap_or_else(|| panic!("a row of the HUD table that starts with {prefix}"));
            let (left, right) = range(row[1]);
            let (top, bottom) = range(row[2]);
            [left, right, top, bottom]
        };
        [
            ("whole", edges("Whole HUD")),
            ("ring", edges("Ring")),
            ("orb", edges("Orb")),
            ("bars", edges("Bars")),
            ("small bar", edges("Small bar")),
            ("bead", edges("Bead")),
        ]
    }

    /// The layout's boxes that the table names, in the table's order.
    fn elements(layout: &HudLayout) -> [Rect; 6] {
        [
            layout.whole,
            layout.ring,
            layout.orb,
            layout.bars,
            layout.small_bar,
            layout.bead,
        ]
    }

    fn inside(inner: Rect, outer: Rect) -> bool {
        inner.x >= outer.x
            && inner.y >= outer.y
            && inner.x + inner.w <= outer.x + outer.w
            && inner.y + inner.h <= outer.y + outer.h
    }

    #[test]
    fn the_layout_follows_the_table_of_the_references() {
        let base = layout(size(1280, 720));
        let (width, height) = (1280.0, 720.0);
        for ((name, [left, right, top, bottom]), rect) in table().into_iter().zip(elements(&base)) {
            let centre = (
                (f64::from(rect.x) + f64::from(rect.w) / 2.0) / width,
                (f64::from(rect.y) + f64::from(rect.h) / 2.0) / height,
            );
            let (want_x, want_y) = ((left + right) / 2.0, (top + bottom) / 2.0);
            assert!(
                (centre.0 - want_x).abs() <= 0.03,
                "{name}: centre x {:.3}, the table says {want_x:.3}",
                centre.0
            );
            assert!(
                (centre.1 - want_y).abs() <= 0.03,
                "{name}: centre y {:.3}, the table says {want_y:.3}",
                centre.1
            );
            let (w, h) = (f64::from(rect.w) / width, f64::from(rect.h) / height);
            assert!(
                (w - (right - left)).abs() <= 0.15 * (right - left),
                "{name}: width {w:.3}, the table says {:.3}",
                right - left
            );
            assert!(
                (h - (bottom - top)).abs() <= 0.15 * (bottom - top),
                "{name}: height {h:.3}, the table says {:.3}",
                bottom - top
            );
        }
        // The orb and the ring are ellipses wider than tall, as the pictures show them.
        assert!(base.orb.w > base.orb.h && base.ring.w > base.ring.h);
    }

    #[test]
    fn the_boxes_are_the_16_to_9_ones_in_pixels_scaled_by_the_height() {
        let base = layout(size(1280, 720));
        // A wider or a narrower overlay keeps its height: the HUD keeps its pixels and its corner.
        assert_eq!(layout(size(960, 720)), base);
        assert_eq!(layout(size(1680, 720)), base);
        // A taller one scales every box: each edge lies at the table's fraction of the 1920 x 1080
        // canvas, to the pixel.
        let big = layout(size(1920, 1080));
        for ((name, [left, right, top, bottom]), rect) in table().into_iter().zip(elements(&big)) {
            for (edge, want) in [
                (rect.x, left * 1920.0),
                (rect.x + rect.w, right * 1920.0),
                (rect.y, top * 1080.0),
                (rect.y + rect.h, bottom * 1080.0),
            ] {
                assert!(
                    (f64::from(edge) - want).abs() <= 0.51,
                    "{name}: an edge at {edge}, the table says {want:.1}"
                );
            }
        }
    }

    #[test]
    fn the_inner_boxes_lie_inside_the_ones_that_hold_them() {
        for shape in [size(1280, 720), size(1920, 1080), size(960, 720)] {
            let l = layout(shape);
            assert!(inside(l.ring, l.whole), "{shape:?}: ring in whole");
            assert!(inside(l.orb, l.ring), "{shape:?}: orb in ring");
            assert!(inside(l.bars, l.whole), "{shape:?}: bars in whole");
            assert!(inside(l.red_bar, l.bars), "{shape:?}: red bar in bars");
            assert!(inside(l.blue_bar, l.bars), "{shape:?}: blue bar in bars");
            assert!(
                inside(l.small_bar, l.whole),
                "{shape:?}: small bar in whole"
            );
            assert!(inside(l.bead, l.whole), "{shape:?}: bead in whole");
            // The red bar is above the blue one with a gap, and they are as wide as one another.
            assert!(l.red_bar.y + l.red_bar.h < l.blue_bar.y, "{shape:?}: a gap");
            assert_eq!((l.red_bar.x, l.red_bar.w), (l.blue_bar.x, l.blue_bar.w));
            assert_eq!(l.red_bar.h, l.blue_bar.h);
        }
    }

    /// A pixel of the fire: not dark, and strongly coloured (its brightest channel leads its weakest
    /// one by half of itself or more). The orb's dark glass, highlight and all, reaches a strength
    /// of 0.46 at most, the fire starts at 0.5 and the ramp of the fire holds it there but for the
    /// pale core of the hot spot, which the checks of the full orb leave out.
    fn is_fire(pixel: [u8; 4]) -> bool {
        let [r, g, b, _] = pixel.map(u32::from);
        let (top, bottom) = (r.max(g).max(b), r.min(g).min(b));
        r >= 60 && 2 * (top - bottom) >= top
    }

    /// The pixels of the orb's box that count as its disc: inside 0.9 of its radii, so that the
    /// rim, where the orb meets the ring, is left out.
    fn disc(orb: Rect) -> impl Iterator<Item = (i32, i32, Vec2)> {
        let centre = Vec2::new(
            orb.x as f32 + orb.w as f32 / 2.0,
            orb.y as f32 + orb.h as f32 / 2.0,
        );
        let radii = Vec2::new(orb.w as f32 / 2.0, orb.h as f32 / 2.0);
        (orb.y..orb.y + orb.h)
            .flat_map(move |y| (orb.x..orb.x + orb.w).map(move |x| (x, y)))
            .filter_map(move |(x, y)| {
                let normal = (Vec2::new(x as f32 + 0.5, y as f32 + 0.5) - centre) / radii;
                (normal.length() <= 0.9).then_some((x, y, normal))
            })
    }

    #[test]
    fn the_orb_is_dark_glass_when_empty_and_fire_when_full() {
        for hud in [standard(), large()] {
            let orb = hud.layout().orb;
            let empty = hud.overlay(&health(0.0));
            for y in orb.y..orb.y + orb.h {
                for x in orb.x..orb.x + orb.w {
                    let pixel = pixel_at(&empty, x, y);
                    assert!(
                        !is_fire(pixel),
                        "fire at ({x}, {y}) with no health: {pixel:?}"
                    );
                }
            }
            let full = hud.overlay(&health(1.0));
            let mut looked_at = 0;
            for (x, y, normal) in disc(orb) {
                // The hot spot's pale core is the one place the fire is not strongly coloured.
                if (normal - paint::HOT_SPOT).length() < 0.4 {
                    continue;
                }
                let pixel = pixel_at(&full, x, y);
                assert!(
                    is_fire(pixel),
                    "no fire at ({x}, {y}) with full health: {pixel:?}"
                );
                looked_at += 1;
            }
            let area = orb.w as f32 * orb.h as f32;
            assert!(
                looked_at as f32 > 0.5 * area,
                "only {looked_at} pixels of the disc looked at"
            );
        }
    }

    /// The row where the fire starts in column `x` of the orb, taken over the rows of the disc; the
    /// fire must go all the way down from there. `None` when the column holds no fire.
    fn fire_line(drawn: &OverlayImage, orb: Rect, x: i32) -> Option<i32> {
        let rows: Vec<(i32, bool)> = disc(orb)
            .filter(|&(column, _, _)| column == x)
            .map(|(_, y, _)| (y, is_fire(pixel_at(drawn, x, y))))
            .collect();
        let first = rows.iter().position(|&(_, fire)| fire)?;
        assert!(
            rows[first..].iter().all(|&(_, fire)| fire),
            "glass under the fire in column {x}: {rows:?}"
        );
        Some(rows[first].0)
    }

    #[test]
    fn the_orb_fills_from_the_bottom_up_to_its_health() {
        for hud in [standard(), large()] {
            let orb = hud.layout().orb;
            let scale = scale_of(hud);
            let bottom = (orb.y + orb.h) as f32;
            let centre_x = orb.x as f32 + orb.w as f32 / 2.0;
            // Columns left of the middle, away from the pale core of the hot spot.
            let columns =
                [-0.6, -0.45, -0.3, -0.2].map(|n| (centre_x + n * orb.w as f32 / 2.0) as i32);
            // The dividing line sits at the middle of the orb's height at 0.5, within 2 pixels; the
            // soft edge, 4 pixels wide, puts the first fire-coloured row a little above it when the
            // fill is mostly full, hence the wider margin at the other fractions.
            for (fraction, slack) in [(0.5, 2.0), (0.25, 3.0), (0.75, 3.0)] {
                let drawn = hud.overlay(&health(fraction));
                for &x in &columns {
                    let line = fire_line(&drawn, orb, x).expect("fire in the column") as f32;
                    let want = bottom - fraction * orb.h as f32;
                    assert!(
                        (line - want).abs() <= slack * scale,
                        "health {fraction}, column {x}: the fire starts at row {line}, the line is at {want}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_orb_grows_with_its_health() {
        for hud in [standard(), large()] {
            let orb = hud.layout().orb;
            let column = (orb.x as f32 + 0.35 * orb.w as f32) as i32;
            let (mut count, mut line) = (0, i32::MAX);
            for step in 0..=16 {
                let drawn = hud.overlay(&health(step as f32 / 16.0));
                let now = (orb.y..orb.y + orb.h)
                    .flat_map(|y| (orb.x..orb.x + orb.w).map(move |x| (x, y)))
                    .filter(|&(x, y)| is_fire(pixel_at(&drawn, x, y)))
                    .count();
                if step == 0 {
                    assert_eq!(now, 0);
                } else {
                    assert!(now > count, "step {step}: {now} fire pixels after {count}");
                }
                count = now;
                match fire_line(&drawn, orb, column) {
                    Some(row) => {
                        assert!(
                            row <= line,
                            "step {step}: the fire's top sank from {line} to {row}"
                        );
                        line = row;
                    }
                    None => assert_eq!(line, i32::MAX, "step {step}: the fire left the column"),
                }
            }
            let area = orb.w as f32 * orb.h as f32;
            assert!(
                count as f32 > 0.6 * area,
                "{count} fire pixels at full health"
            );
        }
    }

    /// The HUD with one live part empty and full, to tell which of the two a pixel of a drawing shows.
    struct Probe {
        empty: OverlayImage,
        full: OverlayImage,
    }

    impl Probe {
        fn new(hud: &Hud, state: StateOf) -> Probe {
            Probe {
                empty: hud.overlay(&state(0.0)),
                full: hud.overlay(&state(1.0)),
            }
        }

        /// Whether the part shows full at the pixel of `drawn`: it lies nearer to the pixel of the
        /// full drawing than to that of the empty one. The two must differ clearly there.
        fn is_full(&self, drawn: &OverlayImage, x: i32, y: i32) -> bool {
            let empty = pixel_at(&self.empty, x, y);
            let full = pixel_at(&self.full, x, y);
            let shown = pixel_at(drawn, x, y);
            assert!(
                distance(empty, full) >= 300,
                "full and empty look alike at ({x}, {y}): {full:?} and {empty:?}"
            );
            distance(shown, full) < distance(shown, empty)
        }
    }

    /// Walks the pixels `xs` of row `y` and says where the part stops showing full: the first
    /// pixel that shows empty (`xs.end` when none does), and whether it never shows full after that.
    fn full_prefix(probe: &Probe, drawn: &OverlayImage, y: i32, xs: Range<i32>) -> (i32, bool) {
        let (mut end, mut clean) = (None, true);
        for x in xs.clone() {
            if probe.is_full(drawn, x, y) {
                clean &= end.is_none();
            } else {
                end.get_or_insert(x);
            }
        }
        (end.unwrap_or(xs.end), clean)
    }

    /// Checks that a bar fills from the left: at each fraction the part that shows full along the
    /// row `y` ends at the fraction of `well`'s width, within 2 pixels (at 720 lines).
    fn check_a_bar_fills_from_the_left(
        hud: &Hud,
        name: &str,
        state: StateOf,
        well: Rect,
        xs: Range<i32>,
        y: i32,
    ) {
        let probe = Probe::new(hud, state);
        let slack = 2.0 * scale_of(hud);
        for fraction in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let drawn = hud.overlay(&state(fraction));
            let (end, clean) = full_prefix(&probe, &drawn, y, xs.clone());
            let edge =
                (well.x as f32 + fraction * well.w as f32).clamp(xs.start as f32, xs.end as f32);
            assert!(
                clean,
                "{name} at {fraction}: full pixels after an empty one on row {y}"
            );
            assert!(
                (end as f32 - edge).abs() <= slack,
                "{name} at {fraction}: the fill ends at x = {end}, it should end at {edge}"
            );
        }
    }

    #[test]
    fn the_bars_fill_from_the_left() {
        for hud in [standard(), large()] {
            let l = hud.layout();
            let middle = |rect: Rect| rect.y + rect.h / 2;
            let across = |rect: Rect| rect.x..rect.x + rect.w;
            check_a_bar_fills_from_the_left(
                hud,
                "red bar",
                swing,
                l.red_bar,
                across(l.red_bar),
                middle(l.red_bar),
            );
            check_a_bar_fills_from_the_left(
                hud,
                "blue bar",
                spell,
                l.blue_bar,
                across(l.blue_bar),
                middle(l.blue_bar),
            );
            // The small bar's ends are its outline and rounding: read between them.
            let end = (3.0 * scale_of(hud)).round() as i32;
            let small = l.small_bar;
            check_a_bar_fills_from_the_left(
                hud,
                "small bar",
                breath,
                small,
                small.x + end..small.x + small.w - end,
                middle(small),
            );
        }
    }

    #[test]
    fn the_arc_fills_from_its_lower_end_round_the_left_by_length() {
        for hud in [standard(), large()] {
            let scale = scale_of(hud);
            let geometry = Geometry::new(hud.layout(), scale);
            let path = geometry.rings.at(U_PATH);
            let (start, sweep) = (geometry.arc.start, geometry.arc.sweep);
            // A point of the arc's path, `t` of the way round its sweep from the lower end, clockwise.
            let point = |t: f32| {
                let angle = start - sweep * t;
                Vec2::new(
                    path.centre.x + path.radii.x * angle.cos(),
                    path.centre.y - path.radii.y * angle.sin(),
                )
            };
            // The length along the path, summed here over short chords, so that the arc's own table
            // is checked and not trusted.
            const STEPS: usize = 4096;
            let mut lengths = vec![0.0f32];
            for k in 1..=STEPS {
                let chord =
                    point(k as f32 / STEPS as f32).distance(point((k - 1) as f32 / STEPS as f32));
                lengths.push(lengths[k - 1] + chord);
            }
            let total = lengths[STEPS];
            assert!(
                (total - geometry.arc.length).abs() <= 0.005 * total,
                "the arc is {total} long, its table says {}",
                geometry.arc.length
            );
            // Probes spread along the arc, each with its distance from the lower end.
            let probes: Vec<(f32, i32, i32)> = (0..24)
                .map(|k| {
                    let along = total * (k as f32 + 0.5) / 24.0;
                    let at = point(
                        lengths.partition_point(|&length| length < along) as f32 / STEPS as f32,
                    );
                    (along, at.x.floor() as i32, at.y.floor() as i32)
                })
                .collect();
            let probe = Probe::new(hud, magic);
            for fraction in [0.0, 0.25, 0.5, 0.75, 1.0] {
                let drawn = hud.overlay(&magic(fraction));
                let edge = fraction * total;
                for &(along, x, y) in &probes {
                    if (along - edge).abs() < 3.0 * scale {
                        continue;
                    }
                    assert_eq!(
                        probe.is_full(&drawn, x, y),
                        along < edge,
                        "magic {fraction}: pixel ({x}, {y}), {along:.0} of {total:.0} pixels along the arc"
                    );
                }
            }
        }
    }

    /// The brightest pixel (by the sum of its channels) on column `x` between the rows of `rect`.
    fn brightest(image: &OverlayImage, x: i32, rect: Rect) -> [u8; 4] {
        (rect.y..rect.y + rect.h)
            .map(|y| pixel_at(image, x, y))
            .max_by_key(|pixel| u32::from(pixel[0]) + u32::from(pixel[1]) + u32::from(pixel[2]))
            .expect("a column of pixels")
    }

    #[test]
    fn the_bars_are_drawn_in_the_colours_of_the_constants() {
        for hud in [standard(), large()] {
            let l = hud.layout();
            let rows = (2.0 * scale_of(hud)).ceil() as i32;
            let bars: [(&str, Rect, StateOf, u32, u32); 3] = [
                ("red bar", l.red_bar, swing, RED_FILLED, GAUGE_EMPTY),
                ("blue bar", l.blue_bar, spell, BLUE_FILLED, GAUGE_EMPTY),
                (
                    "small bar",
                    l.small_bar.inset(rows),
                    breath,
                    BREATH_FILLED,
                    GAUGE_EMPTY,
                ),
            ];
            for (name, rect, state, filled, drained) in bars {
                let x = rect.x + rect.w / 2;
                for (value, colour) in [(1.0, filled), (0.0, drained)] {
                    let found = brightest(&hud.overlay(&state(value)), x, rect);
                    let want = [(colour >> 16) as u8, (colour >> 8) as u8, colour as u8];
                    for channel in 0..3 {
                        assert!(
                            found[channel].abs_diff(want[channel]) <= 8,
                            "{name} at {value}: the brightest pixel is {found:?}, the constant is {want:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn the_empty_arc_is_drawn_in_the_shared_empty_colour() {
        let hud = standard();
        let geometry = Geometry::new(hud.layout(), scale_of(hud));
        let path = geometry.rings.at(U_PATH);
        let (start, sweep) = (geometry.arc.start, geometry.arc.sweep);
        let empty = hud.overlay(&magic(0.0));
        // The channel shades its colour across its width, so each pixel on the arc's path is
        // compared with the constant shaded as it is at that pixel's own place in the nest (not
        // with the brightest of them, which could pass a constant a few levels off); the ends are
        // left out, where the rim closes the channel.
        for k in 4..=36 {
            let angle = start - sweep * k as f32 / 40.0;
            let x = (path.centre.x + path.radii.x * angle.cos()).floor() as i32;
            let y = (path.centre.y - path.radii.y * angle.sin()).floor() as i32;
            let drawn = pixel_at(&empty, x, y);
            let radial = geometry
                .rings
                .locate(Vec2::new(x as f32 + 0.5, y as f32 + 0.5));
            let across = ((radial.u - U_GROOVE.0) / (U_GROOVE.1 - U_GROOVE.0)).clamp(0.0, 1.0);
            let shade = drained_profile(across);
            let want = [16, 8, 0].map(|shift| f32::from((GAUGE_EMPTY >> shift) as u8) * shade);
            for channel in 0..3 {
                assert!(
                    (f32::from(drawn[channel]) - want[channel]).abs() <= 1.0,
                    "the empty arc {k} of 40 along its path is {drawn:?}, where the shared empty colour shaded by {shade:.3} is {want:?}"
                );
            }
        }
    }

    #[test]
    fn nothing_is_drawn_outside_the_whole_box() {
        let hud = standard();
        let whole = hud.layout().whole;
        let marker = [9, 8, 7, 255];
        for state in [
            HudState::new(1.0, 1.0, 1.0, 1.0, 1.0),
            HudState::new(0.5, 0.5, 0.5, 0.5, 0.5),
            HudState::default(),
        ] {
            let mut canvas = Canvas::new(hud.size);
            let all = canvas.bounds();
            canvas.fill(all, marker);
            hud.draw(&mut canvas, &state);
            let mut changed = 0;
            for y in 0..canvas.bounds().h {
                for x in 0..canvas.bounds().w {
                    if canvas.pixel(x, y) != Some(marker) {
                        assert!(whole.contains(x, y), "({x}, {y}) is outside {whole:?}");
                        changed += 1;
                    }
                }
            }
            assert!(changed > 20_000, "only {changed} pixels drawn");
        }
    }

    #[test]
    fn the_canvas_is_transparent_away_from_the_hud() {
        let hud = standard();
        let whole = hud.layout().whole;
        let drawn = hud.overlay(&HudState::new(1.0, 1.0, 1.0, 1.0, 1.0));
        for y in 0..drawn.size.height as i32 {
            for x in 0..drawn.size.width as i32 {
                if !whole.contains(x, y) {
                    assert_eq!(
                        pixel_at(&drawn, x, y)[3],
                        0,
                        "({x}, {y}) is not transparent"
                    );
                }
            }
        }
        // The HUD is no rectangle: the ring is round and the bracket reaches the right alone, so
        // the corners of its box are transparent too.
        for (x, y) in [
            (whole.x, whole.y),
            (whole.x + whole.w - 1, whole.y),
            (whole.x, whole.y + whole.h - 1),
            (whole.x + whole.w - 1, whole.y + whole.h - 1),
        ] {
            assert_eq!(
                pixel_at(&drawn, x, y)[3],
                0,
                "the corner ({x}, {y}) is not transparent"
            );
        }
        // And what is drawn is opaque in the middle of the orb and of the bars.
        for rect in [
            hud.layout().orb,
            hud.layout().red_bar,
            hud.layout().blue_bar,
        ] {
            assert_eq!(
                pixel_at(&drawn, rect.x + rect.w / 2, rect.y + rect.h / 2)[3],
                255
            );
        }
    }

    #[test]
    fn the_same_state_gives_the_same_bytes() {
        let hud = standard();
        let state = HudState::new(0.37, 0.61, 0.5, 0.2, 0.9);
        assert_eq!(hud.overlay(&state), hud.overlay(&state));
        // A second HUD painted for the same size is the same picture: the painting has no clock and
        // no chance in it.
        assert_eq!(
            Hud::new(size(1280, 720)).overlay(&state),
            hud.overlay(&state)
        );
    }

    #[test]
    fn every_live_pixel_is_opaque_and_belongs_to_one_part() {
        for hud in [standard(), large()] {
            let whole = hud.layout().whole;
            let pixels = (whole.w * whole.h) as usize;
            assert_eq!(hud.baked.image.len(), pixels * 4);
            let mut owner = vec![None; pixels];
            for (part, live) in hud.baked.live.iter().enumerate() {
                assert!(!live.cells.is_empty(), "part {part} has no pixels");
                for cell in &live.cells {
                    let index = cell.index as usize;
                    assert!(index < pixels);
                    assert_eq!(
                        hud.baked.image[index * 4 + 3],
                        255,
                        "part {part}, pixel {index}"
                    );
                    assert!(cell.at.is_finite());
                    assert_eq!(
                        owner[index].replace(part),
                        None,
                        "pixel {index} is in two parts"
                    );
                }
            }
        }
    }

    #[test]
    fn a_state_is_held_to_0_to_1_and_rounded_to_512ths() {
        let held = HudState::new(-0.5, 1.5, f32::NAN, f32::INFINITY, 0.3);
        assert_eq!(
            (held.health, held.swing, held.magic, held.spell),
            (0.0, 1.0, 0.0, 1.0)
        );
        assert_eq!(held.breath, 154.0 / 512.0, "0.3 is 153.6 steps, so 154");
        assert_eq!(HudState::new(0.5, 0.25, 0.75, 1.0, 0.0).swing, 0.25);
        assert_eq!(
            HudState::new(0.0, 0.0, 0.0, 0.0, f32::NEG_INFINITY).breath,
            0.0
        );
        // Two values on the same step are the same state, and the next step is another.
        assert_eq!(
            HudState::new(0.3001, 0.0, 0.0, 0.0, 0.0),
            HudState::new(0.3003, 0.0, 0.0, 0.0, 0.0)
        );
        assert_ne!(
            HudState::new(0.3001, 0.0, 0.0, 0.0, 0.0),
            HudState::new(0.3022, 0.0, 0.0, 0.0, 0.0)
        );
        assert_eq!(HudState::default(), HudState::new(0.0, 0.0, 0.0, 0.0, 0.0));
    }

    // The pairs of colours that carry meaning, scored with the script of the `color-pairs` skill
    // (the user's colour vision; `node "$HOME/.claude/skills/color-pairs/check.mjs" <a> <b>`),
    // first the colours of the constants (the brightest row of a bar):
    //   #88350f against #3a2020: 22.0, fine (the red bar)
    //   #27384c against #3a2020: 17.4, fine (the blue bar and the small bar)
    //   #36406a against #3a2020: 24.0, fine (the arc)
    //   #be5525 against #3b2521: 32.9, fine (the orb: its fire against its dark glass)
    //   #88350f against #27384c: 35.5, fine (the two bars side by side)
    // and then the colours of the bars as drawn, which are shaded across their height, so that each
    // part's average is what the eye compares (`SCORED_MEANS` below holds them):
    //   #471c08 against #2e1a1a: 11.5, fine (the red bar)
    //   #141d28 against #2e1a1a: 12.1, fine (the blue bar)
    // The arc and the small bar are scored in the first list only: no two of the gauges that share
    // a colour are ever read against each other.
    #[test]
    fn the_colours_are_the_pairs_that_were_scored() {
        assert_eq!(
            PAIRS,
            [
                ("red bar", 0x88350f, 0x3a2020),
                ("blue bar", 0x27384c, 0x3a2020),
                ("arc", 0x36406a, 0x3a2020),
                ("small bar", 0x27384c, 0x3a2020),
                ("orb", 0xbe5525, 0x3b2521),
            ]
        );
    }

    #[test]
    fn the_two_bars_share_their_empty_colour_and_are_filled_in_their_own() {
        let [red, blue, arc, small, _orb] = PAIRS;
        for (name, _, empty) in [red, blue, arc, small] {
            assert_eq!(empty, GAUGE_EMPTY, "the empty part of the {name}");
        }
        assert_ne!(red.1, blue.1, "the red and the blue bar are filled alike");
        let hud = standard();
        let l = hud.layout();
        let empty = hud.overlay(&HudState::default());
        let (red_empty, blue_empty) = (well_mean(&empty, l.red_bar), well_mean(&empty, l.blue_bar));
        for channel in 0..3 {
            assert!(
                (red_empty[channel] - blue_empty[channel]).abs() <= 1.0,
                "the two empty bars are drawn alike: {red_empty:?} and {blue_empty:?}"
            );
        }
    }

    /// The mean colours of the red and the blue bar over the middle of their wells, drawn full and
    /// drained, that were scored: (filled, drained) for each bar, in the order of `PAIRS`.
    const SCORED_MEANS: [(&str, [u8; 3], [u8; 3]); 2] = [
        ("red bar", [0x47, 0x1c, 0x08], [0x2e, 0x1a, 0x1a]),
        ("blue bar", [0x14, 0x1d, 0x28], [0x2e, 0x1a, 0x1a]),
    ];

    /// The mean colour of the middle three fifths of a well, over all its rows.
    fn well_mean(image: &OverlayImage, well: Rect) -> [f64; 3] {
        let (mut sum, mut count) = ([0.0_f64; 3], 0.0_f64);
        for y in well.y..well.y + well.h {
            for x in well.x + well.w / 5..well.x + well.w * 4 / 5 {
                let pixel = pixel_at(image, x, y);
                for channel in 0..3 {
                    sum[channel] += f64::from(pixel[channel]);
                }
                count += 1.0;
            }
        }
        sum.map(|total| total / count)
    }

    #[test]
    fn the_bars_are_drawn_in_the_mean_colours_that_were_scored() {
        let hud = standard();
        let l = hud.layout();
        let wells = [
            (l.red_bar, swing as StateOf),
            (l.blue_bar, spell as StateOf),
        ];
        for ((name, filled, drained), (well, state)) in SCORED_MEANS.into_iter().zip(wells) {
            for (value, want) in [(1.0, filled), (0.0, drained)] {
                let means = well_mean(&hud.overlay(&state(value)), well);
                for channel in 0..3 {
                    assert!(
                        (means[channel] - f64::from(want[channel])).abs() <= 2.0,
                        "{name} at {value}: the drawn mean is {:.1} in channel {channel}, the \
                         scored one is {}: score the new colours again with the color-pairs script",
                        means[channel],
                        want[channel]
                    );
                }
            }
        }
    }

    #[test]
    fn tiny_and_cropped_canvases_do_not_panic() {
        let state = HudState::new(0.5, 0.5, 0.5, 0.5, 0.5);
        for (width, height) in [(1, 1), (7, 5), (16, 9), (64, 36), (200, 100)] {
            let drawn = Hud::new(size(width, height)).overlay(&state);
            assert_eq!(drawn.size, size(width, height));
            assert_eq!(drawn.rgba.len(), (width * height * 4) as usize);
        }
        // A HUD drawn on a canvas smaller than the one it was made for drops what falls outside.
        let mut canvas = Canvas::new(size(100, 60));
        standard().draw(&mut canvas, &state);
    }

    #[test]
    fn a_redraw_takes_a_few_milliseconds_at_most() {
        let hud = standard();
        let mut canvas = Canvas::new(hud.size);
        let states = [
            HudState::new(0.8, 0.6, 0.5, 0.4, 0.3),
            HudState::new(0.2, 1.0, 1.0, 1.0, 1.0),
            HudState::new(1.0, 0.1, 0.0, 0.0, 0.0),
        ];
        // The best of many runs: a busy machine slows some, and the best is what the code costs.
        let best = (0..30)
            .map(|run| {
                let start = Instant::now();
                hud.draw(&mut canvas, &states[run % states.len()]);
                start.elapsed()
            })
            .min()
            .unwrap_or(Duration::MAX);
        let limit = if cfg!(debug_assertions) { 20.0 } else { 3.0 };
        let milliseconds = best.as_secs_f64() * 1000.0;
        println!(
            "Hud::draw at 1280 x 720: {milliseconds:.3} ms (the best of 30; the bound is {limit} ms)"
        );
        assert!(milliseconds < limit, "a redraw took {milliseconds:.3} ms");
    }

    #[test]
    fn a_whole_overlay_takes_a_few_milliseconds_at_most() {
        // What the window pays each time the bar moves: the canvas, the HUD on it and the finished
        // image that is uploaded (`Hud::overlay`), which a run makes at every step.
        let hud = standard();
        let states = [
            HudState::new(1.0, 0.8, 0.0, 0.0, 0.0),
            HudState::new(1.0, 0.7, 0.0, 0.0, 0.0),
        ];
        let best = (0..30)
            .map(|run| {
                let start = Instant::now();
                let image = hud.overlay(&states[run % states.len()]);
                let took = start.elapsed();
                assert!(!image.rgba.is_empty());
                took
            })
            .min()
            .unwrap_or(Duration::MAX);
        let limit = if cfg!(debug_assertions) { 100.0 } else { 3.0 };
        let milliseconds = best.as_secs_f64() * 1000.0;
        println!(
            "Hud::overlay at 1280 x 720: {milliseconds:.3} ms (the best of 30; the bound is {limit} ms)"
        );
        assert!(milliseconds < limit, "an overlay took {milliseconds:.3} ms");
    }

    /// The HUD in each of `states`, one under another, over a flat dark background so that the
    /// metal shows: the picture's width, its height and its pixels.
    fn picture(hud: &Hud, states: &[HudState], zoom: usize) -> (u32, u32, Vec<u8>) {
        const BACKGROUND: [u8; 3] = [0x14, 0x12, 0x0e];
        let whole = hud.layout().whole;
        let margin = 10;
        let (cell_w, cell_h) = (
            (whole.w + 2 * margin) as usize,
            (whole.h + 2 * margin) as usize,
        );
        let (width, height) = (cell_w * zoom, cell_h * zoom * states.len());
        let mut rgba = vec![0u8; width * height * 4];
        for (n, state) in states.iter().enumerate() {
            let overlay = hud.overlay(state);
            for y in 0..cell_h * zoom {
                for x in 0..cell_w * zoom {
                    let (sx, sy) = (
                        whole.x - margin + (x / zoom) as i32,
                        whole.y - margin + (y / zoom) as i32,
                    );
                    let at = (sy as usize * overlay.size.width as usize + sx as usize) * 4;
                    let pixel = &overlay.rgba[at..at + 4];
                    let alpha = f32::from(pixel[3]) / 255.0;
                    let out = ((n * cell_h * zoom + y) * width + x) * 4;
                    for c in 0..3 {
                        rgba[out + c] = (f32::from(pixel[c]) * alpha
                            + f32::from(BACKGROUND[c]) * (1.0 - alpha)
                            + 0.5) as u8;
                    }
                    rgba[out + 3] = 255;
                }
            }
        }
        (width as u32, height as u32, rgba)
    }

    /// Draws the full, the half full and the empty HUD, one under another, over the dark
    /// background, to `target/shots/hud.png` (and enlarged twice to `hud-2x.png`), where the pictures
    /// of the references can be held against it.
    #[test]
    fn the_full_half_and_empty_hud_are_written_to_target_shots() {
        let hud = standard();
        let states = [
            HudState::new(1.0, 1.0, 1.0, 1.0, 1.0),
            HudState::new(0.5, 0.5, 0.5, 0.5, 0.5),
            HudState::new(0.0, 0.0, 0.0, 0.0, 0.0),
        ];
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/shots");
        std::fs::create_dir_all(&folder).unwrap();
        for (name, zoom) in [("hud.png", 1), ("hud-2x.png", 2)] {
            let (width, height, rgba) = picture(hud, &states, zoom);
            let whole = hud.layout().whole;
            assert_eq!(width as usize, (whole.w as usize + 20) * zoom);
            assert_eq!(
                height as usize,
                (whole.h as usize + 20) * zoom * states.len()
            );
            // The three states are three different pictures.
            let cell = rgba.len() / states.len();
            let cells: Vec<&[u8]> = rgba.chunks_exact(cell).collect();
            assert!(cells[0] != cells[1] && cells[1] != cells[2] && cells[0] != cells[2]);
            crate::headless::write_png(&folder.join(name), width, height, &rgba).unwrap();
        }
        // The same at 1920 x 1080, where everything is one and a half times the size.
        let (width, height, rgba) = picture(large(), &states, 1);
        crate::headless::write_png(&folder.join("hud-1080.png"), width, height, &rgba).unwrap();
    }

    #[test]
    fn the_hud_is_drawn_in_the_states_of_the_references() {
        let hud = standard();
        // 01 (the forest: orb full, both bars full, the arc just started), 02 (the orb nearly empty),
        // 09 (the red bar nearly full, the arc full) and 10 (the red bar empty).
        let states = [
            HudState::new(1.0, 1.0, 0.1, 1.0, 0.0),
            HudState::new(0.13, 1.0, 1.0, 0.0, 0.0),
            HudState::new(1.0, 0.93, 1.0, 0.0, 0.0),
            HudState::new(1.0, 0.0, 1.0, 0.0, 0.0),
        ];
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/shots");
        std::fs::create_dir_all(&folder).unwrap();
        let (width, height, rgba) = picture(hud, &states, 2);
        // The four states are four different pictures.
        let cells: Vec<&[u8]> = rgba.chunks_exact(rgba.len() / states.len()).collect();
        for (n, first) in cells.iter().enumerate() {
            for second in &cells[n + 1..] {
                assert!(
                    first != second,
                    "two of the states of the references look the same"
                );
            }
        }
        crate::headless::write_png(&folder.join("hud-refs-2x.png"), width, height, &rgba).unwrap();
    }
}
