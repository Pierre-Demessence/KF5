//! The sprites: the motes that drift through the forest, the fires of the torches and the campfire,
//! each many tongues with a faint halo, and the sparks that rise from them. Each is a soft quad of
//! one of the four small textures of `art::sprites`, drawn after the world into the same picture:
//! tested against the world's depth, so a trunk hides what stands behind it, and never written to
//! it, so no sprite hides another.
//!
//! [`Emitters::batch`] works out every sprite of a frame on the CPU (where it is, how big, how
//! strong), so a test can read them without a GPU; [`SpritePass`] uploads them and
//! `shaders/sprites.wgsl` draws them.

use std::f32::consts::TAU;
use std::mem::{offset_of, size_of};

use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use wgpu::util::{DeviceExt, TextureDataOrder};

use super::Gpu;
use super::bindings::Bindings;
use super::globals::flicker;
use super::targets::{COLOUR_FORMAT, DEPTH_FORMAT};
use crate::art::sprites::{GLOW_WIDE, SpriteId, TONGUE_FOOT};
use crate::art::textures::Texture;
use crate::world::World;

/// The shader: the shared half and the sprites' own.
pub const SHADER: &str = concat!(
    include_str!("shaders/common.wgsl"),
    include_str!("shaders/sprites.wgsl")
);

/// One sprite as the vertex shader reads it, as two `vec4`s. `#[repr(C)]`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Instance {
    /// Where its centre is, in metres.
    pub centre: [f32; 3],
    /// The distance from its centre to the middle of each edge, in metres.
    pub half: f32,
    /// What the texture's colour is multiplied by.
    pub tint: [f32; 3],
    /// What the texture's alpha is multiplied by; 0 draws nothing. The fog takes its share on the
    /// GPU.
    pub opacity: f32,
}

/// How the pipelines read an [`Instance`]: its centre and half-size as the first `vec4` of the
/// vertex shader's input, its tint and opacity as the second.
const ATTRIBUTES: [wgpu::VertexAttribute; 2] = [
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32x4,
        offset: offset_of!(Instance, centre) as u64,
        shader_location: 0,
    },
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32x4,
        offset: offset_of!(Instance, tint) as u64,
        shader_location: 1,
    },
];

/// Most sprites a frame holds; a batch is cut to it.
const CAPACITY: usize = 512;

/// How many motes there are in all. The air's `mote_density` decides how many of them show.
const MOTES: u32 = 56;

/// Half the size of the box the motes fill around the eye, in metres: a mote that leaves it on one
/// side comes in on the other, so the player is always among motes and none is kept far away.
const MOTE_BOX: Vec3 = Vec3::new(16.0, 4.5, 16.0);

/// How far above the eye the box's centre is, so that more of the box is above the ground.
const MOTE_BOX_RISE: f32 = 1.0;

/// How fast the air carries every mote, in metres a second, and how far each mote also wanders
/// around its own path.
const MOTE_WIND: Vec3 = Vec3::new(0.18, 0.02, 0.07);
const MOTE_WANDER: f32 = 0.35;

/// The range of a mote's half-size in metres and of its opacity: each mote has its own.
const MOTE_SIZE: (f32, f32) = (0.15, 0.36);
const MOTE_OPACITY: (f32, f32) = (0.4, 0.8);

/// The eye's heights, in metres, between which the motes thin out to none: mist hangs near the
/// ground, and a player on foot stays far under the lower of the two.
const MOTE_CEILING: (f32, f32) = (30.0, 50.0);

/// The share of the box's half-width, from its centre, at which a mote starts to fade out, so none
/// pops in or out at the box's edge.
const MOTE_FADE_FROM: f32 = 0.6;

/// How much of the density above a mote's own threshold it takes to show it fully: motes come in
/// one by one as the density rises across the pass.
const MOTE_DENSITY_SPAN: f32 = 0.15;

/// How far from the eye a flame and its sparks are drawn, in metres: past the ravine's fog.
const FLAME_RANGE: f32 = 80.0;

/// How much of the light's own swing the size of the flame's tongues follows.
const FLAME_SWING: f32 = 0.6;

/// How many sparks each flame sends up, and how they go: a spark lives this many seconds (each its
/// own, between the two), rises this far, as many flame heights, and sways this far, in metres. It
/// leaves the flame's top from anywhere over the fire's width.
const SPARKS: u32 = 3;
const SPARK_LIFE: (f32, f32) = (1.1, 2.4);
const SPARK_RISE: f32 = 5.0;
const SPARK_SWAY: f32 = 0.07;
const SPARK_SIZE: f32 = 0.035;

/// A fire is many tongues (`SpriteId::Flame`), each born at the fire's foot, rising, shrinking,
/// cooling from yellow-white to orange and fading out, then born again elsewhere in the fire: this
/// many tongues for each metre of the flame's height, so that a bigger fire is fuller and not only
/// larger. A tongue lives this many seconds (its own, between the two), would rise this many flame
/// heights at its first speed (it slows, and rises 0.7 of it by the end of its life), is born this many flame heights tall and from anywhere within this many flame heights
/// of the fire's middle.
const TONGUES_PER_METRE: f32 = 125.0;
const TONGUE_LIFE: (f32, f32) = (0.7, 1.4);
const TONGUE_RISE: f32 = 1.3;
const TONGUE_SIZE: f32 = 0.55;
const TONGUE_SPREAD: f32 = 0.42;
const TONGUE_HOT: Vec3 = Vec3::new(1.0, 0.92, 0.72);
const TONGUE_COOL: Vec3 = Vec3::new(1.0, 0.42, 0.12);

/// How far under its light a tongue is born, in metres: the light is at the top of the torch's cup
/// or among the campfire's logs, and the tongue's foot hides just inside them.
const TONGUE_SINK: f32 = 0.03;

/// The halo round a flame: a glow-textured sprite, upright like the tongues, its middle this many
/// flame heights above the light, in the light's colour made a deeper orange by `HALO_TINT`. It
/// reaches this many flame heights to each side, little past the tongues, and is faint
/// (`HALO_OPACITY` times the light's flicker): the air nearest the fire glows, and the point light
/// warms the walls and the ground further out. A wide, strong halo reads as a ball round the fire.
const HALO_RISE: f32 = 0.7;
const HALO_REACH: f32 = 1.9;
const HALO_TINT: Vec3 = Vec3::new(1.0, 0.85, 0.75);
const HALO_OPACITY: f32 = 0.45;

/// The tint of the motes: not 1, so that they are a little less than white.
const MOTE_TINT: [f32; 3] = [0.96, 0.98, 0.96];

/// A whole number that looks random and depends on `n` alone (one round of a PCG hash). Integer
/// operations only: the same on every machine.
fn hash(n: u32) -> u32 {
    let state = n.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
    let word = ((state >> ((state >> 28) + 4)) ^ state).wrapping_mul(277_803_737);
    (word >> 22) ^ word
}

/// The hash of `n` as a number from 0 up to but not including 1.
fn unit(n: u32) -> f32 {
    (hash(n) >> 8) as f32 / 16_777_216.0
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// 0 up to `from`, 1 from `to` on, a smooth step between.
fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// `v` brought into the range from `-half` up to `half` by whole turns of twice `half`.
fn wrap(v: f32, half: f32) -> f32 {
    v - 2.0 * half * (v / (2.0 * half) + 0.5).floor()
}

/// A flame of the level: the light it burns in.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Flame {
    /// The light's number in `Lights::all`, which seeds its flicker and its sparks.
    index: usize,
    position: Vec3,
    /// The light's colour, which the halo takes.
    colour: Vec3,
    /// How tall the flame is, in metres.
    height: f32,
    /// The light's flicker: how much of its strength it swings by.
    swing: f32,
}

/// The sprites of one frame, by texture. `glows` are the flames' halos.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Batch {
    pub motes: Vec<Instance>,
    pub flames: Vec<Instance>,
    pub glows: Vec<Instance>,
    pub sparks: Vec<Instance>,
}

impl Batch {
    /// The sprites that use `id`'s texture.
    pub fn of(&self, id: SpriteId) -> &[Instance] {
        match id {
            SpriteId::Mote => &self.motes,
            SpriteId::Flame => &self.flames,
            SpriteId::Glow => &self.glows,
            SpriteId::Spark => &self.sparks,
        }
    }

    fn len(&self) -> usize {
        self.motes.len() + self.flames.len() + self.glows.len() + self.sparks.len()
    }
}

/// Where sprites come from: the flames of the level's lights, and the motes, which come from
/// nowhere and fill the air round the eye.
#[derive(Clone, Debug, PartialEq)]
pub struct Emitters {
    flames: Vec<Flame>,
    /// Where the motes are comes from the world's seed, like the scatter's trees and rocks.
    seed: u32,
}

impl Emitters {
    /// One flame for each light of `world` that burns in a flame, and the motes of its seed.
    pub fn new(world: &World) -> Emitters {
        let flames = world
            .lights
            .all()
            .iter()
            .enumerate()
            .filter(|(_, light)| light.flame_height > 0.0)
            .map(|(index, light)| Flame {
                index,
                position: light.position,
                colour: light.colour,
                height: light.flame_height,
                swing: light.flicker,
            })
            .collect();
        Emitters {
            flames,
            seed: hash(world.seed as u32 ^ hash((world.seed >> 32) as u32)),
        }
    }

    /// Every sprite of the frame seen from `eye`, `time` seconds into the play clock, in air whose
    /// motes have `mote_density` (0 none, 1 all).
    pub fn batch(&self, eye: Vec3, time: f32, mote_density: f32) -> Batch {
        let mut batch = Batch::default();
        self.motes(eye, time, mote_density, &mut batch.motes);
        for flame in &self.flames {
            if flame.position.distance(eye) <= FLAME_RANGE {
                flame.draw(time, &mut batch);
            }
        }
        // What the buffer cannot hold is cut, the sparks first, then the halos, then the tongues.
        let mut room = CAPACITY;
        for kind in [
            &mut batch.motes,
            &mut batch.flames,
            &mut batch.glows,
            &mut batch.sparks,
        ] {
            kind.truncate(room);
            room -= kind.len();
        }
        batch
    }

    fn motes(&self, eye: Vec3, time: f32, density: f32, out: &mut Vec<Instance>) {
        let density = density * (1.0 - smoothstep(MOTE_CEILING.0, MOTE_CEILING.1, eye.y));
        if density <= 0.0 {
            return;
        }
        let centre = eye + Vec3::Y * MOTE_BOX_RISE;
        for k in 0..MOTES {
            let random = |salt: u32| unit(self.seed.wrapping_add(k * 16 + salt));
            // A mote shows when the air's density is above its own threshold.
            let present = ((density - random(0)) / MOTE_DENSITY_SPAN).clamp(0.0, 1.0);
            if present <= 0.0 {
                continue;
            }
            let base = Vec3::new(random(1), random(2), random(3)) * MOTE_BOX * 2.0;
            let phase = Vec3::new(random(4), random(5), random(6)) * TAU;
            let wander = Vec3::new(
                (0.5 * time + phase.x).sin(),
                (0.37 * time + phase.y).sin(),
                (0.43 * time + phase.z).sin(),
            ) * MOTE_WANDER;
            let at = base + MOTE_WIND * time + wander - centre;
            let offset = Vec3::new(
                wrap(at.x, MOTE_BOX.x),
                wrap(at.y, MOTE_BOX.y),
                wrap(at.z, MOTE_BOX.z),
            );
            let edge = (offset.abs() / MOTE_BOX).to_array();
            let inside: f32 = edge
                .iter()
                .map(|e| 1.0 - smoothstep(MOTE_FADE_FROM, 1.0, *e))
                .product();
            let twinkle = 0.8 + 0.2 * (1.7 * time + phase.x + phase.z).sin();
            let opacity =
                lerp(MOTE_OPACITY.0, MOTE_OPACITY.1, random(7)) * twinkle * inside * present;
            if opacity <= 0.002 {
                continue;
            }
            out.push(Instance {
                centre: (centre + offset).to_array(),
                half: lerp(MOTE_SIZE.0, MOTE_SIZE.1, random(8)),
                tint: MOTE_TINT,
                opacity,
            });
        }
    }
}

impl Flame {
    /// The flame's tongues, its halo and its sparks at `time`.
    fn draw(&self, time: f32, batch: &mut Batch) {
        let strength = flicker(self.index, self.swing, time);
        // The tongues grow and shrink with the light, by less.
        let swell = 1.0 + FLAME_SWING * (strength - 1.0);
        self.tongues(time, swell, batch);
        batch.glows.push(Instance {
            centre: (self.position + Vec3::Y * (HALO_RISE * self.height)).to_array(),
            half: HALO_REACH * self.height / GLOW_WIDE,
            tint: (self.colour * HALO_TINT).to_array(),
            opacity: HALO_OPACITY * strength,
        });
        let tip = self.position + Vec3::Y * (self.height * swell);
        for s in 0..SPARKS {
            let random = |salt: u32| unit(self.index as u32 * 64 + s * 8 + salt + 0x5eed);
            let life = lerp(SPARK_LIFE.0, SPARK_LIFE.1, random(0));
            // How far through its life the spark is, from 0 as it leaves the flame to 1 as it goes
            // out; each has its own start, so they never go together.
            let age = (time / life + random(1)).fract();
            let start = Vec3::new(random(4) * 2.0 - 1.0, 0.0, random(5) * 2.0 - 1.0)
                * (TONGUE_SPREAD * self.height);
            let sway = start
                + Vec3::new(
                    (TAU * random(2) + 5.0 * age).sin(),
                    0.0,
                    (TAU * random(3) + 4.0 * age).cos(),
                ) * SPARK_SWAY;
            let fade = 1.0 - age;
            batch.sparks.push(Instance {
                centre: (tip + sway + Vec3::Y * (age * SPARK_RISE * self.height)).to_array(),
                half: SPARK_SIZE * (1.0 - 0.5 * age),
                tint: [1.0; 3],
                opacity: fade * fade,
            });
        }
    }

    /// How many tongues the fire is made of.
    fn tongue_count(&self) -> u32 {
        (TONGUES_PER_METRE * self.height).round() as u32
    }

    /// The tongues of the moment, `swell` times their size at rest.
    fn tongues(&self, time: f32, swell: f32, batch: &mut Batch) {
        for k in 0..self.tongue_count() {
            let salt = self.index as u32 * 389 + k * 17;
            let random = |n: u32| unit(salt + n + 0xf13e);
            let life = lerp(TONGUE_LIFE.0, TONGUE_LIFE.1, random(0));
            // How far through its life the tongue is, and which life it is: each life is born at
            // its own place in the fire and has its own size.
            let lives = time / life + random(1);
            let age = lives.fract();
            let place = |n: u32| unit(hash(salt + n) ^ lives.floor() as u32);
            let angle = TAU * place(2);
            let reach = TONGUE_SPREAD * self.height * place(3).sqrt();
            let foot =
                self.position + Vec3::new(angle.cos() * reach, -TONGUE_SINK, angle.sin() * reach);
            let sway = Vec3::new(
                (TAU * random(4) + 7.0 * age).sin(),
                0.0,
                (TAU * random(5) + 6.0 * age).cos(),
            ) * (0.025 * age);
            // It swells out of nothing as it is born, then shrinks as it rises, slowing.
            let born = smoothstep(0.0, 0.18, age);
            let size = TONGUE_SIZE * self.height * swell * lerp(0.75, 1.25, place(6));
            let half = size * (0.55 + 0.45 * born) * (1.0 - 0.55 * age);
            let rise = age * (1.0 - 0.3 * age) * TONGUE_RISE * self.height;
            let fade = (1.0 - age) * (1.0 - age);
            let tint = TONGUE_HOT.lerp(TONGUE_COOL, smoothstep(0.1, 0.8, age));
            batch.flames.push(Instance {
                centre: (foot + sway + Vec3::Y * (rise + TONGUE_FOOT * half)).to_array(),
                half,
                tint: tint.to_array(),
                opacity: born * fade,
            });
        }
    }
}

/// How a sprite is drawn: the vertex shader that places it and how it mixes with what is behind.
struct Look {
    id: SpriteId,
    vertex: &'static str,
    blend: wgpu::BlendState,
}

/// Motes are blended by their alpha, as a speck of dust in the air is; tongues, halos and sparks
/// are light and are added, so that where tongues cross the fire is whiter, as its heart is. The
/// tongues and the halo stand upright, so the tongues point up and the halo's oval stays level.
fn looks() -> [Look; 4] {
    let added = wgpu::BlendState {
        color: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::SrcAlpha,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        },
        // The picture's alpha is not read again: keep what is there.
        alpha: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::Zero,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        },
    };
    [
        Look {
            id: SpriteId::Mote,
            vertex: "vs_facing",
            blend: wgpu::BlendState::ALPHA_BLENDING,
        },
        Look {
            id: SpriteId::Glow,
            vertex: "vs_upright",
            blend: added,
        },
        Look {
            id: SpriteId::Flame,
            vertex: "vs_upright",
            blend: added,
        },
        Look {
            id: SpriteId::Spark,
            vertex: "vs_facing",
            blend: added,
        },
    ]
}

/// Where each kind of sprite goes in the pass: its pipeline and its texture.
struct Kind {
    id: SpriteId,
    pipeline: wgpu::RenderPipeline,
    texture: wgpu::BindGroup,
}

pub struct SpritePass {
    emitters: Emitters,
    kinds: Vec<Kind>,
    /// Every sprite of the frame in `SpriteId::ALL` order: motes first, then the halos, the tongues
    /// and the sparks.
    instances: wgpu::Buffer,
    /// How many of each kind the buffer holds now, in the order of `kinds`.
    counts: [u32; SpriteId::ALL.len()],
}

impl SpritePass {
    /// Uploads the sprites' textures, `chains` being the mip chain of each in `SpriteId::ALL`
    /// order (`Scene::sprites`), and builds one pipeline for each.
    pub fn new(
        gpu: &Gpu,
        bindings: &Bindings,
        world: &World,
        chains: &[Vec<Texture>],
    ) -> SpritePass {
        let device = &gpu.device;
        let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sprite layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        // A sprite does not repeat: past its edge it is clear.
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("sprite sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("sprites"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sprite pipeline layout"),
            bind_group_layouts: &[Some(&bindings.layout), Some(&texture_layout)],
            immediate_size: 0,
        });
        let kinds = looks()
            .into_iter()
            .zip(chains)
            .map(|(look, chain)| {
                let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some(look.id.name()),
                    layout: Some(&layout),
                    vertex: wgpu::VertexState {
                        module: &module,
                        entry_point: Some(look.vertex),
                        compilation_options: wgpu::PipelineCompilationOptions::default(),
                        buffers: &[Some(wgpu::VertexBufferLayout {
                            array_stride: size_of::<Instance>() as u64,
                            step_mode: wgpu::VertexStepMode::Instance,
                            attributes: &ATTRIBUTES,
                        })],
                    },
                    fragment: Some(wgpu::FragmentState {
                        module: &module,
                        entry_point: Some("fs_sprite"),
                        compilation_options: wgpu::PipelineCompilationOptions::default(),
                        targets: &[Some(wgpu::ColorTargetState {
                            format: COLOUR_FORMAT,
                            blend: Some(look.blend),
                            write_mask: wgpu::ColorWrites::ALL,
                        })],
                    }),
                    primitive: wgpu::PrimitiveState {
                        topology: wgpu::PrimitiveTopology::TriangleStrip,
                        ..Default::default()
                    },
                    // Hidden by the world, hiding nothing.
                    depth_stencil: Some(wgpu::DepthStencilState {
                        format: DEPTH_FORMAT,
                        depth_write_enabled: Some(false),
                        depth_compare: Some(wgpu::CompareFunction::Less),
                        stencil: wgpu::StencilState::default(),
                        bias: wgpu::DepthBiasState::default(),
                    }),
                    multisample: wgpu::MultisampleState::default(),
                    multiview_mask: None,
                    cache: None,
                });
                let texture = upload(gpu, look.id, chain);
                let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
                let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some(look.id.name()),
                    layout: &texture_layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::TextureView(&view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::Sampler(&sampler),
                        },
                    ],
                });
                Kind {
                    id: look.id,
                    pipeline,
                    texture: group,
                }
            })
            .collect();
        let instances = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sprite instances"),
            size: (CAPACITY * size_of::<Instance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        SpritePass {
            emitters: Emitters::new(world),
            kinds,
            instances,
            counts: [0; SpriteId::ALL.len()],
        }
    }

    /// Works out the sprites of the frame about to be recorded and uploads them.
    pub fn prepare(&mut self, gpu: &Gpu, eye: Vec3, time: f32, mote_density: f32) {
        let batch = self.emitters.batch(eye, time, mote_density);
        let mut all: Vec<Instance> = Vec::with_capacity(batch.len());
        for (kind, count) in self.kinds.iter().zip(&mut self.counts) {
            let of = batch.of(kind.id);
            *count = of.len() as u32;
            all.extend_from_slice(of);
        }
        if !all.is_empty() {
            gpu.queue
                .write_buffer(&self.instances, 0, bytemuck::cast_slice(&all));
        }
    }

    /// Draws the sprites [`prepare`](Self::prepare) uploaded, over the world.
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, bindings: &Bindings) {
        let stride = size_of::<Instance>() as u64;
        let mut first = 0u64;
        pass.set_bind_group(0, &bindings.group, &[]);
        for (kind, count) in self.kinds.iter().zip(self.counts) {
            let bytes = u64::from(count) * stride;
            if count > 0 {
                pass.set_pipeline(&kind.pipeline);
                pass.set_bind_group(1, &kind.texture, &[]);
                pass.set_vertex_buffer(0, self.instances.slice(first..first + bytes));
                pass.draw(0..4, 0..count);
            }
            first += bytes;
        }
    }
}

/// A sprite's texture on the GPU with every mip level of `chain`, in display values like the rest
/// (D3).
fn upload(gpu: &Gpu, id: SpriteId, chain: &[Texture]) -> wgpu::Texture {
    let top = &chain[0];
    let data: Vec<u8> = chain.iter().flat_map(|t| t.rgba.iter().copied()).collect();
    gpu.device.create_texture_with_data(
        &gpu.queue,
        &wgpu::TextureDescriptor {
            label: Some(id.name()),
            size: wgpu::Extent3d {
                width: top.width,
                height: top.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: chain.len() as u32,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        },
        TextureDataOrder::LayerMajor,
        &data,
    )
}

#[cfg(test)]
mod tests {

    use glam::Vec3Swizzles;

    use super::*;
    use crate::world::meshes::fixture::first;

    fn emitters() -> Emitters {
        Emitters::new(&first().world)
    }

    #[test]
    fn an_instance_is_the_two_vec4s_the_shader_reads() {
        assert_eq!(size_of::<Instance>(), 32);
        assert_eq!(offset_of!(Instance, centre), 0);
        assert_eq!(offset_of!(Instance, half), 12);
        assert_eq!(offset_of!(Instance, tint), 16);
        assert_eq!(offset_of!(Instance, opacity), 28);
        assert!(SHADER.contains("@location(0) centre_half: vec4<f32>"));
        assert!(SHADER.contains("@location(1) tint_opacity: vec4<f32>"));
        // Both are read as a `vec4<f32>`, the first from the centre and the second from the tint.
        assert!(
            ATTRIBUTES
                .iter()
                .all(|attribute| attribute.format == wgpu::VertexFormat::Float32x4)
        );
        assert_eq!(ATTRIBUTES.map(|attribute| attribute.offset), [0, 16]);
        assert_eq!(
            ATTRIBUTES.map(|attribute| attribute.shader_location),
            [0, 1]
        );
    }

    #[test]
    fn every_look_has_its_vertex_shader_in_the_source() {
        for look in looks() {
            assert!(
                SHADER.contains(&format!("fn {}(", look.vertex)),
                "{}",
                look.vertex
            );
        }
        assert!(SHADER.contains("fn fs_sprite("));
        let ids: Vec<SpriteId> = looks().iter().map(|look| look.id).collect();
        assert_eq!(ids, SpriteId::ALL);
    }

    #[test]
    fn the_hash_spreads_its_units_evenly_over_zero_to_one() {
        assert_eq!(hash(7), hash(7));
        assert_ne!(hash(1), hash(2));
        for n in 0..10_000 {
            let u = unit(n);
            assert!((0.0..1.0).contains(&u), "{n}: {u}");
        }
        let mean = (0..10_000).map(|n| f64::from(unit(n))).sum::<f64>() / 10_000.0;
        assert!((mean - 0.5).abs() < 0.02, "{mean}");
    }

    #[test]
    fn wrap_brings_a_value_into_the_box_by_whole_turns() {
        assert_eq!(wrap(0.0, 5.0), 0.0);
        assert_eq!(wrap(7.0, 5.0), -3.0);
        assert_eq!(wrap(-7.0, 5.0), 3.0);
        assert_eq!(wrap(25.0, 5.0), 5.0 - 10.0);
        for k in -50..50 {
            let w = wrap(k as f32 * 0.73, 5.0);
            assert!((-5.0..5.0).contains(&w), "{k}: {w}");
        }
    }

    #[test]
    fn there_is_a_flame_for_each_torch_and_the_campfire_and_none_for_a_waystone() {
        let lights = &first().world.lights;
        let emitters = emitters();
        assert_eq!(emitters.flames.len(), 5);
        for flame in &emitters.flames {
            assert!(lights.all()[flame.index].flame_height > 0.0);
            assert_eq!(lights.all()[flame.index].position, flame.position);
        }
    }

    /// A batch of `flame` alone, seen from beside it.
    fn alone(flame: Flame, time: f32) -> Batch {
        let eye = flame.position + Vec3::new(2.0, 0.0, 0.0);
        Emitters {
            flames: vec![flame],
            seed: 7,
        }
        .batch(eye, time, 0.0)
    }

    #[test]
    fn a_fire_is_its_tongues_rising_from_its_light_in_a_faint_halo_with_sparks_above() {
        let emitters = emitters();
        let torch = *emitters
            .flames
            .iter()
            .min_by(|a, b| a.height.total_cmp(&b.height))
            .unwrap();
        let campfire = *emitters
            .flames
            .iter()
            .max_by(|a, b| a.height.total_cmp(&b.height))
            .unwrap();
        // A bigger fire is fuller, not only larger.
        assert!(campfire.tongue_count() > torch.tongue_count());
        assert!(torch.tongue_count() >= 20, "{}", torch.tongue_count());
        for flame in [torch, campfire] {
            let batch = alone(flame, 1.3);
            assert_eq!(batch.flames.len(), flame.tongue_count() as usize);
            let most = 1.0 + FLAME_SWING * flame.swing;
            for tongue in &batch.flames {
                let at = Vec3::from(tongue.centre) - flame.position;
                // Born within the fire's width, a little under the light, and gone before it
                // has risen two flame heights.
                assert!(
                    at.xz().length() <= TONGUE_SPREAD * flame.height + 0.04,
                    "{at}"
                );
                assert!(at.y > -TONGUE_SINK && at.y < 2.0 * flame.height, "{at}");
                assert!(tongue.half <= TONGUE_SIZE * flame.height * 1.25 * most + 1e-6);
                assert!((0.0..=1.0).contains(&tongue.opacity));
            }
            // At any moment some tongues are bright and fresh: the fire never goes out.
            let bright = batch.flames.iter().filter(|i| i.opacity > 0.5).count();
            assert!(bright >= 3, "{bright}");

            assert_eq!(batch.glows.len(), 1, "one glow round the fire");
            let halo = batch.glows[0];
            assert_eq!(
                Vec3::from(halo.centre),
                flame.position + Vec3::Y * (HALO_RISE * flame.height)
            );
            // It reaches little past the tongues, and it is faint: not a ball round the fire.
            let reach = halo.half * GLOW_WIDE;
            assert!((reach - HALO_REACH * flame.height).abs() < 1e-5);
            assert!(reach < 1.0, "{reach}");
            assert!(halo.opacity > 0.0 && halo.opacity <= HALO_OPACITY * most + 1e-6);

            assert_eq!(batch.sparks.len(), SPARKS as usize);
            for spark in &batch.sparks {
                assert!(
                    spark.centre[1] > flame.position.y,
                    "a spark rises over the fire"
                );
                assert!((0.0..=1.0).contains(&spark.opacity));
                assert!(spark.half <= SPARK_SIZE && spark.half >= SPARK_SIZE * 0.5);
            }
        }
    }

    #[test]
    fn a_tongue_rises_and_fades_then_is_born_again_elsewhere_in_the_fire() {
        let flame = emitters().flames[0];
        let tongue_at = |time: f32| alone(flame, time).flames[0];
        let mut rose = 0;
        let mut reborn = 0;
        let mut last = tongue_at(0.0);
        for step in 1..600 {
            let now = tongue_at(step as f32 * 0.01);
            if now.centre[1] >= last.centre[1] {
                rose += 1;
            } else {
                reborn += 1;
                let moved = Vec3::from(now.centre)
                    .xz()
                    .distance(Vec3::from(last.centre).xz());
                assert!(moved > 1e-3, "a new life starts elsewhere: {moved}");
                assert!(now.opacity < 0.5, "a new tongue swells out of nothing");
            }
            last = now;
        }
        assert!(rose > 500, "{rose}");
        assert!(reborn >= 3, "it lives about a second: {reborn}");
    }

    #[test]
    fn a_spark_rises_while_it_fades_and_starts_again_when_it_goes_out() {
        let emitters = emitters();
        let flame = emitters.flames[0];
        let eye = flame.position + Vec3::new(2.0, 0.0, 0.0);
        // How far above the fire's top the first spark is, and how bright it is: the top moves
        // with the light's flicker, which is not the spark's own rise.
        let spark_at = |time: f32| {
            let batch = emitters.batch(eye, time, 0.0);
            let swell = 1.0 + FLAME_SWING * (flicker(flame.index, flame.swing, time) - 1.0);
            let tip = flame.position.y + flame.height * swell;
            let spark = batch
                .sparks
                .iter()
                .find(|i| Vec3::from(i.centre).xz().distance(flame.position.xz()) < 0.5)
                .expect("a spark is drawn");
            (spark.centre[1] - tip, spark.opacity)
        };
        let mut rose = 0;
        let mut restarted = 0;
        let (mut last_rise, mut last_opacity) = spark_at(0.0);
        for step in 1..600 {
            let (rise, opacity) = spark_at(step as f32 * 0.01);
            if rise >= last_rise {
                rose += 1;
                assert!(opacity <= last_opacity + 1e-3, "it fades as it rises");
            } else {
                restarted += 1;
                assert!(opacity > last_opacity, "a new spark is bright again");
                assert!(rise < 0.1, "a new spark leaves from the tip: {rise}");
            }
            (last_rise, last_opacity) = (rise, opacity);
        }
        assert!(rose > 500, "{rose}");
        assert!(restarted >= 1, "it was reborn at least once in six seconds");
    }

    #[test]
    fn nothing_burns_beyond_the_range_of_the_flames() {
        let emitters = emitters();
        let flame = emitters.flames[0];
        let alone = Emitters {
            flames: vec![flame],
            seed: emitters.seed,
        };
        let far = flame.position + Vec3::new(FLAME_RANGE + 1.0, 0.0, 0.0);
        let batch = alone.batch(far, 0.0, 0.0);
        assert_eq!(batch.len(), 0);
        let close = flame.position + Vec3::new(FLAME_RANGE - 1.0, 0.0, 0.0);
        let batch = alone.batch(close, 0.0, 0.0);
        assert_eq!(batch.flames.len(), flame.tongue_count() as usize);
        assert_eq!(batch.glows.len(), 1);
        assert_eq!(batch.sparks.len(), SPARKS as usize);
    }

    #[test]
    fn air_without_motes_has_none_and_the_forest_has_them_all() {
        let emitters = emitters();
        let eye = Vec3::new(120.0, 3.0, 40.0);
        assert!(emitters.batch(eye, 2.0, 0.0).motes.is_empty());
        let all = emitters.batch(eye, 2.0, 1.0).motes;
        assert!(all.len() > MOTES as usize / 2, "{}", all.len());
        assert!(all.len() <= MOTES as usize);
        let half = emitters.batch(eye, 2.0, 0.5).motes;
        assert!(
            half.len() < all.len() && !half.is_empty(),
            "{} of {}",
            half.len(),
            all.len()
        );
    }

    #[test]
    fn the_motes_thin_out_with_height_and_none_hang_high_above_the_ground() {
        let emitters = emitters();
        let count = |height: f32| {
            emitters
                .batch(Vec3::new(150.0, height, 10.0), 2.0, 1.0)
                .motes
                .len()
        };
        let low = count(3.0);
        assert!(low > MOTES as usize / 2, "{low}");
        assert!(
            count(MOTE_CEILING.0 - 1.0) > MOTES as usize / 2,
            "all stay below the ceiling"
        );
        let between = count((MOTE_CEILING.0 + MOTE_CEILING.1) / 2.0);
        assert!(between < low, "{between} of {low}");
        assert_eq!(count(MOTE_CEILING.1), 0);
        assert_eq!(count(200.0), 0);
    }

    #[test]
    fn motes_fill_the_box_round_the_eye_and_fade_out_at_its_edge() {
        let emitters = emitters();
        for (eye, time) in [
            (Vec3::new(0.0, 1.6, 0.0), 0.0),
            (Vec3::new(146.0, 4.0, -3.0), 31.7),
            (Vec3::new(-500.0, 20.0, 900.0), 1234.5),
        ] {
            let centre = eye + Vec3::Y * MOTE_BOX_RISE;
            for mote in emitters.batch(eye, time, 1.0).motes {
                let offset = Vec3::from(mote.centre) - centre;
                let edge = offset.abs() / MOTE_BOX;
                assert!(edge.max_element() <= 1.0 + 1e-4, "{offset}");
                if edge.max_element() > 0.95 {
                    assert!(mote.opacity < 0.05, "{offset}: {}", mote.opacity);
                }
                assert!(mote.half >= MOTE_SIZE.0 && mote.half <= MOTE_SIZE.1);
                assert!(mote.opacity > 0.0 && mote.opacity <= MOTE_OPACITY.1);
            }
        }
    }

    #[test]
    fn motes_are_the_same_every_time_and_move_slowly() {
        let emitters = emitters();
        let eye = Vec3::new(150.0, 2.0, 10.0);
        let a = emitters.batch(eye, 5.0, 1.0);
        assert_eq!(a, emitters.batch(eye, 5.0, 1.0));
        // A tenth of a second later every visible mote is within a few centimetres of one that was
        // there (the wind and the wandering are under a metre a second).
        let b = emitters.batch(eye, 5.1, 1.0);
        let visible = |m: &&Instance| m.opacity > 0.1;
        for mote in b.motes.iter().filter(visible) {
            let nearest = a
                .motes
                .iter()
                .map(|other| Vec3::from(other.centre).distance(Vec3::from(mote.centre)))
                .fold(f32::MAX, f32::min);
            assert!(nearest < 0.1, "{nearest}");
        }
        // Standing still, they are not still: after ten seconds they are elsewhere.
        let c = emitters.batch(eye, 15.0, 1.0);
        assert_ne!(a.motes, c.motes);
    }

    #[test]
    fn walking_a_long_way_keeps_the_motes_round_the_eye() {
        let emitters = emitters();
        let mut counts = Vec::new();
        for step in 0..40 {
            let eye = Vec3::new(100.0 + step as f32 * 7.3, 2.0, 5.0);
            counts.push(emitters.batch(eye, 3.0, 1.0).motes.len());
        }
        let (least, most) = (counts.iter().min().unwrap(), counts.iter().max().unwrap());
        assert!(
            *least > MOTES as usize / 2 && *most <= MOTES as usize,
            "{counts:?}"
        );
    }

    /// More fires than the buffer holds: the motes keep their places, then the tongues, then the
    /// halos, and what is cut is the sparks first, to the last instance.
    #[test]
    fn a_batch_cut_to_the_buffer_keeps_the_motes_then_the_tongues_and_cuts_the_sparks() {
        let eye = Vec3::new(0.0, 1.6, 0.0);
        let small = |index: usize| Flame {
            index,
            position: eye + Vec3::new(2.0, 0.0, 0.0),
            colour: Vec3::new(1.0, 0.7, 0.4),
            height: 0.04,
            swing: 0.3,
        };
        let tongues = small(0).tongue_count() as usize;
        assert_eq!(tongues, 5);
        let batch_of = |count: usize| {
            let flames = (0..count).map(small).collect();
            Emitters { flames, seed: 7 }.batch(eye, 0.0, 1.0)
        };
        let alone = batch_of(0);
        assert!(
            !alone.motes.is_empty(),
            "the motes are what the cut must keep"
        );

        // 60 fires fit with their halos, and their 180 sparks are cut to what is left.
        let some = batch_of(60);
        assert_eq!(some.motes.len(), alone.motes.len());
        assert_eq!((some.flames.len(), some.glows.len()), (60 * tongues, 60));
        assert_eq!(some.sparks.len(), CAPACITY - some.motes.len() - 360);
        assert_eq!(some.len(), CAPACITY);

        // 90 fires' tongues fit, their halos are cut to what is left and no spark is.
        let many = batch_of(90);
        assert_eq!(many.motes.len(), alone.motes.len());
        assert_eq!(many.flames.len(), 90 * tongues);
        assert_eq!(many.glows.len(), CAPACITY - many.motes.len() - 450);
        assert!(many.sparks.is_empty());
        assert_eq!(many.len(), CAPACITY);

        // 200 do not: the tongues are cut to what the motes leave and nothing else is left.
        let more = batch_of(200);
        assert_eq!(more.motes.len(), alone.motes.len());
        assert_eq!(more.flames.len(), CAPACITY - more.motes.len());
        assert!(more.glows.is_empty() && more.sparks.is_empty());
        assert_eq!(more.len(), CAPACITY);
    }

    #[test]
    fn a_batch_never_holds_more_than_the_buffer() {
        let emitters = emitters();
        let eye = emitters.flames[0].position;
        let batch = emitters.batch(eye, 0.0, 1.0);
        assert!(batch.len() <= CAPACITY);
        assert!(batch.len() > 0);
        // Every fire of the level and all the motes at once leave room: nothing of it is cut.
        let fires: usize = emitters
            .flames
            .iter()
            .map(|flame| flame.tongue_count() as usize + 1 + SPARKS as usize)
            .sum();
        assert!(MOTES as usize + fires < CAPACITY, "{fires}");
        assert_eq!(
            batch.len(),
            SpriteId::ALL
                .iter()
                .map(|id| batch.of(*id).len())
                .sum::<usize>()
        );
    }
}
