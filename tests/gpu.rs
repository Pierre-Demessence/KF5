//! Draws pictures in-process through the library and checks them. They need a GPU adapter and
//! skip, with a message, on a machine that has none. The pictures the checks draw go under
//! `target/shots/`.

mod common;

use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use glam::Vec3;
use kf5::headless::{screenshot, write_png};
use kf5::pixels::{Canvas, OVERLAY_LINES, Rect};
use kf5::render::test_scene::{FOG_COLOUR, camera_at};
use kf5::render::{Frame, Gpu, Offscreen, OverlayImage, PictureSize, render_image};

/// The lines of the 3D picture the window starts with.
const LINES: u32 = 540;

struct Image {
    width: usize,
    height: usize,
    rgba: Vec<u8>,
}

impl Image {
    fn new((width, height): (u32, u32), rgba: Vec<u8>) -> Self {
        assert_eq!(rgba.len(), width as usize * height as usize * 4);
        Self {
            width: width as usize,
            height: height as usize,
            rgba,
        }
    }

    /// Every pixel, row by row, top row first.
    fn pixels(&self) -> &[[u8; 4]] {
        self.rgba.as_chunks::<4>().0
    }

    fn pixel(&self, x: usize, y: usize) -> [u8; 4] {
        self.pixels()[y * self.width + x]
    }

    /// 0.2126 R + 0.7152 G + 0.0722 B, from 0 to 255.
    fn luminance(&self, x: usize, y: usize) -> f32 {
        let [r, g, b, _] = self.pixel(x, y);
        0.2126 * f32::from(r) + 0.7152 * f32::from(g) + 0.0722 * f32::from(b)
    }

    fn distinct_colours(&self) -> usize {
        self.pixels()
            .iter()
            .collect::<std::collections::HashSet<_>>()
            .len()
    }
}

/// The device every test draws with, opened once; `None` when the machine has no adapter.
fn shared_gpu() -> Option<&'static Gpu> {
    static GPU: OnceLock<Option<Gpu>> = OnceLock::new();
    GPU.get_or_init(|| match Gpu::headless() {
        Ok(gpu) => Some(gpu),
        Err(error) if error.to_string() == "no GPU adapter found" => None,
        Err(error) => panic!("the GPU did not open: {error:#}"),
    })
    .as_ref()
}

/// Runs `test` with the GPU while holding the lock, or says that it was skipped.
fn with_gpu(test: impl FnOnce(&Gpu)) {
    let _lock = common::gpu_lock();
    match shared_gpu() {
        Some(gpu) => test(gpu),
        None => eprintln!("skipped: no GPU adapter"),
    }
}

/// The scene as `--screenshot` draws it, at `size` with a picture of `lines` lines.
fn scene(gpu: &Gpu, size: (u32, u32), lines: u32) -> Image {
    graded(gpu, size, lines, 1.0, 1.0, None)
}

/// The scene with the given fade and dim, and an overlay laid over it when there is one.
fn graded(
    gpu: &Gpu,
    size: (u32, u32),
    lines: u32,
    fade: f32,
    dim: f32,
    overlay: Option<&OverlayImage>,
) -> Image {
    let frame = Frame {
        fade,
        dim,
        ..Frame::new(camera_at(0.0), lines)
    };
    let pixels = render_image(gpu, &frame, size, overlay).expect("the picture is drawn");
    Image::new(size, pixels)
}

/// Where a check writes the picture it draws.
fn shot_path(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/shots");
    std::fs::create_dir_all(&folder).expect("the folder of the pictures");
    folder.join(name)
}

/// Reads an 8-bit RGBA PNG file, the format `--screenshot` writes.
fn read_png(path: &Path) -> Image {
    let decoder = png::Decoder::new(BufReader::new(File::open(path).expect("the file exists")));
    let mut reader = decoder.read_info().expect("a PNG");
    let mut rgba = vec![0; reader.output_buffer_size().expect("a known size")];
    let info = reader.next_frame(&mut rgba).expect("a frame");
    assert_eq!(info.color_type, png::ColorType::Rgba);
    assert_eq!(info.bit_depth, png::BitDepth::Eight);
    rgba.truncate(info.buffer_size());
    Image::new((info.width, info.height), rgba)
}

fn save(name: &str, image: &Image) {
    write_png(
        &shot_path(name),
        image.width as u32,
        image.height as u32,
        &image.rgba,
    )
    .expect("the picture is written");
}

/// The row of the horizon in a picture of `height` lines at the scene's starting camera.
fn horizon_row((width, height): (u32, u32)) -> usize {
    let camera = camera_at(0.0);
    let level = Vec3::new(camera.yaw.sin(), 0.0, -camera.yaw.cos());
    let clip = camera.view_proj(width as f32 / height as f32)
        * (camera.eye + level * 10_000.0).extend(1.0);
    ((1.0 - clip.y / clip.w) / 2.0 * height as f32).round() as usize
}

fn fog_level(channel: usize) -> f32 {
    FOG_COLOUR[channel] * 255.0
}

fn fog_luminance() -> f32 {
    0.2126 * fog_level(0) + 0.7152 * fog_level(1) + 0.0722 * fog_level(2)
}

#[test]
fn the_picture_has_the_requested_size_whatever_the_shape() {
    with_gpu(|gpu| {
        for size in [
            (1280, 720),
            (1001, 333),
            (7, 300),
            (300, 7),
            (1, 1),
            (1024, 768),
            (2560, 1080),
            (360, 800),
            (8192, 16),
        ] {
            let image = scene(gpu, size, LINES);
            assert_eq!(
                (image.width, image.height),
                (size.0 as usize, size.1 as usize)
            );
        }
    });
}

#[test]
fn the_same_arguments_give_the_same_picture() {
    with_gpu(|gpu| {
        for size in [(640, 360), (1001, 333)] {
            let first = scene(gpu, size, LINES);
            let second = scene(gpu, size, LINES);
            assert_eq!(first.rgba, second.rgba, "{size:?}");
        }
        // The same renderer drawing twice gives the same picture too.
        let frame = Frame::new(camera_at(0.0), LINES);
        let mut target = Offscreen::new(gpu, (640, 360));
        let first = target.render(gpu, &frame).expect("drawn");
        let second = target.render(gpu, &frame).expect("drawn");
        assert_eq!(first, second);
    });
}

#[test]
fn the_same_arguments_write_the_same_png_file() {
    let _lock = common::gpu_lock();
    if shared_gpu().is_none() {
        eprintln!("skipped: no GPU adapter");
        return;
    }
    let (first, second) = (shot_path("same-1.png"), shot_path("same-2.png"));
    screenshot(&first, (640, 360), LINES).expect("the first picture is written");
    screenshot(&second, (640, 360), LINES).expect("the second picture is written");
    let bytes = |path: &Path| std::fs::read(path).expect("the file exists");
    assert_eq!(bytes(&first), bytes(&second));
}

#[test]
fn the_png_file_holds_the_picture_the_renderer_draws() {
    let _lock = common::gpu_lock();
    let Some(gpu) = shared_gpu() else {
        eprintln!("skipped: no GPU adapter");
        return;
    };
    let path = shot_path("file.png");
    screenshot(&path, (320, 200), LINES).expect("the picture is written");
    let image = read_png(&path);
    assert_eq!((image.width, image.height), (320, 200));
    assert_eq!(image.rgba, scene(gpu, (320, 200), LINES).rgba);
}

#[test]
fn the_screenshot_option_writes_a_picture_of_the_size_and_lines_asked_for_and_exits_0() {
    let _lock = common::gpu_lock();
    let Some(gpu) = shared_gpu() else {
        eprintln!("skipped: no GPU adapter");
        return;
    };
    let path = shot_path("cli.png");
    // A file left by an earlier run must not pass for this run's.
    let _ = std::fs::remove_file(&path);
    let args = [
        "--screenshot",
        &path.display().to_string(),
        "--size",
        "96x54",
        "--lines",
        "27",
    ]
    .map(str::to_owned);
    assert_eq!(kf5::cli::run(args), 0);
    let image = read_png(&path);
    assert_eq!((image.width, image.height), (96, 54));
    assert_eq!(
        image.rgba,
        scene(gpu, (96, 54), 27).rgba,
        "the picture is the renderer's at 27 lines"
    );
}

#[test]
fn a_picture_that_cannot_be_written_is_a_runtime_error_with_its_message() {
    let _lock = common::gpu_lock();
    if shared_gpu().is_none() {
        eprintln!("skipped: no GPU adapter");
        return;
    }
    let path = shot_path("no-such-folder/picture.png");
    let error = screenshot(&path, (64, 64), LINES).expect_err("the folder does not exist");
    assert!(error.to_string().starts_with("cannot create"), "{error:#}");
    assert_eq!(
        kf5::cli::run(["--screenshot".to_owned(), path.display().to_string()]),
        1
    );
    assert!(!path.exists());
}

#[test]
fn the_scene_is_not_blank_and_has_a_lit_block_on_a_plane_fading_into_fog() {
    with_gpu(|gpu| {
        let size = (1280, 720);
        let image = scene(gpu, size, LINES);
        save("gpu-scene.png", &image);
        assert!(
            image.distinct_colours() > 100,
            "{} colours",
            image.distinct_colours()
        );

        // Above the horizon is the empty picture: the fog's colour.
        let horizon = horizon_row(size);
        for channel in 0..3 {
            let sky = f32::from(image.pixel(40, 10)[channel]);
            assert!(
                (sky - fog_level(channel)).abs() <= 1.0,
                "sky {channel}: {sky}"
            );
        }
        // The plane has faded into the same colour a few rows below the horizon, far from the
        // block, and is darker than the fog at the bottom of the picture.
        let far = image.luminance(160, horizon + 6);
        assert!((far - fog_luminance()).abs() <= 3.0, "far plane {far}");
        let near = image.luminance(640, size.1 as usize - 1);
        assert!(near < fog_luminance() - 20.0, "near plane {near}");
        // The block is in the middle and lighter than the fog.
        let block = image.luminance(size.0 as usize / 2, size.1 as usize / 2);
        assert!(block > fog_luminance() + 25.0, "block {block}");
        // The picture is opaque.
        assert!(image.pixels().iter().all(|pixel| pixel[3] == 255));
    });
}

/// The largest luminance step between neighbours along the sharpest edge in row `y` between
/// columns `from` and `to`, as a share of the whole change across that edge (`reach` columns on
/// each side). A hard block makes the whole change in one step.
fn sharpest_edge_share(image: &Image, y: usize, from: usize, to: usize, reach: usize) -> f32 {
    let step = |x: usize| (image.luminance(x + 1, y) - image.luminance(x, y)).abs();
    let x = (from..to)
        .max_by(|a, b| step(*a).total_cmp(&step(*b)))
        .expect("a range of columns");
    let whole = (image.luminance(x + 1 + reach, y) - image.luminance(x - reach, y)).abs();
    assert!(
        whole > 20.0,
        "row {y}: the edge at column {x} changes by {whole}"
    );
    step(x) / whole
}

#[test]
fn the_picture_is_enlarged_smoothly_at_any_scale() {
    // (window, lines, the most one step may take of an edge's change): a window pixel step is at
    // most 1/scale of the change for a straight ramp. Nearest-neighbour enlargement makes it all.
    with_gpu(|gpu| {
        for (size, lines, most) in [
            ((1920, 1080), 270, 0.45), // 4 window pixels per picture pixel
            ((1920, 1080), 540, 0.65), // 2
            ((1920, 1080), 720, 0.85), // 1.5
        ] {
            let image = scene(gpu, size, lines);
            let reach = (size.1 / lines * 2) as usize;
            let middle = size.1 as usize / 2;
            for y in (middle - 16..middle + 16).step_by(4) {
                let share = sharpest_edge_share(
                    &image,
                    y,
                    size.0 as usize / 4,
                    size.0 as usize * 3 / 4,
                    reach.max(4),
                );
                assert!(
                    share <= most,
                    "{size:?} at {lines} lines, row {y}: one step takes {share} of the edge"
                );
            }
        }
    });
}

#[test]
fn the_picture_follows_the_lines_asked_for() {
    with_gpu(|gpu| {
        let size = (640, 360);
        let coarse = scene(gpu, size, 90);
        let fine = scene(gpu, size, 360);
        assert_ne!(coarse.rgba, fine.rgba);
        assert_eq!((coarse.width, coarse.height), (640, 360));
    });
}

/// Light enough to be the block and not the plane or the sky: the block's faces measure about 125
/// to 170, the fog 85 and the plane 38 to 47.
const BLOCK_LUMINANCE: f32 = 105.0;

/// How far the block reaches from the middle pixel of a picture of the scene, in pixels: to the
/// left, to the right, up and down. The camera looks at the block's middle and the block is lighter
/// than the plane and the sky around it, so its silhouette is where the light ends.
fn block_reach(image: &Image) -> [usize; 4] {
    let (x, y) = (image.width / 2, image.height / 2);
    let is_block = |x: usize, y: usize| image.luminance(x, y) > BLOCK_LUMINANCE;
    assert!(is_block(x, y), "the middle of the picture is the block");
    [
        (0..x).rev().take_while(|&x| is_block(x, y)).count(),
        (x + 1..image.width).take_while(|&x| is_block(x, y)).count(),
        (0..y).rev().take_while(|&y| is_block(x, y)).count(),
        (y + 1..image.height)
            .take_while(|&y| is_block(x, y))
            .count(),
    ]
}

#[test]
fn a_wider_window_shows_more_to_the_sides_and_the_block_keeps_its_size_and_place() {
    // The vertical angle of view is the same in every window shape, and the projection takes the
    // window's aspect, so windows of one height and one line count show the block at the same size
    // and the same distance from the middle, however wide they are. A projection at a fixed aspect
    // stretches the picture in the wider window.
    with_gpu(|gpu| {
        let narrow = block_reach(&scene(gpu, (1920, 1080), LINES));
        let wide = block_reach(&scene(gpu, (2560, 1080), LINES));
        for ((side, in_narrow), in_wide) in ["left", "right", "top", "bottom"]
            .into_iter()
            .zip(narrow)
            .zip(wide)
        {
            assert!(
                in_narrow > 60,
                "the block reaches only {in_narrow} pixels {side}"
            );
            assert!(
                in_narrow.abs_diff(in_wide) <= 3,
                "the block reaches {in_narrow} pixels {side} in a 1920 x 1080 window and \
                 {in_wide} in a 2560 x 1080 one"
            );
        }
    });
}

/// A translucent red box, an opaque green one and a translucent blue one over the green, on a
/// canvas of the overlay's shape for `size`.
fn overlay_for(size: (u32, u32)) -> OverlayImage {
    let mut canvas = Canvas::new(PictureSize::new(size, OVERLAY_LINES));
    canvas.fill_blend(
        Rect {
            x: 100,
            y: 100,
            w: 300,
            h: 200,
        },
        [200, 40, 40, 128],
    );
    canvas.fill(
        Rect {
            x: 500,
            y: 100,
            w: 200,
            h: 150,
        },
        [10, 200, 30, 255],
    );
    canvas.fill_blend(
        Rect {
            x: 600,
            y: 150,
            w: 200,
            h: 150,
        },
        [20, 30, 220, 100],
    );
    canvas.finish()
}

/// What `colour` over `below` looks like: the mix by the colour's alpha.
fn mixed(below: [u8; 4], colour: [u8; 4]) -> [f32; 3] {
    let alpha = f32::from(colour[3]) / 255.0;
    [0, 1, 2].map(|c| f32::from(below[c]) * (1.0 - alpha) + f32::from(colour[c]) * alpha)
}

fn assert_near(found: [u8; 4], expected: [f32; 3], tolerance: f32, what: &str) {
    for c in 0..3 {
        assert!(
            (f32::from(found[c]) - expected[c]).abs() <= tolerance,
            "{what}: {found:?} against {expected:?}"
        );
    }
    assert_eq!(found[3], 255, "{what}: the frame stays opaque");
}

#[test]
fn an_overlay_is_blended_over_every_pixel_by_its_alpha_at_the_same_scale() {
    with_gpu(|gpu| {
        let size = (1280, 720);
        let overlay = overlay_for(size);
        assert_eq!((overlay.size.width, overlay.size.height), (1280, 720));
        let base = scene(gpu, size, LINES);
        let over = graded(gpu, size, LINES, 1.0, 1.0, Some(&overlay));
        save("gpu-overlay.png", &over);
        let texel = |x: usize, y: usize| {
            let at = (y * 1280 + x) * 4;
            [
                overlay.rgba[at],
                overlay.rgba[at + 1],
                overlay.rgba[at + 2],
                overlay.rgba[at + 3],
            ]
        };
        let mut blended = 0;
        for y in 0..720 {
            for x in 0..1280 {
                let colour = texel(x, y);
                let expected = mixed(base.pixel(x, y), colour);
                assert_near(over.pixel(x, y), expected, 2.0, &format!("pixel {x} {y}"));
                if colour[3] != 0 && colour[3] != 255 {
                    blended += 1;
                }
            }
        }
        assert!(
            blended > 50_000,
            "the translucent boxes are {blended} pixels"
        );
        // The translucent red box lets half of the scene through, the opaque one none.
        assert_near(
            over.pixel(250, 200),
            mixed(base.pixel(250, 200), [200, 40, 40, 128]),
            2.0,
            "red",
        );
        assert_near(over.pixel(520, 120), [10.0, 200.0, 30.0], 1.0, "green");
        // Outside the boxes the picture is untouched.
        assert_eq!(over.pixel(900, 500), base.pixel(900, 500));
        assert_eq!(over.pixel(5, 5), base.pixel(5, 5));
    });
}

#[test]
fn an_overlay_is_enlarged_to_the_target_and_blended_whatever_its_shape() {
    with_gpu(|gpu| {
        for size in [(1920, 1080), (1024, 768), (2560, 1080), (900, 900)] {
            let overlay = overlay_for(size);
            let base = scene(gpu, size, LINES);
            let over = graded(gpu, size, LINES, 1.0, 1.0, Some(&overlay));
            let scale_x = size.0 as f32 / overlay.size.width as f32;
            let scale_y = size.1 as f32 / overlay.size.height as f32;
            let texel = |x: i32, y: i32| {
                let at = (y as usize * overlay.size.width as usize + x as usize) * 4;
                [
                    overlay.rgba[at],
                    overlay.rgba[at + 1],
                    overlay.rgba[at + 2],
                    overlay.rgba[at + 3],
                ]
            };
            // Every window pixel whose overlay texel and the four around it hold one colour.
            let mut checked = 0;
            for y in (0..size.1).step_by(7) {
                for x in (0..size.0).step_by(7) {
                    let (tx, ty) = ((x as f32 / scale_x) as i32, (y as f32 / scale_y) as i32);
                    let inside = tx >= 2
                        && ty >= 2
                        && tx + 2 < overlay.size.width as i32
                        && ty + 2 < overlay.size.height as i32;
                    if !inside {
                        continue;
                    }
                    let colour = texel(tx, ty);
                    let uniform =
                        (-2..=2).all(|dy| (-2..=2).all(|dx| texel(tx + dx, ty + dy) == colour));
                    if !uniform {
                        continue;
                    }
                    let (x, y) = (x as usize, y as usize);
                    assert_near(
                        over.pixel(x, y),
                        mixed(base.pixel(x, y), colour),
                        2.0,
                        &format!("{size:?} pixel {x} {y}"),
                    );
                    checked += 1;
                }
            }
            assert!(
                checked > 500,
                "{size:?}: only {checked} pixels were checked"
            );
        }
    });
}

#[test]
fn the_fade_and_the_dim_change_the_picture_by_the_same_multiplier_in_every_channel() {
    with_gpu(|gpu| {
        let size = (640, 360);
        let base = scene(gpu, size, LINES);
        let cases = [
            (1.0, 1.0, 1.0),
            (0.0, 1.0, 0.0),
            (1.0, 0.0, 0.0),
            (0.5, 1.0, 0.5),
            (1.0, 0.25, 0.25),
            (0.5, 0.5, 0.25),
            (0.75, 0.4, 0.3),
            (-1.0, 1.0, 0.0),
            (1.0, 3.0, 1.0),
        ];
        for (fade, dim, gain) in cases {
            let image = graded(gpu, size, LINES, fade, dim, None);
            if (fade, dim) == (1.0, 0.25) {
                save("gpu-dim.png", &image);
            }
            for y in 0..360 {
                for x in 0..640 {
                    let (found, plain) = (image.pixel(x, y), base.pixel(x, y));
                    for c in 0..3 {
                        assert!(
                            (f32::from(found[c]) - f32::from(plain[c]) * gain).abs() <= 1.0,
                            "fade {fade} dim {dim}, pixel {x} {y}: {found:?} against {plain:?}"
                        );
                    }
                    assert_eq!(found[3], 255);
                }
            }
        }
    });
}

#[test]
fn a_fade_of_0_gives_a_black_picture_and_a_dim_of_a_quarter_gives_a_quarter_of_the_light() {
    with_gpu(|gpu| {
        let size = (320, 180);
        let black = graded(gpu, size, LINES, 0.0, 1.0, None);
        assert!(black.pixels().iter().all(|pixel| *pixel == [0, 0, 0, 255]));
        let base = scene(gpu, size, LINES);
        let quarter = graded(gpu, size, LINES, 1.0, 0.25, None);
        let sum = |image: &Image| {
            image
                .pixels()
                .iter()
                .map(|p| u64::from(p[0]) + u64::from(p[1]) + u64::from(p[2]))
                .sum::<u64>()
        };
        let ratio = sum(&quarter) as f64 / sum(&base) as f64;
        assert!((ratio - 0.25).abs() < 0.005, "{ratio}");
    });
}

#[test]
fn the_overlay_is_not_faded_and_not_dimmed() {
    with_gpu(|gpu| {
        let size = (1280, 720);
        let overlay = overlay_for(size);
        for (fade, dim) in [(0.0, 1.0), (1.0, 0.25), (0.0, 0.0)] {
            let over = graded(gpu, size, LINES, fade, dim, Some(&overlay));
            let behind = graded(gpu, size, LINES, fade, dim, None);
            assert_near(
                over.pixel(520, 120),
                [10.0, 200.0, 30.0],
                1.0,
                "opaque green",
            );
            assert_near(
                over.pixel(250, 200),
                mixed(behind.pixel(250, 200), [200, 40, 40, 128]),
                2.0,
                &format!("red over the picture at fade {fade} dim {dim}"),
            );
            if fade == 0.0 {
                assert_eq!(over.pixel(900, 500), [0, 0, 0, 255], "the picture is black");
                // The translucent red over black is half of red.
                assert_near(
                    over.pixel(250, 200),
                    [100.0, 20.0, 20.0],
                    2.0,
                    "red over black",
                );
            }
        }
        save(
            "gpu-overlay-faded.png",
            &graded(gpu, size, LINES, 0.5, 1.0, Some(&overlay)),
        );
    });
}

#[test]
fn a_stored_overlay_is_drawn_every_frame_and_uploaded_once() {
    with_gpu(|gpu| {
        let size = (640, 360);
        let overlay = overlay_for(size);
        let frame = Frame::new(camera_at(0.0), LINES);
        let mut target = Offscreen::new(gpu, size);
        let plain = target.render(gpu, &frame).expect("drawn");
        assert_eq!(target.overlay_uploads(), 0);

        target.set_overlay(gpu, Some(&overlay));
        assert_eq!(target.overlay_uploads(), 1, "the image is uploaded once");
        let frames: Vec<Vec<u8>> = (0..3)
            .map(|_| target.render(gpu, &frame).expect("drawn"))
            .collect();
        assert_eq!(target.overlay_uploads(), 1, "drawing does not upload again");
        assert!(frames.iter().all(|pixels| *pixels == frames[0]));
        assert_ne!(frames[0], plain, "the stored image is on every frame");

        // A new image is a new upload; the same image set again is too, since the caller says
        // when something changed.
        target.set_overlay(gpu, Some(&overlay_for((1000, 400))));
        assert_eq!(target.overlay_uploads(), 2);
        let again = target.render(gpu, &frame).expect("drawn");
        assert_ne!(again, plain);
        assert_eq!(target.overlay_uploads(), 2);

        // No image: the overlay is gone and nothing is uploaded.
        target.set_overlay(gpu, None);
        assert_eq!(target.overlay_uploads(), 2);
        assert_eq!(target.render(gpu, &frame).expect("drawn"), plain);
    });
}
