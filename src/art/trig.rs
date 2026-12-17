//! The one exact trigonometry of the project: the yaw of a direction, the direction of a yaw and
//! the sine and cosine they stand on. `atan2`, `sin` and `cos` of the standard library differ in
//! their last bits between math libraries, so the level, whose bytes AC3 compares, and the meshes
//! turned to a yaw by `mesh.rs` use these instead. Each is made of `+ - * /` and `floor` only, and
//! is within 1e-6 of the true value over the range it documents; the tests hold both facts and pin
//! the bits at fixed inputs.
//!
//! A yaw is the direction something faces on the ground: 0 faces north (-z) and a quarter turn
//! clockwise (east, +x) is PI / 2.

use glam::Vec2;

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
/// `+ - * /` only so that a box or a mesh turned to a yaw has the same axes on every machine.
pub fn sin_cos(angle: f32) -> (f32, f32) {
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

#[cfg(test)]
mod tests {
    use std::f32::consts::{FRAC_PI_2, PI};

    use super::*;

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

    /// `sin_cos` is what meshes turn by: the direction of a yaw is `(sin, -cos)`, so the pair is
    /// held to the true values (f64) directly, on a sweep that is not a multiple of any step the
    /// other tests use, and each pair stays on the unit circle.
    #[test]
    fn sin_cos_is_within_1e_6_of_the_true_values_and_on_the_unit_circle() {
        let mut worst = 0.0f64;
        for k in -100_000..=100_000 {
            let angle = k as f32 * 1.234_5e-4;
            let (sin, cos) = sin_cos(angle);
            let (true_sin, true_cos) = (f64::from(angle).sin(), f64::from(angle).cos());
            worst = worst
                .max((f64::from(sin) - true_sin).abs())
                .max((f64::from(cos) - true_cos).abs());
            assert!((sin * sin + cos * cos - 1.0).abs() < 2e-6, "{angle}");
        }
        assert!(worst < 1e-6, "the worst error is {worst}");
        assert_eq!(sin_cos(0.0), (0.0, 1.0), "no turn is exactly no turn");
    }
}
