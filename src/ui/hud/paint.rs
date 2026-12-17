//! The baking of the HUD: the worn metal, the gold rims, the wells of the bars and the channel of
//! the arc, the fire and the glass of the orb, the bead. Every pixel of the HUD's box is painted
//! once, twice at the same time: with every live part empty and with every live part full. The
//! pixels that differ (the cells of the live parts) are listed with where along their part they lie,
//! so that drawing a state is a copy of the empty picture and a mix of those few cells.
//!
//! The relief of the HUD, rims raised and wells sunk, is a height map lit from the upper left, so
//! the bevels come out smooth whatever the shape. Everything is in display values (D3).

use glam::{Vec2, Vec3};

use super::geometry::{
    Geometry, Radial, U_GROOVE, U_IN_RIM, U_ORB_RIM, U_OUT_RIM, U_SOCKET, U_TUBE,
};
use super::{
    ARC_FILLED, BEAD_BLACK, BLUE_FILLED, BREATH_FILLED, GAUGE_EMPTY, GOLD, HudLayout, METAL,
    ORB_FIRE, ORB_GLASS, RED_FILLED,
};
use crate::art::noise::plane;
use crate::art::paint::{Ramp, hex};
use crate::pixels::Rect;
use crate::ui::shape::{coverage, sd_box, sd_ellipse, smoothstep};

/// The live parts, in the order of [`Baked::live`].
pub(super) const ORB: usize = 0;
pub(super) const RED: usize = 1;
pub(super) const BLUE: usize = 2;
pub(super) const ARC: usize = 3;
pub(super) const BREATH: usize = 4;
pub(super) const LIVE: usize = 5;

/// The pixels the layout's boxes enclose, plus what the live parts need to be drawn from them.
pub(super) struct Baked {
    /// The HUD with every live part empty: `whole.w` x `whole.h` straight-alpha `Rgba8`, top row first.
    pub image: Vec<u8>,
    pub live: [Live; LIVE],
}

/// One live part: its pixels that change with its value, and how a value moves their edge.
pub(super) struct Live {
    /// Where the edge lies at a value of 1, in pixels along the part (a little more than its length
    /// when the edge is soft, so a value of 1 clears the whole part).
    pub reach: f32,
    /// The width of the edge's ramp, in pixels.
    pub soft: f32,
    /// Moves the ramp: 0.5 centres it on the edge (a bar's pixel is half full when the edge is at
    /// its middle), 0 puts it all behind the edge (the orb's fire).
    pub bias: f32,
    pub cells: Vec<Cell>,
}

/// A pixel that changes with the value of its live part.
pub(super) struct Cell {
    /// How far along the part the pixel's centre lies, in pixels from where the part starts.
    pub at: f32,
    /// The pixel's index in the image, row by row.
    pub index: u32,
    /// The pixel's colour with the part full: the image holds it with the part empty.
    pub full: [u8; 3],
}

impl Live {
    /// How full the pixel at `at` is when the part holds `fraction`: 0 when the edge has not reached
    /// it, 1 when the edge has passed it by the ramp's width, a smooth step between.
    pub fn weight(&self, fraction: f32, at: f32) -> f32 {
        smoothstep(
            0.0,
            1.0,
            (fraction * self.reach - at) / self.soft + self.bias,
        )
    }
}

/// How high the relief of each feature stands, in the height map's own unit, and how wide the
/// bevel of the silhouette is in pixels (at 720 lines). The light comes from the upper left, and
/// `LIGHT` says how strongly a slope changes the shade of the metal.
const PLATEAU: f32 = 1.0;
const BEVEL: f32 = 2.3;
const RIM_HEIGHT: f32 = 0.9;
const RECESS: f32 = 0.7;
const LIGHT: f32 = 0.55;

/// The half widths, in pixels at 720 lines, of the gold lines.
const ORB_RIM_HALF: f32 = 1.0;
const IN_RIM_HALF: f32 = 1.0;
const OUT_RIM_HALF: f32 = 1.3;
const CAP_HALF: f32 = 1.5;

/// The seeds of the noises, so that one HUD is the same every time.
const SEED_METAL: u32 = 0x4d45_5441;
const SEED_GRAIN: u32 = 0x4752_4149;
const SEED_SCRATCH: u32 = 0x5343_5241;
const SEED_SCRATCH_TILT: u32 = 0x5343_5442;
const SEED_SCRATCH_MASK: u32 = 0x5343_4d41;
const SEED_GOLD: u32 = 0x474f_4c44;
const SEED_WARP: u32 = 0x5741_5250;
const SEED_SWIRL: u32 = 0x5357_4952;
const SEED_VEIN: u32 = 0x5645_494e;

/// The dark of a channel's edge, of the orb's socket and of the bead's housing.
const GROOVE_DARK: u32 = 0x0b0e12;
const SOCKET_DARK: u32 = 0x1d130e;

fn rgb(colour: u32) -> Vec3 {
    Vec3::from(hex(colour))
}

/// A curve through `(position, value)` stops in rising order, straight between them and held
/// beyond them.
fn curve(stops: &[(f32, f32)], at: f32) -> f32 {
    if at <= stops[0].0 {
        return stops[0].1;
    }
    for pair in stops.windows(2) {
        let ((a, va), (b, vb)) = (pair[0], pair[1]);
        if at <= b {
            return va + (vb - va) * (at - a) / (b - a);
        }
    }
    stops[stops.len() - 1].1
}

/// The brightness across a lit bar or channel, as a share of its colour, from one edge (0) to the
/// other (1): dark at both edges with a bright band a little above the middle, as the pictures'
/// bars read (the profile of the full red and blue bars of `01-forest-mist.png`, normalised to
/// its bright band).
fn filled_profile(across: f32) -> f32 {
    curve(
        &[
            (0.0, 0.20),
            (0.10, 0.26),
            (0.18, 0.40),
            (0.26, 0.68),
            (0.34, 0.88),
            (0.43, 1.0),
            (0.54, 0.84),
            (0.64, 0.46),
            (0.74, 0.38),
            (0.88, 0.25),
            (1.0, 0.20),
        ],
        across,
    )
}

/// The same across a drained bar or channel: a gentler swell of the dull maroon (the drained
/// blue bar of `09-ravine-monster.png`).
pub(super) fn drained_profile(across: f32) -> f32 {
    curve(
        &[
            (0.0, 0.62),
            (0.2, 0.72),
            (0.4, 0.92),
            (0.5, 1.0),
            (0.6, 0.93),
            (0.8, 0.76),
            (1.0, 0.64),
        ],
        across,
    )
}

/// What the painting reads: the colours' ramps and the geometry.
struct Painter {
    g: Geometry,
    metal: Ramp,
    fire: Ramp,
}

/// Everything about one pixel that more than one step needs.
struct Pixel {
    p: Vec2,
    radial: Option<Radial>,
    /// The signed distance to the silhouette of the metal, in pixels.
    sil: f32,
    /// The share of the pixel a gold line covers.
    gold: f32,
    /// The share that lies in a recess: a well, the channel, the sockets.
    recess: f32,
}

/// Paints the HUD of `layout` at `scale` canvas pixels per pixel of the 720-line boxes.
pub(super) fn bake(layout: &HudLayout, scale: f32) -> Baked {
    let painter = Painter {
        g: Geometry::new(layout, scale),
        metal: Ramp::new(&[
            (0.0, 0x0f0d0c),
            (0.30, 0x1c1a18),
            (0.5, METAL),
            (0.70, 0x313633),
            (0.90, 0x3e4642),
            (1.0, 0x55605b),
        ]),
        // The fire's colours by rank in brightness, from the full orb of `09-ravine-monster.png`
        // and `10-first-person-fight.png`: the mean colour of its darkest tenth is `#5e1703`, of
        // the 10th to the 30th percentile `#7f2507`, of the middle 30th to 70th `#a93d11`, of the
        // 70th to the 90th `#dc682a` and of its brightest tenth `#f7b365`. The stops are spread
        // along the ramp so that this fire's own pixels, ranked the same way, come out with these
        // means (within a few levels, as measured on the picture).
        fire: Ramp::new(&[
            (0.0, 0x4a1204),
            (0.1, 0x5e1703),
            (0.3, 0x7f2507),
            (0.55, 0xa93d11),
            (0.68, ORB_FIRE),
            (0.82, 0xdc682a),
            (0.95, 0xf7b365),
            (1.0, 0xfcc27a),
        ]),
    };
    let whole = layout.whole;
    let mut baked = Baked {
        image: vec![0; whole.w.max(0) as usize * whole.h.max(0) as usize * 4],
        live: painter.empty_live(),
    };
    if whole.w <= 0 || whole.h <= 0 {
        return baked;
    }
    // One pixel of margin each side for the height map's slopes, and one more for its blur.
    let margin = 2;
    let (width, height) = (
        (whole.w + 2 * margin) as usize,
        (whole.h + 2 * margin) as usize,
    );
    let mut pixels = Vec::with_capacity(width * height);
    for row in 0..height as i32 {
        for column in 0..width as i32 {
            let at = Vec2::new(
                (whole.x - margin + column) as f32 + 0.5,
                (whole.y - margin + row) as f32 + 0.5,
            );
            pixels.push(painter.pixel(at));
        }
    }
    let relief = blurred(
        &pixels
            .iter()
            .map(|pixel| {
                PLATEAU * smoothstep(0.0, BEVEL * scale, -pixel.sil) + RIM_HEIGHT * pixel.gold
                    - RECESS * pixel.recess
            })
            .collect::<Vec<_>>(),
        width,
    );
    for y in 0..whole.h as usize {
        for x in 0..whole.w as usize {
            let at = (y + margin as usize) * width + x + margin as usize;
            let pixel = &pixels[at];
            let alpha = coverage(pixel.sil);
            if alpha <= 0.0 {
                continue;
            }
            let slope_x = (relief[at + 1] - relief[at - 1]) / 2.0;
            let slope_y = (relief[at + width] - relief[at - width]) / 2.0;
            let shade = (1.0 + LIGHT * (0.6 * slope_x + 0.8 * slope_y)).clamp(0.3, 2.2);
            let stack = painter.paint(pixel, shade);
            let index = y * whole.w as usize + x;
            let (empty, full) = (bytes(stack.empty), bytes(stack.full));
            image_pixel(&mut baked.image, index, empty, alpha);
            if let Some((part, along)) = stack.live
                && empty != full
            {
                baked.live[part].cells.push(Cell {
                    at: along,
                    index: index as u32,
                    full,
                });
            }
        }
    }
    baked
}

fn to_byte(value: f32) -> u8 {
    value.round().clamp(0.0, 255.0) as u8
}

fn bytes(colour: Vec3) -> [u8; 3] {
    [to_byte(colour.x), to_byte(colour.y), to_byte(colour.z)]
}

fn image_pixel(image: &mut [u8], index: usize, colour: [u8; 3], alpha: f32) {
    image[index * 4..index * 4 + 3].copy_from_slice(&colour);
    image[index * 4 + 3] = to_byte(alpha * 255.0);
}

/// `values` (rows of `width`) with each value averaged with its eight neighbours by weights of
/// 1, 2 and 4 (a small binomial blur), the edge rows and columns kept as they are.
fn blurred(values: &[f32], width: usize) -> Vec<f32> {
    let height = values.len() / width;
    let mut out = values.to_vec();
    for y in 1..height - 1 {
        for x in 1..width - 1 {
            let at = y * width + x;
            let sum = 4.0 * values[at]
                + 2.0 * (values[at - 1] + values[at + 1] + values[at - width] + values[at + width])
                + (values[at - width - 1]
                    + values[at - width + 1]
                    + values[at + width - 1]
                    + values[at + width + 1]);
            out[at] = sum / 16.0;
        }
    }
    out
}

/// A pixel's colour while the layers are laid on it: with every live part empty and full.
struct Stack {
    empty: Vec3,
    full: Vec3,
    /// The live part that shapes the pixel, and where along it the pixel lies.
    live: Option<(usize, f32)>,
}

impl Stack {
    fn flat(colour: Vec3) -> Stack {
        Stack {
            empty: colour,
            full: colour,
            live: None,
        }
    }

    /// Lays a layer that is the same whatever the live parts hold.
    fn over(&mut self, colour: Vec3, share: f32) {
        self.empty = self.empty.lerp(colour, share);
        self.full = self.full.lerp(colour, share);
    }

    /// Lays a layer of a live part: `empty` when it holds nothing, `full` when it is full.
    fn over_live(&mut self, empty: Vec3, full: Vec3, share: f32, part: usize, along: f32) {
        if share <= 0.0 {
            return;
        }
        self.empty = self.empty.lerp(empty, share);
        self.full = self.full.lerp(full, share);
        self.live = Some((part, along));
    }
}

impl Painter {
    fn empty_live(&self) -> [Live; LIVE] {
        let g = &self.g;
        let layout = &g.layout;
        let bar = |length: f32| Live {
            reach: length,
            soft: 1.0,
            bias: 0.5,
            cells: Vec::new(),
        };
        let soft = 4.0 * g.scale;
        [
            Live {
                reach: layout.orb.h as f32 + soft,
                soft,
                bias: 0.0,
                cells: Vec::new(),
            },
            bar(layout.red_bar.w as f32),
            bar(layout.blue_bar.w as f32),
            bar(g.arc.length),
            bar(layout.small_bar.w as f32),
        ]
    }

    /// What there is to know about the pixel centred at `p`.
    fn pixel(&self, p: Vec2) -> Pixel {
        let g = &self.g;
        let layout = &g.layout;
        let scale = g.scale;
        let near_ring = layout
            .ring
            .inset(-6)
            .contains(p.x.floor() as i32, p.y.floor() as i32);
        let radial = near_ring.then(|| g.rings.locate(p));
        let sil = g.silhouette(p, radial.as_ref());
        let mut gold = 0.0f32;
        let mut recess = 0.0f32;
        let line = |distance: f32, half: f32| coverage(distance.abs() - half);

        if let Some(r) = &radial {
            let px = |level: f32| (r.u - level) / r.grad;
            gold = gold.max(line(px(U_ORB_RIM), ORB_RIM_HALF * scale));
            gold = gold.max(line(px(U_IN_RIM), IN_RIM_HALF * scale));
            let arc = self.arc_position(r);
            gold = gold.max(line(px(U_OUT_RIM), OUT_RIM_HALF * scale) * arc.rim);
            gold = gold.max(arc.caps * span(r, U_IN_RIM, U_OUT_RIM));
            // The socket round the orb, from its edge to just inside its rim.
            recess = recess.max(coverage(px(U_SOCKET)) * coverage(-px(-0.01)));
            recess = recess.max(arc.groove * span(r, U_GROOVE.0, U_GROOVE.1));
        }

        // The frame of the bars and the divider between them.
        let bars = layout.bars;
        let bars_centre = rect_centre(bars);
        let d_frame = sd_box(p, bars_centre, rect_half(bars), 0.0) + g.frame / 2.0;
        gold = gold.max(line(d_frame, g.frame / 2.0));
        let (red, blue) = (layout.red_bar, layout.blue_bar);
        let divider = Rect {
            x: red.x,
            y: red.y + red.h,
            w: red.w,
            h: blue.y - red.y - red.h,
        };
        gold = gold.max(coverage(sd_box(
            p,
            rect_centre(divider),
            rect_half(divider),
            0.0,
        )));
        for well in [red, blue] {
            recess = recess.max(coverage(sd_box(p, rect_centre(well), rect_half(well), 0.0)));
        }

        // The small bar: a gold outline round a well, both with round ends.
        let small = layout.small_bar;
        let (small_centre, small_half) = (rect_centre(small), rect_half(small));
        let outer = sd_box(p, small_centre, small_half, small_half.y);
        let outline = (1.5 * scale).max(1.0);
        let inner = sd_box(
            p,
            small_centre,
            small_half - Vec2::splat(outline),
            small_half.y - outline,
        );
        gold = gold.max(coverage(outer) * (1.0 - coverage(inner)));
        recess = recess.max(coverage(inner));

        // The bead sinks into a socket of dark metal.
        let bead_edge = sd_ellipse(p - g.bead.centre, g.bead.radii);
        recess = recess.max(coverage(bead_edge - 3.0 * scale) * (1.0 - coverage(bead_edge)) * 0.8);

        Pixel {
            p,
            radial,
            sil,
            gold,
            recess,
        }
    }

    /// Where a pixel of the ring lies along the arc: whether it is in the stretch that carries the
    /// outer rim and the channel, and whether it is in an end cap.
    fn arc_position(&self, r: &Radial) -> ArcPosition {
        let g = &self.g;
        let per_radian = g.arc.length / g.arc.sweep;
        let cap_half = CAP_HALF * g.scale;
        let turn = std::f32::consts::TAU * per_radian;
        let end = g.arc.sweep * per_radian;
        let mut along = g.arc.travelled(r.theta) * per_radian;
        // Past the middle of the open part a pixel is nearer the lower end by the way round.
        if along > (end + turn) / 2.0 {
            along -= turn;
        }
        let inside = (-along).max(along - end);
        let cap_distance = along.abs().min((along - end).abs());
        ArcPosition {
            rim: coverage(inside - cap_half),
            groove: coverage(inside + cap_half),
            caps: coverage(cap_distance - cap_half),
        }
    }

    /// The pixel's colour with its layers laid down.
    fn paint(&self, pixel: &Pixel, shade: f32) -> Stack {
        let g = &self.g;
        let scale = g.scale;
        let layout = &g.layout;
        let p = pixel.p;
        let design = p / scale;

        // The metal, with its worn patches and scratches, and the gold on top of it.
        let mut albedo = rgb_of(self.metal.at(metal_tone(design)));
        let gold = rgb(GOLD)
            * (0.78 + 0.5 * plane::fractal(SEED_GOLD, design.x / 5.0, design.y / 5.0, 3, 0.5));
        albedo = albedo.lerp(gold, pixel.gold);
        if let Some(r) = &pixel.radial {
            let socket = coverage((r.u - U_SOCKET) / r.grad) * coverage(-(r.u + 0.01) / r.grad);
            albedo = albedo.lerp(rgb(SOCKET_DARK), socket);
        }
        let bead_edge = sd_ellipse(p - g.bead.centre, g.bead.radii);
        let housing = smoothstep(0.0, 3.2 * scale, bead_edge);
        albedo *= 0.2 + 0.8 * housing;
        let rim_edge = smoothstep(0.0, 2.0 * scale, -pixel.sil);
        let lit = albedo * shade * (0.25 + 0.75 * rim_edge);
        let mut stack = Stack::flat(lit);

        // The arc's channel.
        if let Some(r) = &pixel.radial {
            let arc = self.arc_position(r);
            let share = arc.groove * span(r, U_GROOVE.0, U_GROOVE.1);
            if share > 0.0 {
                let across = ((r.u - U_GROOVE.0) / (U_GROOVE.1 - U_GROOVE.0)).clamp(0.0, 1.0);
                let tube = smoothstep(U_TUBE.0 - 0.03, U_TUBE.0, r.u)
                    * (1.0 - smoothstep(U_TUBE.1, U_TUBE.1 + 0.03, r.u));
                let dark = rgb(GROOVE_DARK);
                let empty = dark.lerp(rgb(GAUGE_EMPTY) * drained_profile(across), tube);
                let full = dark.lerp(rgb(ARC_FILLED) * filled_profile(across), tube);
                let along = g.arc.length_at(g.arc.travelled(r.theta));
                stack.over_live(empty, full, share, ARC, along);
            }
        }

        // The bars and the small bar.
        for (part, well, filled, drained) in [
            (RED, layout.red_bar, RED_FILLED, GAUGE_EMPTY),
            (BLUE, layout.blue_bar, BLUE_FILLED, GAUGE_EMPTY),
        ] {
            let share = coverage(sd_box(p, rect_centre(well), rect_half(well), 0.0));
            if share > 0.0 {
                let across = ((p.y - well.y as f32) / well.h as f32).clamp(0.0, 1.0);
                stack.over_live(
                    rgb(drained) * drained_profile(across),
                    rgb(filled) * filled_profile(across),
                    share,
                    part,
                    p.x - well.x as f32,
                );
            }
        }
        let small = layout.small_bar;
        let outline = (1.5 * scale).max(1.0);
        let (small_centre, small_half) = (rect_centre(small), rect_half(small));
        let share = coverage(sd_box(
            p,
            small_centre,
            small_half - Vec2::splat(outline),
            small_half.y - outline,
        ));
        if share > 0.0 {
            let across = ((p.y - small.y as f32) / small.h as f32).clamp(0.0, 1.0);
            stack.over_live(
                rgb(GAUGE_EMPTY) * drained_profile(across),
                rgb(BREATH_FILLED) * filled_profile(across),
                share,
                BREATH,
                p.x - small.x as f32,
            );
        }

        // The orb: fire below the edge of its fill, dark glass above it, a highlight over both.
        let orb = g.rings.orb;
        let normal = (p - orb.centre) / orb.radii;
        let share = coverage(sd_ellipse(p - orb.centre, orb.radii));
        if share > 0.0 {
            let (glass, fire) = self.orb_colours(design - orb.centre / scale, normal);
            let highlight = highlight(normal);
            let paint = |base: Vec3| base.lerp(HIGHLIGHT, highlight);
            let bottom = (layout.orb.y + layout.orb.h) as f32;
            stack.over_live(paint(glass), paint(fire), share, ORB, bottom - p.y);
        }

        // The bead: a black sphere with a bright spot.
        let share = coverage(bead_edge);
        if share > 0.0 {
            stack.over(bead_colour((p - g.bead.centre) / g.bead.radii), share);
        }
        stack
    }

    /// The orb's dark glass and its fire at a point of the disc, `normal` being the point in units of
    /// the orb's radii (down is positive) and `design` its place in 720-line pixels from the orb's
    /// middle.
    fn orb_colours(&self, design: Vec2, normal: Vec2) -> (Vec3, Vec3) {
        let q = normal.length();
        let rim = smoothstep(0.7, 1.0, q);
        // The empty glass is a dome: lighter toward its upper middle, dark at the rim.
        let dome = 1.0 - smoothstep(0.0, 1.2, (normal - Vec2::new(0.05, -0.4)).length());
        let glass = rgb(ORB_GLASS) * (0.9 + 0.35 * dome) * (1.0 - 0.4 * rim);
        // The fire: a warped fractal for the swirl, with thin dark ridges for the veins, lifted near
        // the hot spot and sunk toward the rim and the bottom. The result is stretched over 0 to 1
        // so that a pixel's tone is about its rank in brightness, which is what the ramp of the
        // pictures' fire is made of.
        let warp = Vec2::new(
            plane::fractal(SEED_WARP, design.x / 32.0 + 3.0, design.y / 32.0, 3, 0.5) - 0.5,
            plane::fractal(
                SEED_WARP ^ 0x55,
                design.x / 32.0,
                design.y / 32.0 + 7.0,
                3,
                0.5,
            ) - 0.5,
        );
        let at = design / 24.0 + warp * 2.0;
        let swirl = plane::fractal(SEED_SWIRL, at.x, at.y, 3, 0.5);
        let vein =
            1.0 - (2.0 * plane::gradient(SEED_VEIN, at.x * 1.1 + 11.0, at.y * 1.1) - 1.0).abs();
        let hot = (1.0 - smoothstep(0.0, 0.6, (normal - HOT_SPOT).length())).powi(2);
        let mixed = swirl - 0.10 * vein.powi(3) + 0.16 * hot - 0.05 * normal.y - 0.14 * rim;
        let fire = rgb_of(self.fire.at(smoothstep(0.28, 0.70, mixed)));
        (glass, fire)
    }
}

/// Where a ring pixel lies along the arc.
struct ArcPosition {
    /// How far the outer rim runs: along the arc and out to the middle of each end cap.
    rim: f32,
    /// How far the channel runs: along the arc between the end caps.
    groove: f32,
    /// How much of an end cap the pixel is in.
    caps: f32,
}

/// The share of a pixel that lies between the levels `from` and `to` of the ring's nest.
fn span(r: &Radial, from: f32, to: f32) -> f32 {
    coverage(((from - r.u).max(r.u - to)) / r.grad)
}

fn rect_centre(rect: Rect) -> Vec2 {
    Vec2::new(
        rect.x as f32 + rect.w as f32 / 2.0,
        rect.y as f32 + rect.h as f32 / 2.0,
    )
}

fn rect_half(rect: Rect) -> Vec2 {
    Vec2::new(rect.w as f32 / 2.0, rect.h as f32 / 2.0)
}

fn rgb_of(colour: [f32; 3]) -> Vec3 {
    Vec3::from(colour)
}

/// The cream of the orb's highlight.
const HIGHLIGHT: Vec3 = Vec3::new(255.0, 232.0, 170.0);

/// Where the orb's hot spot lies, in units of its radii (down positive): up and to the right of its
/// middle, as `02-ravine-torches.png` and `09-ravine-monster.png` show it.
pub(super) const HOT_SPOT: Vec2 = Vec2::new(0.22, -0.30);

/// How much of the highlight lies over a point of the orb: a broad faint halo round a bright core,
/// over the glass and over the fire alike.
fn highlight(normal: Vec2) -> f32 {
    let away = (normal - HOT_SPOT).length();
    let halo = 0.34 * (1.0 - smoothstep(0.0, 0.65, away)).powi(2);
    let core = 0.8 * (1.0 - smoothstep(0.0, 0.26, away)).powi(2);
    1.0 - (1.0 - halo) * (1.0 - core)
}

/// The metal's tone, from 0 (black) to 1 (the lightest flecks), at a point in 720-line pixels:
/// patches of wear, a fine grain and a few long scratches.
fn metal_tone(at: Vec2) -> f32 {
    let mottle = plane::fractal(SEED_METAL, at.x / 9.0, at.y / 9.0, 4, 0.55);
    let grain = plane::value(SEED_GRAIN, at.x / 1.4, at.y / 1.4);
    let ridge = |noise: f32| 1.0 - (2.0 * noise - 1.0).abs();
    let long = ridge(plane::gradient(SEED_SCRATCH, at.x / 46.0, at.y / 4.0));
    let tilted = Vec2::new(0.82 * at.x + 0.57 * at.y, -0.57 * at.x + 0.82 * at.y);
    let across = ridge(plane::gradient(
        SEED_SCRATCH_TILT,
        tilted.x / 60.0,
        tilted.y / 4.5,
    ));
    let worn = smoothstep(
        0.62,
        0.8,
        plane::value(SEED_SCRATCH_MASK, at.x / 70.0, at.y / 22.0),
    );
    0.5 + 1.8 * (mottle - 0.5)
        + 0.12 * (grain - 0.5)
        + worn * (0.22 * smoothstep(0.9, 0.99, long) + 0.18 * smoothstep(0.92, 0.99, across))
}

/// The bead's colour at a point of its disc (in units of its radii, down positive): a black
/// sphere lit from the upper left, with a bright spot and a faint light on its lower edge.
fn bead_colour(normal: Vec2) -> Vec3 {
    let q = normal.length().min(1.0);
    let height = (1.0 - q * q).sqrt();
    let light = (-0.45 * normal.x - 0.55 * normal.y + 0.7 * height).max(0.0);
    let body = rgb(BEAD_BLACK) + Vec3::new(60.0, 62.0, 64.0) * light * light;
    let rim = smoothstep(0.7, 1.0, q) * (0.5 * normal.x + 0.6 * normal.y).max(0.0);
    let body = body + Vec3::new(20.0, 22.0, 22.0) * rim;
    let spot =
        (1.0 - smoothstep(0.0, 1.0, (normal - Vec2::new(-0.32, -0.36)).length() / 0.16)).powi(2);
    body.lerp(Vec3::new(225.0, 230.0, 228.0), 0.9 * spot)
}
