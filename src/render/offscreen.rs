//! A target that is not a window: an image the renderer draws into, read back as pixels in memory,
//! for the files `--screenshot` writes and the tests read.

use anyhow::{Context, Result, bail};

use super::targets::COLOUR_FORMAT;
use super::{Frame, Gpu, OverlayImage, Renderer, Scene, Target};
use crate::viewer::View;
use crate::world::World;

/// An image of a fixed size and the renderer that draws into it.
pub struct Offscreen {
    size: (u32, u32),
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    renderer: Renderer,
}

impl Offscreen {
    /// An image of `size` (width, height) pixels that draws `scene`.
    pub fn new(gpu: &Gpu, size: (u32, u32), scene: &Scene) -> Self {
        let (width, height) = size;
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("offscreen target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: COLOUR_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Self {
            size,
            texture,
            view,
            renderer: Renderer::new(gpu, COLOUR_FORMAT, scene),
        }
    }

    /// Stores the overlay image the next frames are drawn with (see [`Renderer::set_overlay`]).
    pub fn set_overlay(&mut self, gpu: &Gpu, image: Option<&OverlayImage>) {
        self.renderer.set_overlay(gpu, image);
    }

    /// How many overlay images were uploaded (see [`Renderer::overlay_uploads`]).
    pub fn overlay_uploads(&self) -> usize {
        self.renderer.overlay_uploads()
    }

    /// Draws the same model viewer as the window and returns its pixels, top row first.
    pub fn render_viewer(
        &mut self,
        gpu: &Gpu,
        world: &World,
        state: &View,
        lines: u32,
    ) -> Result<Vec<u8>> {
        let target = Target {
            view: &self.view,
            size: self.size,
        };
        self.renderer
            .render_viewer(gpu, world, state, lines, target);
        read_back(gpu, &self.texture, self.size)
    }

    /// Draws `frame` into the image and returns its `Rgba8` pixels row by row, top row first.
    pub fn render(&mut self, gpu: &Gpu, frame: &Frame) -> Result<Vec<u8>> {
        let target = Target {
            view: &self.view,
            size: self.size,
        };
        self.renderer.render(gpu, frame, target);
        read_back(gpu, &self.texture, self.size)
    }
}

/// Draws `frame` of `scene` into an image of `size` (width, height) pixels, with `overlay` (made
/// for `size`) laid over it when there is one, and returns its `Rgba8` pixels row by row, top row
/// first.
pub fn render_image(
    gpu: &Gpu,
    scene: &Scene,
    frame: &Frame,
    size: (u32, u32),
    overlay: Option<&OverlayImage>,
) -> Result<Vec<u8>> {
    let mut image = Offscreen::new(gpu, size, scene);
    image.set_overlay(gpu, overlay);
    image.render(gpu, frame)
}

/// The pixels of `texture`, which is `size` big and `COPY_SRC`, with the rows' padding removed.
fn read_back(gpu: &Gpu, texture: &wgpu::Texture, (width, height): (u32, u32)) -> Result<Vec<u8>> {
    let row_bytes = width * 4;
    let padded_row_bytes = row_bytes.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("screenshot readback"),
        size: u64::from(padded_row_bytes) * u64::from(height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("screenshot copy"),
        });
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded_row_bytes),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    gpu.queue.submit([encoder.finish()]);

    let (sender, receiver) = std::sync::mpsc::channel();
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
    gpu.device
        .poll(wgpu::PollType::wait_indefinitely())
        .context("waiting for the screenshot copy")?;
    receiver
        .recv()
        .context("the read-back callback never ran")?
        .context("mapping the screenshot buffer")?;
    if let Some(message) = gpu.take_error() {
        bail!(message);
    }

    let mapped = buffer
        .slice(..)
        .get_mapped_range()
        .context("reading the screenshot buffer")?;
    let mut pixels = Vec::with_capacity(row_bytes as usize * height as usize);
    for row in mapped.chunks_exact(padded_row_bytes as usize) {
        pixels.extend_from_slice(&row[..row_bytes as usize]);
    }
    Ok(pixels)
}
