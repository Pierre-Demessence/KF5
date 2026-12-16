//! The picture the 3D view is drawn into, and the rule that sizes it.

/// The picture's colour format: display values, no sRGB step (see `docs/technical/rendering.md`).
pub const COLOUR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// The largest side of a target or a picture, in pixels: wgpu's default limit for a 2D texture.
pub const MAX_SIZE: u32 = 8192;

/// The size of an image drawn for a window: `height` lines, as wide as the window's shape asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PictureSize {
    pub width: u32,
    pub height: u32,
}

impl PictureSize {
    /// The image for a `window` of (width, height) pixels that has `lines` lines: its height is
    /// `lines` and its width is `lines` times the window's width over its height, rounded, so the
    /// image has the window's shape. A side of the window that is 0 counts as 1, and the image is
    /// at least 1 pixel wide and at most [`MAX_SIZE`] on each side.
    pub fn new((window_width, window_height): (u32, u32), lines: u32) -> Self {
        let height = lines.clamp(1, MAX_SIZE);
        let aspect = f64::from(window_width.max(1)) / f64::from(window_height.max(1));
        let width = (f64::from(height) * aspect)
            .round()
            .clamp(1.0, f64::from(MAX_SIZE)) as u32;
        Self { width, height }
    }
}

/// The picture's colour and depth images, for one size.
pub struct Picture {
    pub size: PictureSize,
    pub colour: wgpu::TextureView,
    pub depth: wgpu::TextureView,
}

impl Picture {
    pub fn new(device: &wgpu::Device, size: PictureSize) -> Self {
        let image = |label, format, usage| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d {
                        width: size.width,
                        height: size.height,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage,
                    view_formats: &[],
                    texture_binding_view_dimension: None,
                })
                .create_view(&wgpu::TextureViewDescriptor::default())
        };
        Self {
            size,
            colour: image(
                "picture colour",
                COLOUR_FORMAT,
                wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            ),
            depth: image(
                "picture depth",
                DEPTH_FORMAT,
                wgpu::TextureUsages::RENDER_ATTACHMENT,
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn size(window: (u32, u32), lines: u32) -> (u32, u32) {
        let picture = PictureSize::new(window, lines);
        (picture.width, picture.height)
    }

    #[test]
    fn a_16_by_9_window_gets_960_by_540_whatever_its_size() {
        for window in [(1280, 720), (1920, 1080), (2560, 1440), (3840, 2160)] {
            assert_eq!(size(window, 540), (960, 540), "{window:?}");
        }
    }

    #[test]
    fn a_4_by_3_window_gets_720_by_540() {
        assert_eq!(size((1024, 768), 540), (720, 540));
        assert_eq!(size((1600, 1200), 540), (720, 540));
    }

    #[test]
    fn an_ultrawide_window_gets_a_wider_picture_with_the_same_lines() {
        assert_eq!(size((2560, 1080), 540), (1280, 540), "21:9 is 64:27");
        assert_eq!(size((3440, 1440), 540), (1290, 540));
        assert_eq!(size((5120, 1440), 540), (1920, 540), "32:9 is 16:4.5");
    }

    #[test]
    fn a_portrait_window_gets_a_narrower_picture() {
        // 540 * 720 / 1280 = 303.75 rounds up.
        assert_eq!(size((720, 1280), 540), (304, 540));
    }

    #[test]
    fn the_width_is_rounded_to_the_nearest_column() {
        // 540 * 1366 / 768 = 960.47.
        assert_eq!(size((1366, 768), 540), (960, 540));
        // 540 * 1000 / 999 = 540.54.
        assert_eq!(size((1000, 999), 540), (541, 540));
    }

    #[test]
    fn the_height_is_the_line_count() {
        assert_eq!(size((1920, 1080), 270), (480, 270));
        assert_eq!(size((1920, 1080), 1080), (1920, 1080));
        assert_eq!(size((1920, 1080), 720), (1280, 720));
        assert_eq!(size((1280, 720), 1), (2, 1), "1.78 columns round to 2");
    }

    #[test]
    fn a_one_pixel_window_gets_a_square_picture() {
        assert_eq!(size((1, 1), 540), (540, 540));
    }

    #[test]
    fn a_zero_side_counts_as_one_pixel_and_the_picture_is_never_empty() {
        assert_eq!(size((0, 0), 540), (540, 540), "0x0 is taken as 1x1");
        assert_eq!(size((0, 720), 540), (1, 540), "a zero width counts as 1");
        assert_eq!(
            size((1280, 0), 540),
            (MAX_SIZE, 540),
            "a zero height counts as 1 and the width stops at the limit"
        );
        assert_eq!(size((1280, 720), 0), (2, 1), "0 lines count as 1");
    }

    #[test]
    fn the_picture_never_passes_the_texture_limit() {
        assert_eq!(size((8192, 16), 540), (MAX_SIZE, 540), "512:1");
        assert_eq!(size((1280, 720), 100_000), (MAX_SIZE, MAX_SIZE));
    }

    #[test]
    fn the_picture_has_the_windows_shape_to_within_half_a_column() {
        for width in [1, 2, 3, 639, 640, 1279, 1280, 1281, 1920, 2560, 3440, 5120] {
            for height in [1, 7, 100, 239, 240, 361, 720, 1080, 1440, 2160] {
                for lines in [1, 180, 270, 540, 720, 1080] {
                    let picture = PictureSize::new((width, height), lines);
                    assert_eq!(picture.height, lines);
                    let exact = f64::from(lines) * f64::from(width) / f64::from(height);
                    if (1.0..=f64::from(MAX_SIZE)).contains(&exact) {
                        assert!(
                            (f64::from(picture.width) - exact).abs() <= 0.5,
                            "{width}x{height} at {lines} lines: {} columns for {exact}",
                            picture.width
                        );
                    } else {
                        assert!((1..=MAX_SIZE).contains(&picture.width));
                    }
                }
            }
        }
    }
}
