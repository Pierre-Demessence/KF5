//! The HUD, the screens and the text laid over the frame: an RGBA image drawn on the CPU
//! (`src/pixels.rs`), uploaded to a texture when the caller gives a new one, and enlarged over the
//! target with the same linear filter as the picture, blended by its own alpha.

use super::Gpu;
use super::present::{Mode, PresentPass};
use super::targets::{COLOUR_FORMAT, PictureSize};

/// The overlay as pixels: `size.width` x `size.height` non-premultiplied `Rgba8` values, row by
/// row, top row first. It is stretched over the whole target, so it is made for the target's shape
/// (`PictureSize::new(window, OVERLAY_LINES)`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OverlayImage {
    pub size: PictureSize,
    pub rgba: Vec<u8>,
}

/// The overlay's stored texture and the pass that draws it over the target.
pub struct Overlay {
    pass: PresentPass,
    stored: Option<ImageTexture>,
    uploads: usize,
}

/// The texture for one image size, and its bind group.
struct ImageTexture {
    size: PictureSize,
    texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
}

impl Overlay {
    /// An overlay for targets of `target_format`, with no image yet.
    pub fn new(gpu: &Gpu, target_format: wgpu::TextureFormat) -> Self {
        Self {
            pass: PresentPass::new(gpu, target_format, Mode::Over),
            stored: None,
            uploads: 0,
        }
    }

    /// Stores `image` (the one upload it costs) or, with `None`, shows nothing. The texture is
    /// made again when the image's size changes.
    pub fn set(&mut self, gpu: &Gpu, image: Option<&OverlayImage>) {
        let Some(image) = image else {
            self.stored = None;
            return;
        };
        let size = image.size;
        assert_eq!(
            image.rgba.len(),
            size.width as usize * size.height as usize * 4,
            "the overlay image has the bytes of its size"
        );
        if self.stored.as_ref().is_none_or(|made| made.size != size) {
            self.stored = Some(self.make_texture(gpu, size));
        }
        let made = self.stored.as_ref().expect("the texture was just made");
        gpu.queue.write_texture(
            made.texture.as_image_copy(),
            &premultiplied(&image.rgba),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(size.width * 4),
                rows_per_image: Some(size.height),
            },
            extent(size),
        );
        self.uploads += 1;
    }

    /// How many images [`Overlay::set`] has uploaded.
    pub fn uploads(&self) -> usize {
        self.uploads
    }

    /// Draws the stored image over `target`, or nothing when there is none.
    pub fn record(&self, encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView) {
        if let Some(made) = &self.stored {
            self.pass.record_bound(encoder, &made.bind_group, target);
        }
    }

    fn make_texture(&self, gpu: &Gpu, size: PictureSize) -> ImageTexture {
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("overlay"),
            size: extent(size),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: COLOUR_FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = self.pass.bind_image(gpu, &view);
        ImageTexture {
            size,
            texture,
            bind_group,
        }
    }
}

fn extent(size: PictureSize) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width: size.width,
        height: size.height,
        depth_or_array_layers: 1,
    }
}

/// `rgba` with each colour channel multiplied by its pixel's alpha, rounded to the nearest level.
/// The filter then mixes colour that is already weighted by its alpha, so the transparent black
/// around a shape does not darken its edge.
fn premultiplied(rgba: &[u8]) -> Vec<u8> {
    let (pixels, rest) = rgba.as_chunks::<4>();
    debug_assert!(rest.is_empty(), "the image is whole pixels");
    pixels
        .iter()
        .flat_map(|&[red, green, blue, alpha]| {
            let weight = u32::from(alpha);
            let weighted = |channel: u8| ((u32::from(channel) * weight + 127) / 255) as u8;
            [weighted(red), weighted(green), weighted(blue), alpha]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_opaque_pixel_keeps_its_colour_and_a_transparent_one_loses_it() {
        assert_eq!(premultiplied(&[255, 128, 0, 255]), [255, 128, 0, 255]);
        assert_eq!(premultiplied(&[10, 20, 30, 0]), [0, 0, 0, 0]);
    }

    #[test]
    fn a_translucent_pixel_is_weighted_by_its_alpha() {
        // 200 * 128 / 255 = 100.4, 100 * 128 / 255 = 50.2, 50 * 128 / 255 = 25.1.
        assert_eq!(premultiplied(&[200, 100, 50, 128]), [100, 50, 25, 128]);
    }

    #[test]
    fn every_pixel_is_converted_and_the_length_is_kept() {
        let image = [255, 255, 255, 255, 255, 255, 255, 0, 80, 40, 20, 255];
        assert_eq!(
            premultiplied(&image),
            [255, 255, 255, 255, 0, 0, 0, 0, 80, 40, 20, 255]
        );
    }
}
