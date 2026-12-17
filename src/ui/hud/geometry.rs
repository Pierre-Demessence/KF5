//! Where each part of the HUD lies, as floats in canvas pixels, worked out from the boxes of the
//! layout: the nest of ellipses of the ring, the path of the arc, the bracket's silhouette. Pure
//! shapes and distances: the colours are in `paint.rs`.

use std::f32::consts::TAU;

use glam::Vec2;

use super::HudLayout;
use crate::ui::shape::{sd_box, sd_convex, smooth_union};

/// How far from the orb's edge (0) to the ring's outer edge (1) each part of the ring lies, in the
/// radial coordinate `u` of [`Rings`]. Measured on `docs/design/references/09-ravine-monster.png`
/// as the mean colour at each `u` over the left half of the ring (angles 110 to 250 degrees), where
/// the profile reads, from the orb out: a dark socket, a rim line (peak at 0.14), dark metal, a
/// second rim line (peak at 0.46), a dark gap, the channel of the arc (lit from 0.58 to 0.76, peak at
/// 0.65), a dark gap and the outer rim line (peak at 0.88).
pub(super) const U_SOCKET: f32 = 0.09;
pub(super) const U_ORB_RIM: f32 = 0.145;
pub(super) const U_IN_RIM: f32 = 0.46;
/// The channel of the arc, rim to rim.
pub(super) const U_GROOVE: (f32, f32) = (0.50, 0.81);
/// The lit part of the channel, where the arc's colour shows.
pub(super) const U_TUBE: (f32, f32) = (0.575, 0.765);
pub(super) const U_OUT_RIM: f32 = 0.885;
/// The middle of the arc's path.
pub(super) const U_PATH: f32 = 0.67;

/// Where the arc's channel ends, in degrees counter-clockwise from the right (the picture's angle
/// of the ellipse, not of the plane): the lower end and the upper end. `09-ravine-monster.png`
/// shows the channel's blue from 100 to 330 degrees; the upper end fades into shadow and is
/// read as 42 degrees from the picture's cap. The ring is open between them, on its right, where the
/// bracket joins it.
const ARC_LOWER_DEG: f32 = -30.0;
const ARC_UPPER_DEG: f32 = 42.0;

/// Steps of the table that turns an angle on the arc into a length along it.
const ARC_STEPS: usize = 288;

/// Pixels (at the layout's 720 lines) the bracket reaches above and below its bars.
const PLATE_ABOVE: f32 = 6.5;
const PLATE_BELOW: f32 = 8.0;
/// The bracket's lower tab, under the plate: how far under the bars its top lies, how far under the
/// small bar its bottom lies, and how far beyond the small bar its slanted end reaches at the top
/// and at the bottom (`09-ravine-monster.png`).
const TAB_TOP: f32 = 3.0;
const TAB_BELOW: f32 = 3.5;
const TAB_REACH_TOP: f32 = 20.0;
const TAB_REACH_BOTTOM: f32 = 4.0;
/// The metal round the bead beyond its own edge.
const HOUSING: f32 = 3.2;
/// How far the silhouette's creases are rounded off.
const FILLET: f32 = 2.5;
/// A distance, in pixels, to stand for "well inside" a shape.
const FAR: f32 = 50.0;

/// An axis-aligned ellipse in canvas pixels.
#[derive(Clone, Copy, Debug)]
pub(super) struct Ellipse {
    pub centre: Vec2,
    pub radii: Vec2,
}

impl Ellipse {
    pub fn of(rect: crate::pixels::Rect) -> Ellipse {
        Ellipse {
            centre: Vec2::new(
                rect.x as f32 + rect.w as f32 / 2.0,
                rect.y as f32 + rect.h as f32 / 2.0,
            ),
            radii: Vec2::new(rect.w as f32 / 2.0, rect.h as f32 / 2.0),
        }
    }
}

/// The nest of ellipses round the orb: each is the orb's ellipse moved and grown toward the ring's
/// ellipse by `u`, so `u` is 0 on the orb's edge and 1 on the ring's outer edge. The ring's box is
/// wider and taller than the orb's by different amounts, so the nest is thicker at the sides than
/// at the top and bottom, as the pictures draw it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Rings {
    pub orb: Ellipse,
    pub ring: Ellipse,
}

/// Where a point lies in the nest of [`Rings`].
#[derive(Clone, Copy, Debug)]
pub(super) struct Radial {
    /// The `u` of the ellipse through the point, from -0.3 (well inside the orb) to 1.6.
    pub u: f32,
    /// The pixels the point must move across the nest for `u` to change by 1, as a gradient: `u`
    /// changes by `grad` per pixel. It turns a distance in `u` into a distance in pixels.
    pub grad: f32,
    /// The angle of the point round the ellipse, counter-clockwise from the right, from -PI to
    /// PI, by the ellipse's own parameter (so a quarter turn is a quarter of the way round).
    pub theta: f32,
}

const U_FLOOR: f32 = -0.3;
const U_CEILING: f32 = 1.6;

impl Rings {
    pub fn new(orb: Ellipse, ring: Ellipse) -> Rings {
        Rings { orb, ring }
    }

    /// The ellipse at `u`.
    pub fn at(&self, u: f32) -> Ellipse {
        Ellipse {
            centre: self.orb.centre + (self.ring.centre - self.orb.centre) * u,
            radii: self.orb.radii + (self.ring.radii - self.orb.radii) * u,
        }
    }

    /// The point's place in the nest: bisects for the ellipse through it (the ellipses nest, so
    /// the point is inside the ones above its `u` and outside the ones below), then reads the
    /// gradient of `u` off the implicit equation.
    pub fn locate(&self, p: Vec2) -> Radial {
        let d_centre = self.ring.centre - self.orb.centre;
        let d_radii = self.ring.radii - self.orb.radii;
        let (mut below, mut above) = (U_FLOOR, U_CEILING);
        for _ in 0..16 {
            let mid = 0.5 * (below + above);
            let e = self.at(mid);
            if ((p - e.centre) / e.radii).length_squared() > 1.0 {
                below = mid;
            } else {
                above = mid;
            }
        }
        let u = 0.5 * (below + above);
        let e = self.at(u);
        let rel = p - e.centre;
        // F(p, u) = |(p - c(u)) / r(u)|^2 - 1 = 0 gives du/dp = -(dF/dp) / (dF/du).
        let df_dp = 2.0 * rel / (e.radii * e.radii);
        let df_du =
            -df_dp.dot(d_centre) - 2.0 * ((rel * rel) / (e.radii * e.radii * e.radii)).dot(d_radii);
        let grad = if df_du == 0.0 {
            0.01
        } else {
            df_dp.length() / df_du.abs()
        };
        Radial {
            u,
            grad,
            theta: (-rel.y / e.radii.y).atan2(rel.x / e.radii.x),
        }
    }
}

/// The open arc round the left of the ring that shows magic points: where it starts and ends, and
/// the table that turns an angle along it into a length along its middle, so that the fill grows
/// by length and not by angle (the path is an ellipse, longer to the sides than at the ends).
#[derive(Clone, Debug)]
pub(super) struct Arc {
    /// The angle of the lower end, in radians (see [`Radial::theta`]).
    pub start: f32,
    /// How far the arc runs from the lower end, clockwise (down, round the left and up), in radians.
    pub sweep: f32,
    /// The length of the path, in pixels.
    pub length: f32,
    /// The length along the path at `k / ARC_STEPS` of the sweep.
    lengths: Vec<f32>,
}

impl Arc {
    fn new(path: Ellipse) -> Arc {
        let start = ARC_LOWER_DEG.to_radians();
        let sweep = TAU - (ARC_UPPER_DEG - ARC_LOWER_DEG).to_radians();
        let mut lengths = Vec::with_capacity(ARC_STEPS + 1);
        let mut length = 0.0;
        lengths.push(0.0);
        for k in 0..ARC_STEPS {
            // The speed along the ellipse at the middle of the step: the path turns clockwise.
            let theta = start - sweep * (k as f32 + 0.5) / ARC_STEPS as f32;
            let speed = Vec2::new(path.radii.x * theta.sin(), path.radii.y * theta.cos()).length();
            length += speed * sweep / ARC_STEPS as f32;
            lengths.push(length);
        }
        Arc {
            start,
            sweep,
            length,
            lengths,
        }
    }

    /// The angle a point at `theta` has travelled clockwise from the lower end, from 0 up to a
    /// whole turn: more than `sweep` is in the open part.
    pub fn travelled(&self, theta: f32) -> f32 {
        (self.start - theta).rem_euclid(TAU)
    }

    /// The length along the arc's middle at `travelled` radians from the lower end, held to the
    /// arc.
    pub fn length_at(&self, travelled: f32) -> f32 {
        let at = (travelled / self.sweep).clamp(0.0, 1.0) * ARC_STEPS as f32;
        let k = (at.floor() as usize).min(ARC_STEPS - 1);
        let t = at - k as f32;
        self.lengths[k] + (self.lengths[k + 1] - self.lengths[k]) * t
    }
}

/// Where every part of the HUD lies, for one layout at one scale.
#[derive(Clone, Debug)]
pub(super) struct Geometry {
    /// Canvas pixels per pixel of the 720 lines the boxes of the table are measured on.
    pub scale: f32,
    pub layout: HudLayout,
    pub rings: Rings,
    pub arc: Arc,
    /// The bead as an ellipse (the user's box is a little wider than tall).
    pub bead: Ellipse,
    /// The thickness of the bars' frame lines and of the divider between them, in pixels.
    pub frame: f32,
    plate: (Vec2, Vec2),
    tab: [Vec2; 4],
    housing: (Vec2, f32),
}

impl Geometry {
    pub fn new(layout: &HudLayout, scale: f32) -> Geometry {
        let rings = Rings::new(Ellipse::of(layout.orb), Ellipse::of(layout.ring));
        let arc = Arc::new(rings.at(U_PATH));
        let bead = Ellipse::of(layout.bead);
        let corners = |rect: crate::pixels::Rect| {
            (
                Vec2::new(rect.x as f32, rect.y as f32),
                Vec2::new((rect.x + rect.w) as f32, (rect.y + rect.h) as f32),
            )
        };
        let (bars_min, bars_max) = corners(layout.bars);
        let (_, small_max) = corners(layout.small_bar);
        // The bracket's plate runs from inside the ring to the right end of the whole HUD, a little
        // above and below the bars.
        let plate_min = Vec2::new(
            rings.ring.centre.x + 0.35 * rings.ring.radii.x,
            bars_min.y - PLATE_ABOVE * scale,
        );
        let plate_max = Vec2::new(
            (layout.whole.x + layout.whole.w) as f32,
            bars_max.y + PLATE_BELOW * scale,
        );
        let tab_top = bars_max.y + TAB_TOP * scale;
        let tab_bottom = small_max.y + TAB_BELOW * scale;
        let left = plate_min.x;
        let tab = [
            Vec2::new(left, tab_top),
            Vec2::new(small_max.x + TAB_REACH_TOP * scale, tab_top),
            Vec2::new(small_max.x + TAB_REACH_BOTTOM * scale, tab_bottom),
            Vec2::new(left, tab_bottom),
        ];
        Geometry {
            scale,
            layout: layout.clone(),
            rings,
            arc,
            bead,
            frame: (layout.red_bar.x - layout.bars.x) as f32,
            plate: ((plate_min + plate_max) / 2.0, (plate_max - plate_min) / 2.0),
            tab,
            housing: (bead.centre, bead.radii.max_element() + HOUSING * scale),
        }
    }

    /// The signed distance from `p` to the silhouette of the metal: the ring, the plate of the bars,
    /// the tab of the small bar and the bead's housing joined with their creases rounded. `radial` is
    /// where `p` lies in the ring's nest, or `None` far from the ring (where only the rest counts).
    pub fn silhouette(&self, p: Vec2, radial: Option<&Radial>) -> f32 {
        // Deep inside the nest the ellipses fold over one another and the gradient means nothing,
        // so the ring's own edge is only measured from where the nest is well behaved.
        let ring = radial.map_or(f32::MAX, |r| {
            if r.u < 0.5 {
                -FAR
            } else {
                (r.u - 1.0) / r.grad
            }
        });
        let plate = sd_box(p, self.plate.0, self.plate.1, 2.5 * self.scale);
        let tab = sd_convex(p, &self.tab);
        let housing = (p - self.housing.0).length() - self.housing.1;
        let k = FILLET * self.scale;
        smooth_union(
            smooth_union(ring, plate, k),
            smooth_union(tab, housing, k),
            k,
        )
    }
}
