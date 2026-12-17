//! The sky: the first draw of the picture, one triangle over all of it, coloured from each pixel's
//! view ray (`shaders/sky.wgsl`). It writes no depth, so the world is drawn over it.

use super::Gpu;
use super::bindings::Bindings;
use super::targets::{COLOUR_FORMAT, DEPTH_FORMAT};

/// The shader: the shared half and the sky's own.
pub const SHADER: &str = concat!(
    include_str!("shaders/common.wgsl"),
    include_str!("shaders/sky.wgsl")
);

pub struct SkyPass {
    pipeline: wgpu::RenderPipeline,
}

impl SkyPass {
    pub fn new(gpu: &Gpu, bindings: &Bindings) -> SkyPass {
        let device = &gpu.device;
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("sky"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sky pipeline layout"),
            bind_group_layouts: &[Some(&bindings.layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("sky"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_sky"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_sky"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(COLOUR_FORMAT.into())],
            }),
            primitive: wgpu::PrimitiveState::default(),
            // The pass has a depth image; the sky neither tests against it nor changes it.
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        SkyPass { pipeline }
    }

    /// Draws the sky over the whole picture.
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, bindings: &Bindings) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &bindings.group, &[]);
        pass.draw(0..3, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::art::textures::TextureId;

    #[test]
    fn the_shader_names_the_layers_of_the_two_cloud_textures() {
        for (name, texture) in [
            ("STORM_LAYER", TextureId::StormClouds),
            ("PALE_LAYER", TextureId::PaleClouds),
        ] {
            let line = format!("const {name}: u32 = {}u;", texture.layer());
            assert!(SHADER.contains(&line), "{line}");
        }
    }

    /// The fog fades a far surface into `haze` and the sky is drawn from the same function, so the
    /// two cannot differ above the horizon, where a far trunk is seen against the sky.
    #[test]
    fn the_sky_is_the_haze_with_clouds_on_top() {
        let start = SHADER
            .find("fn fs_sky")
            .expect("the shader has the sky's fragment function");
        let body = &SHADER[start..];
        assert!(body.contains("haze(ray.y)"), "the sky starts from the haze");
        for own in ["fog_colour", "sky_zenith"] {
            assert!(
                !body.contains(own),
                "the sky must not mix {own} itself: that is the haze's job"
            );
        }
    }
}
