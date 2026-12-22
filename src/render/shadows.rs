//! The lamps' shadow maps: for each light with a stand, a cube of depth pictures taken from the
//! middle of its flame, which say how far its light gets each way. The GPU draws them once, from
//! the level's meshes and from the stranger as he sits, when the renderer is made: nothing that casts
//! moves. The gate's slab, the leaf cards, the monsters and the items cast nothing.

use std::mem::size_of;
use std::num::NonZeroU64;

use glam::{Mat4, Vec3, Vec4};

use super::Gpu;
use super::creatures::{Models, upload};
use super::world::WorldPass;
use crate::art::mesh::{Mesh, Vertex};
use crate::world::lights::Light;

/// The side of one face of a map, in texels. Five cubes of this size are 31 MB.
pub const SHADOW_SIZE: u32 = 512;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// Where one lamp's map is taken from and between which distances it sees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShadowView {
    /// The middle of the flame: from its foot the floor's bumps would be seen edge-on.
    pub eye: Vec3,
    /// The lamp's stand: nothing nearer casts.
    pub near: f32,
    /// Far enough for everything within the lamp's reach of its position.
    pub far: f32,
}

impl ShadowView {
    /// The map of `light`, or `None` for one with no stand.
    pub fn of(light: &Light) -> Option<ShadowView> {
        (light.stand > 0.0).then(|| {
            let rise = rise_of(light);
            ShadowView {
                eye: light.position + Vec3::Y * rise,
                near: light.stand,
                far: light.reach + rise,
            }
        })
    }

    /// World to clip space of the six faces, in the order of a cube's layers: +x, -x, +y, -y,
    /// +z, -z. A face's columns and rows run as a cube read by a direction expects them, which
    /// mirrors the picture; the pass culls nothing by the winding, so that does not matter.
    pub fn faces(&self) -> [Mat4; 6] {
        const FACES: [(Vec3, Vec3, Vec3); 6] = [
            // (rightward in the picture, upward, away from the eye)
            (Vec3::NEG_Z, Vec3::Y, Vec3::X),
            (Vec3::Z, Vec3::Y, Vec3::NEG_X),
            (Vec3::X, Vec3::NEG_Z, Vec3::Y),
            (Vec3::X, Vec3::Z, Vec3::NEG_Y),
            (Vec3::X, Vec3::Y, Vec3::Z),
            (Vec3::NEG_X, Vec3::Y, Vec3::NEG_Z),
        ];
        let scale = self.far / (self.far - self.near);
        FACES.map(|(right, up, forward)| {
            let row = |axis: Vec3| axis.extend(-axis.dot(self.eye));
            let w = row(forward);
            // Depth 0 at `near` and 1 at `far`, once divided by w.
            let z = w * scale - Vec4::W * (scale * self.near);
            Mat4::from_cols(row(right), row(up), z, w).transpose()
        })
    }
}

/// How far above `light`'s position its map is taken from, in metres: the middle of its flame. The
/// shaders measure from the same point.
pub(super) fn rise_of(light: &Light) -> f32 {
    light.flame_height / 2.0
}

/// The number of the cube that holds the map of light `index` of `lights`, or `None` when it has
/// none: the lights that have one, in the order of the list.
pub(super) fn cube_of(lights: &[Light], index: usize) -> Option<u32> {
    ShadowView::of(&lights[index])?;
    let before = lights[..index].iter().filter_map(ShadowView::of).count();
    Some(before as u32)
}

/// The maps of the level's lamps, a cube each.
pub struct ShadowMaps {
    /// Six layers for each cube, in the order of [`ShadowView::faces`]. `COPY_SRC`, so that a test
    /// can read it.
    pub texture: wgpu::Texture,
    /// Where each map is taken from, in the order of the cubes.
    views: Vec<ShadowView>,
    /// The maps as the shaders read them, a cube array, and the sampler that compares a depth with
    /// theirs, filtered between four texels.
    pub(super) cubes: wgpu::TextureView,
    pub(super) sampler: wgpu::Sampler,
}

impl ShadowMaps {
    /// The textures of the maps of `lights`, with nothing drawn in them yet. A level with no map
    /// gets one cube that nothing reads, since a texture cannot have none.
    pub(super) fn new(gpu: &Gpu, lights: &[Light]) -> ShadowMaps {
        let views: Vec<ShadowView> = lights.iter().filter_map(ShadowView::of).collect();
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("shadow maps"),
            size: wgpu::Extent3d {
                width: SHADOW_SIZE,
                height: SHADOW_SIZE,
                depth_or_array_layers: 6 * views.len().max(1) as u32,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: Some(wgpu::TextureViewDimension::CubeArray),
        });
        let cubes = texture.create_view(&wgpu::TextureViewDescriptor {
            label: Some("shadow cubes"),
            dimension: Some(wgpu::TextureViewDimension::CubeArray),
            usage: Some(wgpu::TextureUsages::TEXTURE_BINDING),
            ..Default::default()
        });
        let sampler = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("shadow sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            // A read is lit where its depth is no farther than what the flame sees.
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        ShadowMaps {
            texture,
            views,
            cubes,
            sampler,
        }
    }

    /// Where each map is taken from, in the order of the cubes.
    pub fn views(&self) -> &[ShadowView] {
        &self.views
    }

    /// Draws every face of every map from the meshes `world` holds and from `stranger`, a mesh
    /// that stands where it is in the world.
    pub(super) fn draw(&self, gpu: &Gpu, world: &WorldPass, stranger: &Mesh) {
        if self.views.is_empty() {
            return;
        }
        let device = &gpu.device;
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shadow face layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: NonZeroU64::new(size_of::<[[f32; 4]; 4]>() as u64),
                },
                count: None,
            }],
        });
        let pipeline = pipeline(device, &layout);
        let matrices: Vec<Mat4> = self.views.iter().flat_map(ShadowView::faces).collect();
        let faces = Models::new(gpu, "shadow faces", &layout, matrices.len());
        faces.write(gpu, &matrices);

        let (seated_vertices, seated_indices, seated) =
            upload(gpu, "stranger's shadow", &[stranger]);
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("shadow maps"),
        });
        for (cube, view) in self.views.iter().enumerate() {
            let (vertices, indices, spans) = world.casters(view.eye, view.far);
            let spans: Vec<_> = spans.collect();
            for face in 0..6 {
                let layer = 6 * cube + face;
                let target = self.texture.create_view(&wgpu::TextureViewDescriptor {
                    label: Some("shadow face"),
                    dimension: Some(wgpu::TextureViewDimension::D2),
                    usage: Some(wgpu::TextureUsages::RENDER_ATTACHMENT),
                    base_array_layer: layer as u32,
                    array_layer_count: Some(1),
                    ..Default::default()
                });
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("shadow face"),
                    color_attachments: &[],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &target,
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(1.0),
                            store: wgpu::StoreOp::Store,
                        }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                pass.set_pipeline(&pipeline);
                pass.set_bind_group(0, &faces.group, &[Models::offset(layer)]);
                pass.set_vertex_buffer(0, vertices.slice(..));
                pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint32);
                for span in &spans {
                    span.draw(&mut pass);
                }
                pass.set_vertex_buffer(0, seated_vertices.slice(..));
                pass.set_index_buffer(seated_indices.slice(..), wgpu::IndexFormat::Uint32);
                for span in &seated {
                    span.draw(&mut pass);
                }
            }
        }
        gpu.queue.submit([encoder.finish()]);
    }
}

/// Depth only, from the positions alone, with a group of its own for the face's matrix: a texture
/// cannot be drawn into and read through group 0 at once.
fn pipeline(device: &wgpu::Device, layout: &wgpu::BindGroupLayout) -> wgpu::RenderPipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("shadow"),
        source: wgpu::ShaderSource::Wgsl(include_str!("shaders/shadow.wgsl").into()),
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("shadow pipeline layout"),
        bind_group_layouts: &[Some(layout)],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("shadow"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_shadow"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: Vertex::SIZE as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &[wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x3,
                    offset: Vertex::POSITION_OFFSET as u64,
                    shader_location: 0,
                }],
            })],
        },
        fragment: None,
        // Both faces are drawn: the doorway's walls have no outer side.
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Less),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::meshes::fixture::first;

    /// Which face of a cube a direction reads and where on it, as every graphics API defines it
    /// (the OpenGL specification's table of cube map faces): the face, the column and the row
    /// from 0 to 1, and the length of the direction's largest component.
    fn cube_read(d: Vec3) -> (usize, f32, f32, f32) {
        let a = d.abs();
        let (face, sc, tc, ma) = if a.x >= a.y && a.x >= a.z {
            if d.x > 0.0 {
                (0, -d.z, -d.y, a.x)
            } else {
                (1, d.z, -d.y, a.x)
            }
        } else if a.y >= a.z {
            if d.y > 0.0 {
                (2, d.x, d.z, a.y)
            } else {
                (3, d.x, -d.z, a.y)
            }
        } else if d.z > 0.0 {
            (4, d.x, -d.y, a.z)
        } else {
            (5, -d.x, -d.y, a.z)
        };
        (face, (sc / ma + 1.0) / 2.0, (tc / ma + 1.0) / 2.0, ma)
    }

    #[test]
    fn a_face_draws_each_direction_where_a_read_of_the_cube_looks_for_it() {
        let view = ShadowView {
            eye: Vec3::new(3.0, -2.0, 7.0),
            near: 0.35,
            far: 4.6,
        };
        let faces = view.faces();
        let steps = [-1.0, -0.7, -0.2, 0.3, 0.6, 0.9];
        let mut seen = [0; 6];
        for x in steps {
            for y in steps {
                for z in steps {
                    let direction = Vec3::new(x, y * 0.93, z * 0.87) * 1.7;
                    let (face, column, row, along) = cube_read(direction);
                    seen[face] += 1;
                    let clip = faces[face] * (view.eye + direction).extend(1.0);
                    assert!((clip.w - along).abs() < 1e-5, "{direction}: {clip}");
                    // Clip space has y up and a texture's rows go down.
                    let drawn = ((clip.x / clip.w + 1.0) / 2.0, (1.0 - clip.y / clip.w) / 2.0);
                    assert!(
                        (drawn.0 - column).abs() < 1e-5 && (drawn.1 - row).abs() < 1e-5,
                        "{direction} on face {face}: {drawn:?} against {column}, {row}"
                    );
                    let depth = view.far / (view.far - view.near) * (1.0 - view.near / along);
                    assert!((clip.z / clip.w - depth).abs() < 1e-5, "{direction}");
                }
            }
        }
        assert!(seen.iter().all(|&count| count > 0), "{seen:?}");
    }

    #[test]
    fn the_depth_runs_from_the_stand_to_the_far_end() {
        let view = ShadowView {
            eye: Vec3::ZERO,
            near: 0.5,
            far: 9.0,
        };
        for (along, depth) in [(0.5, 0.0), (9.0, 1.0)] {
            let clip = view.faces()[0] * Vec3::new(along, 0.0, 0.0).extend(1.0);
            assert!((clip.z / clip.w - depth).abs() < 1e-6, "{along}: {clip}");
        }
    }

    #[test]
    fn the_cubes_are_numbered_in_the_order_of_the_lights_that_have_a_map() {
        let lights = first().world.lights.all();
        let cubes: Vec<u32> = (0..lights.len())
            .filter_map(|k| cube_of(lights, k))
            .collect();
        assert_eq!(cubes, [0, 1, 2, 3, 4]);
        for (index, light) in lights.iter().enumerate() {
            assert_eq!(cube_of(lights, index).is_some(), light.stand > 0.0);
        }
    }

    #[test]
    fn each_flame_has_a_map_taken_from_its_middle_and_the_waystones_none() {
        let lights = first().world.lights.all();
        for light in lights {
            let has = ShadowView::of(light).is_some();
            assert_eq!(has, light.flame_height > 0.0, "{light:?}");
        }
        let views: Vec<ShadowView> = lights.iter().filter_map(ShadowView::of).collect();
        assert_eq!(views.len(), 5, "four torches and the campfire");
        let with_maps = lights.iter().filter(|light| light.stand > 0.0);
        for (light, view) in with_maps.zip(views) {
            let rise = light.flame_height / 2.0;
            assert_eq!(view.eye, light.position + Vec3::Y * rise);
            assert_eq!((view.near, view.far), (light.stand, light.reach + rise));
        }
    }
}
