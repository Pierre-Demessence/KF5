//! The authored plan of the level: where each place of `docs/design/gameplay.md` lies along the
//! path, how wide the walkable ground is at each distance, the clearings it opens into, and the
//! gate's courtyard, and the notch cut into the ravine's west cliff for its stone doorway.
//! [`Walkable`] turns that plan into a distance function that the terrain
//! carves from and the props and markers measure against, so none of them re-derives the shape.

use glam::Vec2;

use super::path::{Frame, LEN, Path, PathPoint, Projection};
use crate::art::noise::plane;
use crate::art::paint::smoothstep;

/// Where each place of the table "The world" in `docs/design/gameplay.md` lies, in metres along the
/// path. The tests check that what stands at a place is within 3 m of its distance.
pub const STRANGER_S: f32 = 15.0;
pub const DOORWAY_S: f32 = 25.0;
pub const WORM_1_S: f32 = 50.0;
pub const WORM_2_S: f32 = 85.0;
pub const CLEFT_S: f32 = 110.0;
pub const WAYSTONE_1_S: f32 = 125.0;
pub const GROVE_S: f32 = 160.0;
pub const HUSK_1_S: f32 = 190.0;
pub const HUSK_2_S: f32 = 230.0;
pub const TRAVELLER_S: f32 = 250.0;
pub const WAYSTONE_2_S: f32 = 280.0;
pub const RING_S: f32 = 300.0;
pub const WARDEN_S: f32 = 322.0;
pub const GATE_S: f32 = LEN;

/// A place described by its distance along the path and its offset to the right of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub s: f32,
    pub lateral: f32,
}

impl Spot {
    pub const fn new(s: f32, lateral: f32) -> Spot {
        Spot { s, lateral }
    }

    /// The point on the ground.
    pub fn position(self, path: &Path) -> Vec2 {
        path.at(self.s).offset(self.lateral)
    }
}

/// The first worm sleeps in the alcove, five metres off the path.
pub const WORM_1: Spot = Spot::new(WORM_1_S, 5.0);
/// The second worm lies among boulders on the left.
pub const WORM_2: Spot = Spot::new(WORM_2_S, -5.5);
/// The herb beside the second worm.
pub const HERB_RAVINE: Spot = Spot::new(81.0, -2.4);
/// The first waystone's statue, at the cleft's exit.
pub const WAYSTONE_1: Spot = Spot::new(WAYSTONE_1_S, 4.2);
/// The weeping tree's trunk.
pub const WEEPING_TREE: Spot = Spot::new(GROVE_S, 9.5);
/// The herb lying on the path at the grove.
pub const HERB_GROVE: Spot = Spot::new(GROVE_S + 2.0, 0.6);
/// The first husk stands off the path.
pub const HUSK_1: Spot = Spot::new(HUSK_1_S, 6.0);
/// The middle of the second husk's loop across the path.
pub const HUSK_LOOP: Spot = Spot::new(HUSK_2_S, 0.0);
/// The fallen traveller.
pub const TRAVELLER: Spot = Spot::new(TRAVELLER_S, -4.5);
/// The second waystone's statue, in the gap of the ring's near edge.
pub const WAYSTONE_2: Spot = Spot::new(WAYSTONE_2_S, 2.6);
/// The middle of the ring of standing stones.
pub const RING: Spot = Spot::new(RING_S, 0.0);
/// The Hollow Warden's post, before the gate.
pub const WARDEN: Spot = Spot::new(WARDEN_S, 0.0);

/// The half width of the walkable ground at each distance along the path: the ravine's floor is
/// 14 to 22 m wide, narrows to the cleft, then opens into the forest's lane of 12 m. Between two
/// knots the width eases from one value to the other. It dwindles at the gate, where the courtyard
/// and the slot take over.
const HALF_WIDTH: &[(f32, f32)] = &[
    (0.0, 8.2),
    (20.0, 9.0),
    (45.0, 8.4),
    (70.0, 9.2),
    (90.0, 8.0),
    (102.0, 5.0),
    (110.0, 3.6),
    (118.0, 4.8),
    (128.0, 6.0),
    (316.0, 6.0),
    (326.0, 0.6),
    (GATE_S, 0.6),
];

/// The half width of the walkable ground along the path at `s`, before the clearings widen it.
pub fn half_width(s: f32) -> f32 {
    let s = s.clamp(0.0, GATE_S);
    for pair in HALF_WIDTH.windows(2) {
        let ((s0, w0), (s1, w1)) = (pair[0], pair[1]);
        if s <= s1 {
            let t = smoothstep(s0, s1, s);
            return w0 + (w1 - w0) * t;
        }
    }
    HALF_WIDTH[HALF_WIDTH.len() - 1].1
}

/// A round opening of the walkable ground beside or around the path.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clearing {
    pub name: &'static str,
    pub spot: Spot,
    pub radius: f32,
}

/// Every clearing, in order along the path: pockets that hold a worm, a statue, a husk or the
/// traveller, the weeping grove, the husk's loop and the guardian's ring.
pub const CLEARINGS: &[Clearing] = &[
    Clearing {
        name: "alcove",
        spot: Spot::new(WORM_1_S, 8.2),
        radius: 4.6,
    },
    Clearing {
        name: "boulders",
        spot: Spot::new(WORM_2_S, -8.0),
        radius: 4.6,
    },
    Clearing {
        name: "first waystone",
        spot: Spot::new(WAYSTONE_1_S, 2.0),
        radius: 8.0,
    },
    Clearing {
        name: "grove",
        spot: Spot::new(GROVE_S, 2.0),
        radius: 19.0,
    },
    Clearing {
        name: "first husk",
        spot: HUSK_1,
        radius: 5.0,
    },
    Clearing {
        name: "husk loop",
        spot: HUSK_LOOP,
        radius: 9.5,
    },
    Clearing {
        name: "traveller",
        spot: TRAVELLER,
        radius: 5.5,
    },
    Clearing {
        name: "second waystone",
        spot: WAYSTONE_2,
        radius: 5.0,
    },
    Clearing {
        name: "ring",
        spot: RING,
        radius: 23.5,
    },
];

/// The gate's courtyard, in the gate's frame (`u` along the path's end, `v` to the right of it):
/// it runs from `-COURT_DEPTH` to the facade at `FACADE_U` and is `COURT_HALF_WIDTH` either side.
pub const COURT_DEPTH: f32 = 12.0;
pub const COURT_HALF_WIDTH: f32 = 8.5;
/// The facade, where the courtyard's far wall stands and the slot's mouth opens.
pub const FACADE_U: f32 = 0.8;
/// The dark corridor behind the doorway: `SLOT_DEPTH` deep from the facade, `SLOT_HALF_WIDTH`
/// either side.
pub const SLOT_DEPTH: f32 = 8.2;
pub const SLOT_HALF_WIDTH: f32 = 1.9;

/// The ravine doorway's notch, in the doorway's frame ([`Walkable::doorway`]: the origin is where
/// the doorway's axis meets the cliff's foot, and `u` runs into the cliff along it): it runs from
/// `NOTCH_FROM` to `NOTCH_TO` and is `NOTCH_HALF` either side. The floor reaches into the cliff
/// there, as the gate's slot does, and the masonry that lines it stands inside this rectangle's
/// walls (`props.rs`).
pub const NOTCH_FROM: f32 = -1.5;
pub const NOTCH_TO: f32 = 6.7;
pub const NOTCH_HALF: f32 = 3.6;
/// The doorway faces the ravine's middle turned this far toward the wake-up, so that the first view
/// sees its door and both torches: the cosine and the sine of 20 degrees, as a table so that no
/// angle is computed.
const DOORWAY_TURN: (f32, f32) = (0.939_692_6, 0.342_020_14);

/// How far openings are rounded where they meet, in metres: the larger, the softer the corner
/// where a clearing's wall meets the lane's.
const MERGE: f32 = 3.0;

/// The most the edge of the walkable ground wanders from its drawn line, in metres, and the
/// distance between its wanderings; a gentle wander so a wall is never a ruled line. It stays
/// small enough that a wall keeps its steepness (see `terrain.rs`).
const WANDER: f32 = 0.8;
const WANDER_WAVELENGTH: f32 = 26.0;
const WANDER_SEED: u32 = 0x57ad_0e01;

/// A side of the path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

impl Side {
    /// +1 for the right, -1 for the left: the sign of a lateral offset on that side.
    pub fn sign(self) -> f32 {
        match self {
            Side::Left => -1.0,
            Side::Right => 1.0,
        }
    }
}

/// The shape of the walkable ground as a signed distance: negative on it, positive off it, and
/// about the distance to its edge. The lane along the path, the clearings and the gate's courtyard
/// and slot are joined with rounded corners, and the edge wanders a little.
#[derive(Clone, Debug, PartialEq)]
pub struct Walkable {
    clearings: Vec<(Vec2, f32)>,
    gate: Frame,
    /// The doorway's frame, once the notch is cut: `None` while the lane's own edge is measured to
    /// place it.
    doorway: Option<Frame>,
}

impl Walkable {
    pub fn new(path: &Path) -> Walkable {
        let mut walkable = Walkable {
            clearings: CLEARINGS
                .iter()
                .map(|c| (c.spot.position(path), c.radius))
                .collect(),
            gate: path.at(GATE_S).frame(),
            doorway: None,
        };
        let wall = walkable.edge(path, DOORWAY_S, Side::Left);
        walkable.doorway = Some(Frame {
            origin: path.at(DOORWAY_S).offset(-wall),
            forward: -doorway_facing(path),
        });
        walkable
    }

    /// The frame of the ravine doorway's notch: its origin is where the doorway's axis meets the
    /// cliff's foot and its forward runs into the cliff, along the axis.
    pub fn doorway(&self) -> Frame {
        self.doorway
            .expect("the notch is cut once the walkable is made")
    }

    /// The signed distance of `p` to the notch's rectangle: negative inside it, and 0 or more
    /// where the terrain steepens round it (`terrain.rs`).
    pub fn notch_distance(&self, p: Vec2) -> f32 {
        let (u, v) = self.doorway().to_local(p);
        rectangle(u, v, NOTCH_FROM, NOTCH_TO, NOTCH_HALF)
    }

    /// The frame of the gate: its origin is the doorway's middle and its forward runs into it.
    pub fn gate(&self) -> Frame {
        self.gate
    }

    /// The signed distance of `p` to the walkable ground, given `p`'s projection onto the path.
    pub fn sd(&self, p: Vec2, projection: &Projection) -> f32 {
        let mut sd = projection.distance - half_width(projection.s);
        for &(centre, radius) in &self.clearings {
            sd = smooth_min(sd, (p - centre).length() - radius, MERGE);
        }
        let (u, v) = self.gate.to_local(p);
        sd = smooth_min(
            sd,
            rectangle(u, v, -COURT_DEPTH, FACADE_U, COURT_HALF_WIDTH),
            MERGE,
        );
        sd = smooth_min(
            sd,
            rectangle(u, v, FACADE_U, FACADE_U + SLOT_DEPTH, SLOT_HALF_WIDTH),
            0.5,
        );
        if self.doorway.is_some() {
            sd = smooth_min(sd, self.notch_distance(p), 0.5);
        }
        // The wander is gone near the gate and the doorway, where the props' boxes must meet the
        // walls.
        let mut calm = smoothstep(10.0, 22.0, (p - self.gate.origin).length());
        if self.doorway.is_some() {
            calm *= smoothstep(3.0, 9.0, self.notch_distance(p).max(0.0));
        }
        let noise = plane::gradient(
            WANDER_SEED,
            p.x / WANDER_WAVELENGTH,
            p.y / WANDER_WAVELENGTH,
        );
        sd + WANDER * calm * (noise * 2.0 - 1.0)
    }

    /// The signed distance at `p`.
    pub fn sd_at(&self, path: &Path, p: Vec2) -> f32 {
        self.sd(p, &path.project(p.x, p.y))
    }

    /// How far from the path, in metres, the walkable ground reaches on `side` at `s`, walking
    /// outward from the path until the ground ends. A step of 5 cm.
    pub fn edge(&self, path: &Path, s: f32, side: Side) -> f32 {
        let point: PathPoint = path.at(s);
        let mut lateral = 0.0;
        for step in 1..=800 {
            let l = step as f32 * 0.05;
            if self.sd_at(path, point.offset(l * side.sign())) > 0.0 {
                break;
            }
            lateral = l;
        }
        lateral
    }
}

/// The direction the ravine doorway faces: out of the cliff, the path's right turned toward the
/// wake-up by `DOORWAY_TURN`.
pub fn doorway_facing(path: &Path) -> Vec2 {
    let at = path.at(DOORWAY_S);
    let (cos, sin) = DOORWAY_TURN;
    (at.right() * cos - at.forward * sin).normalize()
}

/// The smaller of two distances, rounded where they are within `k` of each other.
fn smooth_min(a: f32, b: f32, k: f32) -> f32 {
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

/// The signed distance of `(u, v)` to the rectangle from `u0` to `u1` and `half_v` either side
/// of `v = 0`.
fn rectangle(u: f32, v: f32, u0: f32, u1: f32, half_v: f32) -> f32 {
    let (qu, qv) = (
        (u - (u0 + u1) * 0.5).abs() - (u1 - u0) * 0.5,
        v.abs() - half_v,
    );
    let outside = Vec2::new(qu.max(0.0), qv.max(0.0)).length();
    outside + qu.max(qv).min(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::path;

    #[test]
    fn the_places_lie_in_order_along_the_path() {
        let order = [
            STRANGER_S,
            DOORWAY_S,
            WORM_1_S,
            WORM_2_S,
            CLEFT_S,
            WAYSTONE_1_S,
            GROVE_S,
            HUSK_1_S,
            HUSK_2_S,
            TRAVELLER_S,
            WAYSTONE_2_S,
            RING_S,
            WARDEN_S,
            GATE_S,
        ];
        assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{order:?}");
        assert_eq!(GATE_S, 330.0);
    }

    #[test]
    fn the_ravine_floor_is_14_to_22_wide_and_the_cleft_is_narrow() {
        for k in 0..=90 {
            let width = 2.0 * half_width(k as f32);
            assert!((14.0..=22.0).contains(&width), "{width} m wide at {k} m");
        }
        assert!(2.0 * half_width(CLEFT_S) < 8.0, "the cleft narrows");
        assert!(
            2.0 * half_width(140.0) >= 11.0,
            "the forest's lane is wide enough to pass a trunk"
        );
    }

    #[test]
    fn a_half_width_changes_smoothly() {
        let mut previous = half_width(0.0);
        for k in 1..=3300 {
            let now = half_width(k as f32 * 0.1);
            assert!(
                (now - previous).abs() < 0.12,
                "a jump at {}",
                k as f32 * 0.1
            );
            previous = now;
        }
    }

    #[test]
    fn the_walkable_is_negative_on_the_path_and_positive_far_from_it() {
        let path = path::built();
        let walkable = Walkable::new(path);
        for s in [0.0, 50.0, 110.0, 160.0, 250.0, 300.0, 328.0] {
            let at = path.at(s).position;
            assert!(walkable.sd_at(path, at) < -0.5, "on the path at {s}");
        }
        assert!(walkable.sd_at(path, Vec2::new(40.0, 40.0)) > 50.0);
        // The ravine's wall is where the floor's edge says: its sign flips there.
        let left = walkable.edge(path, 60.0, Side::Left);
        let right = walkable.edge(path, 60.0, Side::Right);
        assert!(
            (6.5..10.5).contains(&left) && (6.5..10.5).contains(&right),
            "{left} {right}"
        );
    }

    #[test]
    fn each_clearing_contains_its_centre_and_the_places_inside_it() {
        let path = path::built();
        let walkable = Walkable::new(path);
        for clearing in CLEARINGS {
            let centre = clearing.spot.position(path);
            assert!(
                walkable.sd_at(path, centre) < -clearing.radius * 0.5,
                "{}",
                clearing.name
            );
        }
        for spot in [
            WORM_1,
            WORM_2,
            HERB_RAVINE,
            WAYSTONE_1,
            WEEPING_TREE,
            HERB_GROVE,
            HUSK_1,
            HUSK_LOOP,
            TRAVELLER,
            WAYSTONE_2,
            RING,
            WARDEN,
        ] {
            let at = spot.position(path);
            assert!(
                walkable.sd_at(path, at) < -1.5,
                "{spot:?} is not on the walkable ground"
            );
        }
    }

    #[test]
    fn the_gate_has_a_courtyard_and_a_slot_that_only_the_doorway_joins() {
        let path = path::built();
        let walkable = Walkable::new(path);
        let gate = walkable.gate();
        let at = |u: f32, v: f32| walkable.sd_at(path, gate.to_world(u, v));
        assert!(at(-6.0, 0.0) < -3.0, "the courtyard");
        assert!(at(-6.0, 7.0) < -0.5, "the courtyard's side");
        assert!(at(4.0, 0.0) < -1.0, "the slot");
        assert!(at(4.0, 3.5) > 0.5, "the slot's wall");
        assert!(at(4.0, 6.0) > 3.0, "the wall behind the facade");
        assert!(at(12.0, 0.0) > 0.5, "the slot ends");
        assert!(at(-6.0, 12.0) > 2.0, "the courtyard ends");
    }

    #[test]
    fn the_doorways_notch_is_floor_cut_into_the_cliff_and_its_axis_meets_the_cliffs_foot() {
        let path = path::built();
        let walkable = Walkable::new(path);
        let notch = walkable.doorway();
        let at = |u: f32, v: f32| walkable.sd_at(path, notch.to_world(u, v));
        assert!(at(4.0, 0.0) < -2.5, "the notch is floor, deep in the cliff");
        assert!(at(NOTCH_TO - 0.5, NOTCH_HALF - 0.5) < 0.0, "to its corners");
        assert!(at(4.0, NOTCH_HALF + 1.0) > 0.5, "its side is rock");
        assert!(at(NOTCH_TO + 1.0, 0.0) > 0.5, "its back is rock");
        // The axis meets the foot of the lane's cliff: the origin is where the lane's edge is.
        let projection = path.project(notch.origin.x, notch.origin.y);
        assert!(
            (projection.s - DOORWAY_S).abs() < 3.0 && projection.lateral < 0.0,
            "on the left of the path at the doorway: {projection:?}"
        );
        assert!((projection.lateral + half_width(projection.s)).abs() < 1.5);
        // It faces the ravine's middle, 20 degrees toward the wake-up.
        let facing = -notch.forward;
        let at_door = path.at(DOORWAY_S);
        assert!((facing.dot(at_door.right()) - 0.9397).abs() < 0.001);
        assert!(facing.dot(at_door.forward) < 0.0);
        // No wander in the notch's walls, so the lining meets them where it is built to.
        let inside = |v: f32| walkable.sd_at(path, notch.to_world(3.0, v));
        assert!(
            (inside(NOTCH_HALF) - 0.0).abs() < 0.05,
            "{}",
            inside(NOTCH_HALF)
        );
        assert!(
            (inside(-NOTCH_HALF) - 0.0).abs() < 0.05,
            "{}",
            inside(-NOTCH_HALF)
        );
    }
}
