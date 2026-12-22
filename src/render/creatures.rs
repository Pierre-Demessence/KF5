//! The creatures pass: the monsters, the stranger and the items lying in the world, drawn after the world and
//! before the sprites into the same picture. A creature is a rig of parts (`art::creatures`, and
//! `art::walkers` for the people's shape): each part's mesh is uploaded once, in its rest pose, and
//! a frame draws it with the model matrix `placement * pose[part]`, so nothing is made again as a
//! creature moves. An item is one mesh
//! (`art::items`), drawn with the matrix of where it lies ([`ItemDraw::model`]). The shading is the
//! world's (`shaders/world.wgsl`, `vs_object` and `fs_object`: the same texture array, light and
//! fog), so a part is lit and fogged as a trunk is; only the model matrix differs, and it comes from
//! a buffer with a slot for every part drawn (a dynamic offset), since one frame draws many parts
//! with many matrices. The monsters are lit by the air's own ambient light; the items have a copy
//! of the frame's globals of their own, whose ambient light is lifted to at least [`LYING_AMBIENT`]
//! ([`lying_ambient`]), so that a small dark thing on the dark ravine's floor can be seen to be there.
//! A monster that took a blow flashes: it has a copy of the globals too, from a pool of
//! [`FLASH_POOL`], whose ambient light is lifted toward a hot red by its flash ([`flash_ambient`]),
//! so the shader stays the world's own.

use std::mem::size_of;
use std::num::NonZeroU64;

use glam::{Mat4, Vec3};

use super::bindings::Bindings;
use super::globals::Globals;
use super::targets::{COLOUR_FORMAT, DEPTH_FORMAT};
use super::texture_array::TextureArray;
use super::world::{ATTRIBUTES, Cursor, SHADER, Span, mapped_buffer};
use super::{Actors, Gpu};
use crate::art::creatures::{Act, Jolt, Part, Rig};
use crate::art::items::ItemShape;
use crate::art::mesh::{Mesh, Vertex};
use crate::art::stranger::{Gaze, Stranger};
use crate::art::walkers::{Walk, Walker};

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
/// monsters keep the air's own, but for a flash ([`flash_ambient`]).
pub fn lying_ambient(zone: Vec3) -> Vec3 {
    zone.max(Vec3::splat(LYING_AMBIENT))
}

/// The colour a flash adds to a monster's ambient light, in the light's own units: red with a
/// trace of green and blue, so that the pale skin turns a hot red, whose shading and texture stay,
/// and no green or blue lifts it toward white.
pub const FLASH_COLOUR: Vec3 = Vec3::new(1.0, 0.10, 0.04);

/// How much of [`FLASH_COLOUR`] a flash of 1 adds to the ambient light: the ravine's red 0.80 rises
/// to 4.4, which takes the worm's skin from a dull grey to a bright red in the dark (a flash of 0.8,
/// the scripted blow's, shows 80% of that and keeps more of the skin), and the forest's 1.30 to 4.9.
pub const FLASH_GAIN: f32 = 3.6;

/// How many monsters can flash at once in one frame. Each needs a copy of the frame's globals of its
/// own, since every write of a frame lands before the frame's commands run, so the copies are made
/// once, with the pass. A flash lasts 0.30 s, a swing reaches 3 m at most and the level's monsters
/// stand tens of metres apart, so a fight has one flash at a time and four is room to spare; when
/// more flash, the four strongest do and the others are drawn plain.
pub const FLASH_POOL: usize = 4;

/// The ambient light that lights a monster in air whose own ambient light is `zone`, while it
/// flashes by `flash` (0 not at all, 1 the most; a number out of that range, or not a number, is
/// held to it): the air's own with [`FLASH_GAIN`] times the flash of [`FLASH_COLOUR`] added, so a
/// stronger flash is brighter and, red rising most, redder, in the ravine's air and the forest's
/// alike. The shader reads it as the ambient of the world's own, times the baked tint of the part,
/// so the shading of the monster stays and its colour is carried to red.
pub fn flash_ambient(zone: Vec3, flash: f32) -> Vec3 {
    let flash = if flash > 0.0 { flash.min(1.0) } else { 0.0 };
    zone + FLASH_COLOUR * (FLASH_GAIN * flash)
}

/// The copy of the pool that each creature of a frame is drawn with: `None` for one that is drawn
/// plain (it does not flash, or four others flash more), `Some(copy)` for one that flashes. The
/// strongest flash takes the first copy; flashes of one strength take them in the frame's order.
fn flash_copies(creatures: &[CreatureDraw]) -> Vec<Option<usize>> {
    let mut flashing: Vec<usize> = (0..creatures.len())
        .filter(|&index| creatures[index].flash > 0.0)
        .collect();
    // A stable sort, so that equal flashes keep the frame's order.
    flashing.sort_by(|&a, &b| creatures[b].flash.total_cmp(&creatures[a].flash));
    let mut copies = vec![None; creatures.len()];
    for (copy, &index) in flashing.iter().take(FLASH_POOL).enumerate() {
        copies[index] = Some(copy);
    }
    copies
}

/// The creatures the renderer knows how to draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Species {
    Mawworm,
    Husk,
    Warden,
}

impl Species {
    const ALL: [Species; 3] = [Species::Mawworm, Species::Husk, Species::Warden];

    fn figure(self) -> Figure {
        match self {
            Species::Mawworm => Figure::Rig(Rig::mawworm()),
            Species::Husk => Figure::Walker(Walker::husk()),
            Species::Warden => Figure::Walker(Walker::warden()),
        }
    }
}

/// What a species is posed by: the worm's chain of segments, or a walker's body.
enum Figure {
    Rig(Rig),
    Walker(Walker),
}

impl Figure {
    fn parts(&self) -> &[Part] {
        match self {
            Figure::Rig(rig) => &rig.parts,
            Figure::Walker(walker) => &walker.parts,
        }
    }

    /// One matrix for each part, in the creature's own frame, as `creature` is at `time`.
    fn pose(&self, creature: &CreatureDraw, time: f32) -> Vec<Mat4> {
        let CreatureDraw {
            act,
            progress,
            jolt,
            ..
        } = *creature;
        match self {
            Figure::Rig(rig) => rig.pose_with_jolt(act, progress, time, jolt),
            Figure::Walker(walker) => {
                let walk = Walk {
                    stride: creature.stride,
                    gait: creature.gait,
                };
                walker.pose(act, progress, time, walk, creature.sweep, jolt)
            }
        }
    }
}

/// One creature of a frame: where it stands, which way it faces and the pose it is in. The worm
/// takes no notice of `stride`, `gait` and `sweep`, which are a walker's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CreatureDraw {
    pub species: Species,
    /// Where it stands on the ground, in metres.
    pub position: Vec3,
    /// Where it faces, 0 north and growing clockwise, in radians.
    pub yaw: f32,
    pub act: Act,
    /// How far through the act it is, from 0 to 1 (`Rig::pose`, `Walker::pose`).
    pub progress: f32,
    /// The metres it has walked, and how much it walks now, from 0 to 1 (`art::walkers::Walk`).
    pub stride: f32,
    pub gait: f32,
    /// Whether its attack is the sweep.
    pub sweep: bool,
    /// How strongly it flashes from the last blow it took, from 0 (not at all) to 1.
    pub flash: f32,
    /// The push of that blow, which the pose adds (`Rig::pose_with_jolt`).
    pub jolt: Jolt,
}

impl CreatureDraw {
    /// The matrix that moves a rig from its own frame (the origin on the ground, facing north) to
    /// where this creature stands and faces: the turn of `Mesh::rotate_yaw`, then the move.
    pub fn placement(&self) -> Mat4 {
        placement(self.position, self.yaw)
    }
}

/// The matrix that moves a figure from its own frame to `position`, facing `yaw`.
fn placement(position: Vec3, yaw: f32) -> Mat4 {
    Mat4::from_translation(position) * Mat4::from_rotation_y(-yaw)
}

/// The stranger in a frame: where he sits (the ground at the middle of his rock), which way his
/// rock faces and which way he looks from there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StrangerDraw {
    pub position: Vec3,
    /// 0 north and growing clockwise, in radians.
    pub yaw: f32,
    pub gaze: Gaze,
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
    pub(super) fn new(
        gpu: &Gpu,
        label: &str,
        layout: &wgpu::BindGroupLayout,
        capacity: usize,
    ) -> Models {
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

/// One species: what poses it and where each part's mesh lies in the buffers.
struct Uploaded {
    species: Species,
    figure: Figure,
    parts: Vec<Span>,
}

/// A part to draw this frame: its mesh's span and its slot in the models.
#[derive(Clone, Copy)]
struct Drawn {
    span: Span,
    slot: usize,
}

/// The most parts one frame draws (two worms have 16, three walkers 48, the stranger 16, and the
/// level has seven items): the room of the model buffer.
const CAPACITY: usize = 256;

pub struct CreaturePass {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    species: Vec<Uploaded>,
    stranger: Stranger,
    /// Where each of his parts' meshes lies in the buffers.
    stranger_parts: Vec<Span>,
    /// Where each item's mesh lies in the buffers, in the order of `ItemShape::ALL`.
    items: Vec<Span>,
    models: Models,
    /// The parts of the creatures that do not flash, drawn with the frame's own group 0.
    drawn: Vec<Drawn>,
    /// The items, drawn with `lying_bindings`.
    lying: Vec<Drawn>,
    /// The parts of the creatures that flash, a list for each copy of `flash_bindings`.
    flashing: [Vec<Drawn>; FLASH_POOL],
    /// Group 0 of the items: the frame's numbers with the ambient light of a lying item. A uniform
    /// of its own, since every write of a frame lands before the frame's commands run.
    lying_bindings: Bindings,
    /// Group 0 of the creatures that flash: the frame's numbers with the ambient light of a flash,
    /// a copy for each, since the flashes differ.
    flash_bindings: [Bindings; FLASH_POOL],
}

impl CreaturePass {
    /// Uploads the parts of every species, the stranger and the mesh of every item (`items`, in the
    /// order of `ItemShape::ALL`), and makes the group 0 of the items and the pool of the flashing creatures
    /// from the shape of `bindings`.
    pub fn new(
        gpu: &Gpu,
        parts: &PartsPipeline,
        bindings: &Bindings,
        textures: &TextureArray,
        items: &[Mesh],
        stranger: Stranger,
    ) -> CreaturePass {
        assert_eq!(items.len(), ItemShape::ALL.len(), "a mesh for each item");
        let figures: Vec<(Species, Figure)> =
            Species::ALL.iter().map(|&s| (s, s.figure())).collect();
        let meshes: Vec<&Mesh> = figures
            .iter()
            .flat_map(|(_, figure)| figure.parts())
            .chain(&stranger.parts)
            .map(|part| &part.mesh)
            .chain(items)
            .collect();
        let (vertices, indices, spans) = upload(gpu, "creature", &meshes);
        let mut spans = spans.into_iter();
        let species = figures
            .into_iter()
            .map(|(species, figure)| {
                let parts = spans.by_ref().take(figure.parts().len()).collect();
                Uploaded {
                    species,
                    figure,
                    parts,
                }
            })
            .collect();
        let stranger_parts = spans.by_ref().take(stranger.parts.len()).collect();
        CreaturePass {
            vertices,
            indices,
            species,
            stranger,
            stranger_parts,
            items: spans.collect(),
            models: parts.models(gpu, "creature models", CAPACITY),
            drawn: Vec::new(),
            lying: Vec::new(),
            flashing: std::array::from_fn(|_| Vec::new()),
            lying_bindings: bindings.another(gpu, textures),
            flash_bindings: std::array::from_fn(|_| bindings.another(gpu, textures)),
        }
    }

    /// Poses the creatures of a frame at the play clock's `time` (each pushed back by the jolt of
    /// its last blow) and the stranger, puts the items where they lie and writes the matrices of every part, ready
    /// for [`CreaturePass::draw`]. `globals` are the frame's: the items are drawn with a copy whose
    /// ambient light is [`lying_ambient`], and each creature that flashes (the [`FLASH_POOL`]
    /// strongest, if more do) with a copy of its own whose ambient light is [`flash_ambient`] by
    /// its flash.
    pub fn prepare(&mut self, gpu: &Gpu, globals: &Globals, actors: &Actors, time: f32) {
        let mut matrices = Vec::new();
        self.drawn.clear();
        self.lying.clear();
        self.flashing.iter_mut().for_each(Vec::clear);
        let creatures = &actors.creatures;
        let copies = flash_copies(creatures);
        for (creature, copy) in creatures.iter().zip(copies) {
            let Some(uploaded) = self.species.iter().find(|u| u.species == creature.species) else {
                continue;
            };
            if matrices.len() + uploaded.parts.len() > CAPACITY {
                break;
            }
            let placement = creature.placement();
            let pose = uploaded.figure.pose(creature, time);
            let parts = match copy {
                Some(copy) => &mut self.flashing[copy],
                None => &mut self.drawn,
            };
            for (span, part) in uploaded.parts.iter().zip(&pose) {
                parts.push(Drawn {
                    span: *span,
                    slot: matrices.len(),
                });
                matrices.push(placement * *part);
            }
            if let Some(copy) = copy {
                let mut lit = *globals;
                lit.ambient = flash_ambient(Vec3::from(globals.ambient), creature.flash).to_array();
                self.flash_bindings[copy].write(gpu, &lit);
            }
        }
        if let Some(seated) = &actors.stranger
            && matrices.len() + self.stranger_parts.len() <= CAPACITY
        {
            let placement = placement(seated.position, seated.yaw);
            let pose = self.stranger.pose(seated.gaze, time);
            for (&span, part) in self.stranger_parts.iter().zip(&pose) {
                self.drawn.push(Drawn {
                    span,
                    slot: matrices.len(),
                });
                matrices.push(placement * *part);
            }
        }
        for item in &actors.items {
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
    /// with `bindings`, the frame's group 0, then the items with their own, then each creature that
    /// flashes with its copy.
    pub fn draw(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        bindings: &Bindings,
        parts: &PartsPipeline,
    ) {
        if self.drawn.is_empty() && self.lying.is_empty() && self.flashing.iter().all(Vec::is_empty)
        {
            return;
        }
        pass.set_pipeline(&parts.pipeline);
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
        let flashing = self
            .flash_bindings
            .iter()
            .map(|copy| &copy.group)
            .zip(&self.flashing);
        let groups = [
            (&bindings.group, &self.drawn),
            (&self.lying_bindings.group, &self.lying),
        ];
        for (group, drawn) in groups.into_iter().chain(flashing) {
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
                position: Vec3::new(10.0, 2.0, -5.0),
                yaw,
                ..flashing(0.0)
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
            yaw,
            ..flashing(0.0)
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
    fn the_model_buffer_has_a_slot_for_every_part_of_the_levels_creatures_and_items() {
        let parts = |species: Species| species.figure().parts().len();
        let monsters =
            2 * parts(Species::Mawworm) + 2 * parts(Species::Husk) + parts(Species::Warden);
        // The level has seven items; a frame has room for as many again, and for the stranger.
        assert!(CAPACITY >= monsters + Stranger::new().parts.len() + 14);
    }

    #[test]
    fn every_species_is_posed_with_a_matrix_for_each_of_its_parts() {
        for species in Species::ALL {
            let figure = species.figure();
            let draw = CreatureDraw {
                species,
                ..flashing(0.0)
            };
            assert_eq!(figure.pose(&draw, 1.0).len(), figure.parts().len());
        }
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

    /// A worm, with nothing but its flash that matters to the pool.
    fn flashing(flash: f32) -> CreatureDraw {
        CreatureDraw {
            species: Species::Mawworm,
            position: Vec3::ZERO,
            yaw: 0.0,
            act: Act::Idle,
            progress: 0.0,
            stride: 0.0,
            gait: 0.0,
            sweep: false,
            flash,
            jolt: Jolt::NONE,
        }
    }

    /// How much of the light is red.
    fn red_share(light: Vec3) -> f32 {
        light.x / (light.x + light.y + light.z)
    }

    /// The airs the flash is held to: the ravine's, the forest's and the blends between them.
    fn airs() -> impl Iterator<Item = Vec3> {
        (0..=10).map(|step| RAVINE.ambient.lerp(FOREST.ambient, step as f32 / 10.0))
    }

    #[test]
    fn no_flash_leaves_the_air_as_it_is_whatever_is_given_for_none() {
        for zone in airs().chain([Vec3::ZERO, Vec3::new(0.5, 2.0, 1.0)]) {
            for none in [0.0, -0.5, -1e9, f32::NEG_INFINITY, f32::NAN] {
                assert_eq!(flash_ambient(zone, none), zone, "a flash of {none}");
            }
        }
    }

    #[test]
    fn a_stronger_flash_is_brighter_and_redder_in_every_air() {
        for zone in airs() {
            let mut weaker = flash_ambient(zone, 0.0);
            for step in 1..=20 {
                let lit = flash_ambient(zone, step as f32 / 20.0);
                assert!(lit.cmpgt(weaker).all(), "{zone}: {weaker} then {lit}");
                assert!(
                    red_share(lit) > red_share(weaker),
                    "{zone}: red share {} then {}",
                    red_share(weaker),
                    red_share(lit)
                );
                weaker = lit;
            }
        }
    }

    #[test]
    fn a_flash_raises_red_more_than_green_or_blue() {
        for zone in airs() {
            for flash in [0.1, 0.5, 1.0] {
                let rise = flash_ambient(zone, flash) - zone;
                assert!(
                    rise.x > rise.y && rise.x > rise.z,
                    "{zone} at {flash}: red rises by {}, green by {}, blue by {}",
                    rise.x,
                    rise.y,
                    rise.z
                );
            }
        }
        // Red leads in the light a flash makes, in the ravine's dark: the flash is a red one.
        let most = flash_ambient(RAVINE.ambient, 1.0);
        assert!(most.x > 2.0 * most.y.max(most.z), "{most}");
    }

    #[test]
    fn a_flash_is_held_to_its_range_and_the_light_is_finite_and_never_over_the_gain() {
        for zone in airs() {
            let most = flash_ambient(zone, 1.0);
            for over in [1.0001, 2.0, 1e9, f32::MAX, f32::INFINITY] {
                assert_eq!(flash_ambient(zone, over), most, "a flash of {over}");
            }
            assert!(most.is_finite());
            // Colour is under 1 in each channel, so the light is under the air's by the gain.
            assert!(most.cmple(zone + Vec3::splat(FLASH_GAIN)).all(), "{most}");
        }
    }

    #[test]
    fn the_flash_is_a_red_light_that_adds_and_never_takes() {
        assert!(FLASH_GAIN > 0.0 && FLASH_GAIN.is_finite());
        assert!(FLASH_COLOUR.min_element() >= 0.0 && FLASH_COLOUR.max_element() <= 1.0);
        const { assert!(FLASH_COLOUR.x > FLASH_COLOUR.y && FLASH_COLOUR.x > FLASH_COLOUR.z) };
    }

    #[test]
    fn the_pool_gives_no_creature_a_copy_when_none_flashes() {
        assert_eq!(flash_copies(&[]), Vec::<Option<usize>>::new());
        let plain = [flashing(0.0), flashing(-1.0), flashing(f32::NAN)];
        assert_eq!(flash_copies(&plain), vec![None; plain.len()]);
    }

    #[test]
    fn the_strongest_flash_takes_the_first_copy_and_equal_ones_the_frames_order() {
        let frame = [0.3, 0.0, 0.9, 0.5, 0.9].map(flashing);
        assert_eq!(
            flash_copies(&frame),
            vec![Some(3), None, Some(0), Some(2), Some(1)]
        );
    }

    #[test]
    fn when_more_flash_than_the_pool_holds_the_weakest_are_drawn_plain() {
        // Two more than the pool holds, the weakest first in the frame.
        let count = FLASH_POOL + 2;
        let frame: Vec<CreatureDraw> = (1..=count)
            .map(|n| flashing(n as f32 / count as f32))
            .collect();
        let copies = flash_copies(&frame);
        assert_eq!(copies.len(), count);
        assert_eq!(copies[..2], [None, None], "the two weakest are plain");
        for (place, copy) in copies[2..].iter().enumerate() {
            // The strongest is last in the frame and has the first copy.
            assert_eq!(
                *copy,
                Some(FLASH_POOL - 1 - place),
                "creature {}",
                place + 2
            );
        }
    }

    /// The tables of the Monsters section of `docs/design/look.md`: the colour and the gain of the
    /// flash, and the ambient light each air gives a monster at three flashes (none, a half and
    /// the most), by the air's name.
    fn look_flash() -> (Vec3, f32, Vec<(String, [Vec3; 3])>) {
        let doc = include_str!("../../docs/design/look.md");
        let section = doc
            .split("\n## ")
            .find(|part| part.starts_with("Monsters"))
            .expect("a Monsters section in look.md");
        let light = |cell: &str| -> Option<Vec3> {
            let numbers: Vec<f32> = cell
                .split_whitespace()
                .map(|number| number.parse().ok())
                .collect::<Option<_>>()?;
            let [red, green, blue] = numbers[..] else {
                return None;
            };
            Some(Vec3::new(red, green, blue))
        };
        let (mut flash, mut airs) = (None, Vec::new());
        for line in section.lines().filter(|line| line.starts_with('|')) {
            let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
            match cells[..] {
                [colour, gain] => {
                    if let (Some(colour), Ok(gain)) = (light(colour), gain.parse::<f32>()) {
                        flash = Some((colour, gain));
                    }
                }
                [name, none, half, most] => {
                    if let (Some(none), Some(half), Some(most)) =
                        (light(none), light(half), light(most))
                    {
                        airs.push((name.to_owned(), [none, half, most]));
                    }
                }
                _ => {}
            }
        }
        let (colour, gain) = flash.expect("the flash's colour and gain in look.md");
        (colour, gain, airs)
    }

    #[test]
    fn the_look_document_holds_the_flashs_colour_and_gain_and_the_light_they_give() {
        let (colour, gain, airs) = look_flash();
        assert_eq!(colour, FLASH_COLOUR);
        assert_eq!(gain, FLASH_GAIN);
        assert_eq!(airs.len(), 2, "the ravine's and the forest's");
        for (name, shown) in airs {
            let zone = match name.as_str() {
                "ravine" => RAVINE.ambient,
                "forest" => FOREST.ambient,
                other => panic!("an air called {other}"),
            };
            for (lit, flash) in shown.iter().zip([0.0, 0.5, 1.0]) {
                let made = flash_ambient(zone, flash);
                // The table is written to two places.
                assert!(
                    (made - *lit).abs().max_element() < 0.006,
                    "{name} at {flash}: the code gives {made}, the table {lit}"
                );
            }
        }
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
