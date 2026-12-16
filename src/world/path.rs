//! The authored centreline of the level: the way from the wake-up to the gate, a smooth curve of
//! exactly [`LEN`] metres through hand-written control points, sampled every metre.
//!
//! Everything else in the level is placed by a distance along this line (`s`, in metres from the
//! wake-up) and a side offset from it, so the curve is the level's spine: the terrain carves its
//! corridor along it, the props and spawn markers stand at distances of it, and the atmosphere is a
//! function of it. It is built only from `+ - * /` and `sqrt`, which every machine rounds the same
//! way, so it is the same curve everywhere (see `docs/technical/world.md`).

use glam::Vec2;

/// The length of the path in metres: the wake-up is at `s = 0` and the gate's doorway at `s = LEN`.
pub const LEN: f32 = 330.0;

/// How many one-metre steps the path has.
const STEPS: usize = LEN as usize;

/// Hand-written control points `(x, z)` in metres. The curve passes through them (a uniform
/// Catmull-Rom spline) and is cut at [`LEN`] metres of arc, so the last points only shape the
/// final heading and the stub behind the gate. The first three lie on one line running north, so
/// the wake-up looks exactly north (yaw 0) and the ravine starts straight.
const CONTROL: &[[f64; 2]] = &[
    [255.0, 325.0],
    [255.0, 300.0],
    [255.0, 275.0],
    [260.0, 250.0],
    [266.0, 226.0],
    [262.0, 205.0],
    [245.0, 193.0],
    [222.0, 191.0],
    [203.0, 183.0],
    [194.0, 163.0],
    [195.0, 141.0],
    [210.0, 124.0],
    [240.0, 120.0],
    [275.0, 121.0],
    [310.0, 122.0],
    [345.0, 122.0],
];

/// Samples of the dense polyline per control segment, before it is resampled every metre.
const DENSE_PER_SEGMENT: usize = 64;

/// Every how many vertices the coarse level of [`Path::project`] has one.
const COARSE: usize = 16;

/// A place on the path: where it is, which way it runs and the matching yaw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PathPoint {
    /// The position on the ground, in metres (x east, z south).
    pub position: Vec2,
    /// The unit direction of travel.
    pub forward: Vec2,
    /// [`yaw_of`] `forward`: 0 looks north and grows clockwise.
    pub yaw: f32,
}

impl PathPoint {
    /// The unit vector to the right of the direction of travel (east when the path runs north).
    pub fn right(&self) -> Vec2 {
        right_of(self.forward)
    }

    /// The point `lateral` metres to the right of this one (negative: to the left).
    pub fn offset(&self, lateral: f32) -> Vec2 {
        self.position + self.right() * lateral
    }

    /// The frame that has this point as its origin and the direction of travel as its forward.
    pub fn frame(&self) -> Frame {
        Frame {
            origin: self.position,
            forward: self.forward,
        }
    }
}

/// A place and a direction on the ground, and the coordinates they give: `u` metres along the
/// forward direction and `v` metres to its right. Authored things are written in the frame of
/// the place they belong to, so that no angle is needed to turn them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub origin: Vec2,
    /// The unit direction of `u`.
    pub forward: Vec2,
}

impl Frame {
    /// The unit direction of `v`: to the right of `forward`.
    pub fn right(&self) -> Vec2 {
        right_of(self.forward)
    }

    /// The point `u` metres along `forward` and `v` metres to its right.
    pub fn to_world(&self, u: f32, v: f32) -> Vec2 {
        self.origin + self.forward * u + self.right() * v
    }

    /// The `(u, v)` of a point in the world.
    pub fn to_local(&self, p: Vec2) -> (f32, f32) {
        let d = p - self.origin;
        (d.dot(self.forward), d.dot(self.right()))
    }
}

/// Where a point lies relative to the path: see [`Path::project`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Projection {
    /// The distance along the path of the nearest point, from 0 to [`LEN`].
    pub s: f32,
    /// The nearest point on the path.
    pub nearest: Vec2,
    /// The signed offset across the path at the nearest point: positive to the right of the
    /// direction of travel. Past an end of the path it is the part of the offset across the path,
    /// not the whole distance.
    pub lateral: f32,
    /// The distance to the nearest point, never negative.
    pub distance: f32,
}

/// The centreline, sampled at every metre: `points()[k]` is the point at `s = k`.
#[derive(Clone, Debug, PartialEq)]
pub struct Path {
    points: Vec<Vec2>,
    forwards: Vec<Vec2>,
    /// The vertex numbers of the coarse level of [`Path::project`].
    coarse: Vec<usize>,
}

impl Path {
    /// Builds the authored path.
    pub fn build() -> Path {
        let dense = dense_polyline();
        let points = resample(&dense);
        assert_eq!(points.len(), STEPS + 1, "the control points are too short");
        let forwards = (0..=STEPS)
            .map(|k| {
                let (a, b) = (points[k.saturating_sub(1)], points[(k + 1).min(STEPS)]);
                (b - a).normalize()
            })
            .collect();
        let mut coarse: Vec<usize> = (0..=STEPS).step_by(COARSE).collect();
        if coarse.last() != Some(&STEPS) {
            coarse.push(STEPS);
        }
        Path {
            points,
            forwards,
            coarse,
        }
    }

    /// The length in metres: [`LEN`].
    pub fn len(&self) -> f32 {
        LEN
    }

    /// Always false: a path has a start and an end.
    pub fn is_empty(&self) -> bool {
        false
    }

    /// The sampled points, one per metre from `s = 0` to `s = LEN`.
    pub fn points(&self) -> &[Vec2] {
        &self.points
    }

    /// The place at distance `s` (held between 0 and [`LEN`]): the position on the line between
    /// the two metre points around it, and the direction of travel.
    pub fn at(&self, s: f32) -> PathPoint {
        let s = s.clamp(0.0, LEN);
        let i = (s.floor() as usize).min(STEPS - 1);
        let t = s - i as f32;
        let position = self.points[i].lerp(self.points[i + 1], t);
        let forward = self.forwards[i].lerp(self.forwards[i + 1], t).normalize();
        PathPoint {
            position,
            forward,
            yaw: yaw_of(forward),
        }
    }

    /// The nearest point of the path to `(x, z)`. It is exact: a coarse level of every
    /// [`COARSE`]th vertex picks the few stretches that can hold the nearest point and the fine
    /// level tests every segment of those, so a call costs about a hundred distance tests whatever
    /// the point's distance. Ties go to the smaller `s`.
    pub fn project(&self, x: f32, z: f32) -> Projection {
        let p = Vec2::new(x, z);
        let coarse_d2: Vec<f32> = self
            .coarse
            .iter()
            .map(|&c| (p - self.points[c]).length_squared())
            .collect();
        let nearest_coarse = coarse_d2.iter().copied().fold(f32::INFINITY, f32::min);
        // A vertex of the nearest segment lies within half a metre of the nearest point and
        // within COARSE / 2 vertices (so as many metres) of some coarse vertex: that one is within
        // `nearest_coarse.sqrt() + 9` of `p`.
        let reach = nearest_coarse.sqrt() + (COARSE / 2) as f32 + 1.0;
        let reach2 = reach * reach;
        let mut best = (f32::INFINITY, 0usize, 0.0f32);
        for (&c, &d2) in self.coarse.iter().zip(&coarse_d2) {
            if d2 > reach2 {
                continue;
            }
            let first = c.saturating_sub(COARSE / 2 + 1);
            let end = (c + COARSE / 2 + 1).min(STEPS);
            for i in first..end {
                let (on, t) = nearest_on_segment(p, self.points[i], self.points[i + 1]);
                let d2 = (p - on).length_squared();
                if d2 < best.0 || (d2 == best.0 && i < best.1) {
                    best = (d2, i, t);
                }
            }
        }
        let (d2, i, t) = best;
        let nearest = self.points[i].lerp(self.points[i + 1], t);
        let forward = self.forwards[i].lerp(self.forwards[i + 1], t).normalize();
        Projection {
            s: i as f32 + t,
            nearest,
            lateral: (p - nearest).dot(right_of(forward)),
            distance: d2.sqrt(),
        }
    }
}

/// The point of the segment from `a` to `b` that is nearest to `p`, and how far along the segment it
/// is, from 0 at `a` to 1 at `b`. A segment of no length is its one point.
pub(crate) fn nearest_on_segment(p: Vec2, a: Vec2, b: Vec2) -> (Vec2, f32) {
    let ab = b - a;
    let length_squared = ab.length_squared();
    let t = if length_squared > 0.0 {
        ((p - a).dot(ab) / length_squared).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (a + ab * t, t)
}

/// The unit vector to the right of `forward` (east of north).
pub fn right_of(forward: Vec2) -> Vec2 {
    Vec2::new(-forward.y, forward.x)
}

/// The yaw of a direction on the ground: 0 faces north (-z), a quarter turn clockwise (east, +x)
/// is PI / 2, south is PI and west is -PI / 2. Made of `+ - * /` only, so that a yaw stored in the
/// level is the same on every machine.
pub fn yaw_of(forward: Vec2) -> f32 {
    atan2(forward.x, -forward.y)
}

/// The unit direction a yaw faces: the inverse of [`yaw_of`], within 1e-6 of the true direction
/// for a yaw up to two turns from zero. The error grows with the size of the angle, so a yaw of
/// many turns is not for this.
pub fn forward_of(yaw: f32) -> Vec2 {
    let (sin, cos) = sin_cos(yaw);
    Vec2::new(sin, -cos)
}

/// The sine and cosine of an angle in radians, within 1e-6 up to two turns from zero, made of
/// `+ - * /` only so that a box turned to a yaw has the same axes on every machine.
fn sin_cos(angle: f32) -> (f32, f32) {
    use std::f32::consts::FRAC_PI_2;
    // A quarter turn in two parts, so that the reduced angle keeps its digits.
    const QUARTER_HIGH: f32 = 1.570_796_4;
    const QUARTER_LOW: f32 = -4.371_139e-8;
    let quarters = (angle / FRAC_PI_2 + 0.5).floor();
    let r = (angle - quarters * QUARTER_HIGH) - quarters * QUARTER_LOW;
    let s = r * r;
    let sin =
        r * (1.0 + s * (-1.0 / 6.0 + s * (1.0 / 120.0 + s * (-1.0 / 5040.0 + s / 362_880.0))));
    let cos = 1.0
        + s * (-0.5
            + s * (1.0 / 24.0 + s * (-1.0 / 720.0 + s * (1.0 / 40_320.0 - s / 3_628_800.0))));
    match (quarters as i64).rem_euclid(4) {
        0 => (sin, cos),
        1 => (cos, -sin),
        2 => (-sin, -cos),
        _ => (-cos, sin),
    }
}

/// The angle of the vector `(x, y)` from the positive x axis, from -PI to PI, within 1e-6.
fn atan2(y: f32, x: f32) -> f32 {
    use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};
    let (ax, ay) = (x.abs(), y.abs());
    if ax == 0.0 && ay == 0.0 {
        return 0.0;
    }
    let (small, large) = if ay <= ax { (ay, ax) } else { (ax, ay) };
    let ratio = small / large;
    // atan(a) = PI / 4 + atan((a - 1) / (a + 1)) keeps the series' argument under tan(PI / 8).
    let (base, a) = if ratio > 0.414_213_57 {
        (FRAC_PI_4, (ratio - 1.0) / (ratio + 1.0))
    } else {
        (0.0, ratio)
    };
    let s = a * a;
    let series = 1.0
        + s * (-1.0 / 3.0
            + s * (1.0 / 5.0 + s * (-1.0 / 7.0 + s * (1.0 / 9.0 + s * (-1.0 / 11.0 + s / 13.0)))));
    let mut angle = base + a * series;
    if ay > ax {
        angle = FRAC_PI_2 - angle;
    }
    if x < 0.0 {
        angle = PI - angle;
    }
    if y < 0.0 {
        angle = -angle;
    }
    angle
}

/// The Catmull-Rom spline through [`CONTROL`], sampled finely, with a mirrored point beyond each
/// end so that the curve leaves the first point along the first segment.
fn dense_polyline() -> Vec<[f64; 2]> {
    let n = CONTROL.len();
    let mirror = |a: [f64; 2], b: [f64; 2]| [2.0 * a[0] - b[0], 2.0 * a[1] - b[1]];
    let at = |i: isize| -> [f64; 2] {
        if i < 0 {
            mirror(CONTROL[0], CONTROL[1])
        } else if i as usize >= n {
            mirror(CONTROL[n - 1], CONTROL[n - 2])
        } else {
            CONTROL[i as usize]
        }
    };
    let mut dense = Vec::with_capacity((n - 1) * DENSE_PER_SEGMENT + 1);
    for i in 0..n as isize - 1 {
        let (p0, p1, p2, p3) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        for step in 0..DENSE_PER_SEGMENT {
            dense.push(catmull_rom(
                p0,
                p1,
                p2,
                p3,
                step as f64 / DENSE_PER_SEGMENT as f64,
            ));
        }
    }
    dense.push(CONTROL[n - 1]);
    dense
}

fn catmull_rom(p0: [f64; 2], p1: [f64; 2], p2: [f64; 2], p3: [f64; 2], t: f64) -> [f64; 2] {
    let (t2, t3) = (t * t, t * t * t);
    let axis = |a: f64, b: f64, c: f64, d: f64| {
        0.5 * (2.0 * b
            + (-a + c) * t
            + (2.0 * a - 5.0 * b + 4.0 * c - d) * t2
            + (-a + 3.0 * b - 3.0 * c + d) * t3)
    };
    [
        axis(p0[0], p1[0], p2[0], p3[0]),
        axis(p0[1], p1[1], p2[1], p3[1]),
    ]
}

/// Walks along the polyline and drops a point at every whole metre of arc, as many as the
/// polyline's length allows (`STEPS + 1` or more).
fn resample(dense: &[[f64; 2]]) -> Vec<Vec2> {
    let mut out = vec![Vec2::new(dense[0][0] as f32, dense[0][1] as f32)];
    let (mut done, mut next) = (0.0f64, 1.0f64);
    for pair in dense.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
        let length = (dx * dx + dz * dz).sqrt();
        while done + length >= next && out.len() <= STEPS {
            let t = (next - done) / length;
            out.push(Vec2::new(
                (a[0] + (b[0] - a[0]) * t) as f32,
                (a[1] + (b[1] - a[1]) * t) as f32,
            ));
            next += 1.0;
        }
        done += length;
    }
    out
}

#[cfg(test)]
pub(crate) fn built() -> &'static Path {
    static PATH: std::sync::OnceLock<Path> = std::sync::OnceLock::new();
    PATH.get_or_init(Path::build)
}

#[cfg(test)]
mod tests {
    use std::f32::consts::{FRAC_PI_2, PI};

    use super::*;

    #[test]
    fn the_path_is_330_metres_long_and_starts_at_the_wake_up_facing_north() {
        let path = built();
        assert_eq!(path.len(), 330.0);
        assert_eq!(path.points().len(), 331);
        let start = path.at(0.0);
        assert_eq!(start.position, Vec2::new(255.0, 325.0));
        assert_eq!(
            start.forward,
            Vec2::new(0.0, -1.0),
            "the first stretch is straight"
        );
        assert_eq!(start.yaw, 0.0, "yaw 0 looks north");
    }

    #[test]
    fn the_points_are_a_metre_apart_and_the_curve_bends_gently() {
        let path = built();
        for pair in path.points().windows(2) {
            let step = (pair[1] - pair[0]).length();
            assert!((step - 1.0).abs() < 0.01, "a step of {step} m");
        }
        // A bend that turns the heading by more than 3.5 degrees in a metre has a radius under
        // 16 m: tighter than the banks the terrain builds beside it allow.
        for k in 1..330 {
            let (a, b) = (path.forwards[k - 1], path.forwards[k + 1]);
            let turn = a.dot(b).clamp(-1.0, 1.0).acos().to_degrees() / 2.0;
            assert!(turn < 3.5, "the heading turns {turn} degrees at {k} m");
        }
    }

    #[test]
    fn at_gives_the_metre_points_and_the_direction_of_travel() {
        let path = built();
        for k in [0usize, 1, 57, 165, 329, 330] {
            let point = path.at(k as f32);
            assert_eq!(point.position, path.points()[k], "{k}");
            assert!((point.forward.length() - 1.0).abs() < 1e-5);
            assert!((point.right().dot(point.forward)).abs() < 1e-6);
        }
        let middle = path.at(10.5);
        assert!((middle.position - (path.points()[10] + path.points()[11]) / 2.0).length() < 1e-5);
        assert_eq!(path.at(-5.0), path.at(0.0), "s is held at the start");
        assert_eq!(path.at(900.0), path.at(330.0), "s is held at the end");
    }

    #[test]
    fn the_right_of_a_path_running_north_is_east() {
        let point = built().at(10.0);
        assert_eq!(point.right(), Vec2::new(1.0, 0.0));
        assert_eq!(point.offset(3.0), point.position + Vec2::new(3.0, 0.0));
    }

    /// A deterministic spread of points over and around the level.
    fn probes() -> Vec<Vec2> {
        let mut probes = Vec::new();
        for i in 0..70 {
            for j in 0..60 {
                let x = 40.0 + i as f32 * 6.9 + (j % 5) as f32 * 0.37;
                let z = 30.0 + j as f32 * 6.1 + (i % 7) as f32 * 0.41;
                probes.push(Vec2::new(x, z));
            }
        }
        probes.extend([
            Vec2::new(255.0, 340.0),
            Vec2::new(0.0, 0.0),
            Vec2::new(480.0, 400.0),
        ]);
        probes
    }

    /// The nearest point by testing every segment.
    fn brute_force(path: &Path, p: Vec2) -> (f32, f32) {
        let mut best = (f32::INFINITY, 0.0);
        for i in 0..330 {
            let (on, t) = nearest_on_segment(p, path.points[i], path.points[i + 1]);
            let d = (p - on).length();
            if d < best.0 {
                best = (d, i as f32 + t);
            }
        }
        best
    }

    #[test]
    fn project_finds_the_nearest_point_exactly() {
        let path = built();
        for p in probes() {
            let got = path.project(p.x, p.y);
            let (distance, _) = brute_force(path, p);
            assert!(
                (got.distance - distance).abs() < 1e-3,
                "{p}: {} against {distance}",
                got.distance
            );
            assert!((got.nearest - p).length() - got.distance < 1e-3);
            assert!(got.lateral.abs() <= got.distance + 1e-3);
        }
    }

    #[test]
    fn project_of_a_point_on_the_path_gives_its_s_and_no_distance() {
        let path = built();
        for s in [0.0, 12.5, 100.0, 164.25, 250.0, 330.0] {
            let at = path.at(s);
            let got = path.project(at.position.x, at.position.y);
            assert!((got.s - s).abs() < 1e-3, "{s}: {}", got.s);
            assert!(got.distance < 1e-3 && got.lateral.abs() < 1e-3);
        }
    }

    #[test]
    fn lateral_is_positive_to_the_right_of_the_direction_of_travel() {
        let path = built();
        let at = path.at(10.0);
        let right = path.project(at.position.x + 3.0, at.position.y);
        assert!(
            (right.lateral - 3.0).abs() < 1e-3,
            "east of a path running north"
        );
        let left = path.project(at.position.x - 2.0, at.position.y);
        assert!((left.lateral + 2.0).abs() < 1e-3);
        assert!((left.distance - 2.0).abs() < 1e-3);
    }

    #[test]
    fn beyond_the_ends_the_nearest_point_is_the_end() {
        let path = built();
        let behind = path.project(255.0, 340.0);
        assert_eq!((behind.s, behind.nearest), (0.0, path.at(0.0).position));
        assert!((behind.distance - 15.0).abs() < 1e-3 && behind.lateral == 0.0);
        let end = path.at(330.0);
        let past = end.position + end.forward * 12.0;
        let got = path.project(past.x, past.y);
        assert_eq!(got.s, 330.0);
        assert!((got.distance - 12.0).abs() < 1e-3);
    }

    /// How far apart two angles are, in f64, wrapped into -PI..PI so that the two ends of a turn
    /// compare as neighbours.
    fn angle_between(a: f64, b: f64) -> f64 {
        use std::f64::consts::{PI, TAU};
        (a - b + PI).rem_euclid(TAU) - PI
    }

    #[test]
    fn yaw_of_names_the_compass_points() {
        assert_eq!(yaw_of(Vec2::new(0.0, -1.0)), 0.0);
        assert!((yaw_of(Vec2::new(1.0, 0.0)) - FRAC_PI_2).abs() < 1e-6);
        assert!((yaw_of(Vec2::new(0.0, 1.0)) - PI).abs() < 1e-6);
        assert!((yaw_of(Vec2::new(-1.0, 0.0)) + FRAC_PI_2).abs() < 1e-6);
        assert_eq!(forward_of(0.0), Vec2::new(0.0, -1.0), "north is -z");
    }

    /// The "within 1e-6" of the docs, against the true angle (f64, from the very same f32 inputs)
    /// and not against the standard library's f32 functions, whose own rounding would hide part of
    /// it. The worst error measured is 3.4e-7, which leaves the bound a margin.
    #[test]
    fn yaw_of_is_within_1e_6_of_the_true_angle_all_around() {
        const SWEEP: usize = 200_000;
        let mut worst = 0.0f64;
        for k in 0..SWEEP {
            let angle = k as f64 * (std::f64::consts::TAU / SWEEP as f64);
            // Lengths from a quarter up to 9 m, since only the ratio of the two parts counts.
            let length = 0.25 + (k % 13) as f64 * 0.7;
            let direction = Vec2::new(
                (angle.sin() * length) as f32,
                (-angle.cos() * length) as f32,
            );
            let truth = (direction.x as f64).atan2(-(direction.y as f64));
            let error = angle_between(yaw_of(direction) as f64, truth).abs();
            worst = worst.max(error);
        }
        assert!(worst < 1e-6, "the worst error is {worst}");
    }

    /// The same, for the unit direction of a yaw, over two turns each way: more than any yaw the
    /// level stores (they come from `yaw_of`, within one half turn of zero) needs.
    #[test]
    fn forward_of_is_within_1e_6_of_the_true_direction_over_two_turns() {
        let mut worst = 0.0f64;
        for k in -200_000..=200_000 {
            let yaw = k as f32 * 6.3e-5;
            let (sin, cos) = (f64::from(yaw).sin(), f64::from(yaw).cos());
            let got = forward_of(yaw);
            worst = worst
                .max((f64::from(got.x) - sin).abs())
                .max((f64::from(got.y) + cos).abs());
        }
        assert!(worst < 1e-6, "the worst error is {worst}");
    }

    #[test]
    fn forward_of_inverts_yaw_of() {
        let mut worst = 0.0f64;
        for k in 0..3600 {
            let yaw = (k as f32 * 0.1 - 180.0).to_radians();
            let back = yaw_of(forward_of(yaw));
            worst = worst.max(angle_between(f64::from(back), f64::from(yaw)).abs());
        }
        assert!(worst < 1e-6, "the worst turn is {worst}");
    }

    /// The compass of the level is these numbers on every machine: a change of the polynomials,
    /// of the reduction or of the order of an operation moves a bit here.
    #[test]
    fn yaw_of_of_fixed_directions_is_pinned_to_the_last_bit() {
        for (direction, bits) in [
            (Vec2::new(0.6, -0.8), 0x3f24_bc7d),
            (Vec2::new(-0.28, 0.96), 0xc036_e62c),
            (Vec2::new(1.0, 0.0), 0x3fc9_0fdb),
            (Vec2::new(0.0, 1.0), 0x4049_0fdb),
            (Vec2::new(-1.0, 0.0), 0xbfc9_0fdb),
            (Vec2::new(0.0, -1.0), 0x0000_0000),
            (Vec2::new(0.5, 0.5), 0x4016_cbe4),
            (Vec2::new(-3.0, -0.25), 0xbfbe_6b7c),
        ] {
            let got = yaw_of(direction).to_bits();
            assert_eq!(got, bits, "{direction}: {got:#010x}");
        }
    }

    #[test]
    fn forward_of_fixed_yaws_is_pinned_to_the_last_bit() {
        for (yaw, x_bits, y_bits) in [
            (0.0, 0x0000_0000, 0xbf80_0000),
            (0.5, 0x3ef5_7744, 0xbf60_a940),
            (1.0, 0x3f57_6aa4, 0xbf0a_5140),
            (2.5, 0x3f19_3579, 0x3f4d_17bf),
            (-3.0, 0xbe10_81c4, 0x3f7d_7026),
            (4.0, 0xbf41_bdd0, 0x3f27_552f),
            (6.25, 0xbd07_e6ee, 0xbf7f_dbeb),
            (10.0, 0xbf0b_44fb, 0x3f56_cd62),
            (-7.5, 0xbf70_20c3, 0xbeb1_7a33),
        ] {
            let got = forward_of(yaw);
            let got = (got.x.to_bits(), got.y.to_bits());
            assert_eq!(got, (x_bits, y_bits), "{yaw}: {got:#010x?}");
        }
    }
}
