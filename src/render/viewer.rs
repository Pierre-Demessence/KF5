//! A single model in the viewer, with the equipment screen's light and backdrop. The projection
//! holds the whole clip through a turn, so scrubbing or playing a blow never moves the camera.

use std::f32::consts::PI;

use glam::camera::rh::proj::directx::perspective;
use glam::{Mat4, Vec2, Vec3};

use super::bindings::Bindings;
use super::creatures::{Models, PartsPipeline, flash_ambient, upload};
use super::preview::{PixelRect, window_globals};
use super::world::{Span, WorldPass};
use super::{Gpu, PictureSize};
use crate::art::mesh::Aabb;
use crate::viewer::View;
use crate::viewer::models::{Clip, Model, Subject};
use crate::world::World;

/// The points the camera has to hold through the clip, or just in the rest pose.
fn points(subject: &Subject, clip: Option<Clip>) -> impl Iterator<Item = Vec3> + '_ {
    let last = clip.map_or(0, Clip::frames);
    (0..=last).flat_map(move |frame| {
        let pose = subject.pose(clip, frame);
        subject.meshes.iter().zip(pose).flat_map(|(mesh, matrix)| {
            mesh.vertices
                .iter()
                .map(move |vertex| matrix.transform_point3(vertex.position()))
        })
    })
}

/// The sphere a model turns in. Measured once on selection, in metres in the model's frame.
#[derive(Clone, Copy)]
struct Fit {
    centre: Vec3,
    radius: f32,
}

impl Fit {
    fn new(subject: &Subject, clip: Option<Clip>) -> Self {
        let vertices: Vec<_> = points(subject, clip).collect();
        let bounds = Aabb::from_points(vertices.iter().copied()).expect("a model has vertices");
        let centre = (bounds.min + bounds.max) * 0.5;
        let radius = vertices
            .into_iter()
            .map(|p| p.distance_squared(centre))
            .fold(0.0, f32::max)
            .sqrt();
        Self { centre, radius }
    }

    /// The eye stays four radii away. The tangent from it to the sphere has length sqrt(4 * 4 - 1),
    /// so 1 over that length is the tangent of the sphere's apparent half angle. At unit zoom the
    /// sphere spans 90% of the shorter side. Zoom changes the lens and pan shifts the projection,
    /// leaving the depth planes outside the sphere even when inspecting a detail.
    fn projection(self, view: &View, aspect: f32) -> Mat4 {
        const DISTANCE: f32 = 4.0;
        const SHARE: f32 = 0.9;
        let tangent = (DISTANCE * DISTANCE - 1.0).sqrt();
        let half_height = 1.0 / (tangent * SHARE * aspect.min(1.0) * view.zoom);
        let lens = perspective(
            2.0 * half_height.atan(),
            aspect,
            DISTANCE - 1.1,
            DISTANCE + 1.1,
        );
        let pan = (view.pan * Vec2::new(2.0, -2.0)).extend(0.0);
        Mat4::from_translation(pan)
            * lens
            * Mat4::from_translation(-DISTANCE * Vec3::Z)
            * Mat4::from_rotation_x(view.pitch)
            * Mat4::from_rotation_y(PI + view.yaw)
            * Mat4::from_scale(Vec3::splat(self.radius.recip()))
            * Mat4::from_translation(-self.centre)
    }
}

/// The only model the viewer keeps. The input to the mesh builders includes the scatter seed.
struct Uploaded {
    model: Model,
    seed: u64,
    subject: Subject,
    clip: Option<Clip>,
    fit: Fit,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    spans: Vec<Span>,
    models: Models,
}

#[derive(Default)]
pub(super) struct ViewerPass {
    selected: Option<Uploaded>,
    rect: Option<PixelRect>,
}

impl ViewerPass {
    /// A change of clip only refits the camera. Playback and orbit need neither operation.
    pub fn select(&mut self, gpu: &Gpu, parts: &PartsPipeline, world: &World, view: &View) {
        if let Some(selected) = &mut self.selected
            && selected.model == view.model
            && selected.seed == world.seed
        {
            if selected.clip != view.clip {
                selected.clip = view.clip;
                selected.fit = Fit::new(&selected.subject, view.clip);
            }
            return;
        }
        let subject = view.model.build(world);
        let meshes: Vec<_> = subject.meshes.iter().collect();
        let (vertices, indices, spans) = upload(gpu, "viewer", &meshes);
        self.selected = Some(Uploaded {
            model: view.model,
            seed: world.seed,
            clip: view.clip,
            fit: Fit::new(&subject, view.clip),
            subject,
            vertices,
            indices,
            models: parts.models(gpu, "viewer models", spans.len()),
            spans,
        });
    }

    /// This screen replaces the world, so it can write its light and projection directly into
    /// the frame's globals. The model stays in its own coordinates and the camera orbits it.
    pub fn prepare(
        &mut self,
        gpu: &Gpu,
        bindings: &Bindings,
        view: &View,
        size: PictureSize,
        aspect: f32,
    ) {
        self.rect = view.window.pixels(size);
        let (Some(rect), Some(selected)) = (self.rect, &self.selected) else {
            return;
        };
        let projection = selected
            .fit
            .projection(view, rect.shown_aspect(size, aspect));
        let mut globals = window_globals(projection);
        // Some buried surfaces are baked nearly black. Let the viewer lift the ambient
        // light without changing the model's colours or the strength of a hit flash.
        if view.bright {
            globals.ambient = globals.ambient.map(|value| value * 1.65);
        }
        let flash = view.clip.map_or(0.0, |clip| clip.flash(view.frame));
        globals.ambient = flash_ambient(Vec3::from_array(globals.ambient), flash).to_array();
        bindings.write(gpu, &globals);
        let pose = selected.subject.pose(view.clip, view.frame);
        selected.models.write(gpu, &pose);
    }

    pub fn draw(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        bindings: &Bindings,
        parts: &PartsPipeline,
        world: &WorldPass,
    ) {
        let (Some(rect), Some(selected)) = (self.rect, &self.selected) else {
            return;
        };
        rect.apply(pass);
        pass.set_pipeline(&parts.pipeline);
        pass.set_bind_group(0, &bindings.group, &[]);
        pass.set_vertex_buffer(0, selected.vertices.slice(..));
        pass.set_index_buffer(selected.indices.slice(..), wgpu::IndexFormat::Uint32);
        let (opaque, cards) = selected.spans.split_at(selected.subject.opaque_count);
        for (slot, span) in opaque.iter().enumerate() {
            pass.set_bind_group(1, &selected.models.group, &[Models::offset(slot)]);
            span.draw(pass);
        }
        world.draw_cards(pass, cards);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::PreviewWindow;
    use crate::viewer::models::CATALOG;
    use crate::world::meshes::fixture::first;

    fn view(model: Model, clip: Option<Clip>) -> View {
        View {
            model,
            clip,
            frame: 0,
            window: PreviewWindow {
                x: 0.0,
                y: 0.0,
                width: 1.0,
                height: 1.0,
            },
            yaw: 0.0,
            pitch: 0.0,
            zoom: 1.0,
            bright: false,
            pan: Vec2::ZERO,
        }
    }

    #[test]
    fn every_clip_fits_the_same_camera_from_first_to_last_frame() {
        for &model in CATALOG {
            let subject = model.build(&first().world);
            for clip in std::iter::once(None).chain(model.clips().iter().copied().map(Some)) {
                let fit = Fit::new(&subject, clip);
                let mut view = view(model, clip);
                for (aspect, yaw, pitch) in [(1.8, 0.0, 0.0), (0.4, 1.3, -0.75)] {
                    view.yaw = yaw;
                    view.pitch = pitch;
                    let projection = fit.projection(&view, aspect);
                    let bounds = Aabb::from_points(
                        points(&subject, clip).map(|p| projection.project_point3(p)),
                    )
                    .unwrap();
                    let reach = bounds.max.max(-bounds.min).truncate().max_element();
                    assert!(
                        reach <= 0.901 && reach > 0.0 && bounds.min.z > 0.0 && bounds.max.z < 1.0,
                        "{model:?} {clip:?} at {aspect} reaches {bounds:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn orbit_turns_the_front_right_and_down_and_pan_and_zoom_leave_depth_alone() {
        let mut view = view(CATALOG[0], None);
        let fit = Fit {
            centre: Vec3::ZERO,
            radius: 1.0,
        };
        view.yaw = 0.4;
        view.pitch = 0.2;
        let before = fit.projection(&view, 1.5).project_point3(Vec3::NEG_Z);
        assert!(before.x > 0.0 && before.y < 0.0);
        view.pan = Vec2::new(0.1, 0.2);
        view.zoom = 3.0;
        let after = fit.projection(&view, 1.5).project_point3(Vec3::NEG_Z);
        let expected = before * Vec3::new(3.0, 3.0, 1.0) + Vec3::new(0.2, -0.4, 0.0);
        assert!(
            after.abs_diff_eq(expected, 1e-5),
            "{after} against {expected}"
        );
    }
}
