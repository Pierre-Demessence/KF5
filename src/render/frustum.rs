//! Which part of the level the camera can see: the six planes of the view volume against the box
//! of a chunk. Pure: no GPU.

use glam::{Mat4, Vec3, Vec4};

use crate::art::mesh::Aabb;

/// The volume the camera sees, as six planes that face inward.
#[derive(Clone, Copy, Debug)]
pub struct Frustum {
    /// `(normal, offset)` of each plane, the normal a unit vector: a point is on the inner side
    /// of a plane when `normal . point + offset` is 0 or more. Left, right, bottom, top, near, far.
    planes: [Vec4; 6],
}

impl Frustum {
    /// The volume that `view_proj` (world to clip space, depth 0 to 1 as
    /// [`Camera::view_proj`](super::Camera::view_proj) gives it) maps to the picture. A point is
    /// inside when `-w <= x <= w`, `-w <= y <= w` and `0 <= z <= w` in clip space, and each of
    /// those six inequalities is a plane of the world: a row of the matrix, plus or minus another.
    pub fn new(view_proj: &Mat4) -> Frustum {
        let [x, y, z, w] = [0, 1, 2, 3].map(|row| view_proj.row(row));
        let planes = [w + x, w - x, w + y, w - y, z, w - z].map(|plane| {
            let length = plane.truncate().length();
            plane / length
        });
        Frustum { planes }
    }

    /// Whether any part of `bounds` may be in view: `false` only when the whole box lies outside
    /// one of the planes. A box near a corner of the volume can pass without being in view; a
    /// box in view never fails.
    pub fn intersects(&self, bounds: &Aabb) -> bool {
        self.planes.iter().all(|plane| {
            let normal = plane.truncate();
            // The corner farthest along the normal is the one that is inside, if any is.
            let corner = Vec3::select(normal.cmpge(Vec3::ZERO), bounds.max, bounds.min);
            normal.dot(corner) + plane.w >= 0.0
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::camera::{Camera, FAR};
    use crate::world::views;

    const ASPECT: f32 = 16.0 / 9.0;

    /// A camera at the origin looking north, a metre and a half up.
    fn north() -> Camera {
        Camera {
            eye: Vec3::new(0.0, 1.5, 0.0),
            yaw: 0.0,
            pitch: 0.0,
        }
    }

    fn frustum(camera: &Camera) -> Frustum {
        Frustum::new(&camera.view_proj(ASPECT))
    }

    fn block(min: [f32; 3], max: [f32; 3]) -> Aabb {
        Aabb {
            min: Vec3::from_array(min),
            max: Vec3::from_array(max),
        }
    }

    #[test]
    fn a_chunk_in_front_is_kept() {
        let frustum = frustum(&north());
        assert!(frustum.intersects(&block([-5.0, 0.0, -40.0], [5.0, 4.0, -30.0])));
        assert!(frustum.intersects(&block([-1.0, 0.0, -3.0], [1.0, 2.0, -2.0])));
    }

    #[test]
    fn a_chunk_behind_is_dropped() {
        let frustum = frustum(&north());
        assert!(!frustum.intersects(&block([-5.0, 0.0, 30.0], [5.0, 4.0, 40.0])));
        assert!(!frustum.intersects(&block([-1.0, 0.0, 0.5], [1.0, 2.0, 5.0])));
    }

    #[test]
    fn a_chunk_far_to_the_side_is_dropped_on_each_side() {
        let frustum = frustum(&north());
        assert!(!frustum.intersects(&block([100.0, 0.0, -20.0], [130.0, 4.0, -10.0])));
        assert!(!frustum.intersects(&block([-130.0, 0.0, -20.0], [-100.0, 4.0, -10.0])));
    }

    #[test]
    fn a_chunk_above_or_below_the_view_is_dropped() {
        let frustum = frustum(&north());
        assert!(!frustum.intersects(&block([-5.0, 80.0, -20.0], [5.0, 90.0, -10.0])));
        assert!(!frustum.intersects(&block([-5.0, -90.0, -20.0], [5.0, -80.0, -10.0])));
    }

    #[test]
    fn a_chunk_that_straddles_the_edge_of_the_view_is_kept() {
        let frustum = frustum(&north());
        // 40 m ahead the view is about 90 m wide and 51 m high at this aspect: a box from x = 0 to
        // 100 holds its right edge, a tall one its top, a deep one the far plane.
        assert!(frustum.intersects(&block([0.0, 0.0, -42.0], [100.0, 4.0, -38.0])));
        assert!(frustum.intersects(&block([-100.0, 0.0, -42.0], [0.0, 4.0, -38.0])));
        assert!(frustum.intersects(&block([-5.0, 0.0, -42.0], [5.0, 200.0, -38.0])));
        assert!(frustum.intersects(&block([-5.0, -50.0, -42.0], [5.0, 1.0, -38.0])));
        assert!(frustum.intersects(&block([-5.0, 0.0, -FAR - 40.0], [5.0, 4.0, -FAR + 40.0])));
        assert!(frustum.intersects(&block([-5.0, 0.0, -20.0], [5.0, 4.0, 20.0])));
    }

    #[test]
    fn a_chunk_that_holds_the_eye_is_kept_and_one_past_the_far_plane_is_dropped() {
        let frustum = frustum(&north());
        assert!(frustum.intersects(&block([-16.0, 0.0, -16.0], [16.0, 9.0, 16.0])));
        assert!(!frustum.intersects(&block([-5.0, 0.0, -FAR - 60.0], [5.0, 4.0, -FAR - 40.0])));
    }

    #[test]
    fn turning_the_camera_turns_the_volume() {
        let east = Camera {
            yaw: std::f32::consts::FRAC_PI_2,
            ..north()
        };
        let ahead_north = block([-5.0, 0.0, -40.0], [5.0, 4.0, -30.0]);
        let ahead_east = block([30.0, 0.0, -5.0], [40.0, 4.0, 5.0]);
        assert!(frustum(&north()).intersects(&ahead_north));
        assert!(!frustum(&north()).intersects(&ahead_east));
        assert!(frustum(&east).intersects(&ahead_east));
        assert!(!frustum(&east).intersects(&ahead_north));
    }

    #[test]
    fn a_box_with_a_point_in_the_picture_is_never_dropped() {
        // Boxes of every size at scattered places, from a camera that looks level and one that
        // looks down and to the side: whenever one of a box's sample points projects into the
        // picture, the box must be kept; and some boxes must be dropped, or nothing is tested.
        let mut seed = 0x2545_f491_4f6c_dd1d_u64;
        let mut unit = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 40) as f32 / (1u64 << 24) as f32
        };
        let cameras = [
            north(),
            Camera {
                eye: Vec3::new(3.0, 6.0, -2.0),
                yaw: 2.3,
                pitch: -0.5,
            },
        ];
        let (mut kept, mut dropped) = (0, 0);
        for camera in cameras {
            let view_proj = camera.view_proj(ASPECT);
            let frustum = Frustum::new(&view_proj);
            for _ in 0..4000 {
                let centre = Vec3::new(unit() - 0.5, unit() - 0.5, unit() - 0.5) * 300.0;
                let half = Vec3::new(unit(), unit(), unit()) * 20.0 + Vec3::splat(0.1);
                let bounds = Aabb {
                    min: centre - half,
                    max: centre + half,
                };
                let in_picture = (0..64).any(|_| {
                    let point = bounds.min + bounds.size() * Vec3::new(unit(), unit(), unit());
                    let clip = view_proj * point.extend(1.0);
                    clip.w > 0.0
                        && (clip.x.abs() <= clip.w)
                        && (clip.y.abs() <= clip.w)
                        && (0.0..=clip.w).contains(&clip.z)
                });
                let visible = frustum.intersects(&bounds);
                assert!(visible || !in_picture, "{bounds:?} is in view and dropped");
                if visible {
                    kept += 1;
                } else {
                    dropped += 1;
                }
            }
        }
        assert!(
            kept > 100 && dropped > 100,
            "{kept} kept, {dropped} dropped"
        );
    }

    #[test]
    fn a_chunk_with_a_vertex_in_the_picture_is_kept_in_each_view_of_the_level() {
        let level = crate::world::meshes::fixture::first();
        let mut dropped_somewhere = false;
        for view in views::all(&level.world) {
            let camera = Camera::from(view);
            let view_proj = camera.view_proj(ASPECT);
            let frustum = Frustum::new(&view_proj);
            let mut kept = 0;
            for chunk in &level.meshes.chunks {
                let meshes = [&chunk.terrain, &chunk.opaque, &chunk.cutout];
                let seen = meshes.iter().any(|mesh| {
                    mesh.vertices.iter().any(|vertex| {
                        let clip = view_proj * vertex.position().extend(1.0);
                        clip.w > 0.0
                            && clip.x.abs() <= clip.w
                            && clip.y.abs() <= clip.w
                            && (0.0..=clip.w).contains(&clip.z)
                    })
                });
                let visible = frustum.intersects(&chunk.bounds);
                assert!(
                    visible || !seen,
                    "{}: a chunk in view is dropped",
                    view.name
                );
                kept += usize::from(visible);
            }
            assert!(kept > 0, "{} sees no chunk", view.name);
            dropped_somewhere |= kept < level.meshes.chunks.len();
        }
        assert!(dropped_somewhere, "no view drops any chunk of the level");
    }
}
