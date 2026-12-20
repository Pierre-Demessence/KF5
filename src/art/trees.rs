//! The three trees: the ordinary trunk with its small crown, the giant with its buttress roots, and
//! the weeping tree of the grove. Each is built in its own frame (the origin on the ground at its
//! base, `shapes.rs`) from a [`Tree`]: the radius of its base, its height, its seed and the shadow
//! over its foot. A seed gives one tree: its number of lobes, its lean and its bend, its crown.
//!
//! **Intuition.** A trunk is a stack of rings. Each ring is a polygon whose corners alternate
//! between a ridge and a valley near the ground, so the root flare is a handful of buttresses that
//! die out into the round shaft above; the rings are lofted into one skin with smooth normals,
//! leaned and bent a little by noise, and the skin carries the bark with `u` round it and `v` up
//! it. The rings go at least 1.5 m below the base (more where the ground falls away, `Tree::sink`),
//! so the foot never shows a gap on uneven ground.
//!
//! - [`trunk`] has 4 to 6 lobes (8 to 12 sides), a shaft of 0.72 of the base radius that tapers to
//!   0.38 of itself, 3 to 5 thin branches from its upper half that lean up and out, each ending in
//!   a cluster of leaf cards, and a crown of eight double-sided leaf cards, some rising and some
//!   drooping. At most [`TRUNK_BUDGET`] triangles.
//! - [`giant`] has 5 or 6 lobes of four sides each: a ridge with shoulders, reaching the base
//!   radius while the shaft is half of it, 4.6 m up. A coarser bark repeat; a canopy of 7 to 9
//!   branches from 0.28 to 0.48 of its height that climb and level out 6.5 to 8 m from the axis,
//!   each with three clusters of leaf cards and open sky between them; capped, its top lost in
//!   the fog. At most [`GIANT_BUDGET`] triangles.
//! - [`weeping_tree`] has a thin leaning trunk, 3 to 5 branches that arc out and down, leaf cards
//!   along them and, hanging from them, crossed pairs of sheets of strands that fall to a couple
//!   of metres from the ground. At most [`WEEPING_BUDGET`] triangles.
//!
//! The collider of each is the circle of its base radius: nothing of a trunk's body reaches
//! further than that near the ground, and a crown or a branch is not solid.

use std::f32::consts::TAU;

use glam::{Vec2, Vec3};

use super::noise::{lerp, plane, scramble};
use super::paint::smoothstep;
use super::shapes::{CONTACT_METRES, Dice, Light, Paint, Parts, Shaper, ring};
use super::textures::TextureId;
use super::trig::sin_cos;

/// The most triangles each tree has, the crown and the cap included.
pub const TRUNK_BUDGET: usize = 350;
pub const GIANT_BUDGET: usize = 1200;
/// The farthest anything of a giant reaches from the middle of its base on the ground plan, in
/// metres: the tips of its canopy, its lean and its bend included. The scatter keeps a giant this
/// far inside the terrain's edge.
pub const GIANT_REACH: f32 = 12.0;
pub const WEEPING_BUDGET: usize = 1500;

/// How far below its base a trunk reaches at least, in metres.
const SKIRT: f32 = 1.5;
/// How many metres one repeat of the bark covers, round a trunk and up it, and on a giant.
const BARK_METRES: f32 = 3.0;
const GIANT_BARK_METRES: f32 = 5.5;
/// How many metres one repeat of a leaf card covers, and of the strands round and along.
const CARD_METRES: f32 = 2.4;
const STRAND_METRES: Vec2 = Vec2::new(2.5, 5.0);

/// The sides of an ordinary trunk's rings times its gaps between rings: the number of triangles of
/// its skin is twice this.
const TRUNK_SKIN: usize = 63;
/// How high an ordinary trunk's lobes reach, and a giant's, in metres.
const TRUNK_FLARE_TOP: f32 = 2.4;
const GIANT_FLARE_TOP: f32 = 4.6;
/// The gaps between a giant's rings above its flare.
const GIANT_SHAFT_GAPS: usize = 5;

/// The farthest an ordinary trunk's branches and their leaves reach from the middle of its base on
/// the plan, in metres, so that the scatter's 3 m margin from the terrain's edge keeps every leaf
/// on the terrain.
const TRUNK_REACH: f32 = 2.8;
/// How many branches an ordinary trunk has, and where they leave it, as shares of its height.
const TRUNK_BRANCHES: (u32, u32) = (3, 5);
const TRUNK_BRANCHING: (f32, f32) = (0.5, 0.85);
/// The leaf cards of an ordinary trunk's crown.
const CROWN_CARDS: usize = 8;
/// The sides of a branch of an ordinary trunk and of a giant.
const TWIG_SIDES: usize = 5;

/// How many branches a giant's canopy has, and where they leave the trunk, as shares of its
/// height: 25 to 43 m up a giant of 90 m.
const CANOPY_BRANCHES: (u32, u32) = (7, 9);
const CANOPY: (f32, f32) = (0.28, 0.48);
/// How far from the trunk's axis a canopy branch ends, and how far above where it leaves, in
/// metres; and how big its clusters of leaves are (`size` of [`cluster`]).
const CANOPY_REACH: (f32, f32) = (6.5, 8.0);
const CANOPY_RISE: (f32, f32) = (2.5, 4.5);
const CANOPY_LEAVES: (f32, f32) = (1.5, 2.1);
/// Where along a canopy branch its three clusters sit, as shares of its reach.
const CANOPY_CLUSTERS: [f32; 3] = [0.55, 0.8, 1.0];

/// The share of a turn between two branches, the golden ratio's, so that branches one above the
/// other never line up.
const GOLDEN_TURN: f32 = 0.618_034;

/// What the builder of a tree is told.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tree {
    /// The radius of its base in metres, which is its collider's.
    pub radius: f32,
    /// How tall it is, from the ground to its top, in metres.
    pub height: f32,
    /// The number of its own: its lobes, lean, bend, crown and brightness come from it.
    pub seed: u32,
    /// How much of the ground at its foot lies in a tree's shadow, from 0 to 1.
    pub shadow: f32,
    /// How far below its base the trunk has to reach to meet the ground that falls away under
    /// it, in metres; it reaches at least 1.5 m.
    pub sink: f32,
}

impl Tree {
    fn light(&self) -> Light {
        Light::new(self.seed, self.shadow, CONTACT_METRES)
    }

    /// The depth of the trunk's lowest ring.
    fn skirt(&self) -> f32 {
        self.sink.max(SKIRT)
    }
}

/// The stem of a tree: rings of lobes lofted from below the ground to the top.
struct Stem {
    /// The heights of the rings, from the skirt (below 0) to the top, in metres.
    heights: Vec<f32>,
    /// The radius of a lobe's ridge at the ground, and of the bare shaft above the flare.
    flare: f32,
    shaft: f32,
    /// What is left of the shaft's radius at the top, as a share.
    tip: f32,
    /// How high the lobes reach.
    flare_top: f32,
    lobes: usize,
    /// How far out each side of a lobe stands, from 0 (a valley) to 1 (a ridge).
    profile: &'static [f32],
    /// The ground plan's drift per metre of height (the lean), and the most the noise moves the
    /// stem sideways (the bend), in metres.
    lean: Vec2,
    bend: Vec2,
    bend_seed: u32,
    bark_metres: f32,
}

/// The top of a stem: where its middle is, and its last ring.
struct Top {
    centre: Vec3,
    ring: Vec<Vec3>,
}

impl Stem {
    fn sides(&self) -> usize {
        self.lobes * self.profile.len()
    }

    fn top(&self) -> f32 {
        *self.heights.last().expect("a stem has rings")
    }

    /// Where the stem's axis is at height `y`: over the base up to 4 m, then leaning and bending.
    fn centre_at(&self, y: f32) -> Vec3 {
        let up = y.max(0.0);
        let ease = smoothstep(0.0, 4.0, up);
        let wander = plane::gradient(self.bend_seed, up / 7.0, 0.5) * 2.0 - 1.0;
        let shift = (self.lean * up + self.bend * wander) * ease;
        Vec3::new(shift.x, y, shift.y)
    }

    /// The middle of the skin at height `y`: straight between the middles of the two rings round
    /// it, as the skin is, so that a branch set there starts inside the trunk.
    fn axis_at(&self, y: f32) -> Vec3 {
        let last = self.heights.len() - 1;
        let k = self.heights.partition_point(|&h| h <= y).clamp(1, last);
        let (low, high) = (self.heights[k - 1], self.heights[k]);
        let t = ((y - low) / (high - low)).clamp(0.0, 1.0);
        self.centre_at(low).lerp(self.centre_at(high), t)
    }

    /// The radius of the ring at height `y` where the lobe stands out by `lobe` (0 to 1).
    fn radius_at(&self, y: f32, lobe: f32) -> f32 {
        let up = y.max(0.0);
        let top = self.top();
        let body = if up > self.flare_top {
            self.shaft
                * lerp(
                    1.0,
                    self.tip,
                    (up - self.flare_top) / (top - self.flare_top),
                )
        } else {
            self.shaft
        };
        // The flare drops fast near the ground and slowly above: a concave buttress.
        let spread = if up < self.flare_top {
            let left = 1.0 - up / self.flare_top;
            left * left
        } else {
            0.0
        };
        body + (self.flare - self.shaft) * spread * lobe
    }

    /// Lofts the rings into one skin of bark and gives the top.
    fn shape(&self, shaper: &mut Shaper) -> Top {
        let sides = self.sides();
        let rows: Vec<Vec<Vec3>> = self
            .heights
            .iter()
            .map(|&y| {
                ring(self.centre_at(y), sides, |i| {
                    self.radius_at(y, self.profile[i % self.profile.len()])
                })
            })
            .collect();
        let repeats = (TAU * self.shaft / self.bark_metres).round().max(1.0);
        shaper.surface(Paint::of(TextureId::Bark), &rows, true, |r, c| {
            Vec2::new(
                c as f32 / sides as f32 * repeats,
                -self.heights[r] / self.bark_metres,
            )
        });
        Top {
            centre: self.centre_at(self.top()),
            ring: rows.last().expect("a stem has rings").clone(),
        }
    }
}

/// The heights of a stem's rings: the skirt (`-skirt`), the ground, the rings of the flare (`flare`),
/// the top of the flare, then `gaps` rings spaced evenly from there to `top`.
fn heights(skirt: f32, flare: &[f32], flare_top: f32, top: f32, gaps: usize) -> Vec<f32> {
    let mut heights = vec![-skirt, 0.0];
    heights.extend_from_slice(flare);
    heights.push(flare_top);
    for k in 1..=gaps {
        heights.push(lerp(flare_top, top, k as f32 / gaps as f32));
    }
    heights
}

/// A crown of double-sided leaf cards round a stem's top: `cards` of them, 0.7 m wide at the trunk
/// and `2 * half_width` wide `reach` out, the even ones rising and the odd ones drooping, so that
/// the crown reads as a mass of leaves and not a flat star. The farthest corner is within `reach`
/// and `half_width` of the top's axis.
fn crown(
    shaper: &mut Shaper,
    dice: &mut Dice,
    top: &Top,
    cards: usize,
    reach: f32,
    half_width: f32,
) {
    const ROOT_HALF_WIDTH: f32 = 0.35;
    let paint = Paint::of(TextureId::LeafCard);
    let start = dice.unit();
    for k in 0..cards {
        let turn = (k as f32 + start + 0.25 * dice.signed()) / cards as f32;
        let (sin, cos) = sin_cos(TAU * turn);
        let (out, side) = (Vec3::new(cos, 0.0, sin), Vec3::new(-sin, 0.0, cos));
        let root = top.centre - Vec3::Y * (0.8 + 0.3 * dice.unit());
        let rise = if k % 2 == 0 {
            0.6
        } else {
            -1.6 + 0.3 * dice.signed()
        };
        let far = top.centre + out * reach + Vec3::Y * rise;
        let corners = [
            root - side * ROOT_HALF_WIDTH,
            root + side * ROOT_HALF_WIDTH,
            far + side * half_width,
            far - side * half_width,
        ];
        let offset = Vec2::new(dice.unit(), dice.unit());
        shaper.card(paint, corners, CARD_METRES, offset);
    }
}

/// The way out from a trunk at `turn` of a full turn on the plan, and the way across it.
fn way(turn: f32) -> (Vec3, Vec3) {
    let (sin, cos) = sin_cos(TAU * (turn - turn.floor()));
    (Vec3::new(cos, 0.0, sin), Vec3::new(-sin, 0.0, cos))
}

/// A branch that leaves a trunk's axis at `origin` along `out`: at `t` of its length it is `reach *
/// t` out and `rise * (lift * t - (lift - 1) * t * t)` up, so it climbs more steeply where it
/// leaves (`lift` above 1) and ends `rise` above where it left.
struct Bough {
    origin: Vec3,
    out: Vec3,
    reach: f32,
    rise: f32,
    lift: f32,
}

impl Bough {
    fn at(&self, t: f32) -> Vec3 {
        let up = self.rise * (self.lift * t - (self.lift - 1.0) * t * t);
        self.origin + self.out * (self.reach * t) + Vec3::Y * up
    }

    /// Its bark: a tube of `segments`, `base` thick where it leaves and `tip` at its end.
    fn shape(&self, shaper: &mut Shaper, base: f32, tip: f32, segments: usize, bark_metres: f32) {
        let share = |k: usize| k as f32 / segments as f32;
        let path: Vec<Vec3> = (0..=segments).map(|k| self.at(share(k))).collect();
        let radii: Vec<f32> = (0..=segments).map(|k| lerp(base, tip, share(k))).collect();
        shaper.tube(
            Paint::of(TextureId::Bark),
            &path,
            &radii,
            TWIG_SIDES,
            Vec2::new(bark_metres, bark_metres),
        );
    }
}

/// How far the farthest corner of a [`cluster`] is from its centre on the plan, as a share of its
/// `size`: the flat card's corner, `size` along and `0.8 * size` across.
const CLUSTER_SPAN: f32 = 1.29;

/// Three crossed double-sided leaf cards round `centre`: one lies flat and two stand, along the
/// branch's way `out` and across it (`side`), each `2 * size` long and `1.6 * size` wide.
fn cluster(shaper: &mut Shaper, dice: &mut Dice, centre: Vec3, out: Vec3, side: Vec3, size: f32) {
    let paint = Paint::of(TextureId::LeafCard);
    for [along, across] in [[out, side], [out, Vec3::Y], [side, Vec3::Y]] {
        let offset = Vec2::new(dice.unit(), dice.unit());
        let corners = [
            centre - along * size - across * (0.8 * size),
            centre + along * size - across * (0.8 * size),
            centre + along * size + across * (0.8 * size),
            centre - along * size + across * (0.8 * size),
        ];
        shaper.card(paint, corners, CARD_METRES, offset);
    }
}

/// An ordinary trunk of the forest: radius 0.28 to 0.6 and height 11 to 22 m are what the scatter
/// makes. At most [`TRUNK_BUDGET`] triangles; its branches and crown stay within 2.9 m of the
/// base's axis, so that the scatter's 3 m margin from the terrain's edge keeps every leaf on the
/// terrain.
pub fn trunk(tree: &Tree) -> Parts {
    let mut dice = Dice::new(tree.seed ^ 0x7472_756e);
    let mut shaper = Shaper::new(tree.light());
    let lobes = 4 + dice.below(3) as usize;
    let gaps = TRUNK_SKIN / (2 * lobes);
    let stem = Stem {
        // Skirt, ground, one ring in the flare, its top, then what the budget leaves for the shaft.
        heights: heights(tree.skirt(), &[0.9], TRUNK_FLARE_TOP, tree.height, gaps - 3),
        flare: tree.radius,
        shaft: 0.72 * tree.radius,
        tip: 0.38,
        flare_top: TRUNK_FLARE_TOP,
        lobes,
        profile: &[1.0, 0.0],
        lean: dice.turn() * dice.between(0.008, 0.02),
        bend: dice.turn() * dice.between(0.12, 0.25),
        bend_seed: scramble(tree.seed ^ 0x6265_6e64),
        bark_metres: BARK_METRES,
    };
    let top = stem.shape(&mut shaper);

    // Thin branches from the upper half, each leaning up and out to a cluster of leaves, kept
    // within the trunk's reach however far the stem leans.
    let branches = TRUNK_BRANCHES.0 + dice.below(TRUNK_BRANCHES.1 - TRUNK_BRANCHES.0 + 1);
    let spin = dice.unit();
    for b in 0..branches {
        let share = (b as f32 + dice.unit()) / branches as f32;
        let at = tree.height * lerp(TRUNK_BRANCHING.0, TRUNK_BRANCHING.1, share);
        let (out, side) = way(spin + GOLDEN_TURN * b as f32 + 0.1 * dice.signed());
        let origin = stem.axis_at(at);
        let size = dice.between(0.5, 0.65);
        let room = TRUNK_REACH - Vec2::new(origin.x, origin.z).length() - CLUSTER_SPAN * size;
        let reach = dice.between(0.9, 1.4).min(room);
        let bough = Bough {
            origin,
            out,
            reach,
            rise: reach * dice.between(0.8, 1.3),
            lift: 1.3,
        };
        bough.shape(
            &mut shaper,
            0.5 * stem.radius_at(at, 0.0),
            0.02,
            2,
            BARK_METRES,
        );
        let end = bough.at(1.0) + Vec3::Y * (0.2 * size);
        cluster(&mut shaper, &mut dice, end, out, side, size);
    }

    crown(
        &mut shaper,
        &mut dice,
        &top,
        CROWN_CARDS,
        1.3 + tree.radius,
        0.95,
    );
    shaper.finish()
}

/// A giant of the forest: radius 2.0 to 3.2 and height 80 to 100 m are what the scatter makes, so
/// that its top is past the fog's end from anywhere on the lane. At most [`GIANT_BUDGET`]
/// triangles; nothing of it reaches further than [`GIANT_REACH`] from its base's axis.
pub fn giant(tree: &Tree) -> Parts {
    let mut dice = Dice::new(tree.seed ^ 0x6769_616e);
    let mut shaper = Shaper::new(tree.light());
    let stem = Stem {
        heights: heights(
            tree.skirt(),
            &[0.8, 1.9, 3.2],
            GIANT_FLARE_TOP,
            tree.height,
            GIANT_SHAFT_GAPS,
        ),
        flare: tree.radius,
        shaft: 0.5 * tree.radius,
        tip: 0.45,
        flare_top: GIANT_FLARE_TOP,
        lobes: 5 + dice.below(2) as usize,
        profile: &[0.0, 0.45, 1.0, 0.45],
        lean: dice.turn() * dice.between(0.003, 0.01),
        bend: dice.turn() * dice.between(0.15, 0.4),
        bend_seed: scramble(tree.seed ^ 0x6265_6e64),
        bark_metres: GIANT_BARK_METRES,
    };
    let top = stem.shape(&mut shaper);
    shaper.cap(
        Paint::of(TextureId::Bark),
        &top.ring,
        Vec3::Y,
        GIANT_BARK_METRES,
    );

    // The canopy: branches that climb and level out, the lower ones first, each with three
    // clusters of leaves along its outer half, so the sky shows between them.
    let branches = CANOPY_BRANCHES.0 + dice.below(CANOPY_BRANCHES.1 - CANOPY_BRANCHES.0 + 1);
    let spin = dice.unit();
    for b in 0..branches {
        let share = (b as f32 + dice.unit()) / branches as f32;
        let at = tree.height * lerp(CANOPY.0, CANOPY.1, share);
        let (out, side) = way(spin + GOLDEN_TURN * b as f32 + 0.08 * dice.signed());
        let bough = Bough {
            origin: stem.axis_at(at),
            out,
            reach: dice.between(CANOPY_REACH.0, CANOPY_REACH.1),
            rise: dice.between(CANOPY_RISE.0, CANOPY_RISE.1),
            lift: 1.6,
        };
        let base = 0.3 * stem.radius_at(at, 0.0);
        bough.shape(&mut shaper, base, 0.06, 3, GIANT_BARK_METRES);
        for t in CANOPY_CLUSTERS {
            let size = dice.between(CANOPY_LEAVES.0, CANOPY_LEAVES.1);
            cluster(&mut shaper, &mut dice, bough.at(t), out, side, size);
        }
    }
    shaper.finish()
}

/// How long the weeping tree's branches are, in metres, and how they arc: a branch is `rise * t -
/// fall * t * t` metres above where it leaves the trunk at `t` of its reach, so it climbs a little
/// and then falls 3.6 m by its tip.
const BRANCH_REACH: (f32, f32) = (4.4, 5.8);
const BRANCH_ARC: (f32, f32) = (2.4, 6.0);
/// The sides and the segments of a branch.
const BRANCH_SIDES: usize = 6;
const BRANCH_SEGMENTS: usize = 6;
/// How far above the ground the strands stop, in metres.
const STRANDS_STOP: f32 = 1.7;

/// The weeping tree of the grove: footprint radius 1.0, height 15 m. At most [`WEEPING_BUDGET`]
/// triangles; its branches and strands reach 8 m from its base, and none of them is solid.
pub fn weeping_tree(tree: &Tree) -> Parts {
    let mut dice = Dice::new(tree.seed ^ 0x7765_6570);
    let mut shaper = Shaper::new(tree.light());
    let trunk_top = tree.height - 0.8;
    let stem = Stem {
        heights: vec![-tree.skirt(), 0.0, 0.9, 2.4, 5.0, 8.0, 11.0, trunk_top],
        flare: tree.radius,
        shaft: 0.36 * tree.radius,
        tip: 0.5,
        flare_top: TRUNK_FLARE_TOP,
        lobes: 5,
        profile: &[1.0, 0.0],
        lean: dice.turn() * dice.between(0.10, 0.15),
        bend: dice.turn() * dice.between(0.2, 0.5),
        bend_seed: scramble(tree.seed ^ 0x6265_6e64),
        bark_metres: BARK_METRES,
    };
    let top = stem.shape(&mut shaper);

    let branches = 3 + dice.below(3) as usize;
    let spin = dice.unit();
    let bark = Paint::of(TextureId::Bark);
    let leaves = Paint::of(TextureId::LeafCard);
    let strands = Paint::of(TextureId::WeepingLeafStrands);
    let mut hanging = Vec::new();
    for b in 0..branches {
        let (sin, cos) = sin_cos(TAU * (b as f32 + spin + 0.2 * dice.signed()) / branches as f32);
        let (out, side) = (Vec3::new(cos, 0.0, sin), Vec3::new(-sin, 0.0, cos));
        let at = lerp(6.5, 11.0, (b as f32 + dice.unit()) / branches as f32);
        let reach = dice.between(BRANCH_REACH.0, BRANCH_REACH.1);
        let origin = stem.centre_at(at) + out * (0.5 * stem.radius_at(at, 0.0));
        let path: Vec<Vec3> = (0..=BRANCH_SEGMENTS)
            .map(|k| {
                let t = k as f32 / BRANCH_SEGMENTS as f32;
                origin + out * (reach * t) + Vec3::Y * (BRANCH_ARC.0 * t - BRANCH_ARC.1 * t * t)
            })
            .collect();
        let radii: Vec<f32> = (0..=BRANCH_SEGMENTS)
            .map(|k| lerp(0.18, 0.05, k as f32 / BRANCH_SEGMENTS as f32))
            .collect();
        shaper.tube(
            bark,
            &path,
            &radii,
            BRANCH_SIDES,
            Vec2::new(BARK_METRES, BARK_METRES),
        );

        // A cluster of three crossed cards on the branch at each of three places.
        for k in [3, 5, 6] {
            let p = path[k];
            let size = 1.0 + 0.4 * dice.unit();
            for [along, across] in [[out, side], [out, Vec3::Y], [side, Vec3::Y]] {
                let offset = Vec2::new(dice.unit(), dice.unit());
                let corners = [
                    p - along * size - across * (0.8 * size),
                    p + along * size - across * (0.8 * size),
                    p + along * size + across * (0.8 * size),
                    p - along * size + across * (0.8 * size),
                ];
                shaper.card(leaves, corners, CARD_METRES, offset);
            }
        }
        hanging.push((path, out, side));
    }

    // The crown of the trunk's top, then curtains of strands from every branch until the budget is
    // spent: two crossed sheets at each place, each three segments long and double-sided.
    let cards = 5 + dice.below(3) as usize;
    crown(&mut shaper, &mut dice, &top, cards, 2.0, 1.1);
    let per_branch = ((WEEPING_BUDGET - shaper.triangle_count()) / SHEET_PAIR / branches).min(9);
    for (path, out, side) in &hanging {
        for k in 0..per_branch {
            // From a quarter of the way out to its tip.
            let t = lerp(
                0.25,
                1.0,
                (k as f32 + 0.5 * dice.unit()) / per_branch as f32,
            );
            let at = t * BRANCH_SEGMENTS as f32;
            let (low, frac) = (at.floor() as usize, at - at.floor());
            let p = path[low].lerp(path[(low + 1).min(BRANCH_SEGMENTS)], frac);
            let fall = (p.y - STRANDS_STOP - 1.2 * dice.unit()).clamp(1.5, 10.0);
            let half = dice.between(0.6, 0.85);
            for (along, phase) in [(*out, 0.0), (*side, 0.5)] {
                let sway = Vec3::new(dice.signed(), 0.0, dice.signed()) * 0.1;
                let rows: Vec<Vec<Vec3>> = (0..=3)
                    .map(|j| {
                        let down = fall * j as f32 / 3.0;
                        let centre = p - Vec3::Y * down + sway * j as f32;
                        vec![centre - along * half, centre + along * half]
                    })
                    .collect();
                let jitter = Vec2::new(dice.unit() + phase, dice.unit());
                shaper.surface_double(strands, &rows, |r, c| {
                    Vec2::new(
                        c as f32 * 2.0 * half / STRAND_METRES.x,
                        fall * r as f32 / 3.0 / STRAND_METRES.y,
                    ) + jitter
                });
            }
        }
    }
    shaper.finish()
}

/// The triangles of two crossed sheets of strands, double-sided, three segments each.
const SHEET_PAIR: usize = 2 * 3 * 2 * 2;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::art::mesh::Mesh;
    use crate::art::shapes::assert_faces_outward;

    /// The distances from their own middle of the points of the ring of `mesh` at height `y`
    /// (every vertex there, the seam's twin once).
    fn ring_radii(mesh: &Mesh, y: f32) -> Vec<f32> {
        let mut points: Vec<Vec3> = Vec::new();
        for v in &mesh.vertices {
            let p = v.position();
            if (p.y - y).abs() < 1e-4 && !points.contains(&p) {
                points.push(p);
            }
        }
        assert!(points.len() >= 6, "a ring at {y} m: {}", points.len());
        let middle = points.iter().fold(Vec3::ZERO, |sum, &p| sum + p) / points.len() as f32;
        points
            .iter()
            .map(|&p| Vec2::new(p.x - middle.x, p.z - middle.z).length())
            .collect()
    }

    fn bytes(parts: &Parts) -> Vec<u8> {
        let mut all = parts.opaque.vertex_bytes().to_vec();
        all.extend_from_slice(parts.opaque.index_bytes());
        all.extend_from_slice(parts.cutout.vertex_bytes());
        all.extend_from_slice(parts.cutout.index_bytes());
        all
    }

    fn tree(radius: f32, height: f32, seed: u32) -> Tree {
        Tree {
            radius,
            height,
            seed,
            shadow: 0.0,
            sink: SKIRT,
        }
    }

    /// Ordinary trunks, giants and weeping trees at the sizes the level makes, over many seeds.
    fn trunks() -> impl Iterator<Item = Tree> {
        (0..48).map(|k| {
            let t = k as f32 / 47.0;
            tree(lerp(0.28, 0.6, t), lerp(11.0, 22.0, 1.0 - t), 1000 + k)
        })
    }

    fn giants() -> impl Iterator<Item = Tree> {
        (0..48).map(|k| {
            let t = k as f32 / 47.0;
            tree(lerp(2.0, 3.2, t), lerp(80.0, 100.0, 1.0 - t), 2000 + k)
        })
    }

    fn weeping() -> impl Iterator<Item = Tree> {
        (0..24).map(|k| tree(1.0, 15.0, 3000 + k))
    }

    /// The farthest a vertex of `mesh` below `up` metres is from the base's axis, on the plan.
    fn reach_below(mesh: &Mesh, up: f32) -> f32 {
        mesh.vertices
            .iter()
            .filter(|v| v.position[1] < up)
            .map(|v| Vec2::new(v.position[0], v.position[2]).length())
            .fold(0.0, f32::max)
    }

    fn check_parts(parts: &Parts, budget: usize) {
        assert_eq!(parts.opaque.validate(), Ok(()));
        assert_eq!(parts.cutout.validate(), Ok(()));
        assert_faces_outward(&parts.opaque);
        assert_faces_outward(&parts.cutout);
        assert!(
            parts.triangle_count() <= budget,
            "{}",
            parts.triangle_count()
        );
        for v in &parts.opaque.vertices {
            assert!(!TextureId::ALL[usize::from(v.layers[0])].is_cutout());
        }
        for v in &parts.cutout.vertices {
            assert!(TextureId::ALL[usize::from(v.layers[0])].is_cutout());
        }
        for mesh in [&parts.opaque, &parts.cutout] {
            for t in mesh.indices.as_chunks::<3>().0 {
                let layers = mesh.vertices[t[0] as usize].layers;
                assert!(
                    t.iter()
                        .all(|&k| mesh.vertices[k as usize].layers == layers)
                );
            }
            for v in &mesh.vertices {
                assert!(
                    v.tint.iter().all(|&c| (0.1..=1.05).contains(&c)),
                    "{:?}",
                    v.tint
                );
            }
        }
    }

    #[test]
    fn every_tree_is_the_same_twice_and_another_for_another_seed() {
        for (build, sample) in [
            (trunk as fn(&Tree) -> Parts, tree(0.4, 16.0, 5)),
            (giant, tree(2.4, 90.0, 5)),
            (weeping_tree, tree(1.0, 15.0, 5)),
        ] {
            let one = build(&sample);
            assert!(bytes(&one) == bytes(&build(&sample)));
            let other = Tree { seed: 6, ..sample };
            assert!(
                bytes(&one) != bytes(&build(&other)),
                "a seed changes the tree"
            );
            // The shadow at the foot changes the tint and nothing else.
            let dark = build(&Tree {
                shadow: 1.0,
                ..sample
            });
            assert_eq!(dark.opaque.indices, one.opaque.indices);
            assert!(dark.opaque.vertices[0].tint[0] < one.opaque.vertices[0].tint[0]);
        }
    }

    #[test]
    fn a_tree_reaches_down_by_its_sink_but_at_least_a_metre_and_a_half() {
        for build in [trunk as fn(&Tree) -> Parts, giant, weeping_tree] {
            let sample = tree(1.0, 20.0, 9);
            let shallow = build(&Tree {
                sink: 0.2,
                ..sample
            });
            let deep = build(&Tree {
                sink: 3.2,
                ..sample
            });
            assert!((shallow.bounds().unwrap().min.y + SKIRT).abs() < 1e-5);
            assert!((deep.bounds().unwrap().min.y + 3.2).abs() < 1e-5);
            assert_eq!(shallow.triangle_count(), deep.triangle_count());
        }
    }

    #[test]
    fn a_trunk_is_a_valid_budgeted_stem_with_a_crown_of_cut_out_cards() {
        for t in trunks() {
            let parts = trunk(&t);
            check_parts(&parts, TRUNK_BUDGET);
            assert!(parts.opaque.triangle_count() >= 90, "a trunk has a body");
            assert!(parts.cutout.triangle_count() >= 12, "and a crown");
            let bounds = parts.bounds().unwrap();
            // The foot is inside the collider, fills most of it, and goes below the ground.
            let foot = reach_below(&parts.opaque, 0.01);
            assert!(
                foot <= t.radius + 1e-3 && foot >= 0.9 * t.radius,
                "{foot} of {}",
                t.radius
            );
            assert!((bounds.min.y + SKIRT).abs() < 1e-5);
            // It is as tall as it is told, and its crown stays near its axis.
            assert!(
                (bounds.max.y - t.height).abs() < 0.12 * t.height,
                "{} for {}",
                bounds.max.y,
                t.height
            );
            let reach = Vec2::new(
                bounds.max.x.max(-bounds.min.x),
                bounds.max.z.max(-bounds.min.z),
            );
            assert!(reach.x < 2.9 && reach.y < 2.9, "the crown reaches {reach}");
        }
    }

    #[test]
    fn a_trunks_foot_flares_into_lobes_that_die_out_into_the_shaft() {
        let t = tree(0.5, 16.0, 11);
        let parts = trunk(&t);
        let spread = |y: f32| {
            let radii = ring_radii(&parts.opaque, y);
            let least = radii.iter().fold(f32::MAX, |a, &b| a.min(b));
            let most = radii.iter().fold(0.0f32, |a, &b| a.max(b));
            (least, most)
        };
        let (valley, ridge) = spread(0.0);
        assert!(
            ridge > 1.2 * valley,
            "lobes at the foot: {valley} to {ridge}"
        );
        let (valley, ridge) = spread(TRUNK_FLARE_TOP);
        assert!(
            ridge < 1.02 * valley,
            "round above the flare: {valley} to {ridge}"
        );
        assert!(
            ridge < 0.8 * 0.5,
            "the shaft is thinner than the foot: {ridge}"
        );
    }

    #[test]
    fn a_trunk_has_branches_with_leaves_in_its_upper_half() {
        for t in trunks() {
            let parts = trunk(&t);
            // The skin is 112 to 120 triangles, each branch 20 of bark and 12 of leaves, and the
            // crown 8 cards of 4: 3 to 5 branches.
            let (bark, leaves) = (parts.opaque.triangle_count(), parts.cutout.triangle_count());
            assert!(
                (112 + 3 * 20..=120 + 5 * 20).contains(&bark),
                "{bark} triangles of bark"
            );
            assert!(
                (32 + 3 * 12..=32 + 5 * 12).contains(&leaves),
                "{leaves} triangles of leaves"
            );
            assert_eq!(
                (leaves - 32) / 12,
                (bark - 112) / 20,
                "a cluster on each branch"
            );
            let lowest_leaf = parts
                .cutout
                .vertices
                .iter()
                .map(|v| v.position[1])
                .fold(f32::MAX, f32::min);
            assert!(
                lowest_leaf > 0.5 * t.height && lowest_leaf < t.height - 2.5,
                "the lowest leaf is {lowest_leaf} m up a trunk of {} m",
                t.height
            );
        }
    }

    /// A branch starts on the skin's own axis, which runs straight between the rings' middles, and
    /// climbs from there to its tip without ever turning down.
    #[test]
    fn a_branch_leaves_the_skins_axis_and_climbs_out_to_its_tip() {
        let stem = Stem {
            heights: heights(1.5, &[0.8], 4.6, 90.0, GIANT_SHAFT_GAPS),
            flare: 2.4,
            shaft: 1.2,
            tip: 0.45,
            flare_top: 4.6,
            lobes: 5,
            profile: &[1.0, 0.0],
            lean: Vec2::new(0.01, -0.006),
            bend: Vec2::new(0.3, 0.2),
            bend_seed: 5,
            bark_metres: GIANT_BARK_METRES,
        };
        for pair in stem.heights.windows(2) {
            let [low, high] = [pair[0], pair[1]];
            assert_eq!(stem.axis_at(low), stem.centre_at(low));
            let middle = (stem.centre_at(low) + stem.centre_at(high)) / 2.0;
            assert!((stem.axis_at((low + high) / 2.0) - middle).length() < 1e-4);
        }
        let bough = Bough {
            origin: stem.axis_at(30.0),
            out: Vec3::X,
            reach: 7.0,
            rise: 3.0,
            lift: 1.6,
        };
        assert_eq!(bough.at(0.0), bough.origin);
        assert!((bough.at(1.0) - (bough.origin + Vec3::new(7.0, 3.0, 0.0))).length() < 1e-5);
        for k in 0..10 {
            let (a, b) = (bough.at(k as f32 / 10.0), bough.at((k + 1) as f32 / 10.0));
            assert!(b.y > a.y && b.x > a.x, "the branch climbs out at {k}");
        }
    }

    /// The farthest a vertex of `mesh` is from the base's axis on the plan.
    fn plan_reach(mesh: &Mesh) -> f32 {
        reach_below(mesh, f32::MAX)
    }

    /// The share of the points of a 0.25 m grid over the disc of `radius` round the base's axis
    /// that a card of `mesh` lying flat covers, seen from below.
    fn flat_cover(mesh: &Mesh, radius: f32) -> f32 {
        let flat: Vec<[Vec2; 3]> = mesh
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .filter(|t| mesh.vertices[t[0] as usize].normal[1].abs() > 0.9)
            .map(|t| {
                t.map(|k| {
                    Vec2::new(
                        mesh.vertices[k as usize].position[0],
                        mesh.vertices[k as usize].position[2],
                    )
                })
            })
            .collect();
        let inside = |p: Vec2, [a, b, c]: [Vec2; 3]| {
            let side = |u: Vec2, v: Vec2| (v - u).perp_dot(p - u);
            let (x, y, z) = (side(a, b), side(b, c), side(c, a));
            (x >= 0.0 && y >= 0.0 && z >= 0.0) || (x <= 0.0 && y <= 0.0 && z <= 0.0)
        };
        let steps = (radius / 0.25) as i32;
        let (mut all, mut covered) = (0, 0);
        for i in -steps..=steps {
            for j in -steps..=steps {
                let p = Vec2::new(i as f32, j as f32) * 0.25;
                if p.length() <= radius {
                    all += 1;
                    covered += usize::from(flat.iter().any(|&t| inside(p, t)));
                }
            }
        }
        covered as f32 / all as f32
    }

    #[test]
    fn a_giant_has_a_canopy_of_leafy_branches_with_the_sky_between_them() {
        for t in giants() {
            let parts = giant(&t);
            // The canopy's leaves are from a quarter of the way up to 0.6 of it, 25 to 45 m up a
            // giant of 90 m.
            let (low, high) = parts
                .cutout
                .vertices
                .iter()
                .map(|v| v.position[1])
                .fold((f32::MAX, f32::MIN), |(l, h), y| (l.min(y), h.max(y)));
            assert!(
                low > 0.25 * t.height && high < 0.6 * t.height,
                "leaves from {low} to {high} m up a giant of {} m",
                t.height
            );
            // They reach 8 to 11 m out (measured: 9.2 to 10.5), and nothing of the giant reaches
            // past `GIANT_REACH`.
            let leaves = plan_reach(&parts.cutout);
            assert!(
                (8.0..=11.0).contains(&leaves),
                "the leaves reach {leaves} m"
            );
            assert!(plan_reach(&parts.opaque).max(leaves) <= GIANT_REACH);
            // Seen from below, the flat cards cover some of the canopy and leave gaps.
            let cover = flat_cover(&parts.cutout, 9.0);
            // (Measured: 0.41 to 0.63, before the holes of the leaf card's own texture.)
            assert!(
                (0.3..0.7).contains(&cover),
                "the leaves cover {cover} of the canopy"
            );
        }
    }

    #[test]
    fn a_giant_has_strong_buttresses_and_a_cap() {
        for t in giants() {
            let parts = giant(&t);
            check_parts(&parts, GIANT_BUDGET);
            // 7 to 9 branches of 30 triangles of bark, each with three clusters of 12 of leaves.
            let leaves = parts.cutout.triangle_count();
            assert!(
                leaves.is_multiple_of(36) && (7..=9).contains(&(leaves / 36)),
                "{leaves} triangles of leaves"
            );
            let bounds = parts.bounds().unwrap();
            let foot = reach_below(&parts.opaque, 0.01);
            assert!(
                foot <= t.radius + 1e-3 && foot >= 0.9 * t.radius,
                "{foot} of {}",
                t.radius
            );
            assert!((bounds.max.y - t.height).abs() < 0.02 * t.height);
            // Nothing within the first 5 m is wider than the base, and the shaft is half of it.
            assert!(reach_below(&parts.opaque, 5.0) <= t.radius + 0.1);
            let first_ring_of_the_shaft =
                lerp(GIANT_FLARE_TOP, t.height, 1.0 / GIANT_SHAFT_GAPS as f32);
            let shaft = ring_radii(&parts.opaque, first_ring_of_the_shaft)
                .into_iter()
                .fold(0.0, f32::max);
            assert!(
                (0.3 * t.radius..0.5 * t.radius + 1e-3).contains(&shaft),
                "the shaft is {shaft} of {}",
                t.radius
            );
            // The ridges of the flare at the ground are twice the shaft's radius.
            let ridge = ring_radii(&parts.opaque, 0.0)
                .into_iter()
                .fold(0.0, f32::max);
            assert!(
                ridge > 1.8 * shaft,
                "ridges {ridge} against a shaft of {shaft}"
            );
        }
    }

    #[test]
    fn a_giants_bark_repeats_less_often_than_a_trunks() {
        let span = |parts: &Parts| {
            let v = &parts.opaque.vertices;
            let (low, high) = v
                .iter()
                .map(|v| v.uv[1])
                .fold((f32::MAX, f32::MIN), |(l, h), x| (l.min(x), h.max(x)));
            (high - low, parts.bounds().unwrap().size().y)
        };
        let (giant_v, giant_h) = span(&giant(&tree(2.4, 90.0, 1)));
        let (trunk_v, trunk_h) = span(&trunk(&tree(0.4, 16.0, 1)));
        assert!(giant_v / giant_h < trunk_v / trunk_h);
    }

    #[test]
    fn the_weeping_tree_is_a_thin_leaning_trunk_with_branches_and_curtains_of_strands() {
        for t in weeping() {
            let parts = weeping_tree(&t);
            check_parts(&parts, WEEPING_BUDGET);
            assert!(parts.triangle_count() >= 1000, "{}", parts.triangle_count());
            let bounds = parts.bounds().unwrap();
            assert!((bounds.max.y - 15.0).abs() < 1.5, "{}", bounds.max.y);
            // The trunk is inside its collider (the lowest branch tips are above 2.9 m).
            let foot = reach_below(&parts.opaque, 2.0);
            assert!(foot <= t.radius + 1e-3 && foot >= 0.9 * t.radius, "{foot}");
            // The branches and strands spread over a crown some 8 m across, and the strands hang
            // low but never touch the ground.
            let wide = bounds.size();
            assert!(wide.x > 5.0 && wide.z > 5.0, "{wide}");
            assert!(bounds.max.x.max(-bounds.min.x) < 9.0 && bounds.max.z.max(-bounds.min.z) < 9.0);
            let strands_low = parts
                .cutout
                .vertices
                .iter()
                .filter(|v| {
                    TextureId::ALL[usize::from(v.layers[0])] == TextureId::WeepingLeafStrands
                })
                .map(|v| v.position[1])
                .fold(f32::MAX, f32::min);
            assert!(
                (1.0..3.5).contains(&strands_low),
                "the strands stop at {strands_low}"
            );
        }
    }

    #[test]
    fn a_tree_uses_only_its_own_materials() {
        let used = |parts: &Parts| {
            let mut layers: Vec<TextureId> = parts
                .opaque
                .vertices
                .iter()
                .chain(&parts.cutout.vertices)
                .map(|v| TextureId::ALL[usize::from(v.layers[0])])
                .collect();
            layers.sort_by_key(|t| t.layer());
            layers.dedup();
            layers
        };
        assert_eq!(
            used(&giant(&tree(2.4, 90.0, 2))),
            [TextureId::Bark, TextureId::LeafCard]
        );
        assert_eq!(
            used(&trunk(&tree(0.4, 16.0, 2))),
            [TextureId::Bark, TextureId::LeafCard]
        );
        assert_eq!(
            used(&weeping_tree(&tree(1.0, 15.0, 2))),
            [
                TextureId::Bark,
                TextureId::WeepingLeafStrands,
                TextureId::LeafCard
            ]
        );
    }

    #[test]
    fn a_tree_is_darker_at_the_foot_and_in_a_shadow() {
        let lit = giant(&tree(2.4, 90.0, 4));
        let shadowed = giant(&Tree {
            shadow: 1.0,
            ..tree(2.4, 90.0, 4)
        });
        let tint_at = |parts: &Parts, y: f32| {
            let v = parts
                .opaque
                .vertices
                .iter()
                .filter(|v| (v.position[1] - y).abs() < 1e-3)
                .map(|v| v.tint[0])
                .fold(0.0, f32::max);
            assert!(v > 0.0);
            v
        };
        // The first ring of the shaft is above the 6 m the shadow fades out by, and 2 m above the
        // ground contact.
        let high = lerp(GIANT_FLARE_TOP, 90.0, 1.0 / GIANT_SHAFT_GAPS as f32);
        assert!(tint_at(&lit, 0.0) < 0.7 * tint_at(&lit, high));
        assert!(tint_at(&shadowed, 0.0) < tint_at(&lit, 0.0));
        assert!(
            (tint_at(&shadowed, high) - tint_at(&lit, high)).abs() < 1e-6,
            "the shadow has faded out by 6 m"
        );
    }
}
