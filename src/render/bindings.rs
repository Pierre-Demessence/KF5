//! Group 0 of every pass of the picture: the frame's uniform, the texture array and its sampler,
//! and the lamps' shadow maps and theirs, as `shaders/common.wgsl` declares them.

use std::mem::size_of;
use std::num::NonZeroU64;

use super::Gpu;
use super::globals::Globals;
use super::shadows::ShadowMaps;
use super::texture_array::TextureArray;

pub struct Bindings {
    pub layout: wgpu::BindGroupLayout,
    pub group: wgpu::BindGroup,
    uniform: wgpu::Buffer,
    /// The shadow maps and their sampler, which every set made from this one shares.
    shadows: (wgpu::TextureView, wgpu::Sampler),
}

impl Bindings {
    pub fn new(gpu: &Gpu, textures: &TextureArray, shadows: &ShadowMaps) -> Bindings {
        let device = &gpu.device;
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("globals layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        // The shader's struct must fit the buffer: wgpu checks it here.
                        min_binding_size: NonZeroU64::new(size_of::<Globals>() as u64),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::CubeArray,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                    count: None,
                },
            ],
        });
        let shadows = (shadows.cubes.clone(), shadows.sampler.clone());
        Self::with_layout(gpu, layout, textures, shadows)
    }

    /// Another set of the same layout with a uniform of its own: a pass of the same frame that
    /// needs other numbers (the view-model's projection) cannot share the buffer, since every write
    /// of a frame lands before the frame's commands run.
    pub fn another(&self, gpu: &Gpu, textures: &TextureArray) -> Bindings {
        let layout = self.layout.clone();
        Self::with_layout(gpu, layout, textures, self.shadows.clone())
    }

    fn with_layout(
        gpu: &Gpu,
        layout: wgpu::BindGroupLayout,
        textures: &TextureArray,
        shadows: (wgpu::TextureView, wgpu::Sampler),
    ) -> Bindings {
        let device = &gpu.device;
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("globals"),
            size: size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("globals bind group"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&textures.view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&textures.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&shadows.0),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::Sampler(&shadows.1),
                },
            ],
        });
        Bindings {
            layout,
            group,
            uniform,
            shadows,
        }
    }

    /// The numbers the passes of the frames recorded from now on read.
    pub fn write(&self, gpu: &Gpu, globals: &Globals) {
        gpu.queue
            .write_buffer(&self.uniform, 0, bytemuck::bytes_of(globals));
    }
}
