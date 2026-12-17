//! The textures on the GPU: one 2D array texture with a layer for each of the level's textures and
//! all their mip levels, and the one sampler every pass reads it with.

use wgpu::util::{DeviceExt, TextureDataOrder};

use super::Gpu;
use crate::art::textures::{SIZE, Texture};

/// How far the sampler stretches its filter along a surface seen at a slant. The ground is seen
/// from 1.6 m up at a grazing angle, where plain trilinear filtering blurs it; 16 is the most a
/// graphics card is asked for.
pub const ANISOTROPY: u16 = 16;

/// The texture format: display values with no sRGB step (D3), as the picture is.
pub const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// The array and its sampler.
pub struct TextureArray {
    /// One layer per texture, in `TextureId` order, each with every mip level down to 1 x 1.
    /// `COPY_SRC`, so that a test can read what was uploaded.
    pub texture: wgpu::Texture,
    /// The whole array, as `texture_2d_array`.
    pub view: wgpu::TextureView,
    /// Trilinear and anisotropic, repeating: the ground and the objects tile their textures.
    pub sampler: wgpu::Sampler,
}

impl TextureArray {
    /// Uploads `chains`, the mip chain of each texture in layer order (`Scene::textures`): every
    /// chain `SIZE` square at level 0, halving to 1 x 1, and all of one length.
    pub fn new(gpu: &Gpu, chains: &[Vec<Texture>]) -> TextureArray {
        let levels = chains.first().map_or(0, Vec::len);
        let mut data = Vec::new();
        for (layer, chain) in chains.iter().enumerate() {
            assert_eq!(chain.len(), levels, "layer {layer} has another mip count");
            for (level, texture) in chain.iter().enumerate() {
                let side = (SIZE >> level).max(1);
                assert_eq!(
                    (texture.width, texture.height),
                    (side, side),
                    "layer {layer}, level {level}"
                );
                data.extend_from_slice(&texture.rgba);
            }
        }
        let texture = gpu.device.create_texture_with_data(
            &gpu.queue,
            &wgpu::TextureDescriptor {
                label: Some("textures"),
                size: wgpu::Extent3d {
                    width: SIZE,
                    height: SIZE,
                    depth_or_array_layers: chains.len() as u32,
                },
                mip_level_count: levels as u32,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: FORMAT,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
                texture_binding_view_dimension: None,
            },
            TextureDataOrder::LayerMajor,
            &data,
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor {
            label: Some("textures view"),
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let sampler = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("textures sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            // Anisotropic filtering needs linear filters in all three.
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: ANISOTROPY,
            ..Default::default()
        });
        TextureArray {
            texture,
            view,
            sampler,
        }
    }
}
