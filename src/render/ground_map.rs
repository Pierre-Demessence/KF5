//! The ground's mix of textures as a map on the GPU: one texel for each sample of the terrain's
//! grid, a metre apart, with the weights of the six ground layers and the height there. The ground's
//! shader reads it at each pixel through a smooth curve (`ground_weights` in `shaders/world.wgsl`).
//! Weights interpolated over the triangles instead would show them: where one texture gives way to
//! another within a metre, at the foot of a bank, the cells' diagonals stand out as a row of teeth.

use wgpu::util::{DeviceExt, TextureDataOrder};

use super::Gpu;
use super::globals::GROUND_LAYERS;
use crate::world::meshes::LevelMeshes;
use crate::world::terrain::{CELL, COLUMNS, ROWS};

/// The channels of a texel of the map.
const CHANNELS: usize = 4;
/// The layers of the map: the six ground layers four to a texel, then the height, the last
/// channel empty.
const MAP_LAYERS: usize = GROUND_LAYERS.div_ceil(CHANNELS);

/// `value` as the bits of the nearest half float, the 16-bit float of the map's format; a size under
/// the smallest normal one (6e-5) is 0. The map's values stay far under the largest (65504).
fn half(value: f32) -> u16 {
    let size = value.abs().to_bits();
    // The exponent's bias goes from 127 to 15, and 13 bits of the fraction are rounded off.
    let half = (size + (1 << 12)).saturating_sub(112 << 23) >> 13;
    let sign = (value.to_bits() >> 16) & 0x8000;
    if half < 1 << 10 {
        0
    } else {
        (sign | half) as u16
    }
}

/// The texels of the map as half floats, layer by layer, row by row from `z = 0`: the weight of
/// ground layer `k` is in channel `k % 4` of map layer `k / 4`, and the height follows the last. A
/// vertex on a chunk's border is the same in each chunk that has it.
fn texels(meshes: &LevelMeshes) -> Vec<u16> {
    let plane = COLUMNS * ROWS * CHANNELS;
    let mut texels = vec![0; plane * MAP_LAYERS];
    for vertex in meshes.chunks.iter().flat_map(|c| &c.terrain.vertices) {
        let [x, y, z] = vertex.position;
        let (ix, iz) = ((x / CELL).round() as usize, (z / CELL).round() as usize);
        let at = (iz * COLUMNS + ix) * CHANNELS;
        for (&layer, &weight) in vertex.layers.iter().zip(&vertex.weights) {
            // A slot with no weight repeats a layer that has one.
            if weight > 0 {
                let layer = usize::from(layer);
                texels[layer / CHANNELS * plane + at + layer % CHANNELS] =
                    half(f32::from(weight) / 255.0);
            }
        }
        texels[plane + at + 2] = half(y);
    }
    texels
}

/// The map on the GPU: group 2 of the ground's pipeline.
pub(super) struct GroundMap {
    pub(super) layout: wgpu::BindGroupLayout,
    pub(super) group: wgpu::BindGroup,
}

impl GroundMap {
    pub(super) fn new(gpu: &Gpu, meshes: &LevelMeshes) -> GroundMap {
        let device = &gpu.device;
        let texture = device.create_texture_with_data(
            &gpu.queue,
            &wgpu::TextureDescriptor {
                label: Some("ground map"),
                size: wgpu::Extent3d {
                    width: COLUMNS as u32,
                    height: ROWS as u32,
                    depth_or_array_layers: MAP_LAYERS as u32,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba16Float,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            },
            TextureDataOrder::LayerMajor,
            bytemuck::cast_slice(&texels(meshes)),
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor {
            label: Some("ground map view"),
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        // The shader's curve is made of linear reads between texels; past the level's edge the
        // last texel goes on.
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("ground map sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ground map layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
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
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ground map bind group"),
            layout: &layout,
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
        GroundMap { layout, group }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::meshes::fixture::first;

    /// The number a half float's bits stand for, for the normal ones and 0.
    fn number(half: u16) -> f32 {
        if half & 0x7fff == 0 {
            return 0.0;
        }
        let sign = u32::from(half & 0x8000) << 16;
        f32::from_bits(sign | ((u32::from(half & 0x7fff) << 13) + (112 << 23)))
    }

    #[test]
    fn a_half_float_is_the_nearest_to_its_number() {
        for (value, bits) in [
            (0.0, 0x0000),
            (1.0, 0x3c00),
            (-2.0, 0xc000),
            (0.5, 0x3800),
            (65504.0, 0x7bff),
            // One step of 1 is 2^-10, so this is nearer to the next one up.
            (1.0 + 0.6 / 1024.0, 0x3c01),
            (1e-6, 0x0000),
        ] {
            assert_eq!(half(value), bits, "{value}");
        }
        for k in 1..2000 {
            let value = k as f32 * 0.037;
            assert!((number(half(value)) - value).abs() <= value / 2048.0);
        }
    }

    #[test]
    fn the_map_holds_the_weights_and_the_height_of_every_sample_of_the_grid() {
        let level = first();
        let texels = texels(&level.meshes);
        let plane = COLUMNS * ROWS * CHANNELS;
        assert_eq!(texels.len(), plane * MAP_LAYERS);
        let mut shown = [false; GROUND_LAYERS];
        for (k, &height) in level.world.terrain.heights().iter().enumerate() {
            let at = |channel: usize| {
                number(texels[channel / CHANNELS * plane + k * CHANNELS + channel % CHANNELS])
            };
            let weights: [f32; GROUND_LAYERS] = std::array::from_fn(at);
            assert!((weights.iter().sum::<f32>() - 1.0).abs() < 2e-3, "{k}");
            for (shown, weight) in shown.iter_mut().zip(weights) {
                *shown |= weight > 0.5;
            }
            assert!((at(GROUND_LAYERS) - height).abs() < 0.04, "{k}");
        }
        assert_eq!(shown, [true; GROUND_LAYERS]);
        // Each weight is its vertex's, in the channel of its layer.
        for vertex in level.meshes.chunks.iter().flat_map(|c| &c.terrain.vertices) {
            let [x, _, z] = vertex.position;
            let k = (z / CELL) as usize * COLUMNS + (x / CELL) as usize;
            for layer in 0..GROUND_LAYERS {
                let weight = (0..4)
                    .filter(|&slot| usize::from(vertex.layers[slot]) == layer)
                    .map(|slot| f32::from(vertex.weights[slot]) / 255.0)
                    .sum::<f32>();
                let at = layer / CHANNELS * plane + k * CHANNELS + layer % CHANNELS;
                assert!(
                    (number(texels[at]) - weight).abs() < 1e-3,
                    "{x}, {z}: {layer}"
                );
            }
        }
    }
}
