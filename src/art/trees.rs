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
//!   0.38 of itself, and a crown of double-sided leaf cards, some rising and some drooping, as many
//!   as the budget leaves. At most [`TRUNK_BUDGET`] triangles.
//! - [`giant`] has 5 or 6 lobes of four sides each: a ridge with shoulders, reaching the base
//!   radius while the shaft is half of it, 4.6 m up. A coarser bark repeat and no crown (its top
//!   is lost in the fog), capped. At most [`GIANT_BUDGET`] triangles.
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
pub const TRUNK_BUDGET: usize = 150;
pub const GIANT_BUDGET: usize = 450;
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

/// An ordinary trunk of the forest: radius 0.28 to 0.6 and height 11 to 22 m are what the scatter
/// makes. At most [`TRUNK_BUDGET`] triangles; the crown stays within 2.9 m of the base's axis, so
/// that the scatter's 3 m margin from the terrain's edge keeps every leaf on the terrain.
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
    let cards = ((TRUNK_BUDGET - shaper.triangle_count()) / 4).clamp(3, 8);
    crown(&mut shaper, &mut dice, &top, cards, 1.3 + tree.radius, 0.95);
    shaper.finish()
}

/// A giant of the forest: radius 1.3 to 2.0 and height 28 to 40 m are what the scatter makes. At
/// most [`GIANT_BUDGET`] triangles.
pub fn giant(tree: &Tree) -> Parts {
    let mut dice = Dice::new(tree.seed ^ 0x6769_616e);
    let mut shaper = Shaper::new(tree.light());
    let stem = Stem {
        heights: heights(
            tree.skirt(),
            &[0.8, 1.9, 3.2],
            GIANT_FLARE_TOP,
            tree.height,
            3,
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
            tree(lerp(1.3, 2.0, t), lerp(28.0, 40.0, 1.0 - t), 2000 + k)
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
            (giant, tree(1.6, 34.0, 5)),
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
    fn a_giant_has_strong_buttresses_a_cap_and_no_crown() {
        for t in giants() {
            let parts = giant(&t);
            check_parts(&parts, GIANT_BUDGET);
            assert!(parts.cutout.is_empty(), "a giant has no leaves");
            assert!(parts.triangle_count() >= 300, "{}", parts.triangle_count());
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
            let first_ring_of_the_shaft = lerp(GIANT_FLARE_TOP, t.height, 1.0 / 3.0);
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
        let (giant_v, giant_h) = span(&giant(&tree(1.6, 34.0, 1)));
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
        assert_eq!(used(&giant(&tree(1.6, 34.0, 2))), [TextureId::Bark]);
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
        let lit = giant(&tree(1.6, 34.0, 4));
        let shadowed = giant(&Tree {
            shadow: 1.0,
            ..tree(1.6, 34.0, 4)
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
        let high = lerp(GIANT_FLARE_TOP, 34.0, 1.0 / 3.0);
        assert!(tint_at(&lit, 0.0) < 0.7 * tint_at(&lit, high));
        assert!(tint_at(&shadowed, 0.0) < tint_at(&lit, 0.0));
        assert!(
            (tint_at(&shadowed, high) - tint_at(&lit, high)).abs() < 1e-6,
            "the shadow has faded out by 6 m"
        );
    }
}
