//! Draws pictures in-process through the library and checks the frame: the picture's size and
//! shape, the enlargement, the fade and dim, the overlay and the files `--screenshot` writes. They
//! need a GPU adapter and skip, with a message, on a machine that has none. The pictures the checks
//! draw go under `target/shots/`; `tests/views.rs` checks what the views show.

mod common;

use std::path::Path;

use glam::Vec3;
use kf5::art::props::LINING_THICK;
use kf5::art::trig::forward_of;
use kf5::headless::{Shot, screenshot};
use kf5::pixels::{Canvas, OVERLAY_LINES, Rect};
use kf5::render::{
    Camera, Frame, Gpu, Offscreen, OverlayImage, PictureSize, Renderer, SHADOW_SIZE, ShadowMaps,
    render_image,
};
use kf5::ui::hud;
use kf5::world::path::right_of;
use kf5::world::props::{DOORWAY_HALF, PropKind};
use kf5::world::views;

use common::{Image, read_image, read_layer, save, shared_gpu, shared_scene, shot_path, with_gpu};

/// The lines of the 3D picture the window starts with.
const LINES: u32 = 540;

/// The camera of the view `--screenshot` draws when none is named.
fn start_camera() -> Camera {
    let view = views::named(&shared_scene().world, views::DEFAULT).expect("the default view");
    Camera::from(view)
}

/// The frame of that view at time 0, with a picture of `lines` lines.
fn start_frame(lines: u32) -> Frame {
    Frame::new(start_camera(), lines)
}

/// The start view as `--screenshot` draws it, at `size` with a picture of `lines` lines.
fn scene(gpu: &Gpu, size: (u32, u32), lines: u32) -> Image {
    graded(gpu, size, lines, 1.0, 1.0, None)
}

/// The same with the given fade and dim, and an overlay laid over it when there is one.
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
        ..start_frame(lines)
    };
    let pixels =
        render_image(gpu, shared_scene(), &frame, size, overlay).expect("the picture is drawn");
    Image::new(size, pixels)
}

/// A shot of the start view of seed 1 at `size`, as `--screenshot` takes it.
fn shot(size: (u32, u32), lines: u32) -> Shot {
    Shot::new(size, lines, 1)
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
        let frame = start_frame(LINES);
        let mut target = Offscreen::new(gpu, (640, 360), shared_scene());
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
    screenshot(&first, &shot((640, 360), LINES)).expect("the first picture is written");
    screenshot(&second, &shot((640, 360), LINES)).expect("the second picture is written");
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
    screenshot(&path, &shot((320, 200), LINES)).expect("the picture is written");
    let image = read_image(&path);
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
    let image = read_image(&path);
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
    let error = screenshot(&path, &shot((64, 64), LINES)).expect_err("the folder does not exist");
    assert!(error.to_string().starts_with("cannot create"), "{error:#}");
    assert_eq!(
        kf5::cli::run(["--screenshot".to_owned(), path.display().to_string()]),
        1
    );
    assert!(!path.exists());
}

/// A view of the forest grove, whose trunks are long dark edges against the pale mist, high in
/// contrast (43 to 72 levels across the edge) and in every direction: the camera of the checks of
/// the enlargement, which need an edge that crosses every row of the middle. The ravine's cliffs
/// against its dark sky are too dim for it (14 levels at best).
fn edges_frame(lines: u32) -> Frame {
    let view = views::named(&shared_scene().world, "forest-clearing").expect("the forest view");
    Frame::new(Camera::from(view), lines)
}

/// The largest luminance step between neighbours along the sharpest edge in row `y` between
/// columns `from` and `to`, as a share of the whole change round that edge: the brightest pixel
/// less the darkest, `reach` columns on each side. (The two ends alone would not do: across a thin
/// ridge of a texture both ends are dark.) A hard block makes the whole change in one step.
fn sharpest_edge_share(image: &Image, y: usize, from: usize, to: usize, reach: usize) -> f32 {
    let step = |x: usize| (image.luminance(x + 1, y) - image.luminance(x, y)).abs();
    let x = (from..to)
        .max_by(|a, b| step(*a).total_cmp(&step(*b)))
        .expect("a range of columns");
    let (mut darkest, mut brightest) = (f32::MAX, f32::MIN);
    for near in x - reach..=x + 1 + reach {
        let luminance = image.luminance(near, y);
        darkest = darkest.min(luminance);
        brightest = brightest.max(luminance);
    }
    let whole = brightest - darkest;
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
            let pixels = render_image(gpu, shared_scene(), &edges_frame(lines), size, None)
                .expect("the picture is drawn");
            let image = Image::new(size, pixels);
            if lines == 540 {
                save("gpu-edges.png", &image);
            }
            let reach = (size.1 / lines * 2) as usize;
            let middle = size.1 as usize / 2;
            for y in (middle - 16..middle + 16).step_by(4) {
                let share = sharpest_edge_share(
                    &image,
                    y,
                    size.0 as usize / 8,
                    size.0 as usize * 7 / 8,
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

#[test]
fn a_wider_window_shows_more_to_the_sides_and_the_same_picture_in_the_middle() {
    // The vertical angle of view is the same in every window shape and the projection takes the
    // window's aspect, so windows of one height and one line count have the same pixel pitch and
    // the middle of the wider one is the narrower one's picture, whatever the width. A projection
    // at a fixed aspect would stretch the view sideways in the wider window, and its middle would
    // show the ravine wider than the narrow picture does.
    with_gpu(|gpu| {
        let narrow = scene(gpu, (1920, 1080), LINES);
        let wide = scene(gpu, (2560, 1080), LINES);
        let margin = (wide.width - narrow.width) / 2;
        let mut sum = 0.0;
        for y in 0..narrow.height {
            for x in 0..narrow.width {
                sum += (narrow.luminance(x, y) - wide.luminance(x + margin, y)).abs();
            }
        }
        let mean_difference = sum / (narrow.width * narrow.height) as f32;
        assert!(
            mean_difference < 0.05,
            "the middle of the wide picture differs from the narrow one by {mean_difference} \
             levels on average"
        );
        // The wider window shows more at each side: the strip on its left, as wide as its margin,
        // is not the narrow picture's left edge.
        let mut sum = 0.0;
        for y in 0..narrow.height {
            for x in 0..margin {
                sum += (narrow.luminance(x, y) - wide.luminance(x, y)).abs();
            }
        }
        let strip_difference = sum / (margin * narrow.height) as f32;
        assert!(
            strip_difference > 2.0,
            "the left strip differs by {strip_difference} levels on average"
        );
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
        let frame = start_frame(LINES);
        let mut target = Offscreen::new(gpu, size, shared_scene());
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

/// The HUD's box in the pixels of a picture of `size`. The overlay is enlarged by a linear filter,
/// so the box is grown by the pixels the filter spreads a texel over; at the scale of 1 the
/// overlay's texels are the picture's pixels and the box is exact.
fn hud_box(size: (u32, u32)) -> Rect {
    let overlay = PictureSize::new(size, OVERLAY_LINES);
    let whole = hud::layout(overlay).whole;
    let across = size.0 as f32 / overlay.width as f32;
    let down = size.1 as f32 / overlay.height as f32;
    let margin = if across == 1.0 && down == 1.0 {
        0
    } else {
        across.max(down).ceil() as i32 + 2
    };
    let (left, right) = (
        (whole.x as f32 * across).floor() as i32 - margin,
        ((whole.x + whole.w) as f32 * across).ceil() as i32 + margin,
    );
    let (top, bottom) = (
        (whole.y as f32 * down).floor() as i32 - margin,
        ((whole.y + whole.h) as f32 * down).ceil() as i32 + margin,
    );
    Rect {
        x: left,
        y: top,
        w: right - left,
        h: bottom - top,
    }
}

/// The pixels of `hud` that differ from `plain`, inside `area` and outside it.
fn changed_pixels(plain: &Image, hud: &Image, area: Rect) -> (usize, usize) {
    let (mut inside, mut outside) = (0, 0);
    for y in 0..plain.height {
        for x in 0..plain.width {
            if plain.pixel(x, y) == hud.pixel(x, y) {
                continue;
            }
            if area.contains(x as i32, y as i32) {
                inside += 1;
            } else {
                outside += 1;
            }
        }
    }
    (inside, outside)
}

/// How many different colours the pixels of `image` inside `area` have.
fn colours_in(image: &Image, area: Rect) -> usize {
    let mut colours = std::collections::HashSet::new();
    for y in area.y.max(0)..(area.y + area.h).min(image.height as i32) {
        for x in area.x.max(0)..(area.x + area.w).min(image.width as i32) {
            colours.insert(image.pixel(x as usize, y as usize));
        }
    }
    colours.len()
}

#[test]
fn the_hud_option_draws_the_hud_in_its_box_and_nothing_elsewhere() {
    let _lock = common::gpu_lock();
    let Some(gpu) = shared_gpu() else {
        eprintln!("skipped: no GPU adapter");
        return;
    };
    // The option itself: the command line, the file and the HUD at the scale of 1.
    let path = shot_path("cli-hud.png");
    let _ = std::fs::remove_file(&path);
    let args = [
        "--screenshot",
        &path.display().to_string(),
        "--hud",
        "--size",
        "1280x720",
    ]
    .map(str::to_owned);
    assert_eq!(kf5::cli::run(args), 0);
    let drawn = read_image(&path);
    let plain = scene(gpu, (1280, 720), LINES);
    let area = hud_box((1280, 720));
    assert_eq!(
        area,
        hud::layout(PictureSize::new((1280, 720), OVERLAY_LINES)).whole
    );
    let (inside, outside) = changed_pixels(&plain, &drawn, area);
    assert_eq!(outside, 0, "the picture is untouched outside the HUD's box");
    let box_pixels = (area.w * area.h) as usize;
    assert!(
        inside * 3 > box_pixels,
        "the HUD changes {inside} of the {box_pixels} pixels of its box"
    );
    assert!(
        colours_in(&drawn, area) > 100,
        "the HUD's box is not one flat colour"
    );
    save("gpu-hud-1280x720.png", &drawn);

    // The same at other sizes and shapes, where the overlay is enlarged or stretched.
    for size in [(1920, 1080), (960, 540), (1024, 768), (2560, 1080)] {
        let shot = Shot {
            hud: true,
            ..shot(size, LINES)
        };
        let overlay = shot
            .overlay(shared_scene())
            .expect("the view")
            .expect("a shot with the HUD has an overlay");
        assert_eq!(overlay.size, PictureSize::new(size, OVERLAY_LINES));
        let frame = shot.frame(shared_scene()).expect("the view");
        let pixels = render_image(gpu, shared_scene(), &frame, size, Some(&overlay))
            .expect("the picture is drawn");
        let drawn = Image::new(size, pixels);
        let plain = scene(gpu, size, LINES);
        let area = hud_box(size);
        let (inside, outside) = changed_pixels(&plain, &drawn, area);
        assert_eq!(outside, 0, "{size:?}: untouched outside the HUD's box");
        let box_pixels = (area.w * area.h) as usize;
        assert!(
            inside * 3 > box_pixels,
            "{size:?}: the HUD changes {inside} of the {box_pixels} pixels of its box"
        );
        assert!(colours_in(&drawn, area) > 100, "{size:?}");
        if size == (1920, 1080) {
            save("gpu-hud-1920x1080.png", &drawn);
        }
    }
}

#[test]
fn a_shot_without_the_hud_has_no_overlay_and_its_picture_has_none() {
    let _lock = common::gpu_lock();
    let Some(gpu) = shared_gpu() else {
        eprintln!("skipped: no GPU adapter");
        return;
    };
    let plain = shot((640, 360), LINES);
    assert!(plain.overlay(shared_scene()).expect("the view").is_none());
    let path = shot_path("no-hud.png");
    screenshot(&path, &shot((640, 360), LINES)).expect("the picture is written");
    assert_eq!(read_image(&path).rgba, scene(gpu, (640, 360), LINES).rgba);
}

/// The depths of one face of a shadow map as the GPU drew it, row by row.
fn read_face(gpu: &Gpu, maps: &ShadowMaps, layer: u32) -> Vec<f32> {
    let aspect = wgpu::TextureAspect::DepthOnly;
    read_layer(gpu, &maps.texture, layer, 0, aspect, SHADOW_SIZE)
        .as_chunks::<4>()
        .0
        .iter()
        .map(|bytes| f32::from_le_bytes(*bytes))
        .collect()
}

/// How far the map of cube `cube` sees toward `point`, and how far the point is, both in metres
/// along the axis of the face that looks at it.
fn seen(gpu: &Gpu, maps: &ShadowMaps, cube: usize, point: Vec3) -> (f32, f32) {
    let view = maps.views()[cube];
    for (face, matrix) in view.faces().into_iter().enumerate() {
        let clip = matrix * point.extend(1.0);
        if clip.w <= 0.0 || clip.x.abs() > clip.w || clip.y.abs() > clip.w {
            continue;
        }
        let texel = |share: f32| ((share * SHADOW_SIZE as f32) as u32).min(SHADOW_SIZE - 1);
        let column = texel((clip.x / clip.w + 1.0) / 2.0);
        let row = texel((1.0 - clip.y / clip.w) / 2.0);
        let depths = read_face(gpu, maps, (6 * cube + face) as u32);
        let depth = depths[(row * SHADOW_SIZE + column) as usize];
        let stored = view.near * view.far / (view.far - depth * (view.far - view.near));
        return (stored, clip.w);
    }
    panic!("no face looks at {point}");
}

#[test]
fn a_doorway_torchs_map_holds_the_wall_beside_it_and_looks_past_it_toward_the_ravine() {
    with_gpu(|gpu| {
        // wgpu 31 cannot copy out of a cube texture on OpenGL; the pictures of `tests/views.rs`
        // cover the maps there.
        if gpu.adapter.get_info().backend == wgpu::Backend::Gl {
            eprintln!("skipped: no read-back of a cube map on OpenGL");
            return;
        }
        let renderer = Renderer::new(gpu, wgpu::TextureFormat::Rgba8Unorm, shared_scene());
        let maps = renderer.shadows();
        let door = shared_scene()
            .world
            .props
            .iter()
            .find(|prop| prop.kind == PropKind::RavineDoorway)
            .expect("the doorway");
        let (cube, torch) = maps
            .views()
            .iter()
            .enumerate()
            .filter(|(_, view)| view.eye.distance(door.position) < 4.0)
            .map(|(cube, view)| (cube, view.eye))
            .next()
            .expect("a torch in the doorway");
        let front = forward_of(door.yaw);
        let right = right_of(front);
        let across = (torch - door.position).dot(Vec3::new(right.x, 0.0, right.y));
        let to_wall = DOORWAY_HALF.x - LINING_THICK - across.abs();
        let sideways = Vec3::new(right.x, 0.0, right.y) * across.signum();
        let (stored, wall) = seen(gpu, maps, cube, torch + sideways * to_wall);
        assert!(
            (stored - wall).abs() < 0.03,
            "the map sees {stored} m toward the wall, which is {wall} m off"
        );
        let out = Vec3::new(front.x, 0.0, front.y);
        let (stored, _) = seen(gpu, maps, cube, torch + out * 3.0);
        assert!(
            stored > to_wall + 1.0,
            "the map sees only {stored} m toward the open ravine"
        );
    });
}
