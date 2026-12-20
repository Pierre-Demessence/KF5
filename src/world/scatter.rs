//! The seed's scatter: the giant trunks and the ordinary trunks of the forest, and the rocks of
//! both places. It is the only thing the seed changes; the ground, the props and the markers are
//! the same for every seed.
//!
//! **How a thing is placed.** Each kind walks a jittered grid (one candidate per cell, drawn from a
//! ChaCha8 stream of the seed, always the same number of draws whether or not the candidate is
//! kept), or a line of candidates along each side of the path (the ravine's rocks against its
//! walls, and giants at the foot of the forest's banks, where the player sees them). The trunks
//! gather in groves: a noise of the seed, in patches of about 30 m, keeps a candidate in its
//! grove and drops it in the open ground between. A candidate stands where it passes every test:
//!
//! - it is on the right ground: the forest's trunks above the pass (`z` under [`FOREST_BELOW_Z`]),
//!   the rocks of the ravine against its walls, each within its range of distances to the
//!   walkable ground, and not on a bank steeper than the kind allows; a tree's foot does not hang
//!   over the top of a bank (the ground round its edge falls no more steeply than that), though
//!   it may be buried in the bottom of one;
//! - it keeps 2.5 m from the path ([`FROM_PATH`]) and 4 m from every marker and prop
//!   ([`FROM_THINGS`]), measured from its edge; the second mawworm's post is the one marker that
//!   lies among boulders, and a rock keeps only 2.2 m ([`FROM_BOULDER_WORM`]) from its circle;
//! - it keeps 2 m ([`FROM_WALKS`]) from the walk from each marker to the path (and from the
//!   second husk's loop), so that every place of the story stays reachable for every seed; the
//!   tests check the claim on the walk grid;
//! - it keeps off the gate's yard and out of the ring of standing stones, and 1.4 m ([`BETWEEN`])
//!   from every other thing of the scatter, so no two overlap and a walker can pass between.
//!
//! The giants go first, then the trunks, then the rocks, so that the rare things get their places.

use glam::{Vec2, Vec3};
use rand::rngs::ChaCha8Rng;
use rand::{Rng, SeedableRng};

use super::colliders::{BUCKET, BUCKETS_X, BUCKETS_Z, Circle, OrientedBox};
use super::layout::{
    CLEARINGS, COURT_DEPTH, COURT_HALF_WIDTH, FACADE_U, GATE_S, SLOT_DEPTH, Side, Walkable,
    half_width,
};
use super::markers::{Markers, MonsterKind};
use super::path::{Frame, Path, nearest_on_segment};
use super::props::{Footprint, Prop, RING_RADIUS};
use super::terrain::{DEPTH, Terrain, WIDTH};
use crate::art::noise::{lerp, plane};
use crate::art::paint::smoothstep;
use crate::art::trees::GIANT_REACH;

/// How far a thing's edge keeps from the path, from any marker and prop, from the walks that stay
/// free, and from another thing of the scatter, in metres.
pub const FROM_PATH: f32 = 2.5;
pub const FROM_THINGS: f32 = 4.0;
pub const FROM_WALKS: f32 = 2.0;
pub const BETWEEN: f32 = 1.4;
/// How far a thing's edge keeps from the edge of the second mawworm's circle, in metres: it lies
/// among boulders (`docs/design/gameplay.md`), so rocks come nearer to it than to any other marker.
pub const FROM_BOULDER_WORM: f32 = 2.2;

/// No thing stands closer to the edge of the terrain than this, in metres.
const MARGIN: f32 = 3.0;
/// The forest's trunks and rocks stand where `z` is under this: the plateau's forest height ends
/// here (see `terrain.rs`), and the ravine's cliffs have no trees on them.
pub const FOREST_BELOW_Z: f32 = 205.0;
/// The ravine's rocks stand against the walls up to this distance along the path.
pub const RAVINE_UNTIL_S: f32 = 112.0;

/// A tree trunk or a rock.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Instance {
    /// Where its base's middle is, with the ground's height at that point as `y`.
    pub position: Vec3,
    /// The radius of its base in metres, and of its collider.
    pub radius: f32,
    /// How tall it is, from `position.y`, in metres.
    pub height: f32,
    /// A turn about the vertical, from 0 to 2 PI, for the mesh to vary how it faces.
    pub yaw: f32,
    /// A number that is the thing's own, for the mesh's variations (lean, bark, outline).
    pub seed: u32,
}

impl Instance {
    /// Its collider: the circle of its base.
    pub fn collider(&self) -> Circle {
        Circle {
            centre: Vec2::new(self.position.x, self.position.z),
            radius: self.radius,
        }
    }
}

/// Everything the seed places, each list in the order of placing.
#[derive(Clone, Debug, PartialEq)]
pub struct Scatter {
    /// The huge old trunks: few, wide and very tall, at the edge of the clearings and the lane.
    pub giants: Vec<Instance>,
    /// The trunks of the forest.
    pub trunks: Vec<Instance>,
    /// The rocks: the forest's, boulders against the ravine's walls and in the boulders' hollow.
    pub rocks: Vec<Instance>,
}

impl Scatter {
    /// Every thing that is solid: the giants, the trunks and the rocks, as colliders.
    pub fn colliders(&self) -> impl Iterator<Item = Circle> + '_ {
        self.giants
            .iter()
            .chain(&self.trunks)
            .chain(&self.rocks)
            .map(Instance::collider)
    }

    /// How many things there are in all.
    pub fn len(&self) -> usize {
        self.giants.len() + self.trunks.len() + self.rocks.len()
    }

    /// Whether the scatter has no thing at all.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Places the scatter of `seed` on the level made of the rest.
    pub fn build(
        seed: u64,
        path: &Path,
        terrain: &Terrain,
        walkable: &Walkable,
        props: &[Prop],
        markers: &Markers,
    ) -> Scatter {
        let mut builder = Builder {
            path,
            terrain,
            walkable,
            authored: Authored::new(path, props, markers),
            placed: Placed::new(),
            coarse: path
                .points()
                .iter()
                .step_by(COARSE_EVERY)
                .copied()
                .collect(),
        };
        let hollow = CLEARINGS
            .iter()
            .find(|c| c.name == "boulders")
            .expect("the level has the boulders' clearing");
        let hollow = (hollow.spot.position(path), hollow.radius + HOLLOW_MARGIN);

        let mut giants = builder.along_the_banks(seed ^ BANK_GIANT_SALT);
        giants.extend(builder.on_grid(seed ^ GIANT_SALT, &GIANT, None));
        let trunks = builder.on_grid(seed ^ TRUNK_SALT, &TRUNK, None);
        let mut rocks = builder.on_grid(seed ^ FOREST_ROCK_SALT, &FOREST_ROCK, None);
        rocks.extend(builder.along_the_walls(seed ^ WALL_ROCK_SALT));
        rocks.extend(builder.on_grid(seed ^ HOLLOW_ROCK_SALT, &HOLLOW_ROCK, Some(hollow)));
        Scatter {
            giants,
            trunks,
            rocks,
        }
    }
}

const GIANT_SALT: u64 = 0x6a17_0001;
const TRUNK_SALT: u64 = 0x6a17_0002;
const FOREST_ROCK_SALT: u64 = 0x6a17_0003;
const WALL_ROCK_SALT: u64 = 0x6a17_0004;
const HOLLOW_ROCK_SALT: u64 = 0x6a17_0005;
/// Not of the `0x6a17` family: the trunks' seed already carries `TRUNK_SALT`, and a salt of the
/// family would cancel most of it.
const GROVE_SALT: u32 = 0x47f0_e5a3;
const BANK_GIANT_SALT: u64 = 0x6a17_0007;

/// Where the groves' noise turns from open ground (no thing) to grove (the pass's whole density).
const GROVE_EDGE: (f32, f32) = (0.42, 0.56);

/// The boulders' hollow is searched this much wider than its clearing, so that the rocks can lean
/// on its rim.
const HOLLOW_MARGIN: f32 = 1.2;

/// The ground a kind stands on.
#[derive(Clone, Copy, PartialEq)]
enum Zone {
    /// Where the plateau is the forest's.
    Forest,
    /// Along the ravine, up to [`RAVINE_UNTIL_S`].
    Ravine,
}

/// Where a kind stands and what it is like.
#[derive(Clone, Copy)]
struct Pass {
    zone: Zone,
    /// The side of a cell of the jittered grid.
    cell: f32,
    /// The share of cells that hold a candidate.
    density: f32,
    radius: (f32, f32),
    height: (f32, f32),
    /// The range of signed distances to the walkable ground, in metres (negative on it).
    sd: (f32, f32),
    /// The steepest ground, as a rise per metre, a thing may stand on.
    steepest: f32,
    /// The size in metres of the patches a kind gathers in, groves with gaps between, or `None`
    /// for a kind spread evenly.
    groves: Option<f32>,
    /// Whether the ground under its whole foot, and not only under its middle, must be no steeper
    /// than `steepest`: a tree's foot does not hang over a bank, while a rock may lean on one.
    whole_foot: bool,
    /// How far from its middle anything of it reaches on the plan when that is past its radius (a
    /// giant's canopy), or 0: it stands that far inside the terrain's margin too.
    reach: f32,
}

/// The giants: huge, 20 m apart on a jittered grid, at the edge of the walkable ground and beyond.
const GIANT: Pass = Pass {
    zone: Zone::Forest,
    cell: 20.0,
    density: 0.7,
    radius: (2.0, 3.2),
    height: (80.0, 100.0),
    sd: (-2.0, 80.0),
    steepest: 0.45,
    groves: None,
    whole_foot: true,
    reach: GIANT_REACH,
};

/// The giants at the foot of the forest's banks, seen from the path: a candidate every cell
/// metres of it on each side, its middle on the floor within 1.6 m of the bank and its foot buried
/// in the bank behind it. The floor under its middle is flat, so its sd stays under the bank's
/// first rise.
const BANK_GIANT: Pass = Pass {
    zone: Zone::Forest,
    cell: 16.0,
    density: 0.85,
    radius: (2.0, 3.2),
    height: (80.0, 100.0),
    sd: (-2.0, 0.2),
    steepest: 0.45,
    groves: None,
    whole_foot: true,
    reach: GIANT_REACH,
};

/// The trunks: slim, in groves of a few with open ground between, in the lane's margins and across
/// the forest.
const TRUNK: Pass = Pass {
    zone: Zone::Forest,
    cell: 7.0,
    density: 0.8,
    radius: (0.28, 0.6),
    height: (11.0, 22.0),
    sd: (-8.0, 95.0),
    steepest: 0.45,
    groves: Some(30.0),
    whole_foot: true,
    reach: 0.0,
};

/// The forest's rocks.
const FOREST_ROCK: Pass = Pass {
    zone: Zone::Forest,
    cell: 11.0,
    density: 0.55,
    radius: (0.6, 2.0),
    height: (0.5, 1.8),
    sd: (-6.0, 70.0),
    steepest: 0.8,
    groves: None,
    whole_foot: false,
    reach: 0.0,
};

/// The ravine's rocks at the foot of a wall: a candidate every `cell` metres of the path.
const WALL_ROCK: Pass = Pass {
    zone: Zone::Ravine,
    cell: 3.6,
    density: 0.8,
    radius: (0.7, 1.9),
    height: (0.6, 2.0),
    sd: (-2.4, 0.4),
    steepest: 0.9,
    groves: None,
    whole_foot: false,
    reach: 0.0,
};

/// The boulders of the second worm's hollow: smaller, closer rocks on the ground of its clearing.
const HOLLOW_ROCK: Pass = Pass {
    zone: Zone::Ravine,
    cell: 2.6,
    density: 0.9,
    radius: (0.5, 1.3),
    height: (0.5, 1.4),
    sd: (-6.0, 0.6),
    steepest: 0.9,
    groves: None,
    whole_foot: false,
    reach: 0.0,
};

/// Every how many metres of the path a point of the coarse list is.
const COARSE_EVERY: usize = 10;

/// The random numbers of one candidate. Always the same seven draws, so what one candidate takes
/// never changes what the next one gets.
struct Draw {
    x: f32,
    z: f32,
    size: f32,
    tall: f32,
    turn: f32,
    present: f32,
    seed: u32,
}

impl Draw {
    fn from(rng: &mut ChaCha8Rng) -> Draw {
        // 24 bits make an exact float from 0 to 1 (not 1), the same on every machine.
        let mut unit = || (rng.next_u32() >> 8) as f32 * (1.0 / 16_777_216.0);
        let (x, z, size, tall, turn, present) = (unit(), unit(), unit(), unit(), unit(), unit());
        Draw {
            x,
            z,
            size,
            tall,
            turn,
            present,
            seed: rng.next_u32(),
        }
    }
}

/// What the scatter keeps away from, all authored.
struct Authored {
    /// Markers, and props that have no footprint: points. The second mawworm is not one: see
    /// `boulder_worm`.
    points: Vec<Vec2>,
    circles: Vec<Circle>,
    boxes: Vec<OrientedBox>,
    /// The walks that stay free: from each marker to the path, and along the second husk's loop.
    walks: Vec<(Vec2, Vec2)>,
    /// The circle of the second mawworm, which the rocks come nearer to than to a marker.
    boulder_worm: Circle,
    /// The circle of the ring's standing stones: the guardian's ground, kept clear.
    ring: Circle,
    gate: Frame,
}

impl Authored {
    fn new(path: &Path, props: &[Prop], markers: &Markers) -> Authored {
        let plan = |v: Vec3| Vec2::new(v.x, v.z);
        let (mut points, mut circles, mut boxes) = (Vec::new(), Vec::new(), Vec::new());
        for prop in props {
            match prop.kind.footprint() {
                Some(Footprint::Circle(radius)) => circles.push(Circle {
                    centre: prop.plan(),
                    radius,
                }),
                Some(Footprint::Box(half)) => {
                    boxes.push(OrientedBox::new(prop.plan(), half, prop.forward()))
                }
                None => points.push(prop.plan()),
            }
        }
        let marks = markers.points();
        let mut walks: Vec<(Vec2, Vec2)> = marks
            .iter()
            .map(|&m| (m, path.project(m.x, m.y).nearest))
            .collect();
        for monster in &markers.monsters {
            let round = &monster.patrol;
            for k in 0..round.len() {
                walks.push((plan(round[k]), plan(round[(k + 1) % round.len()])));
            }
        }
        let worm = markers
            .monsters
            .iter()
            .filter(|monster| monster.kind == MonsterKind::Mawworm)
            .nth(1)
            .expect("the level has a second mawworm");
        let boulder_worm = Circle {
            centre: plan(worm.post),
            radius: worm.kind.radius(),
        };
        points.extend(
            marks
                .into_iter()
                .filter(|&mark| mark != boulder_worm.centre),
        );
        Authored {
            points,
            circles,
            boxes,
            walks,
            boulder_worm,
            ring: Circle {
                centre: CLEARINGS
                    .iter()
                    .find(|c| c.name == "ring")
                    .expect("the level has the ring")
                    .spot
                    .position(path),
                radius: RING_RADIUS,
            },
            gate: path.at(GATE_S).frame(),
        }
    }

    /// Whether a thing of radius `r` at `p` keeps its distance from every authored thing.
    fn clear(&self, p: Vec2, r: f32) -> bool {
        let (u, v) = self.gate.to_local(p);
        let in_yard = u > -COURT_DEPTH - 3.0 - r
            && u < FACADE_U + SLOT_DEPTH + 3.0 + r
            && v.abs() < COURT_HALF_WIDTH + 3.5 + r;
        !in_yard
            && self.ring.distance(p) - r >= 0.0
            && self
                .points
                .iter()
                .all(|&q| (p - q).length() - r >= FROM_THINGS)
            && self
                .circles
                .iter()
                .all(|c| c.distance(p) - r >= FROM_THINGS)
            && self.boxes.iter().all(|b| b.distance(p) - r >= FROM_THINGS)
            && self.boulder_worm.distance(p) - r >= FROM_BOULDER_WORM
            && self
                .walks
                .iter()
                .all(|&(a, b)| (p - nearest_on_segment(p, a, b).0).length() - r >= FROM_WALKS)
    }
}

/// The things placed so far, in the grid of buckets of `colliders.rs`.
struct Placed {
    buckets: Vec<Vec<(Vec2, f32)>>,
}

impl Placed {
    fn new() -> Placed {
        Placed {
            buckets: vec![Vec::new(); BUCKETS_X * BUCKETS_Z],
        }
    }

    fn bucket_of(p: Vec2) -> (usize, usize) {
        (
            ((p.x / BUCKET) as usize).min(BUCKETS_X - 1),
            ((p.y / BUCKET) as usize).min(BUCKETS_Z - 1),
        )
    }

    /// Whether a thing of radius `r` at `p` is [`BETWEEN`] clear of every one placed. The largest
    /// thing, a giant, is 3.2 m in radius: two of them and the gap between are under a bucket, so
    /// its neighbours are in the buckets around it.
    fn clear(&self, p: Vec2, r: f32) -> bool {
        let (bx, bz) = Self::bucket_of(p);
        for z in bz.saturating_sub(1)..=(bz + 1).min(BUCKETS_Z - 1) {
            for x in bx.saturating_sub(1)..=(bx + 1).min(BUCKETS_X - 1) {
                if self.buckets[z * BUCKETS_X + x]
                    .iter()
                    .any(|&(q, rq)| (p - q).length() - r - rq < BETWEEN)
                {
                    return false;
                }
            }
        }
        true
    }

    fn add(&mut self, p: Vec2, r: f32) {
        let (bx, bz) = Self::bucket_of(p);
        self.buckets[bz * BUCKETS_X + bx].push((p, r));
    }
}

/// How much of a pass's density a candidate at `p` keeps, from 0 in the open to 1 in a grove, for
/// groves of about `size` metres drawn from the noise of `seed`. The noise is 0.5 at its lattice
/// and rarely past 0.2 or 0.8: about a third of the ground is grove, a third open, and the trunks
/// thin out over the rest.
fn grove_share(seed: u32, size: f32, p: Vec2) -> f32 {
    let grove = plane::gradient(seed, p.x / size, p.y / size);
    smoothstep(GROVE_EDGE.0, GROVE_EDGE.1, grove)
}

struct Builder<'a> {
    path: &'a Path,
    terrain: &'a Terrain,
    walkable: &'a Walkable,
    authored: Authored,
    placed: Placed,
    /// Every tenth point of the path, to leave out cells far from the level cheaply.
    coarse: Vec<Vec2>,
}

impl Builder<'_> {
    /// Walks the jittered grid of `pass`, over the whole terrain or only over the disc `(centre,
    /// radius)`, and places what passes.
    fn on_grid(&mut self, seed: u64, pass: &Pass, disc: Option<(Vec2, f32)>) -> Vec<Instance> {
        let mut rng = ChaCha8Rng::seed_from_u64(seed);
        let groves = (seed ^ (seed >> 32)) as u32 ^ GROVE_SALT;
        let columns = (WIDTH / pass.cell).ceil() as usize;
        let rows = (DEPTH / pass.cell).ceil() as usize;
        let mut out = Vec::new();
        for row in 0..rows {
            for column in 0..columns {
                let draw = Draw::from(&mut rng);
                // The middle 70 % of the cell: two candidates of a pass are never nearer than 30 %
                // of a cell.
                let p = Vec2::new(
                    (column as f32 + 0.15 + 0.7 * draw.x) * pass.cell,
                    (row as f32 + 0.15 + 0.7 * draw.z) * pass.cell,
                );
                if disc.is_none_or(|(centre, radius)| (p - centre).length() <= radius) {
                    let share = pass.groves.map_or(1.0, |size| grove_share(groves, size, p));
                    self.place(p, &draw, pass, share, &mut out);
                }
            }
        }
        out
    }

    /// Places the ravine's rocks at the foot of its walls: along each side of the path, a candidate
    /// every 3.6 m of it, a little inside the wall or a little off it.
    fn along_the_walls(&mut self, seed: u64) -> Vec<Instance> {
        let mut rng = ChaCha8Rng::seed_from_u64(seed);
        let mut out = Vec::new();
        let steps = (RAVINE_UNTIL_S / WALL_ROCK.cell) as usize;
        for side in [-1.0f32, 1.0] {
            for k in 0..=steps {
                let draw = Draw::from(&mut rng);
                let s = (k as f32 + draw.x) * WALL_ROCK.cell;
                let r = lerp(WALL_ROCK.radius.0, WALL_ROCK.radius.1, draw.size);
                // `z` gives how far the rock's middle is from the wall: from just inside it to most
                // of a radius out from it.
                let depth = lerp(-0.2, 1.0, draw.z) * r;
                let p = self.path.at(s).offset(side * (half_width(s) - depth));
                self.place(p, &draw, &WALL_ROCK, 1.0, &mut out);
            }
        }
        out
    }

    /// Places the giants at the foot of the forest's banks: along each side of the path, a
    /// candidate every 16 m of it, its middle up to 1.6 m inside the edge of the walkable ground.
    fn along_the_banks(&mut self, seed: u64) -> Vec<Instance> {
        let mut rng = ChaCha8Rng::seed_from_u64(seed);
        let mut out = Vec::new();
        let steps = (GATE_S / BANK_GIANT.cell) as usize;
        for side in [Side::Left, Side::Right] {
            for k in 0..=steps {
                let draw = Draw::from(&mut rng);
                let s = ((k as f32 + draw.x) * BANK_GIANT.cell).min(GATE_S);
                let edge = self.walkable.edge(self.path, s, side);
                let p = self.path.at(s).offset(side.sign() * (edge - 1.6 * draw.z));
                self.place(p, &draw, &BANK_GIANT, 1.0, &mut out);
            }
        }
        out
    }

    /// Places a thing of `pass` at `p` when the candidate is present (in `share` of the pass's
    /// density) and passes every test.
    fn place(&mut self, p: Vec2, draw: &Draw, pass: &Pass, share: f32, out: &mut Vec<Instance>) {
        let r = lerp(pass.radius.0, pass.radius.1, draw.size);
        if draw.present >= pass.density * share || !self.accepts(p, r, pass) {
            return;
        }
        self.placed.add(p, r);
        out.push(Instance {
            position: self.terrain.ground(p.x, p.y),
            radius: r,
            height: lerp(pass.height.0, pass.height.1, draw.tall),
            yaw: draw.turn * std::f32::consts::TAU,
            seed: draw.seed,
        });
    }

    /// Whether the ground at eight points round the edge of a foot of radius `r` at `p` falls no
    /// more than `steepest` times `r` below the ground at its middle. It may rise: a foot at the
    /// bottom of a bank is buried in it, as a tree that grew there.
    fn foot_is_level(&self, p: Vec2, r: f32, steepest: f32) -> bool {
        let middle = self.terrain.height(p.x, p.y);
        // The eight directions of the compass: a diagonal is (1, 1) over the square root of 2.
        let d = std::f32::consts::FRAC_1_SQRT_2;
        [
            (1.0, 0.0),
            (d, d),
            (0.0, 1.0),
            (-d, d),
            (-1.0, 0.0),
            (-d, -d),
            (0.0, -1.0),
            (d, -d),
        ]
        .into_iter()
        .all(|(x, z)| {
            let edge = p + Vec2::new(x, z) * r;
            middle - self.terrain.height(edge.x, edge.y) <= steepest * r
        })
    }

    /// The tests of the module's text, from the cheapest to the dearest.
    fn accepts(&self, p: Vec2, r: f32, pass: &Pass) -> bool {
        let wide = r.max(pass.reach);
        if p.x < MARGIN + wide
            || p.x > WIDTH - MARGIN - wide
            || p.y < MARGIN + wide
            || p.y > DEPTH - MARGIN - wide
        {
            return false;
        }
        if pass.zone == Zone::Forest && p.y + r > FOREST_BELOW_Z {
            return false;
        }
        // Far from the level the fog hides it, and the projection is the dear part.
        let nearest = self
            .coarse
            .iter()
            .map(|&q| (p - q).length())
            .fold(f32::MAX, f32::min);
        if nearest - COARSE_EVERY as f32 * 0.51 > pass.sd.1 + 30.0 {
            return false;
        }
        let projection = self.path.project(p.x, p.y);
        if projection.distance - r < FROM_PATH {
            return false;
        }
        if pass.zone == Zone::Ravine && projection.s > RAVINE_UNTIL_S {
            return false;
        }
        let sd = self.walkable.sd(p, &projection);
        if sd < pass.sd.0 || sd > pass.sd.1 {
            return false;
        }
        self.terrain.gradient(p.x, p.y).length() <= pass.steepest
            && (!pass.whole_foot || self.foot_is_level(p, r, pass.steepest))
            && self.authored.clear(p, r)
            && self.placed.clear(p, r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The scatter of every machine starts from these numbers: ChaCha8's stream is fixed by its
    /// seed, and a float is made of 24 bits of it by hand. Pinned bit for bit, so that a change of
    /// the generator, of its seeding or of the conversion cannot pass unseen.
    #[test]
    fn the_first_draws_of_seed_1_are_pinned_to_the_last_bit() {
        let mut rng = ChaCha8Rng::seed_from_u64(1 ^ GIANT_SALT);
        for expected in [
            [
                0x3f3c_4e47,
                0x3ee0_230a,
                0x3f67_01c9,
                0x3f72_84dc,
                0x3ecf_873a,
                0x3f7e_5413,
                0xe7f9_7a6d,
            ],
            [
                0x3e62_d4b4,
                0x3f5b_9b05,
                0x3e44_3fec,
                0x3f5a_1489,
                0x3f24_a9db,
                0x3ef2_3df6,
                0x92d8_0506,
            ],
        ] {
            let draw = Draw::from(&mut rng);
            let got: [u32; 7] = [
                draw.x.to_bits(),
                draw.z.to_bits(),
                draw.size.to_bits(),
                draw.tall.to_bits(),
                draw.turn.to_bits(),
                draw.present.to_bits(),
                draw.seed,
            ];
            assert_eq!(got, expected, "{got:#010x?}");
        }
    }

    /// The trunks are not spread evenly: over the forest, about a third of the ground is grove,
    /// where a candidate keeps the trunks' whole density, and about a third is open, where it keeps
    /// none.
    #[test]
    fn the_groves_cover_a_third_of_the_forest_and_open_ground_another_third() {
        for seed in [1u32, 2, 3, 7, 42] {
            let (mut grove, mut open, mut count) = (0, 0, 0);
            for row in 0..100 {
                for column in 0..100 {
                    let p = Vec2::new(150.0 + 2.0 * column as f32, 2.0 * row as f32);
                    let share = grove_share(seed ^ GROVE_SALT, 30.0, p);
                    grove += usize::from(share == 1.0);
                    open += usize::from(share == 0.0);
                    count += 1;
                }
            }
            let (grove, open) = (grove as f32 / count as f32, open as f32 / count as f32);
            eprintln!("measured: seed {seed}: {grove} of the ground grove, {open} open");
            assert!((0.25..0.5).contains(&grove), "seed {seed}: grove {grove}");
            assert!((0.2..0.45).contains(&open), "seed {seed}: open {open}");
        }
    }

    /// A giant stands its canopy's reach inside the terrain's margin, so no leaf of it hangs past
    /// the terrain's edge; a trunk and a rock only their radius.
    #[test]
    fn a_giant_stands_its_canopys_reach_inside_the_margin() {
        for seed in [1u64, 2, 3, 7, 42] {
            let world = crate::world::World::build(seed);
            let edge = |p: Vec3| p.x.min(WIDTH - p.x).min(p.z).min(DEPTH - p.z);
            for giant in &world.scatter.giants {
                assert!(
                    edge(giant.position) >= MARGIN + GIANT_REACH,
                    "seed {seed}: a giant at {}",
                    giant.position
                );
            }
            for thing in world.scatter.trunks.iter().chain(&world.scatter.rocks) {
                assert!(edge(thing.position) >= MARGIN + thing.radius);
            }
        }
    }

    #[test]
    fn a_draw_is_a_float_from_0_up_to_but_not_including_1() {
        let mut rng = ChaCha8Rng::seed_from_u64(7 ^ TRUNK_SALT);
        for _ in 0..20_000 {
            let draw = Draw::from(&mut rng);
            for unit in [
                draw.x,
                draw.z,
                draw.size,
                draw.tall,
                draw.turn,
                draw.present,
            ] {
                assert!((0.0..1.0).contains(&unit), "{unit}");
            }
        }
    }
}
