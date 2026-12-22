//! The solid things of the level, seen from above: circles (trunks, boulders, statues, standing
//! stones, the weeping tree's trunk, the stranger's rock, the campfire) and oriented boxes (the
//! ravine's stone doorway's walls and facade, the gate's pillars and wings), and the gate's slab, which is solid only
//! while the gate is shut.
//!
//! A thing that walks (the player, a monster) is a circle too. [`Colliders::push_out`] moves such a
//! circle out of whatever it overlaps: only the part of a move that goes into a solid thing is
//! undone, so a walker that pushes diagonally against a wall slides along it. A move is at most
//! 5 m/s times 1/60 s, 8 cm, far less than the thinnest solid (a 0.6 m slab) and the radii around
//! it, so a walker never skips over one. A grid of 8 m buckets keeps a query to the handful of
//! solids near the circle.

use glam::Vec2;

use super::path::right_of;
use super::terrain::{DEPTH, WIDTH};
use crate::art::trig::{forward_of, yaw_of};

/// A circle that is only just touched is not an overlap: this much of a depth, in metres, is
/// forgiven, so a walker pushed out to touching is not found overlapping by rounding.
const TOUCH: f32 = 1e-4;

/// The side of a bucket of the index, in metres, and the buckets along x and z. The scatter keeps
/// the things it has placed in the same grid.
pub(super) const BUCKET: f32 = 8.0;
pub(super) const BUCKETS_X: usize = (WIDTH / BUCKET) as usize;
pub(super) const BUCKETS_Z: usize = (DEPTH / BUCKET) as usize;

/// How many times [`Colliders::push_out`] looks again after a push, since leaving one solid can
/// press against another.
const PASSES: usize = 4;

/// Whether the gate's slab is in the doorway. The slab is solid while the gate is shut and gone
/// once it is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GateState {
    Shut,
    Open,
}

/// A solid disc seen from above.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Circle {
    pub centre: Vec2,
    pub radius: f32,
}

impl Circle {
    /// How to move a circle of `radius` at `centre` to leave this one, or `None` when it does not
    /// overlap it.
    pub fn push(&self, centre: Vec2, radius: f32) -> Option<Vec2> {
        let reach = self.radius + radius;
        let d = centre - self.centre;
        let distance = d.length();
        if distance >= reach - TOUCH {
            return None;
        }
        let normal = if distance > 1e-6 {
            d / distance
        } else {
            Vec2::X
        };
        Some(normal * (reach - distance))
    }

    /// Whether a circle of `radius` at `centre` overlaps this one.
    pub fn overlaps(&self, centre: Vec2, radius: f32) -> bool {
        self.push(centre, radius).is_some()
    }

    /// Whether the straight line from `from` to `to` passes through the circle.
    pub fn crosses(&self, from: Vec2, to: Vec2) -> bool {
        let line = to - from;
        let along = (self.centre - from).dot(line) / line.length_squared().max(f32::MIN_POSITIVE);
        self.distance(from + line * along.clamp(0.0, 1.0)) < 0.0
    }

    /// The distance from the point to the circle's edge: negative inside it.
    pub fn distance(&self, p: Vec2) -> f32 {
        (p - self.centre).length() - self.radius
    }
}

/// A solid rectangle seen from above, turned to face a direction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OrientedBox {
    pub centre: Vec2,
    /// Half its size: `x` across it (to the right of `forward`) and `y` along `forward`.
    pub half: Vec2,
    /// The unit direction it faces.
    pub forward: Vec2,
}

impl OrientedBox {
    /// A box facing `forward` (made a unit vector).
    pub fn new(centre: Vec2, half: Vec2, forward: Vec2) -> OrientedBox {
        OrientedBox {
            centre,
            half,
            forward: forward.normalize(),
        }
    }

    /// A box facing `yaw` (0 faces north, clockwise).
    pub fn from_yaw(centre: Vec2, half: Vec2, yaw: f32) -> OrientedBox {
        OrientedBox::new(centre, half, forward_of(yaw))
    }

    /// The yaw it faces.
    pub fn yaw(&self) -> f32 {
        yaw_of(self.forward)
    }

    /// The unit direction across it, to the right of `forward`.
    pub fn right(&self) -> Vec2 {
        right_of(self.forward)
    }

    /// The `(across, along)` of a point in the box's own axes, from its centre.
    pub fn to_local(&self, p: Vec2) -> Vec2 {
        let d = p - self.centre;
        Vec2::new(d.dot(self.right()), d.dot(self.forward))
    }

    /// A vector of the box's own axes as a vector of the world.
    fn world_vector(&self, local: Vec2) -> Vec2 {
        self.right() * local.x + self.forward * local.y
    }

    /// The four corners.
    pub fn corners(&self) -> [Vec2; 4] {
        let (h, r, f) = (self.half, self.right(), self.forward);
        [
            self.centre - r * h.x - f * h.y,
            self.centre + r * h.x - f * h.y,
            self.centre + r * h.x + f * h.y,
            self.centre - r * h.x + f * h.y,
        ]
    }

    /// The smallest axis-aligned box around it, as `(min, max)`.
    pub fn bounds(&self) -> (Vec2, Vec2) {
        let corners = self.corners();
        let min = corners.iter().fold(Vec2::splat(f32::MAX), |a, &c| a.min(c));
        let max = corners.iter().fold(Vec2::splat(f32::MIN), |a, &c| a.max(c));
        (min, max)
    }

    /// Whether the point is inside the box (its edge counts).
    pub fn contains(&self, p: Vec2) -> bool {
        let local = self.to_local(p).abs();
        local.x <= self.half.x && local.y <= self.half.y
    }

    /// The distance from the point to the box: 0 inside it.
    pub fn distance(&self, p: Vec2) -> f32 {
        let local = self.to_local(p);
        (local - local.clamp(-self.half, self.half)).length()
    }

    /// How to move a circle of `radius` at `centre` to leave this box, or `None` when it does not
    /// overlap it. A centre inside the box leaves by the nearest face.
    fn push(&self, centre: Vec2, radius: f32) -> Option<Vec2> {
        let local = self.to_local(centre);
        let delta = local - local.clamp(-self.half, self.half);
        let distance = delta.length();
        if distance > 0.0 {
            if distance >= radius - TOUCH {
                return None;
            }
            return Some(self.world_vector(delta / distance * (radius - distance)));
        }
        let to_face = self.half - local.abs();
        let out = if to_face.x < to_face.y {
            Vec2::new(local.x.signum() * (to_face.x + radius), 0.0)
        } else {
            Vec2::new(0.0, local.y.signum() * (to_face.y + radius))
        };
        Some(self.world_vector(out))
    }

    /// Whether a circle of `radius` at `centre` overlaps this box.
    pub fn overlaps(&self, centre: Vec2, radius: f32) -> bool {
        self.push(centre, radius).is_some()
    }

    /// Whether the straight line from `from` to `to` passes through the box.
    pub fn crosses(&self, from: Vec2, to: Vec2) -> bool {
        let (a, line) = (self.to_local(from), self.to_local(to) - self.to_local(from));
        // The shares of the line that lie within both pairs of faces.
        let (mut first, mut last) = (0.0_f32, 1.0_f32);
        for (start, step, half) in [(a.x, line.x, self.half.x), (a.y, line.y, self.half.y)] {
            if step == 0.0 {
                if start.abs() > half {
                    return false;
                }
                continue;
            }
            let (one, other) = ((-half - start) / step, (half - start) / step);
            first = first.max(one.min(other));
            last = last.min(one.max(other));
        }
        first <= last
    }
}

/// Every solid thing of the level and the index that finds the ones near a circle.
#[derive(Clone, Debug, PartialEq)]
pub struct Colliders {
    circles: Vec<Circle>,
    boxes: Vec<OrientedBox>,
    slab: OrientedBox,
    /// For each bucket, the numbers of the circles and of the boxes that touch it.
    circle_index: Vec<Vec<u32>>,
    box_index: Vec<Vec<u32>>,
}

impl Colliders {
    /// Indexes the solids. `slab` is the gate's slab: it is solid only while the gate is shut.
    pub fn new(circles: Vec<Circle>, boxes: Vec<OrientedBox>, slab: OrientedBox) -> Colliders {
        let mut circle_index = vec![Vec::new(); BUCKETS_X * BUCKETS_Z];
        let mut box_index = vec![Vec::new(); BUCKETS_X * BUCKETS_Z];
        for (i, circle) in circles.iter().enumerate() {
            let r = Vec2::splat(circle.radius);
            for bucket in buckets(circle.centre - r, circle.centre + r) {
                circle_index[bucket].push(i as u32);
            }
        }
        for (i, shape) in boxes.iter().enumerate() {
            let (min, max) = shape.bounds();
            for bucket in buckets(min, max) {
                box_index[bucket].push(i as u32);
            }
        }
        Colliders {
            circles,
            boxes,
            slab,
            circle_index,
            box_index,
        }
    }

    /// The circles.
    pub fn circles(&self) -> &[Circle] {
        &self.circles
    }

    /// The boxes, without the gate's slab.
    pub fn boxes(&self) -> &[OrientedBox] {
        &self.boxes
    }

    /// The gate's slab: solid only while the gate is shut.
    pub fn slab(&self) -> &OrientedBox {
        &self.slab
    }

    /// Whether a circle of `radius` at `centre` overlaps any solid. Resting against a solid is not
    /// overlapping it.
    pub fn overlaps(&self, centre: Vec2, radius: f32, gate: GateState) -> bool {
        if gate == GateState::Shut && self.slab.overlaps(centre, radius) {
            return true;
        }
        let r = Vec2::splat(radius);
        buckets(centre - r, centre + r).any(|bucket| {
            self.circle_index[bucket]
                .iter()
                .any(|&i| self.circles[i as usize].overlaps(centre, radius))
                || self.box_index[bucket]
                    .iter()
                    .any(|&i| self.boxes[i as usize].overlaps(centre, radius))
        })
    }

    /// Whether a solid thing stands on the straight line from `from` to `to`, which hides one
    /// end from the other.
    pub fn blocks_sight(&self, from: Vec2, to: Vec2, gate: GateState) -> bool {
        if gate == GateState::Shut && self.slab.crosses(from, to) {
            return true;
        }
        buckets(from.min(to), from.max(to)).any(|bucket| {
            self.circle_index[bucket]
                .iter()
                .any(|&i| self.circles[i as usize].crosses(from, to))
                || self.box_index[bucket]
                    .iter()
                    .any(|&i| self.boxes[i as usize].crosses(from, to))
        })
    }

    /// The centre a circle of `radius` that was moved to `centre` ends at: where it was moved to
    /// when nothing is in the way, otherwise out of every solid it overlaps, along the way the
    /// solid pushes it. A walker that moves into a wall at an angle keeps the part of the move
    /// along the wall, so it slides.
    pub fn push_out(&self, centre: Vec2, radius: f32, gate: GateState) -> Vec2 {
        let mut centre = centre;
        for _ in 0..PASSES {
            let mut moved = false;
            let r = Vec2::splat(radius);
            for bucket in buckets(centre - r, centre + r) {
                for &i in &self.circle_index[bucket] {
                    if let Some(push) = self.circles[i as usize].push(centre, radius) {
                        centre += push;
                        moved = true;
                    }
                }
                for &i in &self.box_index[bucket] {
                    if let Some(push) = self.boxes[i as usize].push(centre, radius) {
                        centre += push;
                        moved = true;
                    }
                }
            }
            if gate == GateState::Shut
                && let Some(push) = self.slab.push(centre, radius)
            {
                centre += push;
                moved = true;
            }
            if !moved {
                break;
            }
        }
        centre
    }
}

/// The numbers of the buckets that the box from `min` to `max` touches, held inside the grid.
fn buckets(min: Vec2, max: Vec2) -> impl Iterator<Item = usize> {
    let column = |x: f32| ((x / BUCKET).floor().max(0.0) as usize).min(BUCKETS_X - 1);
    let row = |z: f32| ((z / BUCKET).floor().max(0.0) as usize).min(BUCKETS_Z - 1);
    let (x0, x1, z0, z1) = (column(min.x), column(max.x), row(min.y), row(max.y));
    (z0..=z1).flat_map(move |bz| (x0..=x1).map(move |bx| bz * BUCKETS_X + bx))
}

#[cfg(test)]
mod tests {
    use std::f32::consts::FRAC_PI_4;

    use super::*;

    const WALKER: f32 = 0.35;

    fn tree(x: f32, z: f32, radius: f32) -> Circle {
        Circle {
            centre: Vec2::new(x, z),
            radius,
        }
    }

    fn wall(x: f32, z: f32, half_x: f32, half_z: f32, yaw: f32) -> OrientedBox {
        OrientedBox::from_yaw(Vec2::new(x, z), Vec2::new(half_x, half_z), yaw)
    }

    fn slab() -> OrientedBox {
        wall(100.0, 100.0, 1.6, 0.3, 0.0)
    }

    fn sample() -> Colliders {
        Colliders::new(
            vec![
                tree(50.0, 50.0, 1.0),
                tree(63.9, 50.0, 0.5),
                tree(200.0, 300.0, 2.0),
            ],
            vec![
                wall(80.0, 60.0, 3.0, 1.0, 0.0),
                wall(90.0, 120.0, 2.0, 0.5, 0.6),
            ],
            slab(),
        )
    }

    #[test]
    fn a_walker_is_pushed_out_of_a_circle_to_touching() {
        let colliders = sample();
        let inside = Vec2::new(50.5, 50.0);
        assert!(colliders.overlaps(inside, WALKER, GateState::Open));
        let out = colliders.push_out(inside, WALKER, GateState::Open);
        assert!(((out - Vec2::new(50.0, 50.0)).length() - 1.35).abs() < 1e-4);
        assert!(
            out.x > 50.0 && (out.y - 50.0).abs() < 1e-5,
            "pushed along the line from the centre"
        );
        assert!(
            !colliders.overlaps(out, WALKER, GateState::Open),
            "touching is not overlapping"
        );
        let clear = Vec2::new(60.0, 50.0);
        assert_eq!(colliders.push_out(clear, WALKER, GateState::Open), clear);
    }

    #[test]
    fn a_walker_is_pushed_out_of_a_box_from_every_side_and_from_inside() {
        let colliders = sample();
        // The box at (80, 60), 6 m across (x) and 2 m deep (z), facing north.
        for (from, expected) in [
            (Vec2::new(80.0, 60.0 + 1.2), Vec2::new(80.0, 60.0 + 1.35)),
            (Vec2::new(80.0, 60.0 - 1.2), Vec2::new(80.0, 60.0 - 1.35)),
            (Vec2::new(83.2, 60.0), Vec2::new(83.35, 60.0)),
            (Vec2::new(76.8, 60.0), Vec2::new(76.65, 60.0)),
        ] {
            let out = colliders.push_out(from, WALKER, GateState::Open);
            assert!((out - expected).length() < 1e-4, "{from} gave {out}");
        }
        // A corner leaves along the line from the corner.
        let corner = colliders.push_out(Vec2::new(83.1, 61.1), WALKER, GateState::Open);
        assert!(((corner - Vec2::new(83.0, 61.0)).length() - WALKER).abs() < 1e-4);
        // Deep inside, it leaves by the nearest face and ends outside.
        let deep = colliders.push_out(Vec2::new(80.0, 60.4), WALKER, GateState::Open);
        assert!(!colliders.overlaps(deep, WALKER, GateState::Open));
        assert!((deep.y - 61.35).abs() < 1e-4);
    }

    #[test]
    fn a_turned_box_pushes_along_its_own_axes() {
        let colliders = sample();
        let shape = colliders.boxes()[1];
        // A point 0.3 m in front of the face, along the box's forward, ends 0.35 m from it.
        let front = shape.centre + shape.forward * (shape.half.y + 0.1);
        let out = colliders.push_out(front, WALKER, GateState::Open);
        assert!((shape.to_local(out).y - (shape.half.y + WALKER)).abs() < 1e-4);
        assert!(shape.to_local(out).x.abs() < 1e-4);
        assert!(shape.contains(shape.centre) && !shape.contains(front));
    }

    #[test]
    fn the_distance_to_a_solid_is_zero_inside_a_box_and_negative_inside_a_circle() {
        let colliders = sample();
        let shape = colliders.boxes()[0];
        assert_eq!(shape.distance(shape.centre), 0.0);
        assert!((shape.distance(Vec2::new(80.0, 60.0 + 3.0)) - 2.0).abs() < 1e-5);
        assert!(
            (shape.distance(Vec2::new(83.0 + 3.0, 61.0 + 4.0)) - 5.0).abs() < 1e-5,
            "from a corner"
        );
        let circle = colliders.circles()[0];
        assert!((circle.distance(Vec2::new(53.0, 50.0)) - 2.0).abs() < 1e-5);
        assert!((circle.distance(circle.centre) + 1.0).abs() < 1e-5);
    }

    #[test]
    fn a_wall_or_a_trunk_on_the_line_hides_one_end_from_the_other() {
        let colliders = sample();
        let sees = |from: Vec2, to: Vec2| !colliders.blocks_sight(from, to, GateState::Open);
        // The box at (80, 60), 6 m by 2 m: through it, past it parallel to its side, short of it
        // and ending inside it.
        assert!(!sees(Vec2::new(80.0, 50.0), Vec2::new(80.0, 70.0)));
        assert!(sees(Vec2::new(90.0, 50.0), Vec2::new(90.0, 70.0)));
        assert!(sees(Vec2::new(80.0, 50.0), Vec2::new(80.0, 58.0)));
        assert!(!sees(Vec2::new(80.0, 50.0), Vec2::new(80.0, 60.0)));
        // A turned box blocks along its own axes and not along the world's.
        let turned = OrientedBox::from_yaw(Vec2::ZERO, Vec2::new(3.0, 0.5), FRAC_PI_4);
        let (along, across) = (turned.right(), turned.forward);
        assert!(turned.crosses(along * 2.0 - across * 2.0, along * 2.0 + across * 2.0));
        assert!(!turned.crosses(along * 4.0 - across * 2.0, along * 4.0 + across * 2.0));
        assert!(!turned.crosses(along * -5.0 + across, along * 5.0 + across));
        // The trunk at (50, 50).
        assert!(!sees(Vec2::new(45.0, 50.0), Vec2::new(55.0, 50.0)));
        assert!(sees(Vec2::new(45.0, 52.0), Vec2::new(55.0, 52.0)));
        // The gate's slab hides only while the gate is shut.
        let (near, far) = (Vec2::new(100.0, 95.0), Vec2::new(100.0, 105.0));
        assert!(colliders.blocks_sight(near, far, GateState::Shut));
        assert!(sees(near, far));
    }

    #[test]
    fn the_gates_slab_is_solid_only_while_the_gate_is_shut() {
        let colliders = sample();
        let at_slab = Vec2::new(100.0, 100.1);
        assert!(colliders.overlaps(at_slab, WALKER, GateState::Shut));
        assert!(!colliders.overlaps(at_slab, WALKER, GateState::Open));
        let out = colliders.push_out(at_slab, WALKER, GateState::Shut);
        assert!(!colliders.overlaps(out, WALKER, GateState::Shut));
        assert_eq!(
            colliders.push_out(at_slab, WALKER, GateState::Open),
            at_slab
        );
    }

    #[test]
    fn a_walker_slides_along_a_wall_and_never_goes_through_at_running_speed() {
        let colliders = sample();
        let step = 5.0 / 60.0;
        // Straight at a solid's middle, then at an angle, from every side, at the run speed: it
        // is never inside one. A run at an angle slides round the corner and goes on, a straight
        // run stops against the solid.
        for (start, heading, stops) in [
            (Vec2::new(80.0, 70.0), Vec2::new(0.0, -1.0), true),
            (Vec2::new(80.0, 50.0), Vec2::new(0.0, 1.0), true),
            (Vec2::new(95.0, 60.0), Vec2::new(-1.0, 0.0), true),
            (
                Vec2::new(70.0, 70.0),
                Vec2::new(1.0, -1.0).normalize(),
                false,
            ),
            (Vec2::new(40.0, 40.0), Vec2::new(1.0, 1.0).normalize(), true),
            (Vec2::new(60.0, 50.0), Vec2::new(-1.0, 0.0), true),
        ] {
            let mut at = start;
            for _ in 0..600 {
                at = colliders.push_out(at + heading * step, WALKER, GateState::Shut);
                assert!(
                    !colliders.overlaps(at, WALKER, GateState::Shut),
                    "inside at {at}"
                );
            }
            if stops {
                assert!((at - start).dot(heading) < 40.0, "ran through from {start}");
            }
        }
        // Into the box's south face (z = 61) at an angle: the part of the move along the face is
        // kept. It reaches the face after 62 steps, at x = 79.65, and slides east along it.
        let mut at = Vec2::new(76.0, 65.0);
        for _ in 0..110 {
            at = colliders.push_out(
                at + Vec2::new(1.0, -1.0).normalize() * step,
                WALKER,
                GateState::Open,
            );
        }
        assert!(at.x > 81.0, "slid along the face: {at}");
        assert!(
            (at.y - (61.0 + WALKER)).abs() < 1e-3,
            "and stayed against it, outside: {at}"
        );
    }

    #[test]
    fn the_index_finds_what_testing_every_solid_finds() {
        let mut circles = Vec::new();
        let mut boxes = Vec::new();
        for k in 0..400 {
            let (x, z) = ((k * 37 % 470) as f32 + 5.0, (k * 91 % 390) as f32 + 5.0);
            if k % 3 == 0 {
                boxes.push(wall(x, z, 1.5 + (k % 4) as f32, 0.6, k as f32 * 0.37));
            } else {
                circles.push(tree(x, z, 0.4 + (k % 5) as f32 * 0.5));
            }
        }
        let colliders = Colliders::new(circles, boxes, slab());
        for k in 0..4000 {
            let at = Vec2::new(
                (k * 53 % 4790) as f32 / 10.0 + 0.2,
                (k * 71 % 3990) as f32 / 10.0 + 0.1,
            );
            let radius = [0.35, 0.6, 0.7][k % 3];
            let brute = colliders.circles().iter().any(|c| c.overlaps(at, radius))
                || colliders.boxes().iter().any(|b| b.overlaps(at, radius))
                || colliders.slab().overlaps(at, radius);
            assert_eq!(
                colliders.overlaps(at, radius, GateState::Shut),
                brute,
                "{at}"
            );
        }
    }

    #[test]
    fn solids_at_the_edge_of_the_world_are_indexed() {
        let colliders = Colliders::new(
            vec![tree(0.0, 0.0, 1.0), tree(480.0, 400.0, 1.0)],
            vec![
                wall(-1.0, 200.0, 2.0, 2.0, 0.0),
                wall(481.0, 200.0, 2.0, 2.0, 0.0),
            ],
            slab(),
        );
        for at in [
            Vec2::new(0.2, 0.2),
            Vec2::new(479.9, 399.9),
            Vec2::new(0.5, 200.0),
            Vec2::new(479.5, 200.0),
        ] {
            assert!(colliders.overlaps(at, WALKER, GateState::Open), "{at}");
        }
    }
}
