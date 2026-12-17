//! The creatures pass: the monsters, drawn after the world and before the sprites into the same
//! picture. A creature is a rig of parts (`art::creatures`): each part's mesh is uploaded once, in
//! its rest pose, and a frame draws it with the model matrix `placement * pose[part]`, so nothing is
//! made again as a creature moves. The shading is the world's (`shaders/world.wgsl`, `vs_object`
//! and `fs_object`: the same texture array, light and fog), so a part is lit and fogged as a trunk
//! is; only the model matrix differs, and it comes from a buffer with a slot for every part drawn
//! (a dynamic offset), since one frame draws many parts with many matrices.

use std::mem::size_of;
use std::num::NonZeroU64;

use glam::{Mat4, Vec3};

use super::Gpu;
use super::bindings::Bindings;
use super::targets::{COLOUR_FORMAT, DEPTH_FORMAT};
use super::world::{ATTRIBUTES, Cursor, SHADER, Span, mapped_buffer};
use crate::art::creatures::{Act, Rig};
use crate::art::mesh::{Mesh, Vertex};

/// How far apart two model matrices lie in a [`Models`] buffer: the least a dynamic offset can be
/// (the default limit of wgpu, which every adapter meets).
const SLOT_BYTES: u64 = 256;

/// The creatures the renderer knows how to draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Species {
    Mawworm,
}

impl Species {
    const ALL: [Species; 1] = [Species::Mawworm];

    fn rig(self) -> Rig {
        match self {
            Species::Mawworm => Rig::mawworm(),
        }
    }
}

/// One creature of a frame: where it stands, which way it faces and the pose its rig is in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CreatureDraw {
    pub species: Species,
    /// Where it stands on the ground, in metres.
    pub position: Vec3,
    /// Where it faces, 0 north and growing clockwise, in radians.
    pub yaw: f32,
    pub act: Act,
    /// How far through the act it is, from 0 to 1 (`Rig::pose`).
    pub progress: f32,
}

impl CreatureDraw {
    /// The matrix that moves a rig from its own frame (the origin on the ground, facing north) to
    /// where this creature stands and faces: the turn of `Mesh::rotate_yaw`, then the move.
    pub fn placement(&self) -> Mat4 {
        Mat4::from_translation(self.position) * Mat4::from_rotation_y(-self.yaw)
    }
}

/// The model matrices of the parts a pass draws: one 256-byte slot each, in a uniform buffer that a
/// draw reads at a dynamic offset.
pub struct Models {
    buffer: wgpu::Buffer,
    pub(super) group: wgpu::BindGroup,
    capacity: usize,
}

impl Models {
    /// Slots for `capacity` matrices, laid out as `layout` says.
    fn new(gpu: &Gpu, label: &str, layout: &wgpu::BindGroupLayout, capacity: usize) -> Models {
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: capacity as u64 * SLOT_BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &buffer,
                    offset: 0,
                    size: NonZeroU64::new(size_of::<[[f32; 4]; 4]>() as u64),
                }),
            }],
        });
        Models {
            buffer,
            group,
            capacity,
        }
    }

    /// Writes the matrices into slots 0, 1, 2 and so on; a matrix past the capacity is dropped.
    pub(super) fn write(&self, gpu: &Gpu, matrices: &[Mat4]) {
        let mut bytes = vec![[0u8; SLOT_BYTES as usize]; matrices.len().min(self.capacity)];
        for (slot, matrix) in bytes.iter_mut().zip(matrices) {
            slot[..size_of::<[[f32; 4]; 4]>()]
                .copy_from_slice(bytemuck::bytes_of(&matrix.to_cols_array_2d()));
        }
        let bytes = bytes.as_flattened();
        if !bytes.is_empty() {
            gpu.queue.write_buffer(&self.buffer, 0, bytes);
        }
    }

    /// The dynamic offset of slot `slot`.
    pub(super) fn offset(slot: usize) -> u32 {
        (slot as u64 * SLOT_BYTES) as u32
    }
}

/// The pipeline that draws a part with the world's shading and a model matrix from a [`Models`]
/// slot, shared by the creatures and the view-model, and the layout of the slots.
pub struct PartsPipeline {
    pub(super) pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
}

impl PartsPipeline {
    pub fn new(gpu: &Gpu, bindings: &Bindings) -> PartsPipeline {
        let device = &gpu.device;
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("part model layout"),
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
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("parts"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("parts pipeline layout"),
            bind_group_layouts: &[Some(&bindings.layout), Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("parts"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_object"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: Vertex::SIZE as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &ATTRIBUTES,
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_object"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(COLOUR_FORMAT.into())],
            }),
            primitive: wgpu::PrimitiveState {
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
        });
        PartsPipeline { pipeline, layout }
    }

    /// Slots for `capacity` matrices that this pipeline can draw with.
    pub(super) fn models(&self, gpu: &Gpu, label: &str, capacity: usize) -> Models {
        Models::new(gpu, label, &self.layout, capacity)
    }
}

/// Uploads `meshes` into one vertex buffer and one index buffer, and says where each lies.
pub(super) fn upload(
    gpu: &Gpu,
    label: &str,
    meshes: &[&Mesh],
) -> (wgpu::Buffer, wgpu::Buffer, Vec<Span>) {
    let mut cursor = Cursor::default();
    let spans: Vec<Span> = meshes.iter().map(|mesh| cursor.take(mesh)).collect();
    let vertices = mapped_buffer(
        &gpu.device,
        label,
        cursor.vertices * Vertex::SIZE,
        wgpu::BufferUsages::VERTEX,
    );
    let indices = mapped_buffer(
        &gpu.device,
        label,
        cursor.indices * size_of::<u32>(),
        wgpu::BufferUsages::INDEX,
    );
    {
        let mut vertex_view = vertices
            .get_mapped_range_mut(..)
            .expect("a buffer made mapped can be written");
        let mut index_view = indices
            .get_mapped_range_mut(..)
            .expect("a buffer made mapped can be written");
        for (mesh, span) in meshes.iter().zip(&spans) {
            let at = span.base_vertex as usize * Vertex::SIZE;
            vertex_view
                .slice(at..at + mesh.vertex_bytes().len())
                .copy_from_slice(mesh.vertex_bytes());
            let at = span.first_index as usize * size_of::<u32>();
            index_view
                .slice(at..at + mesh.index_bytes().len())
                .copy_from_slice(mesh.index_bytes());
        }
    }
    vertices.unmap();
    indices.unmap();
    (vertices, indices, spans)
}

/// One species: its rig for the poses and where each part's mesh lies in the buffers.
struct Uploaded {
    species: Species,
    rig: Rig,
    parts: Vec<Span>,
}

/// A part to draw this frame: its mesh's span and its slot in the models.
#[derive(Clone, Copy)]
struct Drawn {
    span: Span,
    slot: usize,
}

/// The most parts one frame draws (two worms have 16): the room of the model buffer.
const CAPACITY: usize = 256;

pub struct CreaturePass {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    rigs: Vec<Uploaded>,
    models: Models,
    drawn: Vec<Drawn>,
}

impl CreaturePass {
    /// Uploads the rig of every species.
    pub fn new(gpu: &Gpu, parts: &PartsPipeline) -> CreaturePass {
        let rigs: Vec<(Species, Rig)> = Species::ALL.iter().map(|&s| (s, s.rig())).collect();
        let meshes: Vec<&Mesh> = rigs
            .iter()
            .flat_map(|(_, rig)| rig.parts.iter().map(|part| &part.mesh))
            .collect();
        let (vertices, indices, spans) = upload(gpu, "creature", &meshes);
        let mut spans = spans.into_iter();
        let rigs = rigs
            .into_iter()
            .map(|(species, rig)| {
                let parts = spans.by_ref().take(rig.parts.len()).collect();
                Uploaded {
                    species,
                    rig,
                    parts,
                }
            })
            .collect();
        CreaturePass {
            vertices,
            indices,
            rigs,
            models: parts.models(gpu, "creature models", CAPACITY),
            drawn: Vec::new(),
        }
    }

    /// Poses the creatures of a frame at the play clock's `time` and writes the matrices of every
    /// part, ready for [`CreaturePass::draw`].
    pub fn prepare(&mut self, gpu: &Gpu, creatures: &[CreatureDraw], time: f32) {
        let mut matrices = Vec::new();
        self.drawn.clear();
        for creature in creatures {
            let Some(uploaded) = self.rigs.iter().find(|u| u.species == creature.species) else {
                continue;
            };
            if matrices.len() + uploaded.parts.len() > CAPACITY {
                break;
            }
            let placement = creature.placement();
            let pose = uploaded.rig.pose(creature.act, creature.progress, time);
            for (span, part) in uploaded.parts.iter().zip(&pose) {
                self.drawn.push(Drawn {
                    span: *span,
                    slot: matrices.len(),
                });
                matrices.push(placement * *part);
            }
        }
        self.models.write(gpu, &matrices);
    }

    /// Draws the parts that [`CreaturePass::prepare`] posed.
    pub fn draw(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        bindings: &Bindings,
        parts: &PartsPipeline,
    ) {
        if self.drawn.is_empty() {
            return;
        }
        pass.set_pipeline(&parts.pipeline);
        pass.set_bind_group(0, &bindings.group, &[]);
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
        for drawn in &self.drawn {
            pass.set_bind_group(1, &self.models.group, &[Models::offset(drawn.slot)]);
            drawn.span.draw(pass);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::art::trig::forward_of;

    #[test]
    fn a_placement_turns_a_creature_to_the_way_the_levels_yaw_faces_and_moves_it() {
        // The rig's front is -z, so a yaw of 0 faces north, and the turn must take it where
        // `forward_of` says the yaw faces: a quarter turn clockwise faces east.
        for yaw in [0.0, 0.7, 1.5707964, -2.0, 3.0] {
            let draw = CreatureDraw {
                species: Species::Mawworm,
                position: Vec3::new(10.0, 2.0, -5.0),
                yaw,
                act: Act::Idle,
                progress: 0.0,
            };
            let front = draw.placement().transform_vector3(Vec3::NEG_Z);
            let ahead = forward_of(yaw);
            assert!((front.x - ahead.x).abs() < 1e-5, "{yaw}: {front} {ahead}");
            assert!((front.z - ahead.y).abs() < 1e-5, "{yaw}: {front} {ahead}");
            assert_eq!(front.y, 0.0);
            let foot = draw.placement().transform_point3(Vec3::ZERO);
            assert!((foot - draw.position).length() < 1e-6);
        }
    }

    #[test]
    fn the_placement_does_what_mesh_rotate_yaw_does() {
        let mut mesh = Rig::mawworm().parts[1].mesh.clone();
        let yaw = 1.1;
        let draw = CreatureDraw {
            species: Species::Mawworm,
            position: Vec3::ZERO,
            yaw,
            act: Act::Idle,
            progress: 0.0,
        };
        let by_matrix: Vec<Vec3> = mesh
            .vertices
            .iter()
            .map(|v| draw.placement().transform_point3(v.position()))
            .collect();
        mesh.rotate_yaw(yaw);
        for (turned, vertex) in by_matrix.iter().zip(&mesh.vertices) {
            assert!((*turned - vertex.position()).length() < 1e-4);
        }
    }

    #[test]
    fn the_model_buffer_has_a_slot_for_every_part_of_both_worms() {
        assert!(CAPACITY >= 2 * Rig::mawworm().parts.len());
    }
}
