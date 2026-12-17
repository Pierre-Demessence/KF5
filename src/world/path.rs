//! The authored centreline of the level: the way from the wake-up to the gate, a smooth curve of
//! exactly [`LEN`] metres through hand-written control points, sampled every metre.
//!
//! Everything else in the level is placed by a distance along this line (`s`, in metres from the
//! wake-up) and a side offset from it, so the curve is the level's spine: the terrain carves its
//! corridor along it, the props and spawn markers stand at distances of it, and the atmosphere is a
//! function of it. It is built only from `+ - * /` and `sqrt`, which every machine rounds the same
//! way, so it is the same curve everywhere (see `docs/technical/world.md`).

use glam::Vec2;

use crate::art::trig::yaw_of;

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
        // 16.4 m: tighter than the banks the terrain builds beside it allow.
        for k in 1..330 {
            let (a, b) = (path.forwards[k - 1], path.forwards[k + 1]);
            let turn = a.dot(b).clamp(-1.0, 1.0).acos().to_degrees() / 2.0;
            assert!(turn < 3.5, "the heading turns {turn} degrees at {k} m");
        }
    }

    /// The tightest bend, as the circle through three points a metre apart, is the 17 m that
    /// `docs/technical/world.md` and `world/meshes.rs` give, at `s` = 187; the next is 18.7 m.
    #[test]
    fn the_tightest_bend_has_a_radius_of_17_metres_near_187() {
        let path = built();
        let radius_at = |k: usize| {
            let (a, b, c) = (path.points[k - 1], path.points[k], path.points[k + 1]);
            let sides = (b - a).length() * (c - b).length() * (a - c).length();
            sides / (2.0 * (b - a).perp_dot(c - a).abs())
        };
        let (radius, at) =
            (1..330)
                .map(|k| (radius_at(k), k))
                .fold((f32::INFINITY, 0), |least, next| {
                    if next.0 < least.0 { next } else { least }
                });
        assert!((16.5..17.5).contains(&radius), "{radius} m at s = {at}");
        assert!((185..=189).contains(&at), "at s = {at}");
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
}
