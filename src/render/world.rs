//! The world pass: the level's ground, objects and cut-outs, drawn after the sky into the same
//! picture. The level's meshes are uploaded once into one vertex buffer and one index buffer; a
//! frame draws each mesh of each chunk the camera can see with one `draw_indexed`, and the gate's
//! slab with a model matrix of its own. `shaders/world.wgsl` has the shading.

use std::iter::once;
use std::mem::size_of;
use std::num::NonZeroU64;

use glam::{Mat4, Vec3};
use wgpu::util::DeviceExt;

use super::Gpu;
use super::bindings::Bindings;
use super::frustum::Frustum;
use super::ground_map::GroundMap;
use super::targets::{COLOUR_FORMAT, DEPTH_FORMAT};
use crate::art::mesh::{Aabb, Mesh, Vertex};
use crate::world::meshes::LevelMeshes;
use crate::world::objects::GateSlab;

/// The shader: the shared half and the world's own.
pub const SHADER: &str = concat!(
    include_str!("shaders/common.wgsl"),
    include_str!("shaders/world.wgsl")
);

/// What a vertex's fields are to the shader: the location, the format the buffer is read as, and
/// where the field starts in the 52 bytes of a [`Vertex`] (`docs/technical/meshes.md`). The vertex
/// shader reads each as the matching `VertexInput` field; the normal says how the surface faces the lamps.
pub(super) const ATTRIBUTES: [wgpu::VertexAttribute; 6] = [
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32x3,
        offset: Vertex::POSITION_OFFSET as u64,
        shader_location: 0,
    },
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32x2,
        offset: Vertex::UV_OFFSET as u64,
        shader_location: 1,
    },
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32x3,
        offset: Vertex::TINT_OFFSET as u64,
        shader_location: 2,
    },
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Uint8x4,
        offset: Vertex::LAYERS_OFFSET as u64,
        shader_location: 3,
    },
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Unorm8x4,
        offset: Vertex::WEIGHTS_OFFSET as u64,
        shader_location: 4,
    },
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32x3,
        offset: Vertex::NORMAL_OFFSET as u64,
        shader_location: 5,
    },
];

/// Where one mesh lies in the two shared buffers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Span {
    /// The first of its indices in the index buffer, counted in indices.
    pub(super) first_index: u32,
    pub(super) index_count: u32,
    /// The number of vertices before its own: its indices count from its first vertex (a mesh's
    /// indices do), and the draw adds this to find them in the shared vertex buffer.
    pub(super) base_vertex: i32,
}

impl Span {
    pub(super) fn draw(self, pass: &mut wgpu::RenderPass<'_>) {
        if self.index_count > 0 {
            pass.draw_indexed(
                self.first_index..self.first_index + self.index_count,
                self.base_vertex,
                0..1,
            );
        }
    }
}

/// A chunk's box and where its three meshes lie.
#[derive(Clone, Copy, Debug, PartialEq)]
struct ChunkDraw {
    bounds: Aabb,
    terrain: Span,
    opaque: Span,
    cutout: Span,
}

/// Where every mesh of the level goes in the buffers: each chunk's ground, solid objects and
/// cut-outs in the order of `LevelMeshes::chunks`, then the gate's slab.
#[derive(Debug, PartialEq)]
struct Plan {
    chunks: Vec<ChunkDraw>,
    slab: Span,
    vertex_count: usize,
    index_count: usize,
}

/// The vertices and indices handed out so far.
#[derive(Default)]
pub(super) struct Cursor {
    pub(super) vertices: usize,
    pub(super) indices: usize,
}

impl Cursor {
    pub(super) fn take(&mut self, mesh: &Mesh) -> Span {
        let span = Span {
            first_index: u32::try_from(self.indices).expect("the index buffer fits 32 bits"),
            index_count: mesh.indices.len() as u32,
            base_vertex: i32::try_from(self.vertices).expect("the vertex buffer fits 31 bits"),
        };
        self.vertices += mesh.vertices.len();
        self.indices += mesh.indices.len();
        span
    }
}

impl Plan {
    fn new(meshes: &LevelMeshes) -> Plan {
        let mut cursor = Cursor::default();
        let chunks = meshes
            .chunks
            .iter()
            .map(|chunk| ChunkDraw {
                bounds: chunk.bounds,
                terrain: cursor.take(&chunk.terrain),
                opaque: cursor.take(&chunk.opaque),
                cutout: cursor.take(&chunk.cutout),
            })
            .collect();
        let slab = cursor.take(&meshes.slab.mesh);
        Plan {
            chunks,
            slab,
            vertex_count: cursor.vertices,
            index_count: cursor.indices,
        }
    }

    /// What casts a lamp's shadow: the ground and the solid objects of each chunk whose box comes
    /// within `reach` metres of `centre`. Not the cut-outs, whose thin leaves would sparkle in a
    /// map, nor the gate's slab, which moves.
    fn casters(&self, centre: Vec3, reach: f32) -> impl Iterator<Item = Span> {
        self.chunks
            .iter()
            .filter(move |chunk| {
                let nearest = centre.clamp(chunk.bounds.min, chunk.bounds.max);
                nearest.distance(centre) <= reach
            })
            .flat_map(|chunk| [chunk.terrain, chunk.opaque])
    }

    /// Every mesh of the level with its span, in the order of the buffers.
    fn placed<'a>(&'a self, meshes: &'a LevelMeshes) -> impl Iterator<Item = (&'a Mesh, Span)> {
        meshes
            .chunks
            .iter()
            .zip(&self.chunks)
            .flat_map(|(chunk, draw)| {
                [
                    (&chunk.terrain, draw.terrain),
                    (&chunk.opaque, draw.opaque),
                    (&chunk.cutout, draw.cutout),
                ]
            })
            .chain(once((&meshes.slab.mesh, self.slab)))
    }

    /// Hands every mesh's bytes to the two writers, each with the byte offset its span gives it
    /// in its buffer: `write_vertices(offset, bytes)` and `write_indices(offset, bytes)`. A mapped
    /// buffer can only be written to (wgpu has no slice to give), so the buffers are reached through
    /// functions, and a test passes ones that write into a `Vec`.
    fn fill(
        &self,
        meshes: &LevelMeshes,
        mut write_vertices: impl FnMut(usize, &[u8]),
        mut write_indices: impl FnMut(usize, &[u8]),
    ) {
        for (mesh, span) in self.placed(meshes) {
            write_vertices(
                span.base_vertex as usize * Vertex::SIZE,
                mesh.vertex_bytes(),
            );
            write_indices(
                span.first_index as usize * size_of::<u32>(),
                mesh.index_bytes(),
            );
        }
    }
}

/// A buffer of `size` bytes that is written while it is mapped, so that the level's 26 MB are
/// copied once, straight into it. At least 4 bytes, the GPU's word.
pub(super) fn mapped_buffer(
    device: &wgpu::Device,
    label: &str,
    size: usize,
    usage: wgpu::BufferUsages,
) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: size.max(4) as u64,
        usage,
        mapped_at_creation: true,
    })
}

pub struct WorldPass {
    ground: wgpu::RenderPipeline,
    objects: wgpu::RenderPipeline,
    cutouts: wgpu::RenderPipeline,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    plan: Plan,
    /// Group 1 for the chunks, whose meshes are in the world's frame already.
    identity: wgpu::BindGroup,
    /// Group 1 for the gate's slab, its buffer, and what places it.
    slab_model: wgpu::BindGroup,
    slab_buffer: wgpu::Buffer,
    slab: GateSlab,
    /// Group 2 for the ground: its mix of textures.
    ground_map: wgpu::BindGroup,
}

impl WorldPass {
    /// Uploads the level's meshes and builds the three pipelines.
    pub fn new(gpu: &Gpu, bindings: &Bindings, meshes: &LevelMeshes) -> WorldPass {
        let device = &gpu.device;
        let plan = Plan::new(meshes);
        let vertices = mapped_buffer(
            device,
            "level vertices",
            plan.vertex_count * Vertex::SIZE,
            wgpu::BufferUsages::VERTEX,
        );
        let indices = mapped_buffer(
            device,
            "level indices",
            plan.index_count * size_of::<u32>(),
            wgpu::BufferUsages::INDEX,
        );
        {
            let mut vertex_view = vertices
                .get_mapped_range_mut(..)
                .expect("a buffer made mapped can be written");
            let mut index_view = indices
                .get_mapped_range_mut(..)
                .expect("a buffer made mapped can be written");
            plan.fill(
                meshes,
                |at, bytes| {
                    vertex_view
                        .slice(at..at + bytes.len())
                        .copy_from_slice(bytes);
                },
                |at, bytes| {
                    index_view
                        .slice(at..at + bytes.len())
                        .copy_from_slice(bytes);
                },
            );
        }
        vertices.unmap();
        indices.unmap();

        let model_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("model layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: NonZeroU64::new(size_of::<[[f32; 4]; 4]>() as u64),
                },
                count: None,
            }],
        });
        let model_group = |label: &str, matrix: Mat4| {
            let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents: bytemuck::bytes_of(&matrix.to_cols_array_2d()),
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            });
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout: &model_layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: buffer.as_entire_binding(),
                }],
            });
            (buffer, group)
        };
        let (_, identity) = model_group("identity model", Mat4::IDENTITY);
        let (slab_buffer, slab_model) = model_group("gate slab model", meshes.slab.model(0.0));

        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("world"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let ground_map = GroundMap::new(gpu, meshes);
        let pipeline_layout = |label: &str, groups: &[Option<&wgpu::BindGroupLayout>]| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: groups,
                immediate_size: 0,
            })
        };
        let layout = pipeline_layout(
            "world pipeline layout",
            &[Some(&bindings.layout), Some(&model_layout)],
        );
        let ground_layout = pipeline_layout(
            "ground pipeline layout",
            &[
                Some(&bindings.layout),
                Some(&model_layout),
                Some(&ground_map.layout),
            ],
        );
        let pipeline =
            |label: &str, layout: &wgpu::PipelineLayout, vertex: &str, fragment: &str| {
                device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some(label),
                    layout: Some(layout),
                    vertex: wgpu::VertexState {
                        module: &module,
                        entry_point: Some(vertex),
                        compilation_options: wgpu::PipelineCompilationOptions::default(),
                        buffers: &[Some(wgpu::VertexBufferLayout {
                            array_stride: Vertex::SIZE as u64,
                            step_mode: wgpu::VertexStepMode::Vertex,
                            attributes: &ATTRIBUTES,
                        })],
                    },
                    fragment: Some(wgpu::FragmentState {
                        module: &module,
                        entry_point: Some(fragment),
                        compilation_options: wgpu::PipelineCompilationOptions::default(),
                        targets: &[Some(COLOUR_FORMAT.into())],
                    }),
                    primitive: wgpu::PrimitiveState {
                        // Every triangle is counter-clockwise seen from outside; a leaf card that
                        // shows from both sides is two triangles (`docs/technical/meshes.md`).
                        cull_mode: Some(wgpu::Face::Back),
                        ..Default::default()
                    },
                    depth_stencil: Some(wgpu::DepthStencilState {
                        format: DEPTH_FORMAT,
                        depth_write_enabled: Some(true),
                        depth_compare: Some(wgpu::CompareFunction::Less),
                        stencil: wgpu::StencilState::default(),
                        bias: wgpu::DepthBiasState::default(),
                    }),
                    multisample: wgpu::MultisampleState::default(),
                    multiview_mask: None,
                    cache: None,
                })
            };
        WorldPass {
            ground: pipeline("ground", &ground_layout, "vs_ground", "fs_ground"),
            objects: pipeline("objects", &layout, "vs_object", "fs_object"),
            cutouts: pipeline("cutouts", &layout, "vs_object", "fs_cutout"),
            vertices,
            indices,
            plan,
            identity,
            slab_model,
            slab_buffer,
            slab: meshes.slab.clone(),
            ground_map: ground_map.group,
        }
    }

    /// Puts the gate's slab `sunk` of the way into the ground, from 0 (shut) to 1 (gone).
    pub(super) fn set_gate(&self, gpu: &Gpu, sunk: f32) {
        let model = self.slab.model(sunk.clamp(0.0, 1.0) * GateSlab::SUNK);
        gpu.queue.write_buffer(
            &self.slab_buffer,
            0,
            bytemuck::bytes_of(&model.to_cols_array_2d()),
        );
    }

    /// The buffers of the level's meshes and the spans in them of what casts a shadow for a lamp
    /// at `centre` that reaches `reach` metres (`Plan::casters`).
    pub(super) fn casters(
        &self,
        centre: Vec3,
        reach: f32,
    ) -> (&wgpu::Buffer, &wgpu::Buffer, impl Iterator<Item = Span>) {
        (
            &self.vertices,
            &self.indices,
            self.plan.casters(centre, reach),
        )
    }

    /// Draws the viewer's static leaf cards in the same cut-out pipeline as the world's.
    /// The caller sets the view, textures and mesh buffers.
    pub(super) fn draw_cards(&self, pass: &mut wgpu::RenderPass<'_>, cards: &[Span]) {
        if !cards.is_empty() {
            pass.set_pipeline(&self.cutouts);
            pass.set_bind_group(1, &self.identity, &[]);
            for card in cards {
                card.draw(pass);
            }
        }
    }

    /// Draws what `frustum` sees of the level: the ground, then the solid objects and the gate's
    /// slab, then the cut-outs. A cut-out writes depth where it is solid and nothing elsewhere, so
    /// it needs no sorting; it comes last only to spare the solid objects its heavier shader.
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, bindings: &Bindings, frustum: &Frustum) {
        pass.set_bind_group(0, &bindings.group, &[]);
        pass.set_bind_group(1, &self.identity, &[]);
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);

        let visible: Vec<&ChunkDraw> = self
            .plan
            .chunks
            .iter()
            .filter(|chunk| frustum.intersects(&chunk.bounds))
            .collect();
        pass.set_pipeline(&self.ground);
        pass.set_bind_group(2, &self.ground_map, &[]);
        for chunk in &visible {
            chunk.terrain.draw(pass);
        }
        pass.set_pipeline(&self.objects);
        for chunk in &visible {
            chunk.opaque.draw(pass);
        }
        pass.set_bind_group(1, &self.slab_model, &[]);
        self.plan.slab.draw(pass);
        pass.set_bind_group(1, &self.identity, &[]);
        pass.set_pipeline(&self.cutouts);
        for chunk in &visible {
            chunk.cutout.draw(pass);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::layout::wgsl_struct_size;
    use super::*;
    use crate::world::meshes::fixture::first;

    #[test]
    fn the_shader_holds_the_metres_of_one_unit_of_the_ground_uv() {
        let line = format!(
            "const UV_METRES: f32 = {:?};",
            crate::art::terrain::UV_METRES
        );
        assert!(SHADER.contains(&line), "{line}");
    }

    #[test]
    fn the_shader_holds_the_metres_between_two_samples_of_the_grid() {
        let line = format!("const CELL: f32 = {:?};", crate::world::terrain::CELL);
        assert!(SHADER.contains(&line), "{line}");
    }

    #[test]
    fn the_model_matches_the_shader_struct() {
        assert_eq!(
            wgsl_struct_size(SHADER, "Model"),
            size_of::<[[f32; 4]; 4]>()
        );
    }

    #[test]
    fn the_pipelines_read_the_vertex_in_the_order_and_the_formats_the_shader_declares() {
        let types = |format: wgpu::VertexFormat| match format {
            wgpu::VertexFormat::Float32x2 => "vec2<f32>",
            wgpu::VertexFormat::Float32x3 => "vec3<f32>",
            wgpu::VertexFormat::Uint8x4 => "vec4<u32>",
            wgpu::VertexFormat::Unorm8x4 => "vec4<f32>",
            other => panic!("the shader does not read {other:?}"),
        };
        // The varying structs repeat some of these lines, so only `VertexInput`'s own text counts.
        let start = SHADER
            .find("struct VertexInput {")
            .expect("the shader declares VertexInput");
        let input = &SHADER[start..start + SHADER[start..].find('}').expect("it closes")];
        let names = ["position", "uv", "tint", "layers", "weights", "normal"];
        for (attribute, name) in ATTRIBUTES.iter().zip(names) {
            let line = format!(
                "@location({}) {name}: {},",
                attribute.shader_location,
                types(attribute.format)
            );
            assert!(input.contains(&line), "{line}");
        }
        let offsets = ATTRIBUTES.map(|attribute| attribute.offset as usize);
        assert_eq!(
            offsets,
            [
                Vertex::POSITION_OFFSET,
                Vertex::UV_OFFSET,
                Vertex::TINT_OFFSET,
                Vertex::LAYERS_OFFSET,
                Vertex::WEIGHTS_OFFSET,
                Vertex::NORMAL_OFFSET
            ]
        );
        let locations = ATTRIBUTES.map(|attribute| attribute.shader_location);
        assert_eq!(locations, [0, 1, 2, 3, 4, 5]);
    }

    #[test]
    fn the_plan_gives_every_mesh_the_room_after_the_one_before_it() {
        let meshes = &first().meshes;
        let plan = Plan::new(meshes);
        assert_eq!(plan.chunks.len(), meshes.chunks.len());
        let (mut vertices, mut indices) = (0usize, 0usize);
        for (mesh, span) in plan.placed(meshes) {
            assert_eq!(span.base_vertex as usize, vertices);
            assert_eq!(span.first_index as usize, indices);
            assert_eq!(span.index_count as usize, mesh.indices.len());
            vertices += mesh.vertices.len();
            indices += mesh.indices.len();
        }
        assert_eq!(vertices, plan.vertex_count);
        assert_eq!(indices, plan.index_count);
        assert_eq!(
            plan.vertex_count,
            meshes.vertex_count() + meshes.slab.mesh.vertices.len()
        );
        assert_eq!(
            plan.index_count,
            3 * meshes.triangle_count() + meshes.slab.mesh.indices.len()
        );
        assert_eq!(
            plan.slab.index_count as usize,
            meshes.slab.mesh.indices.len()
        );
        for (chunk, draw) in meshes.chunks.iter().zip(&plan.chunks) {
            assert_eq!(draw.bounds, chunk.bounds);
        }
    }

    #[test]
    fn a_triangle_drawn_with_a_spans_base_vertex_finds_its_own_corners_in_the_buffers() {
        // Fills the buffers in memory as the upload does and reads three corners of each mesh back
        // the way the GPU does: the index plus the span's base vertex, in the vertex buffer.
        let meshes = &first().meshes;
        let plan = Plan::new(meshes);
        let mut vertices = vec![0u8; plan.vertex_count * Vertex::SIZE];
        let mut indices = vec![0u8; plan.index_count * size_of::<u32>()];
        let mut written = (0, 0);
        plan.fill(
            meshes,
            |at, bytes| {
                vertices[at..at + bytes.len()].copy_from_slice(bytes);
                written.0 += bytes.len();
            },
            |at, bytes| {
                indices[at..at + bytes.len()].copy_from_slice(bytes);
                written.1 += bytes.len();
            },
        );
        assert_eq!(
            written,
            (vertices.len(), indices.len()),
            "every byte of the buffers is written"
        );
        let index_at = |at: usize| {
            let bytes = &indices[at * 4..at * 4 + 4];
            u32::from_le_bytes(bytes.try_into().expect("four bytes"))
        };
        let mut checked = 0;
        for (mesh, span) in plan.placed(meshes) {
            let count = span.index_count as usize;
            for k in [0, count / 2, count.saturating_sub(1)] {
                if count == 0 {
                    continue;
                }
                let index = index_at(span.first_index as usize + k);
                assert_eq!(index, mesh.indices[k]);
                let corner = (span.base_vertex as usize + index as usize) * Vertex::SIZE;
                let found: Vertex =
                    bytemuck::pod_read_unaligned(&vertices[corner..corner + Vertex::SIZE]);
                assert_eq!(found, mesh.vertices[index as usize]);
                checked += 1;
            }
        }
        assert!(checked > 500, "{checked} corners checked");
    }

    #[test]
    fn a_lamp_casts_from_the_ground_and_the_objects_of_the_chunks_within_its_reach() {
        let level = first();
        let plan = Plan::new(&level.meshes);
        for light in level.world.lights.all() {
            let (at, reach) = (light.position, light.reach);
            let spans: Vec<Span> = plan.casters(at, reach).collect();
            let mut near = 0;
            for chunk in &plan.chunks {
                // How far the box is, axis by axis.
                let below = (chunk.bounds.min - at).max(Vec3::ZERO);
                let above = (at - chunk.bounds.max).max(Vec3::ZERO);
                let within = (below + above).length() <= reach;
                near += usize::from(within);
                for span in [chunk.terrain, chunk.opaque] {
                    if span.index_count > 0 {
                        assert_eq!(spans.contains(&span), within, "{:?}", chunk.bounds);
                    }
                }
                if chunk.cutout.index_count > 0 {
                    assert!(!spans.contains(&chunk.cutout), "leaf cards cast nothing");
                }
            }
            assert!(!spans.contains(&plan.slab), "the gate's slab casts nothing");
            assert!(
                (1..=6).contains(&near),
                "{near} chunks within reach of {at}"
            );
        }
    }

    #[test]
    fn the_buffers_hold_every_triangle_of_the_level_and_the_slab() {
        let meshes = &first().meshes;
        let plan = Plan::new(meshes);
        assert_eq!(plan.index_count % 3, 0);
        // Seed 1: 481 826 triangles in the chunks and 56 in the slab.
        assert!(plan.index_count / 3 > 400_000, "{}", plan.index_count / 3);
        assert!(plan.vertex_count < i32::MAX as usize);
        let empty: Vec<_> = plan
            .placed(meshes)
            .filter(|(_, span)| span.index_count == 0)
            .collect();
        // Most chunks hold ground, so the empty meshes are the objects of chunks that have none.
        assert!(empty.len() < plan.chunks.len() * 3 / 2, "{}", empty.len());
    }
}
