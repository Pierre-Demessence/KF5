//! Signed distances to the shapes the screens draw, in pixels and negative inside, and the
//! coverage that turns a distance into an alpha: a round or slanted edge is then smooth (an alpha
//! that falls over one pixel), never a hard step.

use glam::Vec2;

/// The share of a pixel that lies inside a shape, from the signed distance `d` (in pixels) of the
/// pixel's centre to the shape's edge: 1 half a pixel or more inside, 0 half a pixel or more
/// outside, a straight ramp between (a box filter across a straight edge).
pub fn coverage(d: f32) -> f32 {
    (0.5 - d).clamp(0.0, 1.0)
}

/// 0 below `lo`, 1 above `hi`, and an S-shaped ramp between.
pub fn smoothstep(lo: f32, hi: f32, x: f32) -> f32 {
    let t = ((x - lo) / (hi - lo)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The signed distance from `p` to a box of half sizes `half` round `centre`, its corners rounded
/// by `radius` (at most the smaller half size).
pub fn sd_box(p: Vec2, centre: Vec2, half: Vec2, radius: f32) -> f32 {
    let radius = radius.min(half.x).min(half.y);
    let q = (p - centre).abs() - half + Vec2::splat(radius);
    q.max(Vec2::ZERO).length() + q.x.max(q.y).min(0.0) - radius
}

/// The signed distance to an axis-aligned ellipse of `radii` at the origin (the first-order
/// estimate `k0 (k0 - 1) / k1`: exact on the axes and within a few percent of the true distance
/// near the edge of the ellipses the HUD uses, which is all a one pixel edge needs).
pub fn sd_ellipse(p: Vec2, radii: Vec2) -> f32 {
    let k0 = (p / radii).length();
    let k1 = (p / (radii * radii)).length();
    if k1 == 0.0 {
        // The centre: the nearest edge is the smaller radius away.
        return -radii.min_element();
    }
    k0 * (k0 - 1.0) / k1
}

/// The signed distance to the convex polygon whose corners are `corners`, in either winding: the
/// largest signed distance to the lines of its sides. Exact inside and along a side, and a little
/// short beside a corner outside, which only rounds that corner by a fraction of a pixel.
pub fn sd_convex(p: Vec2, corners: &[Vec2]) -> f32 {
    let centre = corners.iter().copied().sum::<Vec2>() / corners.len() as f32;
    let mut worst = f32::NEG_INFINITY;
    for (i, &from) in corners.iter().enumerate() {
        let to = corners[(i + 1) % corners.len()];
        let side = (to - from).normalize_or_zero();
        let mut outward = Vec2::new(side.y, -side.x);
        if outward.dot(centre - from) > 0.0 {
            outward = -outward;
        }
        worst = worst.max(outward.dot(p - from));
    }
    worst
}

/// The union of two shapes with the crease between them rounded off over about `k` pixels (the
/// polynomial smooth minimum): never above the plain union, and equal to it where the shapes are
/// more than `k` apart.
pub fn smooth_union(a: f32, b: f32, k: f32) -> f32 {
    let h = (0.5 + 0.5 * (b - a) / k).clamp(0.0, 1.0);
    b + (a - b) * h - k * h * (1.0 - h)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORIGIN: Vec2 = Vec2::ZERO;

    #[test]
    fn coverage_is_a_one_pixel_ramp_across_the_edge() {
        assert_eq!(coverage(-3.0), 1.0);
        assert_eq!(coverage(-0.5), 1.0);
        assert_eq!(coverage(0.0), 0.5);
        assert_eq!(coverage(0.25), 0.25);
        assert_eq!(coverage(0.5), 0.0);
        assert_eq!(coverage(9.0), 0.0);
    }

    #[test]
    fn a_smoothstep_is_flat_at_both_ends_and_half_way_in_the_middle() {
        assert_eq!(smoothstep(1.0, 3.0, 0.0), 0.0);
        assert_eq!(smoothstep(1.0, 3.0, 1.0), 0.0);
        assert_eq!(smoothstep(1.0, 3.0, 2.0), 0.5);
        assert_eq!(smoothstep(1.0, 3.0, 3.0), 1.0);
        assert_eq!(smoothstep(1.0, 3.0, 9.0), 1.0);
    }

    #[test]
    fn a_box_has_exact_distances_on_its_sides_and_round_corners() {
        let half = Vec2::new(10.0, 4.0);
        assert_eq!(sd_box(Vec2::new(0.0, 0.0), ORIGIN, half, 0.0), -4.0);
        assert_eq!(sd_box(Vec2::new(10.0, 0.0), ORIGIN, half, 0.0), 0.0);
        assert_eq!(sd_box(Vec2::new(13.0, 0.0), ORIGIN, half, 0.0), 3.0);
        assert_eq!(sd_box(Vec2::new(0.0, -7.0), ORIGIN, half, 0.0), 3.0);
        // The corner of a square box is its diagonal away; rounded, it is nearer by the rounding.
        let corner = Vec2::new(13.0, 8.0);
        assert!((sd_box(corner, ORIGIN, half, 0.0) - 5.0).abs() < 1e-6);
        let rounded = sd_box(corner, ORIGIN, half, 2.0);
        assert!(rounded > 5.0, "{rounded}");
        // A radius larger than the box's half height is held to it.
        assert_eq!(
            sd_box(Vec2::new(0.0, 0.0), ORIGIN, half, 99.0),
            sd_box(Vec2::new(0.0, 0.0), ORIGIN, half, 4.0)
        );
    }

    #[test]
    fn an_ellipse_has_exact_distances_on_its_axes() {
        let radii = Vec2::new(20.0, 10.0);
        for (p, want) in [
            (Vec2::new(20.0, 0.0), 0.0),
            (Vec2::new(0.0, -10.0), 0.0),
            (Vec2::new(23.0, 0.0), 3.0),
            (Vec2::new(0.0, 14.0), 4.0),
            (Vec2::new(17.0, 0.0), -3.0),
        ] {
            let d = sd_ellipse(p, radii);
            assert!((d - want).abs() < 1e-4, "{p:?}: {d}, want {want}");
        }
        assert_eq!(sd_ellipse(ORIGIN, radii), -10.0);
    }

    #[test]
    fn an_ellipse_is_inside_and_outside_where_it_should_be_off_its_axes() {
        let radii = Vec2::new(20.0, 10.0);
        // (14.14, 7.07) is on the curve (0.5 + 0.5 = 1 in the normalised square).
        let on = Vec2::new(14.142, 7.071);
        assert!(sd_ellipse(on, radii).abs() < 0.05);
        assert!(sd_ellipse(on * 0.8, radii) < -1.0);
        assert!(sd_ellipse(on * 1.2, radii) > 1.0);
    }

    #[test]
    fn a_convex_polygon_has_the_distance_to_its_nearest_side_inside() {
        // A square 10 wide whose corners are given clockwise, then the other way.
        let square = [
            Vec2::new(0.0, 0.0),
            Vec2::new(10.0, 0.0),
            Vec2::new(10.0, 10.0),
            Vec2::new(0.0, 10.0),
        ];
        let mut backwards = square;
        backwards.reverse();
        for corners in [square, backwards] {
            assert_eq!(sd_convex(Vec2::new(5.0, 5.0), &corners), -5.0);
            assert_eq!(sd_convex(Vec2::new(2.0, 5.0), &corners), -2.0);
            assert_eq!(sd_convex(Vec2::new(10.0, 5.0), &corners), 0.0);
            assert_eq!(sd_convex(Vec2::new(14.0, 5.0), &corners), 4.0);
            assert_eq!(sd_convex(Vec2::new(5.0, -3.0), &corners), 3.0);
        }
    }

    #[test]
    fn a_slanted_side_of_a_polygon_is_measured_square_to_it() {
        // A right triangle: its hypotenuse from (10, 0) to (0, 10) lies on x + y = 10.
        let triangle = [
            Vec2::new(0.0, 0.0),
            Vec2::new(10.0, 0.0),
            Vec2::new(0.0, 10.0),
        ];
        let d = sd_convex(Vec2::new(8.0, 8.0), &triangle);
        assert!((d - 6.0 / 2f32.sqrt()).abs() < 1e-5, "{d}");
    }

    #[test]
    fn a_smooth_union_is_the_union_far_apart_and_rounds_the_crease_near() {
        assert_eq!(smooth_union(-5.0, 9.0, 2.0), -5.0);
        assert_eq!(smooth_union(9.0, -5.0, 2.0), -5.0);
        let joined = smooth_union(0.5, 0.5, 2.0);
        assert!(joined < 0.5, "two equal distances lose k / 4: {joined}");
        assert!((joined - 0.0).abs() < 1e-6);
        for (a, b) in [(0.3, 1.1), (-0.2, 0.4), (1.5, 1.4)] {
            assert!(smooth_union(a, b, 2.0) <= f32::min(a, b) + 1e-6);
        }
    }
}
