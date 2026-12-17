//! Enlarges an image into any target with linear filtering: the picture replaces the target, with
//! the fade and the dim applied, and the overlay image is laid over it.

use std::mem::size_of;
use std::num::NonZeroU64;

use wgpu::util::DeviceExt;

use super::Gpu;
use super::targets::Picture;

/// How the enlarged image meets what the target already holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Clears the target and writes the image over all of it, no blending.
    Replace,
    /// Keeps the target and blends the image over it. The image holds premultiplied colour (so the
    /// filter does not bleed the colour of transparent texels into an edge) and the blend is
    /// `colour + target * (1 - alpha)`. The target's alpha stays as it is, so a target that is
    /// opaque stays opaque.
    Over,
}

impl Mode {
    fn blend(self) -> Option<wgpu::BlendState> {
        match self {
            Mode::Replace => None,
            Mode::Over => Some(wgpu::BlendState {
                color: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::One,
                    dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                    operation: wgpu::BlendOperation::Add,
                },
                alpha: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::Zero,
                    dst_factor: wgpu::BlendFactor::One,
                    operation: wgpu::BlendOperation::Add,
                },
            }),
        }
    }

    fn load(self) -> wgpu::LoadOp<wgpu::Color> {
        match self {
            Mode::Replace => wgpu::LoadOp::Clear(wgpu::Color::BLACK),
            Mode::Over => wgpu::LoadOp::Load,
        }
    }
}

/// What the present shader does to the image's colour: a tint mixed in (the flash of a hurt or of
/// a waystone's touch), then the fade and the dim multiplied. `#[repr(C)]` and mirrored by
/// `struct Grade` in `shaders/present.wgsl` (a test compares the two).
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub struct Grade {
    /// 1 shows the image, 0 turns it black.
    pub fade: f32,
    /// A brightness multiplier: 1 changes nothing, 0.25 shows a quarter of the light.
    pub dim: f32,
    /// How much of `tint` replaces the image's colour, from 0 (none) to 1 (all of it).
    pub tint_amount: f32,
    /// Starts `tint` on the 16-byte line a `vec3` takes in a uniform.
    padding: f32,
    /// The colour the image is mixed toward, in display values.
    pub tint: [f32; 3],
    /// Fills the struct to 32 bytes.
    padding_end: f32,
}

impl Grade {
    /// Leaves the image as it is.
    pub const NONE: Self = Self {
        fade: 1.0,
        dim: 1.0,
        tint_amount: 0.0,
        padding: 0.0,
        tint: [0.0; 3],
        padding_end: 0.0,
    };

    /// A `fade` and a `dim`, each held between 0 and 1, and no tint.
    pub fn new(fade: f32, dim: f32) -> Self {
        Self {
            fade: fade.clamp(0.0, 1.0),
            dim: dim.clamp(0.0, 1.0),
            ..Self::NONE
        }
    }

    /// The same grade with `amount` (held between 0 and 1) of `colour` mixed into the image.
    pub fn tinted(self, colour: [f32; 3], amount: f32) -> Self {
        Self {
            tint: colour,
            tint_amount: amount.clamp(0.0, 1.0),
            ..self
        }
    }
}

pub struct PresentPass {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    grade: wgpu::Buffer,
    mode: Mode,
}

/// A picture ready to be enlarged: the bind group holds its image.
pub struct Presentable {
    pub picture: Picture,
    bind_group: wgpu::BindGroup,
}

const SHADER: &str = include_str!("shaders/present.wgsl");

impl PresentPass {
    /// A pass that draws into targets of `target_format`, in `mode`, with no fade and no dim until
    /// [`PresentPass::set_grade`] says otherwise.
    pub fn new(gpu: &Gpu, target_format: wgpu::TextureFormat, mode: Mode) -> Self {
        let device = &gpu.device;
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("present layout"),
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
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        // The shader's struct must fit the buffer: wgpu checks it here.
                        min_binding_size: NonZeroU64::new(size_of::<Grade>() as u64),
                    },
                    count: None,
                },
            ],
        });
        // Bilinear at any scale: no hard blocks, whatever the picture's lines and the window's
        // height. The edges clamp, so the border texels are not mixed with the opposite side.
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("present sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let grade = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("present grade"),
            contents: bytemuck::bytes_of(&Grade::NONE),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("present"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("present pipeline layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("present"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: mode.blend(),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        Self {
            pipeline,
            layout,
            sampler,
            grade,
            mode,
        }
    }

    /// Binds `picture`'s colour image.
    pub fn bind(&self, gpu: &Gpu, picture: Picture) -> Presentable {
        let bind_group = self.bind_image(gpu, &picture.colour);
        Presentable {
            picture,
            bind_group,
        }
    }

    /// Binds `image` with the pass's sampler and grade.
    pub fn bind_image(&self, gpu: &Gpu, image: &wgpu::TextureView) -> wgpu::BindGroup {
        gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("present bind group"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(image),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: self.grade.as_entire_binding(),
                },
            ],
        })
    }

    /// The fade and the dim of the frames recorded from now on.
    pub fn set_grade(&self, gpu: &Gpu, grade: Grade) {
        gpu.queue
            .write_buffer(&self.grade, 0, bytemuck::bytes_of(&grade));
    }

    /// Draws the enlarged picture into `target`.
    pub fn record(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        presentable: &Presentable,
        target: &wgpu::TextureView,
    ) {
        self.record_bound(encoder, &presentable.bind_group, target);
    }

    /// Draws the image of `bind_group` (from [`PresentPass::bind_image`]) into `target`.
    pub fn record_bound(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        bind_group: &wgpu::BindGroup,
        target: &wgpu::TextureView,
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("present"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: self.mode.load(),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, bind_group, &[]);
        pass.draw(0..3, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::super::layout::wgsl_struct_size;
    use super::*;

    #[test]
    fn the_grade_matches_the_shader_struct() {
        assert_eq!(size_of::<Grade>(), wgsl_struct_size(SHADER, "Grade"));
        assert_eq!(size_of::<Grade>(), 32);
        assert_eq!(std::mem::offset_of!(Grade, fade), 0);
        assert_eq!(std::mem::offset_of!(Grade, dim), 4);
        assert_eq!(std::mem::offset_of!(Grade, tint_amount), 8);
        assert_eq!(std::mem::offset_of!(Grade, tint), 16);
    }

    #[test]
    fn a_grade_holds_the_fade_and_the_dim_between_0_and_1() {
        assert_eq!(Grade::new(0.5, 0.25).fade, 0.5);
        assert_eq!(Grade::new(0.5, 0.25).dim, 0.25);
        assert_eq!(Grade::new(-1.0, 2.0), Grade::new(0.0, 1.0));
        assert_eq!(Grade::new(1.0, 1.0), Grade::NONE);
    }

    #[test]
    fn a_tint_is_held_between_0_and_1_and_leaves_the_fade_and_the_dim() {
        let grade = Grade::new(0.5, 0.25).tinted([0.6, 0.0, 0.0], 2.0);
        assert_eq!((grade.fade, grade.dim), (0.5, 0.25));
        assert_eq!((grade.tint_amount, grade.tint), (1.0, [0.6, 0.0, 0.0]));
        assert_eq!(Grade::new(1.0, 1.0).tinted([1.0; 3], -1.0).tint_amount, 0.0);
    }

    #[test]
    fn the_overlay_blends_premultiplied_colour_and_keeps_the_targets_alpha() {
        let blend = Mode::Over.blend().expect("the overlay blends");
        assert_eq!(blend.color.src_factor, wgpu::BlendFactor::One);
        assert_eq!(blend.color.dst_factor, wgpu::BlendFactor::OneMinusSrcAlpha);
        assert_eq!(blend.alpha.src_factor, wgpu::BlendFactor::Zero);
        assert_eq!(blend.alpha.dst_factor, wgpu::BlendFactor::One);
        assert!(
            Mode::Replace.blend().is_none(),
            "the picture replaces the target"
        );
    }

    #[test]
    fn the_picture_clears_the_target_and_the_overlay_keeps_it() {
        assert!(matches!(Mode::Replace.load(), wgpu::LoadOp::Clear(_)));
        assert!(matches!(Mode::Over.load(), wgpu::LoadOp::Load));
    }
}
