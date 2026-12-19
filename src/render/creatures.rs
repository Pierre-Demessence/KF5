//! The creatures pass: the monsters and the items lying in the world, drawn after the world and
//! before the sprites into the same picture. A creature is a rig of parts (`art::creatures`): each
//! part's mesh is uploaded once, in its rest pose, and a frame draws it with the model matrix
//! `placement * pose[part]`, so nothing is made again as a creature moves. An item is one mesh
//! (`art::items`), drawn with the matrix of where it lies ([`ItemDraw::model`]). The shading is the
//! world's (`shaders/world.wgsl`, `vs_object` and `fs_object`: the same texture array, light and
//! fog), so a part is lit and fogged as a trunk is; only the model matrix differs, and it comes from
//! a buffer with a slot for every part drawn (a dynamic offset), since one frame draws many parts
//! with many matrices. The monsters are lit by the air's own ambient light; the items have a copy
//! of the frame's globals of their own, whose ambient light is lifted to at least [`LYING_AMBIENT`]
//! ([`lying_ambient`]), so that a small dark thing on the dark ravine's floor can be seen to be there.

use std::mem::size_of;
use std::num::NonZeroU64;

use glam::{Mat4, Vec3};

use super::Gpu;
use super::bindings::Bindings;
use super::globals::Globals;
use super::targets::{COLOUR_FORMAT, DEPTH_FORMAT};
use super::texture_array::TextureArray;
use super::world::{ATTRIBUTES, Cursor, SHADER, Span, mapped_buffer};
use crate::art::creatures::{Act, Jolt, Rig};
use crate::art::items::ItemShape;
use crate::art::mesh::{Mesh, Vertex};

/// How far apart two model matrices lie in a [`Models`] buffer: the least a dynamic offset can be
/// (the default limit of wgpu, which every adapter meets).
const SLOT_BYTES: u64 = 256;

/// The least ambient light, in each channel, that lights an item lying in the world. The ravine's
/// air (0.80, 0.83, 0.80) is lifted to it, so that the Rusted Hatchet, the first thing the story
/// sends the player to find, shows against the floor and does not melt into it; the forest's
/// (1.30, 1.34, 1.30) is at or over it already, so the items there are lit as the world is.
pub const LYING_AMBIENT: f32 = 1.3;

/// The ambient light that lights an item lying in the world, in air whose own ambient light is
/// `zone`: the air's own, lifted to [`LYING_AMBIENT`] in each channel that is under it. The
/// monsters keep the air's own.
pub fn lying_ambient(zone: Vec3) -> Vec3 {
    zone.max(Vec3::splat(LYING_AMBIENT))
}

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
    /// How strongly it flashes from the last blow it took, from 0 (not at all) to 1.
    pub flash: f32,
    /// The push of that blow, which the pose adds (`Rig::pose_with_jolt`).
    pub jolt: Jolt,
}

impl CreatureDraw {
    /// The matrix that moves a rig from its own frame (the origin on the ground, facing north) to
    /// where this creature stands and faces: the turn of `Mesh::rotate_yaw`, then the move.
    pub fn placement(&self) -> Mat4 {
        Mat4::from_translation(self.position) * Mat4::from_rotation_y(-self.yaw)
    }
}

/// One item lying in the world: which, where and how it lies (`ItemShape::model` says what the
/// numbers mean).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ItemDraw {
    pub shape: ItemShape,
    /// The ground point it lies at, in metres (the foot of a leaning item).
    pub position: Vec3,
    /// The direction its top or its front faces, 0 north and growing clockwise, in radians.
    pub yaw: f32,
    /// Whether it leans on the bank at the cliff's foot: a weapon then stands on its butt with its
    /// top on the bank, the others lie as they do flat.
    pub leaning: bool,
}

impl ItemDraw {
    /// The matrix that puts the item's mesh where it lies.
    pub fn model(&self) -> Mat4 {
        self.shape.model(self.position, self.yaw, self.leaning)
    }
}

/// The place of `shape`'s mesh among the six of `ItemShape::ALL`, the order they are uploaded in.
pub(super) fn item_index(shape: ItemShape) -> usize {
    ItemShape::ALL
        .iter()
        .position(|&s| s == shape)
        .expect("every shape is in the list of all")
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

/// The most parts one frame draws (two worms have 16, and the level has seven items): the room of
/// the model buffer.
const CAPACITY: usize = 256;

pub struct CreaturePass {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    rigs: Vec<Uploaded>,
    /// Where each item's mesh lies in the buffers, in the order of `ItemShape::ALL`.
    items: Vec<Span>,
    models: Models,
    /// The parts of the creatures, drawn with the frame's own group 0.
    drawn: Vec<Drawn>,
    /// The items, drawn with `lying_bindings`.
    lying: Vec<Drawn>,
    /// Group 0 of the items: the frame's numbers with the ambient light of a lying item. A uniform
    /// of its own, since every write of a frame lands before the frame's commands run.
    lying_bindings: Bindings,
}

impl CreaturePass {
    /// Uploads the rig of every species and the mesh of every item (`items`, in the order of
    /// `ItemShape::ALL`), and makes the group 0 of the items from the shape of `bindings`.
    pub fn new(
        gpu: &Gpu,
        parts: &PartsPipeline,
        bindings: &Bindings,
        textures: &TextureArray,
        items: &[Mesh],
    ) -> CreaturePass {
        assert_eq!(items.len(), ItemShape::ALL.len(), "a mesh for each item");
        let rigs: Vec<(Species, Rig)> = Species::ALL.iter().map(|&s| (s, s.rig())).collect();
        let meshes: Vec<&Mesh> = rigs
            .iter()
            .flat_map(|(_, rig)| rig.parts.iter().map(|part| &part.mesh))
            .chain(items)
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
            items: spans.collect(),
            models: parts.models(gpu, "creature models", CAPACITY),
            drawn: Vec::new(),
            lying: Vec::new(),
            lying_bindings: bindings.another(gpu, textures),
        }
    }

    /// Poses the creatures of a frame at the play clock's `time` (each pushed back by the jolt of
    /// its last blow), puts the items where they lie and writes the matrices of every part, ready
    /// for [`CreaturePass::draw`]. `globals` are the frame's: the items are drawn with a copy whose
    /// ambient light is [`lying_ambient`].
    pub fn prepare(
        &mut self,
        gpu: &Gpu,
        globals: &Globals,
        creatures: &[CreatureDraw],
        items: &[ItemDraw],
        time: f32,
    ) {
        let mut matrices = Vec::new();
        self.drawn.clear();
        self.lying.clear();
        for creature in creatures {
            let Some(uploaded) = self.rigs.iter().find(|u| u.species == creature.species) else {
                continue;
            };
            if matrices.len() + uploaded.parts.len() > CAPACITY {
                break;
            }
            let placement = creature.placement();
            let (act, progress, jolt) = (creature.act, creature.progress, creature.jolt);
            let pose = uploaded.rig.pose_with_jolt(act, progress, time, jolt);
            for (span, part) in uploaded.parts.iter().zip(&pose) {
                self.drawn.push(Drawn {
                    span: *span,
                    slot: matrices.len(),
                });
                matrices.push(placement * *part);
            }
        }
        for item in items {
            if matrices.len() >= CAPACITY {
                break;
            }
            self.lying.push(Drawn {
                span: self.items[item_index(item.shape)],
                slot: matrices.len(),
            });
            matrices.push(item.model());
        }
        if !self.lying.is_empty() {
            let mut lit = *globals;
            lit.ambient = lying_ambient(Vec3::from(globals.ambient)).to_array();
            self.lying_bindings.write(gpu, &lit);
        }
        self.models.write(gpu, &matrices);
    }

    /// Draws the parts and the items that [`CreaturePass::prepare`] posed: the creatures' parts
    /// with `bindings`, the frame's group 0, then the items with their own.
    pub fn draw(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        bindings: &Bindings,
        parts: &PartsPipeline,
    ) {
        if self.drawn.is_empty() && self.lying.is_empty() {
            return;
        }
        pass.set_pipeline(&parts.pipeline);
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
        for (group, drawn) in [
            (&bindings.group, &self.drawn),
            (&self.lying_bindings.group, &self.lying),
        ] {
            if drawn.is_empty() {
                continue;
            }
            pass.set_bind_group(0, group, &[]);
            for part in drawn {
                pass.set_bind_group(1, &self.models.group, &[Models::offset(part.slot)]);
                part.span.draw(pass);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::art::trig::forward_of;
    use crate::world::atmosphere::{FOREST, RAVINE};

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
                flash: 0.0,
                jolt: Jolt::NONE,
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
            flash: 0.0,
            jolt: Jolt::NONE,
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
    fn the_model_buffer_has_a_slot_for_every_part_of_both_worms_and_for_the_levels_items() {
        // The level has seven items; a frame has room for as many again.
        assert!(CAPACITY >= 2 * Rig::mawworm().parts.len() + 14);
    }

    #[test]
    fn an_items_mesh_lies_at_its_shapes_place_in_the_list_of_all_six() {
        for (place, shape) in ItemShape::ALL.iter().enumerate() {
            assert_eq!(item_index(*shape), place, "{shape:?}");
        }
    }

    #[test]
    fn a_lying_item_has_the_ravines_ambient_lifted_to_the_floor_and_the_forests_as_it_is() {
        // The ravine's air is under the floor in every channel, so each is lifted to it.
        assert!(RAVINE.ambient.max_element() < LYING_AMBIENT);
        assert_eq!(lying_ambient(RAVINE.ambient), Vec3::splat(LYING_AMBIENT));
        // The forest's is at the floor in two channels and over it in the third: nothing moves.
        assert!(FOREST.ambient.min_element() >= LYING_AMBIENT);
        assert_eq!(lying_ambient(FOREST.ambient), FOREST.ambient);
        // Each channel stands alone: one over the floor stays, the others are lifted.
        assert_eq!(
            lying_ambient(Vec3::new(0.5, 2.0, 1.0)),
            Vec3::new(LYING_AMBIENT, 2.0, LYING_AMBIENT)
        );
        // Between the two airs the light never falls under the floor or under the air's own.
        for step in 0..=20 {
            let zone = RAVINE.ambient.lerp(FOREST.ambient, step as f32 / 20.0);
            let lit = lying_ambient(zone);
            assert!(lit.cmpge(zone).all() && lit.min_element() >= LYING_AMBIENT);
        }
        // It lights an item and no more than a held one: the cue's floor is the greater.
        const { assert!(LYING_AMBIENT <= crate::render::cue::CUE_AMBIENT) };
    }

    #[test]
    fn an_item_is_drawn_with_the_matrix_of_where_the_art_rests_it() {
        for (shape, leaning) in [
            (ItemShape::Hatchet, true),
            (ItemShape::Hatchet, false),
            (ItemShape::PaddedCoat, false),
        ] {
            let draw = ItemDraw {
                shape,
                position: Vec3::new(10.0, 2.0, -5.0),
                yaw: 0.7,
                leaning,
            };
            assert_eq!(draw.model(), shape.model(draw.position, draw.yaw, leaning));
        }
    }
}
