//! Where the picture is seen from, first person. Pure: no GPU.

use glam::camera::rh::proj::directx::perspective;
use glam::camera::rh::view::look_to_mat4;
use glam::{Mat4, Vec3};

use crate::world::views::View;

/// The vertical angle of view, in degrees, at every window shape: a wider window shows more to
/// the sides, never more up and down.
pub const FOV_Y_DEGREES: f32 = 65.0;
/// Nearest and farthest distance drawn, in metres.
pub const NEAR: f32 = 0.05;
pub const FAR: f32 = 300.0;

/// An eye with a direction, in metres (x east, y up, z south). Yaw 0 looks north and grows
/// clockwise seen from above (east is a quarter turn); pitch 0 is level and positive looks up.
/// Both are in radians.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub eye: Vec3,
    pub yaw: f32,
    pub pitch: f32,
}

impl From<View> for Camera {
    /// The camera of a named view of the level.
    fn from(view: View) -> Self {
        Camera {
            eye: view.eye,
            yaw: view.yaw,
            pitch: view.pitch,
        }
    }
}

impl Camera {
    /// The unit vector the camera looks along.
    pub fn direction(&self) -> Vec3 {
        Vec3::new(
            self.pitch.cos() * self.yaw.sin(),
            self.pitch.sin(),
            -self.pitch.cos() * self.yaw.cos(),
        )
    }

    /// World to clip space (depth 0 to 1, as wgpu wants) for a window of this aspect ratio: the
    /// window's, not the picture's, so the enlarged picture is not stretched by the rounding of
    /// the picture's width.
    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        self.view_proj_between(aspect, NEAR, FAR)
    }

    /// World to the camera's frame: x right, y up, the view toward -z.
    pub fn view(&self) -> Mat4 {
        look_to_mat4(self.eye, self.direction(), Vec3::Y)
    }

    /// [`Camera::view_proj`] with its own near and far planes: the view-model's covers only the
    /// arm's length in front of the eye, so its depth keeps its precision there.
    pub fn view_proj_between(&self, aspect: f32, near: f32, far: f32) -> Mat4 {
        perspective(FOV_Y_DEGREES.to_radians(), aspect, near, far) * self.view()
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::{FRAC_PI_2, PI};

    use super::*;

    fn close(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-5
    }

    fn at(eye: Vec3, yaw: f32, pitch: f32) -> Camera {
        Camera { eye, yaw, pitch }
    }

    /// The point `offset` from `camera`'s eye, in normalised device coordinates and depth.
    fn ndc(camera: &Camera, aspect: f32, offset: Vec3) -> (f32, f32, f32) {
        let clip = camera.view_proj(aspect) * (camera.eye + offset).extend(1.0);
        (clip.x / clip.w, clip.y / clip.w, clip.z / clip.w)
    }

    #[test]
    fn yaw_0_looks_north_and_grows_clockwise() {
        let level = |yaw| at(Vec3::ZERO, yaw, 0.0).direction();
        assert!(close(level(0.0), Vec3::new(0.0, 0.0, -1.0)), "north");
        assert!(close(level(FRAC_PI_2), Vec3::new(1.0, 0.0, 0.0)), "east");
        assert!(close(level(PI), Vec3::new(0.0, 0.0, 1.0)), "south");
        assert!(
            close(level(3.0 * FRAC_PI_2), Vec3::new(-1.0, 0.0, 0.0)),
            "west"
        );
    }

    #[test]
    fn pitch_up_looks_up_and_pitch_down_looks_down() {
        assert!(at(Vec3::ZERO, 0.0, 0.5).direction().y > 0.4);
        assert!(at(Vec3::ZERO, 0.0, -0.5).direction().y < -0.4);
        assert!(close(at(Vec3::ZERO, 0.0, FRAC_PI_2).direction(), Vec3::Y));
    }

    #[test]
    fn the_direction_is_a_unit_vector() {
        for (yaw, pitch) in [(0.0, 0.0), (1.0, 0.3), (-2.5, -1.2), (6.0, 1.5)] {
            let length = at(Vec3::ZERO, yaw, pitch).direction().length();
            assert!((length - 1.0).abs() < 1e-5, "{yaw} {pitch}");
        }
    }

    #[test]
    fn a_point_ahead_projects_to_the_centre_and_one_behind_does_not() {
        let camera = at(Vec3::new(5.0, 1.6, 5.0), FRAC_PI_2, 0.0);
        let (x, y, z) = ndc(&camera, 16.0 / 9.0, Vec3::new(5.0, 0.0, 0.0));
        assert!(x.abs() < 1e-5 && y.abs() < 1e-5 && (0.0..1.0).contains(&z));
        let behind =
            camera.view_proj(16.0 / 9.0) * (camera.eye + Vec3::new(-5.0, 0.0, 0.0)).extend(1.0);
        assert!(behind.w < 0.0);
    }

    #[test]
    fn yaw_turns_clockwise_so_a_point_to_the_south_of_an_east_facing_camera_is_on_the_right() {
        let camera = at(Vec3::ZERO, FRAC_PI_2, 0.0);
        let (x, ..) = ndc(&camera, 16.0 / 9.0, Vec3::new(5.0, 0.0, 1.0));
        assert!(x > 0.0);
        let (x, ..) = ndc(&camera, 16.0 / 9.0, Vec3::new(5.0, 0.0, -1.0));
        assert!(x < 0.0);
    }

    #[test]
    fn a_point_above_the_view_direction_is_above_the_centre() {
        let camera = at(Vec3::ZERO, 0.0, 0.0);
        let (_, y, _) = ndc(&camera, 16.0 / 9.0, Vec3::new(0.0, 1.0, -10.0));
        assert!(y > 0.0);
    }

    #[test]
    fn the_vertical_angle_of_view_is_65_degrees_at_every_aspect() {
        let top = (FOV_Y_DEGREES / 2.0).to_radians().tan();
        for aspect in [1.0, 4.0 / 3.0, 16.0 / 9.0, 21.0 / 9.0, 32.0 / 9.0] {
            let camera = at(Vec3::ZERO, 0.0, 0.0);
            let (_, y, _) = ndc(&camera, aspect, Vec3::new(0.0, 10.0 * top, -10.0));
            assert!((y - 1.0).abs() < 1e-4, "aspect {aspect}: {y}");
            let (_, y, _) = ndc(&camera, aspect, Vec3::new(0.0, -10.0 * top, -10.0));
            assert!((y + 1.0).abs() < 1e-4, "aspect {aspect}: {y}");
        }
    }

    #[test]
    fn a_wider_window_shows_more_to_the_sides() {
        let top = (FOV_Y_DEGREES / 2.0).to_radians().tan();
        let camera = at(Vec3::ZERO, 0.0, 0.0);
        for aspect in [4.0 / 3.0, 16.0 / 9.0, 21.0 / 9.0] {
            let edge = Vec3::new(10.0 * top * aspect, 0.0, -10.0);
            let (x, ..) = ndc(&camera, aspect, edge);
            assert!((x - 1.0).abs() < 1e-4, "aspect {aspect}: {x}");
        }
    }

    #[test]
    fn depth_runs_from_the_near_plane_to_the_far_plane() {
        assert_eq!((NEAR, FAR), (0.05, 300.0));
        let camera = at(Vec3::ZERO, 0.0, 0.0);
        let depth = |distance: f32| ndc(&camera, 16.0 / 9.0, Vec3::new(0.0, 0.0, -distance)).2;
        assert!(
            depth(NEAR * 1.001).abs() < 1e-3,
            "the near plane is depth 0"
        );
        assert!(
            (depth(FAR * 0.999) - 1.0).abs() < 1e-3,
            "the far plane is depth 1"
        );
        assert!(depth(299.0) < 1.0);
        assert!(depth(301.0) > 1.0, "beyond the far plane is clipped");
        assert!(depth(0.04) < 0.0, "before the near plane is clipped");
    }
}
