use std::sync::Arc;

use anyhow::{Context, Result};
use winit::window::Window;

use super::Gpu;

/// The window's swap chain. Colour is written as display values with no sRGB step, so the format
/// is not an sRGB one.
pub struct WindowSurface {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
}

impl WindowSurface {
    /// Creates the surface from the instance the adapter is chosen with (see [`Gpu::new`]).
    pub fn create(
        instance: &wgpu::Instance,
        window: Arc<Window>,
    ) -> Result<wgpu::Surface<'static>> {
        instance
            .create_surface(window)
            .context("could not create the window surface")
    }

    /// The swap chain of `window`, waiting for the display's refresh when `vsync` is on.
    pub fn new(
        gpu: &Gpu,
        surface: wgpu::Surface<'static>,
        window: Arc<Window>,
        vsync: bool,
    ) -> Result<Self> {
        let size = window.inner_size();
        let capabilities = surface.get_capabilities(&gpu.adapter);
        let mut config = surface
            .get_default_config(&gpu.adapter, size.width.max(1), size.height.max(1))
            .context("the adapter cannot present to this window")?;
        config.format = pick_format(&capabilities.formats).unwrap_or_else(|| {
            log::warn!("the surface offers no format without an sRGB step; colours will be off");
            config.format
        });
        config.present_mode = present_mode(vsync);
        surface.configure(&gpu.device, &config);
        Ok(Self {
            window,
            surface,
            config,
        })
    }

    /// Waits for the display's refresh from the next frame on when `on`, or presents at once when
    /// not (the pause menu's V-Sync row).
    pub fn set_vsync(&mut self, gpu: &Gpu, on: bool) {
        self.config.present_mode = present_mode(on);
        self.surface.configure(&gpu.device, &self.config);
    }

    /// The format of the frames [`WindowSurface::acquire`] hands out.
    pub fn format(&self) -> wgpu::TextureFormat {
        self.config.format
    }

    /// Does nothing for a zero size (a minimised window): the surface keeps its last size.
    pub fn resize(&mut self, gpu: &Gpu, (width, height): (u32, u32)) {
        if width == 0 || height == 0 {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&gpu.device, &self.config);
    }

    /// The next frame to draw into, or `None` when this frame has to be skipped (minimised,
    /// occluded, surface rebuilt).
    pub fn acquire(&mut self, gpu: &Gpu) -> Option<(wgpu::SurfaceTexture, wgpu::TextureView)> {
        use wgpu::CurrentSurfaceTexture as Current;
        let frame = match self.surface.get_current_texture() {
            Current::Success(frame) => frame,
            Current::Suboptimal(frame) => {
                drop(frame);
                self.surface.configure(&gpu.device, &self.config);
                return None;
            }
            Current::Timeout | Current::Occluded => return None,
            Current::Outdated => {
                self.surface.configure(&gpu.device, &self.config);
                return None;
            }
            Current::Lost => {
                match Self::create(&gpu.instance, self.window.clone()) {
                    Ok(surface) => {
                        self.surface = surface;
                        self.surface.configure(&gpu.device, &self.config);
                    }
                    Err(error) => log::error!("{error:#}"),
                }
                return None;
            }
            Current::Validation => {
                log::error!("the surface reported a validation error");
                return None;
            }
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        Some((frame, view))
    }

    /// Hands the finished frame to the display.
    pub fn present(&self, gpu: &Gpu, frame: wgpu::SurfaceTexture) {
        self.window.pre_present_notify();
        gpu.queue.present(frame);
    }
}

fn present_mode(vsync: bool) -> wgpu::PresentMode {
    if vsync {
        wgpu::PresentMode::AutoVsync
    } else {
        wgpu::PresentMode::AutoNoVsync
    }
}

/// The first of the two usual 8-bit formats the surface offers, else any format without an sRGB
/// step: the program writes display values and the screen must not encode them again.
fn pick_format(offered: &[wgpu::TextureFormat]) -> Option<wgpu::TextureFormat> {
    use wgpu::TextureFormat::{Bgra8Unorm, Rgba8Unorm};
    [Bgra8Unorm, Rgba8Unorm]
        .into_iter()
        .find(|format| offered.contains(format))
        .or_else(|| {
            offered
                .iter()
                .copied()
                .find(|format| *format == format.remove_srgb_suffix())
        })
}

#[cfg(test)]
mod tests {
    use wgpu::TextureFormat::{
        Bgra8Unorm, Bgra8UnormSrgb, Rgba8Unorm, Rgba8UnormSrgb, Rgba16Float,
    };

    use super::{pick_format, present_mode};

    #[test]
    fn v_sync_picks_the_auto_present_modes() {
        assert_eq!(present_mode(true), wgpu::PresentMode::AutoVsync);
        assert_eq!(present_mode(false), wgpu::PresentMode::AutoNoVsync);
    }

    #[test]
    fn an_srgb_format_is_never_picked_when_another_exists() {
        assert_eq!(pick_format(&[Bgra8UnormSrgb, Bgra8Unorm]), Some(Bgra8Unorm));
        assert_eq!(pick_format(&[Rgba8UnormSrgb, Rgba8Unorm]), Some(Rgba8Unorm));
        assert_eq!(
            pick_format(&[Rgba8UnormSrgb, Rgba16Float]),
            Some(Rgba16Float)
        );
    }

    #[test]
    fn nothing_is_picked_when_every_format_is_srgb() {
        assert_eq!(pick_format(&[Bgra8UnormSrgb, Rgba8UnormSrgb]), None);
        assert_eq!(pick_format(&[]), None);
    }
}
