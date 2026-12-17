//! Draws the four named views of the level in-process and checks what they show: that each is
//! drawn, as bright and as coloured as the reference picture it is framed on, that the play clock
//! moves the lights, the clouds, the flames and the motes and nothing else, that the ground fades
//! completely into the fog and meets the sky with no edge, and that the textures reach the GPU as
//! painted. They need a GPU adapter and skip, with a message, on a machine that has none. The
//! pictures they draw go under `target/shots/`.

mod common;

use glam::Vec3;
use kf5::render::{Camera, Frame, Gpu, TextureArray, render_image};
use kf5::world::atmosphere::{FOREST, RAVINE};
use kf5::world::lights::Light;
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

/// The pixel of a picture `SIZE` big that `point` is drawn at, or `None` when the camera does not
/// see it: it is behind the camera or outside the picture.
fn screen_of(camera: &Camera, point: Vec3) -> Option<(usize, usize)> {
    let clip = camera.view_proj(SIZE.0 as f32 / SIZE.1 as f32) * point.extend(1.0);
    if clip.w <= 0.0 || clip.x.abs() > clip.w || clip.y.abs() > clip.w {
        return None;
    }
    Some((
        ((clip.x / clip.w + 1.0) / 2.0 * SIZE.0 as f32) as usize,
        ((1.0 - clip.y / clip.w) / 2.0 * SIZE.1 as f32) as usize,
    ))
}

/// The flames of the level that `camera` sees (the lights that burn in one), nearest first, with
/// where each is in the picture.
fn visible_flames(camera: &Camera) -> Vec<(Light, (usize, usize))> {
    let mut flames: Vec<_> = shared_scene()
        .world
        .lights
        .all()
        .iter()
        .filter(|light| light.flame_height > 0.0)
        .filter_map(|light| Some((*light, screen_of(camera, light.position)?)))
        .collect();
    flames.sort_by(|a, b| {
        a.0.position
            .distance(camera.eye)
            .total_cmp(&b.0.position.distance(camera.eye))
    });
    flames
}

/// The height of a torch's flame, from the Light table of `docs/design/look.md`: what tells a torch
/// from the campfire, whose flame is taller.
fn torch_flame_height() -> f32 {
    let table = look_table("Light", 0);
    let torch = table
        .iter()
        .find(|row| row[0] == "torch")
        .expect("a torch row");
    torch[4].parse().expect("a height")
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
fn the_play_clock_moves_the_lights_the_clouds_the_flames_and_the_motes_and_nothing_else() {
    with_gpu(|gpu| {
        let camera = view_camera("ravine-start");
        let (a, b) = (
            draw_view(gpu, "ravine-start", 0.0),
            draw_view(gpu, "ravine-start", 0.45),
        );
        let (width, height) = (SIZE.0 as usize, SIZE.1 as usize);
        // The clouds: the middle third of the top rows is sky, and has nothing else to change.
        // (Measured: 6535 of 12,800 pixels.)
        let sky = changed(&a, &b, (width / 3, 0), (2 * width / 3, 40));
        assert!(sky > 50, "only {sky} pixels of the sky move in 0.45 s");
        // The lights: the stone round the torch nearest the eye is lit by it, and the flicker
        // changes how much.
        let (light, (x, y)) = visible_flames(&camera)[0];
        assert_eq!(
            light.flame_height,
            torch_flame_height(),
            "the nearest flame in view is a torch of the doorway, not the campfire"
        );
        // (Measured: 3507 of 3600 pixels.)
        let lit = changed(
            &a,
            &b,
            (x.saturating_sub(30), y.saturating_sub(30)),
            (x + 30, y + 30),
        );
        assert!(lit > 50, "only {lit} pixels round the torch move in 0.45 s");
        // The ground at the bottom of the picture of `ravine-monster` is far from every light and
        // under no sky, in air with no motes: it does not move. (The start's is within reach of
        // the campfire beside the eye.)
        let (c, d) = (
            draw_view(gpu, "ravine-monster", 0.0),
            draw_view(gpu, "ravine-monster", 0.45),
        );
        assert_eq!(changed(&c, &d, (0, height - 40), (width, height)), 0);
    });
}

/// How many pixels of the box (from `from` up to but not including `to`) of `image` satisfy `test`.
fn count_in(
    image: &Image,
    from: (i64, i64),
    to: (i64, i64),
    test: impl Fn([u8; 4]) -> bool,
) -> usize {
    let (x0, y0) = (from.0.max(0) as usize, from.1.max(0) as usize);
    let (x1, y1) = (
        (to.0.max(0) as usize).min(image.width),
        (to.1.max(0) as usize).min(image.height),
    );
    (y0..y1)
        .flat_map(|y| (x0..x1).map(move |x| (x, y)))
        .filter(|&(x, y)| test(image.pixel(x, y)))
        .count()
}

#[test]
fn a_torch_is_drawn_as_a_bright_warm_flame_and_the_flame_moves() {
    with_gpu(|gpu| {
        let camera = view_camera("ravine-start");
        // The nearest flame in the picture: a torch of the stone doorway.
        let flames = visible_flames(&camera);
        let (light, (x, y)) = flames[0];
        assert_eq!(
            light.flame_height,
            torch_flame_height(),
            "the nearest flame in view is a torch of the doorway, not the campfire"
        );
        // The flame rises from the light's position by half a metre or so, which is a few dozen
        // pixels at this size.
        let (from, to) = (
            (x as i64 - 14, y as i64 - 30),
            (x as i64 + 14, y as i64 + 8),
        );
        // Stone lit by a torch is warm too, and nowhere near as bright: a flame is red and high
        // in the red channel, the blue one well below it.
        let flame_pixel =
            |pixel: [u8; 4]| pixel[0] >= 220 && pixel[0].saturating_sub(pixel[2]) >= 70;
        let early = draw_view(gpu, "ravine-start", 0.0);
        save("flame-ravine-start.png", &early);
        // (Measured: 73 of 1064 pixels.)
        let bright = count_in(&early, from, to, flame_pixel);
        assert!(
            bright >= 20,
            "only {bright} bright warm pixels where the torch burns"
        );
        // Only a flame is that bright and that warm: the doorway's stone, which the torches light,
        // and the ground and the halos are not, so every such pixel of the picture is where some
        // flame burns (within 40 pixels either side of it, 60 above and 20 below).
        let stray = (0..SIZE.1 as usize)
            .flat_map(|py| (0..SIZE.0 as usize).map(move |px| (px, py)))
            .filter(|&(px, py)| flame_pixel(early.pixel(px, py)))
            .filter(|&(px, py)| {
                !flames
                    .iter()
                    .any(|&(_, (fx, fy))| px.abs_diff(fx) <= 40 && py + 60 >= fy && py <= fy + 20)
            })
            .count();
        assert_eq!(stray, 0, "bright warm pixels away from every flame");
        // It flickers: a moment later it has another shape. Everything the torch lights changes a
        // little with it, so the pixels that changed at all prove nothing (all 1064 of them did);
        // the ones that are flame at one moment and not at the other do. (Measured: 15.)
        let later = draw_view(gpu, "ravine-start", 0.37);
        let reshaped = (y.saturating_sub(30)..y + 8)
            .flat_map(|py| (x.saturating_sub(14)..x + 14).map(move |px| (px, py)))
            .filter(|&(px, py)| {
                flame_pixel(early.pixel(px, py)) != flame_pixel(later.pixel(px, py))
            })
            .count();
        assert!(
            reshaped >= 5,
            "only {reshaped} pixels of the flame turn into no flame or back in 0.37 s"
        );
    });
}

#[test]
fn motes_drift_through_the_forest_and_the_ravine_has_none() {
    with_gpu(|gpu| {
        let (width, height) = (SIZE.0 as usize, SIZE.1 as usize);
        // Below the middle of the forest view everything is ground, bank and trunk, and only the
        // motes move from one moment to the next: a few small specks.
        let low = ((0, height * 11 / 20), (width, height));
        let area = width * (height - height * 11 / 20);
        let (a, b) = (
            draw_view(gpu, "forest-clearing", 0.0),
            draw_view(gpu, "forest-clearing", 2.0),
        );
        // (Measured: 653 of 233,280 pixels.)
        let specks = changed(&a, &b, low.0, low.1);
        assert!(
            specks > 30,
            "only {specks} pixels of the forest change in two seconds"
        );
        assert!(
            specks < area / 20,
            "{specks} of {area} pixels change in two seconds: more than motes"
        );
        // The ravine's air has none: the same part of its picture does not change at all.
        let (a, b) = (
            draw_view(gpu, "ravine-monster", 0.0),
            draw_view(gpu, "ravine-monster", 2.0),
        );
        assert_eq!(changed(&a, &b, low.0, low.1), 0);
    });
}

#[test]
fn the_ground_at_the_feet_is_not_the_fog_in_any_view() {
    with_gpu(|gpu| {
        for (name, fog) in [
            ("ravine-start", RAVINE.fog_colour),
            ("ravine-monster", RAVINE.fog_colour),
            ("forest-clearing", FOREST.fog_colour),
            ("forest-gate", FOREST.fog_colour),
        ] {
            let image = draw_view(gpu, name, 0.0);
            // The middle fifth of the picture's width over its bottom rows is the ground a few
            // metres ahead.
            let (x0, x1) = (image.width * 2 / 5, image.width * 3 / 5);
            let (y0, y1) = (image.height * 9 / 10, image.height * 49 / 50);
            let mut away = 0.0;
            for y in y0..y1 {
                for x in x0..x1 {
                    let pixel = image.pixel(x, y);
                    away += (0..3)
                        .map(|c| (f32::from(pixel[c]) - fog[c] * 255.0).abs())
                        .fold(0.0, f32::max);
                }
            }
            let away = away / ((x1 - x0) * (y1 - y0)) as f32;
            // A world that drew no ground would show the fog's colour here, to within a level.
            // (Measured: 33.4, 17.0, 56.1 and 44.7 levels, in the order of the list above.)
            assert!(
                away > 8.0,
                "{name}: the ground at the feet is {away:.1} levels from the fog"
            );
        }
    });
}

/// The rows of the `index`th table under the `## section` heading of `docs/design/look.md`, each as
/// its cells with the spaces and the backticks gone; the header and the rule under it are left out.
fn look_table(section: &str, index: usize) -> Vec<Vec<String>> {
    let doc = include_str!("../docs/design/look.md");
    let part = doc
        .split("\n## ")
        .find(|part| part.starts_with(section))
        .unwrap_or_else(|| panic!("a {section} section in look.md"));
    let mut tables: Vec<Vec<&str>> = Vec::new();
    let mut in_table = false;
    for line in part.lines() {
        let row = line.starts_with('|');
        if row && !in_table {
            tables.push(Vec::new());
        }
        if row {
            tables.last_mut().expect("a table").push(line);
        }
        in_table = row;
    }
    tables[index]
        .iter()
        .skip(2)
        .map(|line| {
            line.trim_matches('|')
                .split('|')
                .map(|cell| cell.trim().trim_matches('`').to_owned())
                .collect()
        })
        .collect()
}

/// The size the pictures of the references are compared at.
const FULL: (u32, u32) = (1920, 1080);

/// The views that have a reference picture, with the kind of place each is.
const REFERENCED: [(&str, &str); 3] = [
    ("ravine-start", "ravine"),
    ("forest-clearing", "forest"),
    ("ravine-monster", "ravine"),
];

/// The mean luminance and the mean saturation of `image` over its rows from 10 % to 90 %.
fn brightness_and_colour(image: &Image) -> (f32, f32) {
    let rows = image.height / 10..image.height * 9 / 10;
    let (mut luminance, mut saturation, mut count) = (0.0_f64, 0.0_f64, 0.0_f64);
    for y in rows {
        for x in 0..image.width {
            let [r, g, b, _] = image.pixel(x, y);
            let (high, low) = (r.max(g).max(b), r.min(g).min(b));
            luminance += f64::from(image.luminance(x, y));
            if high > 0 {
                saturation += f64::from(high - low) / f64::from(high);
            }
            count += 1.0;
        }
    }
    ((luminance / count) as f32, (saturation / count) as f32)
}

/// The mean colour of a box of `image`, given by the shares of the width and height where its left,
/// top, right and bottom edges are: red, green and blue from 0 to 255.
fn patch_colour(image: &Image, [left, top, right, bottom]: [f32; 4]) -> [f32; 3] {
    let (width, height) = (image.width as f32, image.height as f32);
    let (x0, x1) = ((left * width) as usize, (right * width) as usize);
    let (y0, y1) = ((top * height) as usize, (bottom * height) as usize);
    let mut sum = [0.0_f64; 3];
    for y in y0..y1 {
        for x in x0..x1 {
            let pixel = image.pixel(x, y);
            for c in 0..3 {
                sum[c] += f64::from(pixel[c]);
            }
        }
    }
    let count = ((x1 - x0) * (y1 - y0)) as f64;
    sum.map(|total| (total / count) as f32)
}

/// The mean luminance step between neighbouring pixels of a box of `image` (given as the shares of
/// the width and height of its left, top, right and bottom edges), one pixel along `(dx, dy)`.
fn mean_step(image: &Image, [left, top, right, bottom]: [f32; 4], (dx, dy): (usize, usize)) -> f32 {
    let (width, height) = (image.width as f32, image.height as f32);
    let (x0, x1) = ((left * width) as usize, (right * width) as usize);
    let (y0, y1) = ((top * height) as usize, (bottom * height) as usize);
    let mut sum = 0.0_f64;
    for y in y0..y1 {
        for x in x0..x1 {
            sum += f64::from((image.luminance(x + dx, y + dy) - image.luminance(x, y)).abs());
        }
    }
    (sum / ((x1 - x0) * (y1 - y0)) as f64) as f32
}

#[test]
fn a_cliff_face_is_not_stretched_into_vertical_streaks() {
    with_gpu(|gpu| {
        let image = draw(gpu, &Frame::new(view_camera("ravine-start"), LINES), FULL);
        // The cliff patch of `ravine-start` in the Pictures table of look.md: the east cliff's face.
        let patches = look_table("Pictures", 1);
        let cliff = patches
            .iter()
            .find(|row| row[0] == "ravine-start" && row[1] == "cliff")
            .expect("a cliff patch for ravine-start");
        let edges: Vec<f32> = cliff[2]
            .split_whitespace()
            .map(|edge| edge.parse().expect("a share"))
            .collect();
        let face = [edges[0], edges[1], edges[2], edges[3]];
        let along = mean_step(&image, face, (1, 0));
        let up = mean_step(&image, face, (0, 1));
        // The ground's flat uv stretches the texture of a steep face along it, so the pixels above
        // each other come out alike and the face is streaked: with it the step up is 0.40 of the
        // step along (0.072 and 0.178 levels). The rock layers' texture sampled on the planes a wall
        // lies in (`walled_texel`) varies both ways: 1.16 (0.125 and 0.108).
        assert!(
            up >= 0.8 * along,
            "the cliff's pixels change {up:.3} levels going up and {along:.3} going along: streaks"
        );
    });
}

#[test]
fn the_views_with_a_reference_are_as_bright_and_as_coloured_as_it_and_match_its_patches() {
    with_gpu(|gpu| {
        let ranges = look_table("Pictures", 0);
        let patches = look_table("Pictures", 1);
        assert_eq!(
            patches.len(),
            9,
            "three patches for each of the three views"
        );
        for (name, place) in REFERENCED {
            let frame = Frame::new(view_camera(name), LINES);
            let image = draw(gpu, &frame, FULL);
            save(&format!("look-{name}.png"), &image);
            let row = ranges
                .iter()
                .find(|row| row[0] == place)
                .unwrap_or_else(|| panic!("a range for the {place}"));
            let number = |cell: usize| row[cell].parse::<f32>().expect("a number");
            let (luminance, saturation) = brightness_and_colour(&image);
            assert!(
                (number(1)..=number(2)).contains(&luminance),
                "{name}: the mean luminance is {luminance:.1}, the {place}'s is {} to {}",
                number(1),
                number(2)
            );
            assert!(
                (number(3)..=number(4)).contains(&saturation),
                "{name}: the mean saturation is {saturation:.3}, the {place}'s is {} to {}",
                number(3),
                number(4)
            );
            let mut count = 0;
            for patch in patches.iter().filter(|row| row[0] == name) {
                count += 1;
                let edges: Vec<f32> = patch[2]
                    .split_whitespace()
                    .map(|edge| edge.parse().expect("a share"))
                    .collect();
                let hex = patch[3].strip_prefix('#').expect("a colour starts with #");
                let wanted = u32::from_str_radix(hex, 16).expect("six hex digits");
                let wanted = [wanted >> 16, (wanted >> 8) & 255, wanted & 255].map(|c| c as f32);
                let got = patch_colour(&image, [edges[0], edges[1], edges[2], edges[3]]);
                for channel in 0..3 {
                    assert!(
                        (got[channel] - wanted[channel]).abs() <= 30.0,
                        "{name}, {}: the patch averages {got:?}, the reference's is {wanted:?}",
                        patch[1]
                    );
                }
            }
            assert_eq!(count, 3, "{name} has three patches");
        }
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
