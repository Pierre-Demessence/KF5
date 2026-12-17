//! Draws the four named views of the level in-process and checks what they show: that each is
//! drawn, that the play clock moves the lights and the clouds and nothing else, that the ground
//! fades completely into the fog and meets the sky with no edge, and that the textures reach the
//! GPU as painted. They need a GPU adapter and skip, with a message, on a machine that has none.
//! The pictures they draw go under `target/shots/`.

mod common;

use glam::Vec3;
use kf5::render::{Camera, Frame, Gpu, TextureArray, render_image};
use kf5::world::atmosphere::{FOREST, RAVINE};
use kf5::world::views;

use common::{Image, read_image, save, shared_scene, shot_path, with_gpu};

const LINES: u32 = 540;
/// The size the pictures of the views are drawn at.
const SIZE: (u32, u32) = (960, 540);

fn view_camera(name: &str) -> Camera {
    let view = views::named(&shared_scene().world, name).expect("the view exists");
    Camera::from(view)
}

fn draw(gpu: &Gpu, frame: &Frame, size: (u32, u32)) -> Image {
    let pixels = render_image(gpu, shared_scene(), frame, size, None).expect("drawn");
    Image::new(size, pixels)
}

fn draw_view(gpu: &Gpu, name: &str, time: f32) -> Image {
    let frame = Frame {
        time,
        ..Frame::new(view_camera(name), LINES)
    };
    draw(gpu, &frame, SIZE)
}

#[test]
fn each_view_is_drawn_opaque_and_full_of_detail_and_the_four_differ() {
    with_gpu(|gpu| {
        let images: Vec<Image> = views::NAMES
            .iter()
            .map(|name| {
                let image = draw_view(gpu, name, 0.0);
                save(&format!("view-{name}.png"), &image);
                image
            })
            .collect();
        for (name, image) in views::NAMES.iter().zip(&images) {
            assert!(
                image.pixels().iter().all(|pixel| pixel[3] == 255),
                "{name} is opaque"
            );
            assert!(
                image.distinct_colours() > 1000,
                "{name} has {} colours",
                image.distinct_colours()
            );
        }
        for (a, first) in images.iter().enumerate() {
            for (b, second) in images.iter().enumerate().skip(a + 1) {
                assert_ne!(
                    first.rgba,
                    second.rgba,
                    "{} and {}",
                    views::NAMES[a],
                    views::NAMES[b]
                );
            }
        }
    });
}

#[test]
fn the_same_view_is_drawn_the_same_twice() {
    with_gpu(|gpu| {
        for name in views::NAMES {
            let first = draw_view(gpu, name, 1.25);
            let second = draw_view(gpu, name, 1.25);
            assert_eq!(first.rgba, second.rgba, "{name}");
        }
    });
}

/// How many pixels differ between `a` and `b` inside the box from `(x0, y0)` up to but not
/// including `(x1, y1)`.
fn changed(a: &Image, b: &Image, (x0, y0): (usize, usize), (x1, y1): (usize, usize)) -> usize {
    (y0..y1)
        .flat_map(|y| (x0..x1).map(move |x| (x, y)))
        .filter(|&(x, y)| a.pixel(x, y) != b.pixel(x, y))
        .count()
}

#[test]
fn the_play_clock_moves_the_lights_and_the_clouds_and_nothing_else() {
    with_gpu(|gpu| {
        let camera = view_camera("ravine-start");
        let (a, b) = (
            draw_view(gpu, "ravine-start", 0.0),
            draw_view(gpu, "ravine-start", 0.45),
        );
        let (width, height) = (SIZE.0 as usize, SIZE.1 as usize);
        // The clouds: the middle third of the top rows is sky, and has nothing else to change.
        let sky = changed(&a, &b, (width / 3, 0), (2 * width / 3, 40));
        assert!(sky > 50, "only {sky} pixels of the sky move in 0.45 s");
        // The lights: the stone round the torch nearest the eye is lit by it, and the flicker
        // changes how much.
        let torch = shared_scene().world.lights.nearest(camera.eye, 1)[0].position;
        let at = camera
            .view_proj(SIZE.0 as f32 / SIZE.1 as f32)
            .project_point3(torch);
        let (x, y) = (
            ((at.x + 1.0) / 2.0 * SIZE.0 as f32) as usize,
            ((1.0 - at.y) / 2.0 * SIZE.1 as f32) as usize,
        );
        let lit = changed(&a, &b, (x - 30, y - 30), (x + 30, y + 30));
        assert!(lit > 50, "only {lit} pixels round the torch move in 0.45 s");
        // The ground at the bottom of the picture is far from every light and under no sky: it
        // does not move.
        assert_eq!(changed(&a, &b, (0, height - 40), (width, height)), 0);
    });
}

/// The view's eye `height` metres up, tilted by `pitch_degrees` (negative looks down): the ground is
/// then at least 100 m down, and from there everything is beyond the end of the fog.
fn high_above(name: &str, height: f32, pitch_degrees: f32) -> Frame {
    let mut camera = view_camera(name);
    camera.eye = Vec3::new(camera.eye.x, height, camera.eye.z);
    camera.pitch = pitch_degrees.to_radians();
    Frame::new(camera, LINES)
}

/// Whether `pixel` is `colour` (display values from 0 to 1) to within `tolerance` levels.
fn is_colour(pixel: [u8; 4], colour: Vec3, tolerance: f32) -> bool {
    (0..3).all(|c| (f32::from(pixel[c]) - colour[c] * 255.0).abs() <= tolerance)
}

/// The row of the picture the horizon is on, for a camera tilted by `pitch_degrees` with the
/// picture's vertical angle of view: the camera looks that far below the horizontal at the
/// middle row.
fn horizon_row(pitch_degrees: f32) -> usize {
    let half = (kf5::render::FOV_Y_DEGREES / 2.0).to_radians().tan();
    let above_middle = (-pitch_degrees).to_radians().tan() / half;
    ((1.0 - above_middle) * SIZE.1 as f32 / 2.0).round() as usize
}

/// Everything below the horizon of `image` is the fog's colour, to the last bit the picture holds,
/// and the sky just above it is the same, so no line shows between them. Seen from this high every
/// point of the ground is farther than the fog's end, whether the camera's far plane reaches it or
/// not. A world pass that drew no ground would pass too: that the ground is drawn is for the
/// pictures of the views, which are full of it, to show.
fn assert_ground_is_fog_to_the_horizon(name: &str, image: &Image, fog: Vec3, horizon: usize) {
    for y in horizon + 1..SIZE.1 as usize {
        for x in 0..SIZE.0 as usize {
            assert!(
                is_colour(image.pixel(x, y), fog, 1.0),
                "{name}: pixel {x} {y} is {:?}, the fog is {fog}",
                image.pixel(x, y)
            );
        }
    }
    for x in 0..SIZE.0 as usize {
        for y in horizon - 3..=horizon {
            assert!(
                is_colour(image.pixel(x, y), fog, 2.0),
                "{name}: the horizon at {x} {y} is {:?}, the fog is {fog}",
                image.pixel(x, y)
            );
        }
    }
}

#[test]
fn from_high_above_the_ground_has_faded_into_the_fog_and_meets_the_sky_with_no_edge() {
    with_gpu(|gpu| {
        for (name, fog) in [
            ("forest-clearing", FOREST.fog_colour),
            ("ravine-start", RAVINE.fog_colour),
        ] {
            // Looking level: the horizon is the middle row and the sky fills the top half.
            let level = draw(gpu, &high_above(name, 200.0, 0.0), SIZE);
            save(&format!("fog-{name}.png"), &level);
            assert_ground_is_fog_to_the_horizon(name, &level, fog, horizon_row(0.0));
            // Higher up the sky leaves the fog's colour: there is a sky, not a flat colour.
            let top = level.pixel(SIZE.0 as usize / 2, 4);
            assert!(
                !is_colour(top, fog, 12.0),
                "{name}: the top of the sky is {top:?}"
            );
            // Looking 20 degrees down the ground fills a fifth of the picture or more inside the
            // camera's far plane, all of it past the fog's end.
            let down = draw(gpu, &high_above(name, 200.0, -20.0), SIZE);
            save(&format!("fog-down-{name}.png"), &down);
            assert_ground_is_fog_to_the_horizon(name, &down, fog, horizon_row(-20.0));
        }
    });
}

#[test]
fn the_screenshot_options_draw_the_view_the_time_and_the_yaw_they_name() {
    with_gpu(|gpu| {
        let path = shot_path("options.png");
        let _ = std::fs::remove_file(&path);
        let args = [
            "--screenshot",
            &path.display().to_string(),
            "--view",
            "forest-gate",
            "--time",
            "1.5",
            "--yaw",
            "90",
            "--size",
            "96x54",
            "--lines",
            "54",
        ]
        .map(str::to_owned);
        assert_eq!(kf5::cli::run(args), 0);
        let mut camera = view_camera("forest-gate");
        camera.yaw = 90.0_f32.to_radians();
        let frame = Frame {
            time: 1.5,
            ..Frame::new(camera, 54)
        };
        let expected = draw(gpu, &frame, (96, 54));
        let written = read_image(&path);
        assert_eq!(written.rgba, expected.rgba);
        // The yaw turned the camera: the view's own picture is another one.
        let own = draw(
            gpu,
            &Frame {
                time: 1.5,
                ..Frame::new(view_camera("forest-gate"), 54)
            },
            (96, 54),
        );
        assert_ne!(own.rgba, expected.rgba);
    });
}

/// The bytes of one mip `level` of one `layer` of the array, read back from the GPU: `side` texels
/// across, tightly packed.
fn read_texture(gpu: &Gpu, array: &TextureArray, layer: u32, level: u32, side: u32) -> Vec<u8> {
    let row = side * 4;
    let padded = row.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("texture readback"),
        size: u64::from(padded) * u64::from(side),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("texture copy"),
        });
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &array.texture,
            mip_level: level,
            origin: wgpu::Origin3d {
                x: 0,
                y: 0,
                z: layer,
            },
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded),
                rows_per_image: Some(side),
            },
        },
        wgpu::Extent3d {
            width: side,
            height: side,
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
        .expect("the copy finishes");
    receiver
        .recv()
        .expect("the callback runs")
        .expect("the buffer maps");
    let mapped = buffer.slice(..).get_mapped_range().expect("a mapped range");
    let mut bytes = Vec::with_capacity((row * side) as usize);
    for rows in mapped.chunks_exact(padded as usize) {
        bytes.extend_from_slice(&rows[..row as usize]);
    }
    bytes
}

#[test]
fn the_texture_array_holds_every_layer_and_every_mip_level_as_painted() {
    with_gpu(|gpu| {
        let chains = &shared_scene().textures;
        let array = TextureArray::new(gpu, chains);
        assert_eq!(array.texture.depth_or_array_layers(), chains.len() as u32);
        assert_eq!(array.texture.mip_level_count(), chains[0].len() as u32);
        for (layer, chain) in chains.iter().enumerate() {
            for (level, texture) in chain.iter().enumerate() {
                let read = read_texture(gpu, &array, layer as u32, level as u32, texture.width);
                assert!(
                    read == texture.rgba,
                    "layer {layer} level {level} was not uploaded as painted"
                );
            }
        }
    });
}
