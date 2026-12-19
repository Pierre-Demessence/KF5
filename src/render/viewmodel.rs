//! The view-model pass: the weapon with the hand that holds it and the forearm behind the hand,
//! and the item of the pickup cue, drawn last into the picture over a cleared depth, so neither
//! ever clips into a wall however near one is. The weapon's meshes are `art::items`' weapons in
//! the camera's frame (x right, y up, the view toward -z): [`WeaponDraw::pose`] places the weapon
//! there, the hand (`art::hand`, in the weapon's frame) goes with it, and the forearm is laid from
//! the wrist out of the picture's right or lower edge by `forearm_matrix` (past the picture it may
//! run beside the eye, nearer than the near plane, where nothing is drawn); the pass turns them into
//! the world with the camera's own matrix so that the shading is the world's,
//! `shaders/world.wgsl`: the lights near the player light it, and the fog is the air's, which at
//! an arm's length shows nothing (it starts metres away). The cue's item ([`CueDraw`], `cue.rs`)
//! is drawn by the same pass and the same pipeline, with the matrix `cue_model` gives: where the
//! item lay it has the world's own place and, by `cue_ambient`, the light of a lying item, so the
//! hand-over from the world's picture shows no jump. The projection is the world's but for the
//! planes: its near and far planes (`NEAR` and `FAR` here) cover the arm's length alone and the
//! held item's distance. The pass has a uniform of its own for that and for the cue's ambient
//! light, since every write of a frame lands before the frame's commands run, and the world's pass
//! would read it too.

use glam::{Mat4, Vec3};

use super::Actors;
use super::Gpu;
use super::bindings::Bindings;
use super::camera::Camera;
use super::creatures::{Models, PartsPipeline, item_index, upload};
use super::cue::{cue_ambient, cue_model};
use super::globals::Globals;
use super::texture_array::TextureArray;
use super::world::Span;
use crate::art::hand::{forearm_matrix, forearm_mesh, hand_mesh};
use crate::art::items::{ItemShape, ViewModelPose, WeaponKind, weapon_mesh};
use crate::art::mesh::Mesh;

/// The nearest and the farthest distance the view-model draws, in metres: the weapon is within a
/// metre and a half of the eye, and the held items within four (`cue.rs` holds the farthest at
/// 3.5 m, and the largest item reaches half a metre past its middle); the depth image then keeps
/// its precision for them. The preview's item window holds its item the same way (`preview.rs`).
pub(super) const NEAR: f32 = 0.05;
pub(super) const FAR: f32 = 8.0;

/// The weapon in hand of a frame: which, and where it is in the camera's frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WeaponDraw {
    pub kind: WeaponKind,
    pub pose: ViewModelPose,
}

/// A mesh to draw this frame: where it lies in the buffers and its slot in the models.
#[derive(Clone, Copy)]
struct Shown {
    span: Span,
    slot: usize,
}

/// An item's mesh in the buffers and the middle of its box, which the cue turns it about.
struct Held {
    span: Span,
    middle: Vec3,
}

/// The most this pass draws in a frame: the weapon, the hand, the forearm and the cue's item.
const CAPACITY: usize = 4;

pub struct ViewModelPass {
    /// Group 0 of this pass: the world's numbers with the view-model's projection.
    bindings: Bindings,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    /// Each weapon's mesh and the mesh of the hand that holds it.
    spans: Vec<(WeaponKind, Span, Span)>,
    forearm: Span,
    /// Each item's mesh, in the order of `ItemShape::ALL`.
    items: Vec<Held>,
    models: Models,
    /// What this frame draws, once [`ViewModelPass::prepare`] has posed it.
    shown: Vec<Shown>,
}

impl ViewModelPass {
    /// Uploads both weapons, the hand on each, the forearm and the six items (`items`, in the
    /// order of `ItemShape::ALL`).
    pub fn new(
        gpu: &Gpu,
        parts: &PartsPipeline,
        bindings: &Bindings,
        textures: &TextureArray,
        items: &[Mesh],
    ) -> ViewModelPass {
        assert_eq!(items.len(), ItemShape::ALL.len(), "a mesh for each item");
        let weapons: Vec<Mesh> = WeaponKind::ALL.iter().map(|&k| weapon_mesh(k)).collect();
        let hands: Vec<Mesh> = WeaponKind::ALL.iter().map(|&k| hand_mesh(k)).collect();
        let forearm = forearm_mesh();
        let meshes: Vec<&Mesh> = weapons
            .iter()
            .chain(&hands)
            .chain([&forearm])
            .chain(items)
            .collect();
        let (vertices, indices, spans) = upload(gpu, "view-model", &meshes);
        let (weapon_spans, rest) = spans.split_at(weapons.len());
        let (hand_spans, rest) = rest.split_at(hands.len());
        let (forearm_span, item_spans) = rest.split_at(1);
        let held = items
            .iter()
            .zip(item_spans)
            .map(|(mesh, span)| {
                let bounds = mesh.bounds().expect("an item is not empty");
                Held {
                    span: *span,
                    middle: (bounds.min + bounds.max) * 0.5,
                }
            })
            .collect();
        ViewModelPass {
            bindings: bindings.another(gpu, textures),
            vertices,
            indices,
            spans: WeaponKind::ALL
                .into_iter()
                .zip(weapon_spans.iter().zip(hand_spans))
                .map(|(kind, (weapon, hand))| (kind, *weapon, *hand))
                .collect(),
            forearm: forearm_span[0],
            items: held,
            models: parts.models(gpu, "view-model model", CAPACITY),
            shown: Vec::new(),
        }
    }

    /// Poses the weapon in hand and the cue's item of `actors` for the frame seen from `camera`,
    /// in a window of this `aspect` (`globals` are the frame's, whose projection this replaces), or
    /// shows nothing when it has neither. A cue lights its item by [`cue_ambient`]: the ambient
    /// light of a lying item as it lifts off, rising to at least `CUE_AMBIENT` as it is held.
    pub fn prepare(
        &mut self,
        gpu: &Gpu,
        globals: &Globals,
        camera: &Camera,
        aspect: f32,
        actors: &Actors,
    ) {
        self.shown.clear();
        let mut matrices: Vec<Mat4> = Vec::new();
        if let Some(weapon) = &actors.weapon
            && let Some((_, span, hand)) = self.spans.iter().find(|(kind, ..)| *kind == weapon.kind)
        {
            let to_world = camera.view().inverse();
            // From the weapon's frame to the camera's, then from the camera's to the world's: the
            // hand is built in the weapon's frame, so the one matrix carries both.
            let held = to_world * weapon.pose.matrix();
            let forearm = to_world * forearm_matrix(weapon.kind, &weapon.pose);
            for (span, matrix) in [(*span, held), (*hand, held), (self.forearm, forearm)] {
                self.shown.push(Shown {
                    span,
                    slot: matrices.len(),
                });
                matrices.push(matrix);
            }
        }
        if let Some(cue) = &actors.cue {
            let held = &self.items[item_index(cue.item.shape)];
            self.shown.push(Shown {
                span: held.span,
                slot: matrices.len(),
            });
            matrices.push(cue_model(camera, cue, held.middle, aspect));
        }
        if matrices.is_empty() {
            return;
        }
        let mut globals = *globals;
        globals.view_proj = camera
            .view_proj_between(aspect, NEAR, FAR)
            .to_cols_array_2d();
        if let Some(cue) = &actors.cue {
            globals.ambient = cue_ambient(Vec3::from(globals.ambient), cue.float).to_array();
        }
        self.bindings.write(gpu, &globals);
        self.models.write(gpu, &matrices);
    }

    /// Draws what [`ViewModelPass::prepare`] posed, if there is anything.
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, parts: &PartsPipeline) {
        if self.shown.is_empty() {
            return;
        }
        pass.set_pipeline(&parts.pipeline);
        pass.set_bind_group(0, &self.bindings.group, &[]);
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
        for shown in &self.shown {
            pass.set_bind_group(1, &self.models.group, &[Models::offset(shown.slot)]);
            shown.span.draw(pass);
        }
    }
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::*;
    use crate::art::items::{SwingStage, item_mesh, swing_pose};
    use crate::render::{CueDraw, ItemDraw};

    #[test]
    fn the_weapon_and_its_hand_are_inside_the_planes_and_the_forearm_meets_the_near_one_out_of_the_picture()
     {
        use crate::render::camera::FOV_Y_DEGREES;
        let forearm = forearm_mesh();
        let widest = forearm
            .vertices
            .iter()
            .map(|v| v.position[0].hypot(v.position[2]))
            .fold(0.0, f32::max);
        // The picture's half sizes at the near plane, at its widest shape.
        let half_height = NEAR * (FOV_Y_DEGREES / 2.0).to_radians().tan();
        let half_width = half_height * 21.0 / 9.0;
        for kind in WeaponKind::ALL {
            let (weapon, hand) = (weapon_mesh(kind), hand_mesh(kind));
            for stage in SwingStage::ALL {
                for step in 0..=20 {
                    let progress = step as f32 / 20.0;
                    for (time, bob) in [(0.0, 0.0), (1.37, 0.03), (52.9, -0.03)] {
                        let pose = swing_pose(kind, stage, progress, time, bob);
                        let held = pose.matrix();
                        for mesh in [&weapon, &hand] {
                            for vertex in &mesh.vertices {
                                let at = held.transform_point3(vertex.position());
                                assert!(
                                    (NEAR..FAR).contains(&-at.z),
                                    "{kind:?} {stage:?} at {progress}: {at}"
                                );
                            }
                        }
                        // The forearm runs on past the picture, and may pass beside the eye: it
                        // is nowhere farther than the far plane, and where its axis crosses the
                        // near plane the whole sleeve is right of the picture or below it.
                        let stretched = forearm_matrix(kind, &pose);
                        for vertex in &forearm.vertices {
                            let at = stretched.transform_point3(vertex.position());
                            assert!(-at.z < FAR, "{kind:?} {stage:?} at {progress}: {at}");
                        }
                        let (wrist, arm) =
                            (stretched.w_axis.truncate(), stretched.y_axis.truncate());
                        let t = (-NEAR - wrist.z) / arm.z;
                        if arm.z > 0.0 && t < 1.0 {
                            let at = wrist + arm * t;
                            assert!(
                                at.x - widest > half_width || at.y + widest < -half_height,
                                "{kind:?} {stage:?} at {progress}: the forearm meets the near \
                                 plane at {at}"
                            );
                        }
                    }
                }
            }
            let rest = swing_pose(kind, SwingStage::Rest, 0.0, 0.0, 0.0);
            assert!(
                rest.position.x > 0.0 && rest.position.y < 0.0,
                "the grip at the lower right"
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

    #[test]
    fn with_the_view_models_projection_the_forearms_far_end_is_out_of_the_picture_at_every_shape() {
        let camera = Camera {
            eye: Vec3::new(4.0, 1.6, -9.0),
            yaw: 0.9,
            pitch: -0.3,
        };
        let to_world = camera.view().inverse();
        let far: Vec<Vec3> = forearm_mesh()
            .vertices
            .iter()
            .map(|v| v.position())
            .filter(|p| p.y > 0.999)
            .collect();
        for kind in WeaponKind::ALL {
            for stage in SwingStage::ALL {
                for step in 0..=20 {
                    let pose = swing_pose(kind, stage, step as f32 / 20.0, 0.6, 0.02);
                    let stretched = forearm_matrix(kind, &pose);
                    let model = to_world * stretched;
                    for aspect in [4.0 / 3.0, 16.0 / 9.0, 21.0 / 9.0] {
                        let clip = camera.view_proj_between(aspect, NEAR, FAR);
                        for &p in &far {
                            // Nearer than the near plane, it is not drawn at all.
                            if -stretched.transform_point3(p).z < NEAR {
                                continue;
                            }
                            let at = clip.project_point3(model.transform_point3(p));
                            assert!(
                                at.y < -1.0 || at.x > 1.0,
                                "{kind:?} {stage:?} {step} at {aspect}: {at}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_held_item_is_inside_the_planes_at_every_moment_of_the_turn() {
        for shape in ItemShape::ALL {
            let mesh = item_mesh(shape);
            let bounds = mesh.bounds().expect("not empty");
            let middle = (bounds.min + bounds.max) * 0.5;
            let camera = Camera {
                eye: Vec3::new(4.0, 1.6, -9.0),
                yaw: 0.9,
                pitch: -0.2,
            };
            // From a wide window to the narrowest, which holds every item at the farthest.
            for aspect in [16.0 / 9.0, 0.45, 0.001] {
                for turn in [0.0, 0.7, 1.5, 3.1, 4.7] {
                    let cue = CueDraw {
                        item: ItemDraw {
                            shape,
                            position: Vec3::new(4.0, 0.0, -11.0),
                            yaw: 0.9,
                            leaning: false,
                        },
                        float: 1.0,
                        turn,
                        stow: 0.0,
                    };
                    let model = cue_model(&camera, &cue, middle, aspect);
                    for vertex in &mesh.vertices {
                        let at = camera
                            .view()
                            .transform_point3(model.transform_point3(vertex.position()));
                        assert!(
                            (NEAR..FAR).contains(&-at.z),
                            "{shape:?} at {aspect} and a turn of {turn}: {at}"
                        );
                    }
                }
            }
        }
    }
}
