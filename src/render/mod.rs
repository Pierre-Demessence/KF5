//! Drawing: the GPU device, the swap chain and the frame. Nothing outside this folder and
//! `src/app.rs` names a wgpu type.
//!
//! A frame has three steps, in this order, all in [`Renderer::render`]:
//!
//! 1. The 3D picture: the passes that draw the view into the picture's colour and depth images
//!    (`targets.rs`), which has `lines` lines at the window's aspect. Today that is the test scene
//!    (`test_scene.rs`); the sky, the world, the creatures, the sprites and the view-model go here,
//!    in that order, and nothing else changes.
//! 2. The present pass (`present.rs`) enlarges the picture into the target with linear filtering,
//!    multiplying it by the fade and the dim.
//! 3. The overlay (`overlay.rs`) blends the stored HUD image over the target, not faded or dimmed.

mod camera;
mod gpu;
#[cfg(test)]
mod layout;
mod offscreen;
mod overlay;
mod present;
mod surface;
mod targets;
pub mod test_scene;

pub use camera::Camera;
pub use gpu::{Gpu, require_adapter};
pub use offscreen::{Offscreen, render_image};
pub use overlay::OverlayImage;
pub use surface::WindowSurface;
pub use targets::{MAX_SIZE, PictureSize};

use overlay::Overlay;
use present::{Grade, Mode, PresentPass, Presentable};
use targets::Picture;
use test_scene::TestScene;

/// What a frame is drawn into: a texture view and its size in pixels.
#[derive(Clone, Copy)]
pub struct Target<'a> {
    pub view: &'a wgpu::TextureView,
    pub size: (u32, u32),
}

/// What one frame shows: where the camera is, how many lines the 3D picture has and how the
/// present pass grades it. The fade and the dim change the picture only, not the overlay.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub camera: Camera,
    /// The picture's height in lines; its width follows the window's shape.
    pub lines: u32,
    /// 1 shows the picture, 0 turns it black.
    pub fade: f32,
    /// A brightness multiplier for the picture: 1 changes nothing.
    pub dim: f32,
}

impl Frame {
    /// A frame seen from `camera` with a picture of `lines` lines, not faded and not dimmed.
    pub fn new(camera: Camera, lines: u32) -> Self {
        Self {
            camera,
            lines,
            fade: 1.0,
            dim: 1.0,
        }
    }
}

/// Draws the 3D view into a picture, enlarges it into a target of any size and lays the overlay
/// over it.
pub struct Renderer {
    scene: TestScene,
    present: PresentPass,
    overlay: Overlay,
    /// The picture of the last frame, kept while its size stays the same.
    picture: Option<Presentable>,
}

impl Renderer {
    /// A renderer for targets of `target_format`.
    pub fn new(gpu: &Gpu, target_format: wgpu::TextureFormat) -> Self {
        Self {
            scene: TestScene::new(gpu),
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

        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("frame"),
            });
        // 1. The 3D picture. Passes that draw the view go here, each recording into
        // `presentable.picture` (colour and depth), the first one clearing both.
        self.scene.record(
            gpu,
            &mut encoder,
            &presentable.picture,
            &frame.camera,
            aspect,
        );
        // 2. The picture enlarged into the target, faded and dimmed.
        self.present.record(&mut encoder, presentable, target.view);
        // 3. The overlay over it.
        self.overlay.record(&mut encoder, target.view);
        gpu.queue.submit([encoder.finish()]);
    }
}
