//! Drawing: the GPU device, the swap chain and the frame. Nothing outside this folder and
//! `src/app.rs` names a wgpu type.
//!
//! A frame has three steps, in this order, all in [`Renderer::render`]:
//!
//! 1. The 3D picture: one pass that draws the view into the picture's colour and depth images
//!    (`targets.rs`), which has `lines` lines at the window's aspect. It clears both, draws the
//!    sky (`sky.rs`), then the world (`world.rs`: the ground, the solid objects, the gate's slab
//!    and the cut-outs) and then the sprites (`sprites.rs`: motes, flames and sparks). The
//!    creatures go between the world and the sprites, since a sprite writes no depth and must
//!    come after everything solid that it can stand behind; the view-model goes last, and
//!    nothing else changes.
//! 2. The present pass (`present.rs`) enlarges the picture into the target with linear filtering,
//!    multiplying it by the fade and the dim.
//! 3. The overlay (`overlay.rs`) blends the stored HUD image over the target, not faded or dimmed.

mod bindings;
mod camera;
mod frustum;
mod globals;
mod gpu;
#[cfg(test)]
mod layout;
mod offscreen;
mod overlay;
mod present;
mod scene;
mod sky;
mod sprites;
mod surface;
mod targets;
mod texture_array;
mod world;

pub use camera::{Camera, FOV_Y_DEGREES};
pub use gpu::{Gpu, require_adapter};
pub use offscreen::{Offscreen, render_image};
pub use overlay::OverlayImage;
pub use scene::Scene;
pub use surface::WindowSurface;
pub use targets::{MAX_SIZE, PictureSize};
pub use texture_array::TextureArray;

use bindings::Bindings;
use frustum::Frustum;
use glam::Mat4;
use globals::Environment;
use overlay::Overlay;
use present::{Grade, Mode, PresentPass, Presentable};
use sky::SkyPass;
use sprites::SpritePass;
use targets::Picture;
use world::WorldPass;

/// What a frame is drawn into: a texture view and its size in pixels.
#[derive(Clone, Copy)]
pub struct Target<'a> {
    pub view: &'a wgpu::TextureView,
    pub size: (u32, u32),
}

/// What one frame shows: where the camera is, how many lines the 3D picture has, how long the play
/// clock has run and how the present pass grades the picture. The fade and the dim change the
/// picture only, not the overlay.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub camera: Camera,
    /// The picture's height in lines; its width follows the window's shape.
    pub lines: u32,
    /// Seconds of the play clock: the lights flicker, the clouds drift and the motes and sparks
    /// move by it.
    pub time: f32,
    /// 1 shows the picture, 0 turns it black.
    pub fade: f32,
    /// A brightness multiplier for the picture: 1 changes nothing.
    pub dim: f32,
}

impl Frame {
    /// A frame seen from `camera` with a picture of `lines` lines, at time 0, not faded and not
    /// dimmed.
    pub fn new(camera: Camera, lines: u32) -> Self {
        Self {
            camera,
            lines,
            time: 0.0,
            fade: 1.0,
            dim: 1.0,
        }
    }
}

/// Draws the 3D view into a picture, enlarges it into a target of any size and lays the overlay
/// over it.
pub struct Renderer {
    environment: Environment,
    bindings: Bindings,
    sky: SkyPass,
    world: WorldPass,
    sprites: SpritePass,
    present: PresentPass,
    overlay: Overlay,
    /// The picture of the last frame, kept while its size stays the same.
    picture: Option<Presentable>,
}

impl Renderer {
    /// A renderer of `scene` for targets of `target_format`: it uploads the level's meshes and
    /// textures and keeps what it needs of the rest, so `scene` need not outlive it.
    pub fn new(gpu: &Gpu, target_format: wgpu::TextureFormat, scene: &Scene) -> Self {
        let textures = TextureArray::new(gpu, &scene.textures);
        let bindings = Bindings::new(gpu, &textures);
        Self {
            environment: Environment::new(&scene.world),
            sky: SkyPass::new(gpu, &bindings),
            world: WorldPass::new(gpu, &bindings, &scene.meshes),
            sprites: SpritePass::new(gpu, &bindings, &scene.world, &scene.sprites),
            bindings,
            present: PresentPass::new(gpu, target_format, Mode::Replace),
            overlay: Overlay::new(gpu, target_format),
            picture: None,
        }
    }

    /// Stores the image drawn over every following frame, uploading it once: a HUD that does not
    /// change costs no upload, and the caller gives a new image only when what it shows changes or
    /// the window's shape does (the image is stretched over the target). `None` shows no overlay.
    pub fn set_overlay(&mut self, gpu: &Gpu, image: Option<&OverlayImage>) {
        self.overlay.set(gpu, image);
    }

    /// How many overlay images [`Renderer::set_overlay`] has uploaded.
    pub fn overlay_uploads(&self) -> usize {
        self.overlay.uploads()
    }

    /// Draws `frame` into `target`: a picture of `frame.lines` lines at the target's aspect,
    /// enlarged to fill it, and the stored overlay over that. The picture is made again when its
    /// size changes.
    pub fn render(&mut self, gpu: &Gpu, frame: &Frame, target: Target) {
        let size = PictureSize::new(target.size, frame.lines);
        if self
            .picture
            .as_ref()
            .is_none_or(|presentable| presentable.picture.size != size)
        {
            let picture = Picture::new(&gpu.device, size);
            self.picture = Some(self.present.bind(gpu, picture));
        }
        let presentable = self.picture.as_ref().expect("the picture was just made");
        // The projection takes the window's aspect, not the picture's: the picture's width is
        // rounded to a whole column.
        let aspect = target.size.0.max(1) as f32 / target.size.1.max(1) as f32;
        self.present
            .set_grade(gpu, Grade::new(frame.fade, frame.dim));
        let globals = self.environment.globals(&frame.camera, aspect, frame.time);
        self.bindings.write(gpu, &globals);
        let air = self.environment.air(frame.camera.eye);
        self.sprites
            .prepare(gpu, frame.camera.eye, frame.time, air.mote_density);
        let frustum = Frustum::new(&Mat4::from_cols_array_2d(&globals.view_proj));

        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("frame"),
            });
        // 1. The 3D picture: the sky, the world and the sprites, over a cleared colour and depth.
        {
            let picture = &presentable.picture;
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("picture"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &picture.colour,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &picture.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            self.sky.draw(&mut pass, &self.bindings);
            self.world.draw(&mut pass, &self.bindings, &frustum);
            self.sprites.draw(&mut pass, &self.bindings);
        }
        // 2. The picture enlarged into the target, faded and dimmed.
        self.present.record(&mut encoder, presentable, target.view);
        // 3. The overlay over it.
        self.overlay.record(&mut encoder, target.view);
        gpu.queue.submit([encoder.finish()]);
    }
}
