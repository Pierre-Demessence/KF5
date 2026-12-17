//! The view-model pass: the weapon in the player's hand, drawn last into the picture over a cleared
//! depth, so it never clips into a wall however near one is. Its meshes are `art::items`' weapons in
//! the camera's frame (x right, y up, the view toward -z): [`WeaponDraw::pose`] places the weapon
//! there, and the pass turns it into the world with the camera's own matrix so that the shading is
//! the world's, `shaders/world.wgsl`: the lights near the player light it, and the fog is the
//! air's, which at an arm's length shows nothing (it starts metres away). Only the projection
//! differs from the world's: its near and far planes (`NEAR` and `FAR` here) cover the arm's
//! length alone. It has a uniform of its own for that, since every write of a frame lands before the
//! frame's commands run, and the world's pass would read it too.

use glam::Mat4;

use super::Gpu;
use super::bindings::Bindings;
use super::camera::Camera;
use super::creatures::{Models, PartsPipeline, upload};
use super::globals::Globals;
use super::texture_array::TextureArray;
use super::world::Span;
use crate::art::items::{ViewModelPose, WeaponKind, weapon_mesh};

/// The nearest and the farthest distance the view-model draws, in metres: the weapon is within a
/// metre and a half of the eye, and the depth image then keeps its precision for it.
const NEAR: f32 = 0.05;
const FAR: f32 = 8.0;

/// The weapon in hand of a frame: which, and where it is in the camera's frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WeaponDraw {
    pub kind: WeaponKind,
    pub pose: ViewModelPose,
}

pub struct ViewModelPass {
    /// Group 0 of this pass: the world's numbers with the view-model's projection.
    bindings: Bindings,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    spans: Vec<(WeaponKind, Span)>,
    models: Models,
    /// The weapon of this frame, once [`ViewModelPass::prepare`] has posed it.
    shown: Option<Span>,
}

impl ViewModelPass {
    /// Uploads both weapons.
    pub fn new(
        gpu: &Gpu,
        parts: &PartsPipeline,
        bindings: &Bindings,
        textures: &TextureArray,
    ) -> ViewModelPass {
        let meshes: Vec<_> = WeaponKind::ALL.iter().map(|&k| weapon_mesh(k)).collect();
        let (vertices, indices, spans) =
            upload(gpu, "view-model", &meshes.iter().collect::<Vec<_>>());
        ViewModelPass {
            bindings: bindings.another(gpu, textures),
            vertices,
            indices,
            spans: WeaponKind::ALL.into_iter().zip(spans).collect(),
            models: parts.models(gpu, "view-model model", 1),
            shown: None,
        }
    }

    /// Poses `weapon` for the frame seen from `camera` (`globals` are the frame's, whose
    /// projection this replaces), or shows nothing for `None`.
    pub fn prepare(
        &mut self,
        gpu: &Gpu,
        globals: &Globals,
        camera: &Camera,
        aspect: f32,
        weapon: Option<&WeaponDraw>,
    ) {
        self.shown = weapon.and_then(|draw| {
            self.spans
                .iter()
                .find(|(kind, _)| *kind == draw.kind)
                .map(|(_, span)| *span)
        });
        let (Some(weapon), Some(_)) = (weapon, self.shown) else {
            return;
        };
        let mut globals = *globals;
        globals.view_proj = camera
            .view_proj_between(aspect, NEAR, FAR)
            .to_cols_array_2d();
        self.bindings.write(gpu, &globals);
        // From the weapon's frame to the camera's, then from the camera's to the world's.
        let model: Mat4 = camera.view().inverse() * weapon.pose.matrix();
        self.models.write(gpu, &[model]);
    }

    /// Draws the weapon that [`ViewModelPass::prepare`] posed, if there is one.
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, parts: &PartsPipeline) {
        let Some(span) = self.shown else {
            return;
        };
        pass.set_pipeline(&parts.pipeline);
        pass.set_bind_group(0, &self.bindings.group, &[]);
        pass.set_bind_group(1, &self.models.group, &[Models::offset(0)]);
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
        span.draw(pass);
    }
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::*;
    use crate::art::items::{SwingStage, swing_pose};

    #[test]
    fn the_resting_weapon_is_in_front_of_the_eye_and_inside_the_planes() {
        for kind in WeaponKind::ALL {
            let pose = swing_pose(kind, SwingStage::Rest, 0.0, 0.0, 0.0);
            let matrix = pose.matrix();
            for vertex in &weapon_mesh(kind).vertices {
                let at = matrix.transform_point3(vertex.position());
                let depth = -at.z;
                assert!((NEAR..FAR).contains(&depth), "{kind:?}: {at}");
            }
            assert!(
                pose.position.x > 0.0 && pose.position.y < 0.0,
                "low at the right"
            );
        }
    }

    #[test]
    fn the_model_matrix_takes_the_weapon_to_the_world_in_front_of_the_camera() {
        let camera = Camera {
            eye: Vec3::new(4.0, 1.6, -9.0),
            yaw: 0.9,
            pitch: 0.2,
        };
        let pose = swing_pose(WeaponKind::Hatchet, SwingStage::Rest, 0.0, 0.0, 0.0);
        let model = camera.view().inverse() * pose.matrix();
        let grip = model.transform_point3(Vec3::ZERO);
        let ahead = (grip - camera.eye).dot(camera.direction());
        assert!(ahead > 0.4 && ahead < 1.0, "{ahead} m ahead of the eye");
        // And back to the camera's frame it is where the pose says.
        let back = camera.view().transform_point3(grip);
        assert!((back - pose.position).length() < 1e-4);
    }
}
