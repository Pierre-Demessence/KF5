//! Draws the named views of the level in-process and checks what they show: that each is
//! drawn, as bright and as coloured as the reference picture it is framed on, that the play clock
//! moves the lights, the clouds, the flames and the motes and nothing else, that the ground fades
//! completely into the fog and meets the sky with no edge, that the textures reach the GPU as
//! painted, that the items lying in the world and the item of the pickup cue, with its name
//! under it, are drawn where they belong, that the edge between two ground textures at the foot of a
//! bank shows no teeth, and that a monster that takes a blow flashes red, lights
//! nothing else and fades. The swing sheet draws each weapon through the stages of its swing, and
//! the walkers' sheets draw the Husks and the Warden walking and striking in the game: pictures to
//! look at. They need a GPU adapter and skip, with a message, on a
//! machine that has none, but for the one that checks which views have a name in their overlay,
//! which needs only the level. The pictures they draw go under `target/shots/`.

mod common;

use std::sync::OnceLock;

use glam::{Vec2, Vec3};
use kf5::actors::{frame_of, item_draw};
use kf5::art::items::{ItemShape, SwingStage, WeaponKind, swing_pose};
use kf5::art::props::LINING_THICK;
use kf5::art::textures::TextureId;
use kf5::art::trig::{forward_of, yaw_of};
use kf5::game::combat::Weapon;
use kf5::game::items::Loadout;
use kf5::game::monsters::MonsterPhase;
use kf5::game::{Game, Input, MonsterView, Start};
use kf5::headless::Shot;
use kf5::pixels::OVERLAY_LINES;
use kf5::render::{
    Camera, CueDraw, Frame, Gpu, ItemDraw, PictureSize, Scene, TextureArray, WeaponDraw,
    render_image,
};
use kf5::script;
use kf5::ui::conversation;
use kf5::ui::cue;
use kf5::ui::hud::{Hud, HudState};
use kf5::ui::overlay::OverlayState;
use kf5::world::atmosphere::{FOREST, RAVINE};
use kf5::world::layout::{GATE_S, STRANGER_S};
use kf5::world::lights::{Light, Lights};
use kf5::world::markers::{ItemKind, ItemSpawn, Placement};
use kf5::world::path::right_of;
use kf5::world::props::{DOORWAY_HALF, Prop, PropKind};
use kf5::world::views;

use common::{Image, read_image, read_layer, save, shared_scene, sheet, shot_path, with_gpu};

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
    torch[6].parse().expect("a height")
}

/// The view's camera alone: the world, nothing moving in it.
fn draw_view(gpu: &Gpu, name: &str, time: f32) -> Image {
    let frame = Frame {
        time,
        ..Frame::new(view_camera(name), LINES)
    };
    draw(gpu, &frame, SIZE)
}

/// The frame of the view as `--screenshot` draws it: a moment of the game for the views that
/// `script::is_scripted` names, the world with the stranger on his rock for the others.
fn scripted_frame(name: &str, lines: u32, time: f32, weapon: Option<Weapon>) -> Frame {
    let world = &shared_scene().world;
    let view = views::named(world, name).expect("the view exists");
    script::frame(world, &view, lines, time, weapon)
}

fn draw_scripted(gpu: &Gpu, name: &str, time: f32, weapon: Option<Weapon>) -> Image {
    draw(gpu, &scripted_frame(name, LINES, time, weapon), SIZE)
}

#[test]
fn each_view_is_drawn_opaque_and_full_of_detail_and_all_differ() {
    with_gpu(|gpu| {
        let images: Vec<Image> = views::NAMES
            .iter()
            .map(|name| {
                let image = draw_scripted(gpu, name, 0.0, None);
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
            let first = draw_scripted(gpu, name, 1.25, None);
            let second = draw_scripted(gpu, name, 1.25, None);
            assert_eq!(first.rgba, second.rgba, "{name}");
            // The camera alone is the same twice too.
            assert_eq!(
                draw_view(gpu, name, 1.25).rgba,
                draw_view(gpu, name, 1.25).rgba,
                "{name}"
            );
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

/// How many pixels differ between `a` and `b`, over the whole picture.
fn changed_anywhere(a: &Image, b: &Image) -> usize {
    changed(a, b, (0, 0), (a.width, a.height))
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
        // The flame rises from the light's position, at its foot, by a quarter of a metre or so,
        // under a dozen pixels at this size; the box leaves room for its flicker and its sparks.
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
        // (Measured: 22 of 1064 pixels.)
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
        // Its halo is faint and hugs the fire, so it reads as no ball of light: the stone inside
        // the halo is lit warm, and only a little brighter than the stone just outside it. It is
        // the wall on the right of the doorway's other torch, which faces its flame; the wall on
        // the left of this one is turned away. (Measured: a mean of 104, 83, 49 inside against 91,
        // 72, 43 outside.)
        let (_, (wall_x, wall_y)) = flames[1];
        let strip_mean = |from: usize, to: usize, c: usize| {
            let strip: Vec<[u8; 4]> = (wall_x + from..wall_x + to)
                .flat_map(|px| (wall_y - 2..=wall_y + 2).map(move |py| (px, py)))
                .map(|(px, py)| early.pixel(px, py))
                .collect();
            strip.iter().map(|p| f32::from(p[c])).sum::<f32>() / strip.len() as f32
        };
        let (red, blue, out) = (
            strip_mean(8, 14, 0),
            strip_mean(8, 14, 2),
            strip_mean(18, 24, 0),
        );
        assert!(
            red - blue >= 20.0 && red <= 1.3 * out,
            "the stone beside the flame is {red} red and {blue} blue, and {out} red outside the halo"
        );
        // It flickers: a moment later it has another shape. Everything the torch lights changes a
        // little with it, so the pixels that changed at all prove nothing (all 1064 of them did);
        // the ones that are flame at one moment and not at the other do. (Measured: 12.)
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
fn the_doorways_stone_is_bright_beside_a_torch_and_dark_away_from_it() {
    with_gpu(|gpu| {
        let camera = view_camera("ravine-start");
        // The nearest two: the gate's torches lie behind the ravine's rock on the same line.
        let mut torches: Vec<(usize, usize)> = visible_flames(&camera)
            .into_iter()
            .filter(|(light, _)| light.flame_height == torch_flame_height())
            .map(|(_, at)| at)
            .take(2)
            .collect();
        torches.sort_unstable();
        let [(left, _), (right, y)] = torches[..] else {
            panic!("the view shows the doorway's two torches: {torches:?}");
        };
        let picture = draw_view(gpu, "ravine-start", 0.0);
        let mean = |(cx, cy): (usize, usize)| {
            let pixels: Vec<f32> = (cy - 5..cy + 5)
                .flat_map(|y| (cx - 5..cx + 5).map(move |x| (x, y)))
                .map(|(x, y)| picture.luminance(x, y))
                .collect();
            pixels.iter().sum::<f32>() / pixels.len() as f32
        };
        // The lining beside the right torch, clear of its poles and of its halo, and the facade over the door between the two. The
        // reference (`02-ravine-torches.png`) has about 90 beside a flame and 19 on the dark wall.
        // (Measured: 70 and 19.)
        let beside = mean((right + 24, y));
        let away = mean(((left + right) / 2, y - 68));
        assert!(
            (58.0..=115.0).contains(&beside) && away <= 30.0,
            "the stone is {beside} beside the torch and {away} away from both"
        );
    });
}

#[test]
fn a_torch_lights_the_stone_that_faces_it_and_not_the_stone_turned_away() {
    with_gpu(|gpu| {
        let world = &shared_scene().world;
        let door = world
            .props
            .iter()
            .find(|prop| prop.kind == PropKind::RavineDoorway)
            .expect("the doorway");
        // The doorway's own frame: `across` to the right of the way it faces, `out` along it.
        let front = forward_of(door.yaw);
        let at = |across: f32, up: f32, out: f32| {
            let plan = front * out + right_of(front) * across;
            door.position + Vec3::new(plan.x, up, plan.y)
        };
        let half = DOORWAY_HALF;
        let inner = half.x - LINING_THICK;
        // From before the doorway, across from its right wall: the wall's inner face, beside the
        // torch, and its end, which looks out at the ravine and away from the torch.
        let eye = at(-2.0, 1.6, half.y + 5.0);
        let look = at(inner, 1.7, half.y) - eye;
        let camera = Camera {
            eye,
            yaw: yaw_of(Vec2::new(look.x, look.z)),
            pitch: 0.0,
        };
        let picture = draw(gpu, &Frame::new(camera, LINES), SIZE);
        save("torch-facing.png", &picture);
        let mean = |point: Vec3| {
            let (x, y) = screen_of(&camera, point).expect("in the picture");
            let pixels = (y - 6..y + 6).flat_map(|py| (x - 6..x + 6).map(move |px| (px, py)));
            pixels
                .map(|(px, py)| picture.luminance(px, py))
                .sum::<f32>()
                / 144.0
        };
        let toward = mean(at(inner, 2.0, half.y - 0.8));
        let turned = mean(at(inner + 0.4, 2.0, half.y));
        assert!(
            turned <= 30.0 && toward >= 2.5 * turned,
            "the wall is {toward} where it faces the torch and {turned} where it does not"
        );
    });
}

#[test]
fn a_monster_is_lit_on_the_side_toward_the_torch_whichever_way_it_is_turned() {
    with_gpu(|gpu| {
        // A worm in front of the doorway, 1.2 m out from a torch, seen from the side: the worm is in
        // the middle of the picture and the torch to one side of it.
        let (torch, _) = visible_flames(&view_camera("ravine-start"))[1];
        let world = &shared_scene().world;
        let door = world
            .props
            .iter()
            .find(|prop| prop.kind == PropKind::RavineDoorway)
            .expect("the doorway");
        let out = forward_of(door.yaw);
        let inward =
            (door.position - torch.position).dot(Vec3::new(right_of(out).x, 0.0, right_of(out).y));
        let across = right_of(out) * inward.signum();
        let at = |out_by: f32, across_by: f32| {
            let plan = out * out_by + across * across_by;
            let (x, z) = (torch.position.x + plan.x, torch.position.z + plan.y);
            world.terrain.ground(x, z)
        };
        let post = at(1.2, 0.0);
        let eye = at(1.2, 3.0) + Vec3::Y * 1.2;
        let camera = Camera {
            eye,
            yaw: yaw_of(Vec2::new(post.x - eye.x, post.z - eye.z)),
            pitch: 0.0,
        };
        let empty = Frame::new(camera, LINES);
        let plain = draw(gpu, &empty, SIZE);
        let middle = SIZE.0 as usize / 2;
        let torch_on_the_right = screen_of(&camera, torch.position).is_some_and(|p| p.0 > middle);
        for quarter in 0..4 {
            let mut frame = Frame::new(camera, LINES);
            frame.actors.creatures = vec![kf5::render::CreatureDraw {
                position: post,
                yaw: quarter as f32 * std::f32::consts::FRAC_PI_2,
                ..worm_draw(&camera, kf5::art::creatures::Act::Idle)
            }];
            let picture = draw(gpu, &frame, SIZE);
            save(&format!("worm-by-torch-{quarter}.png"), &picture);
            // The worm's body, under its mouth: the pixels it changes, a side at a time.
            let foot = screen_of(&camera, post).expect("in the picture").1;
            let head = screen_of(&camera, post + Vec3::Y * 0.9)
                .expect("in the picture")
                .1;
            let side = |from: usize, to: usize| {
                let lit: Vec<f32> = (head..foot)
                    .flat_map(|y| (from..to).map(move |x| (x, y)))
                    .filter(|&(x, y)| picture.pixel(x, y) != plain.pixel(x, y))
                    .map(|(x, y)| picture.luminance(x, y))
                    .collect();
                assert!(lit.len() > 200, "{} pixels of the worm", lit.len());
                lit.iter().sum::<f32>() / lit.len() as f32
            };
            let (left, right) = (side(0, middle), side(middle, SIZE.0 as usize));
            let (toward, away) = if torch_on_the_right {
                (right, left)
            } else {
                (left, right)
            };
            assert!(
                toward >= 1.5 * away,
                "turned by {quarter} quarters, the worm is {toward} toward the torch and {away} away"
            );
        }
    });
}

#[test]
fn a_torchs_flicker_only_stirs_the_light_on_the_wall_beside_it() {
    with_gpu(|gpu| {
        let (_, (x, y)) = visible_flames(&view_camera("ravine-start"))[1];
        // The lining beside the right torch, clear of its poles and of its halo, 15 times a second
        // for the 1.5 s in which the slow part of the flicker swings once.
        let levels: Vec<f32> = (0..23)
            .map(|step| {
                let picture = draw_view(gpu, "ravine-start", step as f32 / 15.0);
                let pixels = (y - 5..y + 5).flat_map(|py| (x + 19..x + 29).map(move |px| (px, py)));
                pixels
                    .map(|(px, py)| picture.luminance(px, py))
                    .sum::<f32>()
                    / 100.0
            })
            .collect();
        let low = levels.iter().copied().fold(f32::MAX, f32::min);
        let high = levels.iter().copied().fold(f32::MIN, f32::max);
        let swing = (high - low) / (levels.iter().sum::<f32>() / levels.len() as f32);
        // Nearly all of the wall's light is the torch's, so the wall swings as much as the torch
        // does: more than about a fifth reads as a lamp that pulses.
        assert!(
            (0.03..=0.18).contains(&swing),
            "the wall swings by {swing} of its brightness: {levels:?}"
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
        for (name, fog, least) in [
            ("ravine-start", RAVINE.fog_colour, 8.0),
            // The stranger's rock keeps the fire's light off the ground here, so only the air's
            // ambient light reaches it (7.5 levels).
            ("item-get", RAVINE.fog_colour, 7.0),
            ("ravine-monster", RAVINE.fog_colour, 8.0),
            ("ravine-fight", RAVINE.fog_colour, 8.0),
            ("forest-clearing", FOREST.fog_colour, 8.0),
            ("forest-gate", FOREST.fog_colour, 8.0),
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
            assert!(
                away > least,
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
        // each other come out alike and the face is streaked: with it the step up is 0.36 of the
        // step along (0.239 and 0.665 levels). The rock layers' texture sampled on the planes a wall
        // lies in (`walled_texel`) varies both ways: 0.93 (0.573 and 0.618).
        assert!(
            up >= 0.8 * along,
            "the cliff's pixels change {up:.3} levels going up and {along:.3} going along: streaks"
        );
    });
}

#[test]
fn a_cliffs_painted_light_comes_from_above() {
    with_gpu(|gpu| {
        // The rock's tile is painted lit from its top, so going down it brightens in few large steps
        // (onto a crest) and darkens in many small ones: the steps lean to the bright side. Drawn
        // upside down on the wall they lean the other way.
        let image = draw(gpu, &Frame::new(view_camera("ravine-start"), LINES), FULL);
        const STEP: usize = 4;
        let mut steps = Vec::new();
        for y in image.height / 20..image.height / 2 {
            for x in image.width * 86 / 100..image.width * 99 / 100 {
                steps.push(f64::from(
                    image.luminance(x, y + STEP) - image.luminance(x, y),
                ));
            }
        }
        let count = steps.len() as f64;
        let mean = steps.iter().sum::<f64>() / count;
        let moment = |power| steps.iter().map(|s| (s - mean).powi(power)).sum::<f64>() / count;
        let skew = moment(3) / moment(2).powf(1.5);
        // It measures 0.17, and -0.09 with the walls' textures upside down.
        assert!(
            skew > 0.04,
            "the cliff's steps lean by {skew:.3}: lit from below"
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
            // As `--screenshot` draws it: `ravine-monster` with its monster, no weapon, no HUD.
            let frame = scripted_frame(name, LINES, 0.0, None);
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
        let mut frame = Frame {
            time: 1.5,
            ..Frame::new(camera, 54)
        };
        // The gate's view has the monsters at their posts, whichever way it is turned.
        frame.actors.creatures = scripted_frame("forest-gate", 54, 1.5, None)
            .actors
            .creatures;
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

#[test]
fn the_texture_array_holds_every_layer_and_every_mip_level_as_painted() {
    with_gpu(|gpu| {
        let chains = &shared_scene().textures;
        let array = TextureArray::new(gpu, chains);
        assert_eq!(array.texture.depth_or_array_layers(), chains.len() as u32);
        assert_eq!(array.texture.mip_level_count(), chains[0].len() as u32);
        for (layer, chain) in chains.iter().enumerate() {
            for (level, texture) in chain.iter().enumerate() {
                let read = read_layer(
                    gpu,
                    &array.texture,
                    layer as u32,
                    level as u32,
                    wgpu::TextureAspect::All,
                    texture.width,
                );
                assert!(
                    read == texture.rgba,
                    "layer {layer} level {level} was not uploaded as painted"
                );
            }
        }
    });
}

// ---- The creatures, the view-model and the feedback --------------------------------------------

/// Where two pictures of one size differ: how many pixels, the middle of them as shares of the
/// width and the height, the rows of the highest and the lowest, and the columns of the leftmost
/// and the rightmost.
struct Spread {
    count: usize,
    centre: (f32, f32),
    top: usize,
    bottom: usize,
    left: usize,
    right: usize,
}

fn spread(a: &Image, b: &Image) -> Option<Spread> {
    assert_eq!((a.width, a.height), (b.width, b.height));
    let (mut count, mut sum_x, mut sum_y) = (0usize, 0.0_f64, 0.0_f64);
    let (mut top, mut bottom) = (usize::MAX, 0);
    let (mut left, mut right) = (usize::MAX, 0);
    for y in 0..a.height {
        for x in 0..a.width {
            if a.pixel(x, y) != b.pixel(x, y) {
                count += 1;
                sum_x += x as f64;
                sum_y += y as f64;
                top = top.min(y);
                bottom = bottom.max(y);
                left = left.min(x);
                right = right.max(x);
            }
        }
    }
    (count > 0).then(|| Spread {
        count,
        centre: (
            (sum_x / count as f64 / a.width as f64) as f32,
            (sum_y / count as f64 / a.height as f64) as f32,
        ),
        top,
        bottom,
        left,
        right,
    })
}

/// The first worm of the level in `act`, turned toward `camera`'s eye.
fn worm_draw(camera: &Camera, act: kf5::art::creatures::Act) -> kf5::render::CreatureDraw {
    let post = shared_scene().world.markers.monsters[0].post;
    let to_eye = camera.eye - post;
    kf5::render::CreatureDraw {
        species: kf5::render::Species::Mawworm,
        position: post,
        yaw: kf5::art::trig::yaw_of(glam::Vec2::new(to_eye.x, to_eye.z)),
        act,
        progress: 0.0,
        stride: 0.0,
        gait: 0.0,
        sweep: false,
        flash: 0.0,
        jolt: kf5::art::creatures::Jolt::NONE,
    }
}

fn with_creature(name: &str, act: kf5::art::creatures::Act) -> Frame {
    let mut frame = Frame::new(view_camera(name), LINES);
    frame.actors.creatures = vec![worm_draw(&frame.camera, act)];
    frame
}

#[test]
fn a_worm_stands_in_the_picture_where_it_is_and_asleep_it_is_a_low_mound() {
    use kf5::art::creatures::Act;
    with_gpu(|gpu| {
        let camera = view_camera("ravine-monster");
        let post = shared_scene().world.markers.monsters[0].post;
        let plain = draw_view(gpu, "ravine-monster", 0.0);
        let awake = draw(gpu, &with_creature("ravine-monster", Act::Idle), SIZE);
        let asleep = draw(gpu, &with_creature("ravine-monster", Act::Sleep), SIZE);
        save("worm-idle.png", &awake);
        save("worm-sleep.png", &asleep);

        let standing = spread(&plain, &awake).expect("the worm is drawn");
        let (foot_x, foot_y) = screen_of(&camera, post).expect("the post is in view");
        let (_, head_y) = screen_of(&camera, post + Vec3::Y * 2.0).expect("2 m up is in view");
        // It stands on its post, and its head is high above its foot.
        assert!(standing.count > 2000, "{} pixels", standing.count);
        assert!(
            (standing.centre.0 * SIZE.0 as f32 - foot_x as f32).abs() < 40.0,
            "its middle is {} of the width, its post is at column {foot_x}",
            standing.centre.0
        );
        assert!(standing.top <= head_y, "its top is row {}", standing.top);
        assert!(standing.bottom + 12 >= foot_y, "it reaches its foot");

        // Asleep it is a mound: nothing of it above 0.8 m.
        let (_, mound_y) = screen_of(&camera, post + Vec3::Y * 0.8).expect("in view");
        let low = spread(&plain, &asleep).expect("the mound is drawn");
        assert!(
            low.top >= mound_y,
            "the mound reaches row {}, above 0.8 m (row {mound_y})",
            low.top
        );
        assert!(
            low.count * 3 < standing.count,
            "{} against {}",
            low.count,
            standing.count
        );
    });
}

#[test]
fn a_worms_pose_changes_what_is_drawn() {
    use kf5::art::creatures::Act;
    with_gpu(|gpu| {
        let idle = draw(gpu, &with_creature("ravine-monster", Act::Idle), SIZE);
        for act in [Act::Windup, Act::Strike, Act::Die] {
            let mut frame = with_creature("ravine-monster", act);
            frame.actors.creatures[0].progress = 0.6;
            let image = draw(gpu, &frame, SIZE);
            assert_ne!(image.rgba, idle.rgba, "{act:?}");
        }
    });
}

#[test]
fn a_worms_jolt_moves_what_is_drawn_more_for_a_harder_blow_and_not_before_or_after_it() {
    use kf5::art::creatures::{Act, Jolt};
    with_gpu(|gpu| {
        let drawn = |progress: f32, strength: f32| {
            let mut frame = with_creature("ravine-monster", Act::Idle);
            frame.actors.creatures[0].jolt = Jolt { progress, strength };
            draw(gpu, &frame, SIZE)
        };
        let plain = drawn(0.0, 0.0);
        let differing = |image: &Image| {
            let pairs = image.pixels().iter().zip(plain.pixels());
            pairs.filter(|(a, b)| a != b).count()
        };
        // At its peak (a fifth of the way in) the jolt pushes the worm, and a harder blow further.
        let (glancing, hard) = (differing(&drawn(0.2, 0.25)), differing(&drawn(0.2, 1.0)));
        assert!(glancing > 0, "a glancing blow moves nothing");
        assert!(hard > glancing, "{hard} pixels against {glancing}");
        // Before it starts, once it has settled and with no strength, nothing moves.
        for (progress, strength) in [(0.0, 1.0), (1.0, 1.0), (0.2, 0.0)] {
            assert_eq!(
                drawn(progress, strength).rgba,
                plain.rgba,
                "progress {progress}, strength {strength}"
            );
        }
    });
}

#[test]
fn a_worm_behind_the_camera_changes_nothing() {
    with_gpu(|gpu| {
        let plain = draw_view(gpu, "forest-clearing", 0.7);
        let mut behind = Frame::new(view_camera("forest-clearing"), LINES);
        behind.time = 0.7;
        let mut worm = worm_draw(&behind.camera, kf5::art::creatures::Act::Idle);
        let ahead = kf5::art::trig::forward_of(behind.camera.yaw);
        worm.position = behind.camera.eye - Vec3::new(ahead.x, 1.6, ahead.y) * 6.0;
        behind.actors.creatures = vec![worm];
        assert_eq!(draw(gpu, &behind, SIZE).rgba, plain.rgba);
    });
}

// ---- A monster's flash --------------------------------------------------------------------------

/// What the monsters of `frame` cover and light, read off `image`, the frame drawn: the pixels that
/// differ from the same frame drawn without its creatures.
struct Monsters {
    /// How many pixels differ.
    count: usize,
    /// Their mean luminance, from 0 to 255.
    luminance: f32,
    /// The share of their light that is in the red channel.
    red: f32,
}

fn monsters_in(gpu: &Gpu, frame: &Frame, image: &Image) -> Monsters {
    let without = without_creatures(gpu, frame);
    let (mut count, mut luminance, mut sums) = (0usize, 0.0_f64, [0.0_f64; 3]);
    for y in 0..image.height {
        for x in 0..image.width {
            if image.pixel(x, y) == without.pixel(x, y) {
                continue;
            }
            count += 1;
            luminance += f64::from(image.luminance(x, y));
            for (sum, level) in sums.iter_mut().zip(image.pixel(x, y)) {
                *sum += f64::from(level);
            }
        }
    }
    assert!(count > 0, "no monster is drawn in the picture");
    Monsters {
        count,
        luminance: (luminance / count as f64) as f32,
        red: (sums[0] / sums.iter().sum::<f64>()) as f32,
    }
}

#[test]
fn a_monster_that_takes_a_blow_flashes_hot_and_red_and_is_plain_again_when_the_flash_is_over() {
    with_gpu(|gpu| {
        let frames = script::blow(&shared_scene().world, LINES, 0.0);
        let [at, stop, later] = [
            ("blow-at.png", &frames.at),
            ("blow-after-stop.png", &frames.after_the_stop),
            ("blow-later.png", &frames.later),
        ]
        .map(|(name, frame)| {
            let image = draw(gpu, frame, SIZE);
            save(name, &image);
            monsters_in(gpu, frame, &image)
        });
        // The worm is in each picture, and is a large part of it.
        let area = (SIZE.0 * SIZE.1) as usize;
        for (when, shown) in [
            ("at the blow", &at),
            ("after the stop", &stop),
            ("later", &later),
        ] {
            assert!(shown.count > area / 25, "{when}: {} pixels", shown.count);
        }
        // It is brightest at the blow and falls back through the next frame to its own skin.
        assert!(
            at.luminance > 1.5 * later.luminance,
            "luminance {} at the blow, {} later",
            at.luminance,
            later.luminance
        );
        assert!(
            at.luminance > 1.1 * stop.luminance && stop.luminance > 1.15 * later.luminance,
            "luminance {}, {}, {}",
            at.luminance,
            stop.luminance,
            later.luminance
        );
        // It is red: most of its light is red at the blow, not most of it later, and the red
        // share falls along the three frames.
        assert!(
            at.red > 0.55 && later.red < 0.45,
            "red is {} of the light at the blow and {} later",
            at.red,
            later.red
        );
        assert!(
            at.red > stop.red + 0.03 && stop.red > later.red + 0.1,
            "red share {}, {}, {}",
            at.red,
            stop.red,
            later.red
        );
    });
}

/// `frame` drawn without its creatures.
fn without_creatures(gpu: &Gpu, frame: &Frame) -> Image {
    let mut bare = frame.clone();
    bare.actors.creatures.clear();
    draw(gpu, &bare, SIZE)
}

/// Which pixels of `image`, a frame drawn, differ from `bare`, the same frame drawn without its
/// creatures: the pixels the creatures cover or light, row by row.
fn creature_mask(image: &Image, bare: &Image) -> Vec<bool> {
    let pairs = image.pixels().iter().zip(bare.pixels());
    pairs.map(|(drawn, plain)| drawn != plain).collect()
}

/// How many of the pixels of `image` that `mask` says (`wanted`, or all the others if not) are
/// not what they are in `other`.
fn differing_in(mask: &[bool], wanted: bool, image: &Image, other: &Image) -> usize {
    let pairs = image.pixels().iter().zip(other.pixels());
    let masked = mask.iter().zip(pairs);
    masked
        .filter(|(inside, (a, b))| **inside == wanted && a != b)
        .count()
}

#[test]
fn a_flash_lights_the_monster_and_nothing_else() {
    with_gpu(|gpu| {
        let frame = script::blow(&shared_scene().world, LINES, 0.0).at;
        assert!(frame.actors.creatures[0].flash > 0.0, "the blow flashes");
        let (flashing, calm, bare) = (
            draw(gpu, &frame, SIZE),
            draw(gpu, &calm_frame(&frame), SIZE),
            without_creatures(gpu, &frame),
        );
        // Where the monster is not, the flash changes no pixel (a flash that lit the world, the
        // weapon or the sky would). Where it is, it changes most of them.
        let monster = creature_mask(&calm, &bare);
        let size = monster.iter().filter(|inside| **inside).count();
        let strays = differing_in(&monster, false, &flashing, &calm);
        let lit = differing_in(&monster, true, &flashing, &calm);
        assert_eq!(
            strays, 0,
            "the flash changed {strays} pixels off the monster"
        );
        assert!(
            lit * 10 > size * 9,
            "the flash changed {lit} of the monster's {size} pixels"
        );
    });
}

/// `frame` with no creature flashing.
fn calm_frame(frame: &Frame) -> Frame {
    let mut calm = frame.clone();
    for creature in &mut calm.actors.creatures {
        creature.flash = 0.0;
    }
    calm
}

#[test]
fn a_flash_shows_on_a_sleeping_mound_a_rearing_worm_and_a_dying_one_alike() {
    use kf5::art::creatures::Act;
    with_gpu(|gpu| {
        for act in [Act::Sleep, Act::Windup, Act::Die] {
            let mut frame = with_creature("ravine-monster", act);
            frame.actors.creatures[0].progress = 0.4;
            frame.actors.creatures[0].flash = 0.8;
            let calm = calm_frame(&frame);
            let (lit, plain) = (draw(gpu, &frame, SIZE), draw(gpu, &calm, SIZE));
            let (lit, plain) = (
                monsters_in(gpu, &frame, &lit),
                monsters_in(gpu, &calm, &plain),
            );
            assert!(
                lit.luminance > 1.3 * plain.luminance && lit.red > plain.red + 0.15,
                "{act:?}: luminance {} then {}, red share {} then {}",
                plain.luminance,
                lit.luminance,
                plain.red,
                lit.red
            );
        }
    });
}

/// A worm of the level on the ground, `ahead` metres before `camera` (behind it when negative) and
/// `right` metres to the right of its line of sight, standing, turned to the eye, with no flash.
fn worm_on_the_ground(camera: &Camera, ahead: f32, right: f32) -> kf5::render::CreatureDraw {
    use kf5::art::trig::{forward_of, yaw_of};
    let forward = forward_of(camera.yaw);
    let eye = Vec2::new(camera.eye.x, camera.eye.z);
    let spot = eye + forward * ahead + Vec2::new(-forward.y, forward.x) * right;
    kf5::render::CreatureDraw {
        species: kf5::render::Species::Mawworm,
        position: shared_scene().world.terrain.ground(spot.x, spot.y),
        yaw: yaw_of(eye - spot),
        act: kf5::art::creatures::Act::Idle,
        progress: 0.0,
        stride: 0.0,
        gait: 0.0,
        sweep: false,
        flash: 0.0,
        jolt: kf5::art::creatures::Jolt::NONE,
    }
}

#[test]
fn a_husk_and_the_warden_are_drawn_standing_in_the_forest() {
    use kf5::render::{CreatureDraw, Species};
    with_gpu(|gpu| {
        let camera = view_camera("forest-clearing");
        let walker = |species, act, ahead: f32, right: f32| CreatureDraw {
            species,
            act,
            ..worm_on_the_ground(&camera, ahead, right)
        };
        let frame_of = |creatures: Vec<CreatureDraw>| {
            let mut frame = Frame::new(camera, LINES);
            frame.time = 0.7;
            frame.actors.creatures = creatures;
            frame
        };
        use kf5::art::creatures::Act;
        let husk = walker(Species::Husk, Act::Idle, 4.0, -1.4);
        let warden = walker(Species::Warden, Act::Idle, 6.0, 1.6);
        let standing = frame_of(vec![husk, warden]);
        save("walkers.png", &draw(gpu, &standing, SIZE));
        let asleep = frame_of(vec![
            walker(Species::Husk, Act::Sleep, 4.0, -1.4),
            walker(Species::Warden, Act::Sleep, 6.0, 1.6),
        ]);
        save("walkers-unaware.png", &draw(gpu, &asleep, SIZE));
        // Each is in the picture on its own side, and the Warden is the bigger of the two.
        let bare = without_creatures(gpu, &standing);
        let covered = |creature: CreatureDraw| {
            let alone = draw(gpu, &frame_of(vec![creature]), SIZE);
            let mask = creature_mask(&alone, &bare);
            mask.iter().filter(|&&changed| changed).count()
        };
        let (small, large) = (covered(husk), covered(warden));
        assert!(small > 2000, "the Husk changes {small} pixels");
        assert!(large > small, "the Warden {large}, the Husk {small}");
    });
}

/// The view `name` at 0.7 s of the play clock with a worm on the ground `ahead` metres before its
/// camera.
fn view_with_a_worm_ahead(name: &str, ahead: f32) -> Frame {
    let mut frame = Frame::new(view_camera(name), LINES);
    frame.time = 0.7;
    frame.actors.creatures = vec![worm_on_the_ground(&frame.camera, ahead, 0.0)];
    frame
}

#[test]
fn a_flash_too_small_to_move_the_light_draws_what_no_flash_draws() {
    with_gpu(|gpu| {
        // The copy of the frame's numbers that a flashing monster is drawn with is the frame's own
        // in everything but the ambient light (the eye, the fog, the clock), in the ravine's air
        // and in the forest's, with the worm in the picture in each.
        let ravine = script::blow(&shared_scene().world, LINES, 0.0).at;
        let forest = view_with_a_worm_ahead("forest-clearing", 6.0);
        for (place, frame) in [("ravine", ravine), ("forest", forest)] {
            let mut tiny = frame.clone();
            tiny.actors.creatures[0].flash = f32::MIN_POSITIVE;
            let mut none = frame;
            none.actors.creatures[0].flash = 0.0;
            let bare = without_creatures(gpu, &none);
            let (tiny, none) = (draw(gpu, &tiny, SIZE), draw(gpu, &none, SIZE));
            let worm = changed_anywhere(&none, &bare);
            assert!(
                worm > 500,
                "{place}: the worm is {worm} pixels of the picture"
            );
            assert_eq!(
                changed_anywhere(&tiny, &none),
                0,
                "{place}: pixels that differ"
            );
        }
    });
}

#[test]
fn a_flash_on_a_monster_behind_the_camera_changes_nothing_in_front_of_it() {
    with_gpu(|gpu| {
        // The worm in front is drawn with the frame's own group, the one behind, out of the
        // picture, with a copy of its own: its flash lights nothing of what is in view.
        let mut frame = view_with_a_worm_ahead("forest-clearing", 6.0);
        let behind = worm_on_the_ground(&frame.camera, -6.0, 0.0);
        frame.actors.creatures.push(behind);
        let plain = draw(gpu, &frame, SIZE);
        let worm = changed_anywhere(&plain, &without_creatures(gpu, &frame));
        assert!(
            worm > 500,
            "the worm in front is {worm} pixels of the picture"
        );
        frame.actors.creatures[1].flash = 1.0;
        let flashed = draw(gpu, &frame, SIZE);
        assert_eq!(changed_anywhere(&flashed, &plain), 0, "pixels that differ");
    });
}

#[test]
fn when_more_monsters_flash_than_the_pool_holds_the_strongest_are_lit_and_the_rest_are_not() {
    use kf5::render::{CreatureDraw, FLASH_POOL};
    with_gpu(|gpu| {
        let camera = view_camera("forest-clearing");
        let count = FLASH_POOL + 1;
        // A row across the view, side by side so that none hides another, each flashing by a
        // strength of its own: the weakest first in the frame, then the strongest, and so on from
        // the two ends in turn.
        let rank = |k: usize| {
            if k.is_multiple_of(2) {
                k / 2
            } else {
                count - 1 - k / 2
            }
        };
        let strength = |k: usize| 0.2 + 0.7 * rank(k) as f32 / (count - 1) as f32;
        let worm = |k: usize, flash: f32| CreatureDraw {
            flash,
            ..worm_on_the_ground(&camera, 6.0, 2.2 * (k as f32 - (count - 1) as f32 / 2.0))
        };
        let frame_of_worms = |worms: Vec<CreatureDraw>| {
            let mut frame = Frame::new(camera, LINES);
            frame.time = 0.7;
            frame.actors.creatures = worms;
            frame
        };
        let together = frame_of_worms((0..count).map(|k| worm(k, strength(k))).collect());
        let all = draw(gpu, &together, SIZE);
        save("flash-pool.png", &all);
        let bare = without_creatures(gpu, &together);
        let mut taken = vec![false; bare.pixels().len()];
        for k in 0..count {
            // The worm alone, lit as its flash says and not lit.
            let lit = draw(gpu, &frame_of_worms(vec![worm(k, strength(k))]), SIZE);
            let plain = draw(gpu, &frame_of_worms(vec![worm(k, 0.0)]), SIZE);
            let mask = creature_mask(&plain, &bare);
            let size = mask.iter().filter(|inside| **inside).count();
            assert!(size > 500, "worm {k} is {size} pixels");
            assert!(
                mask.iter()
                    .zip(&taken)
                    .all(|(mine, other)| !(*mine && *other)),
                "worm {k} hides another or is hidden by it"
            );
            taken
                .iter_mut()
                .zip(&mask)
                .for_each(|(taken, mine)| *taken |= *mine);
            // It is lit when it is one of the strongest of the pool's size, and drawn plain when
            // not; and its flash does change it, so that a miss would be seen.
            let in_the_pool = rank(k) >= count - FLASH_POOL;
            let expected = if in_the_pool { &lit } else { &plain };
            let wrong = differing_in(&mask, true, &all, expected);
            assert_eq!(
                wrong,
                0,
                "worm {k}, of strength {}, is not drawn as it is alone and {}",
                strength(k),
                if in_the_pool { "lit" } else { "plain" }
            );
            let flash = differing_in(&mask, true, &lit, &plain);
            assert!(
                flash * 2 > size,
                "worm {k}'s flash changes {flash} of {size} pixels"
            );
        }
    });
}

fn rest_weapon_frame(name: &str, weapon: Weapon) -> Frame {
    scripted_frame(name, LINES, 0.0, Some(weapon))
}

#[test]
fn the_weapon_rests_upright_at_the_right_and_a_swing_puts_it_elsewhere() {
    use kf5::art::items::{SwingStage, WeaponKind, swing_pose};
    with_gpu(|gpu| {
        let plain = draw_view(gpu, "ravine-start", 0.0);
        for weapon in [Weapon::Hatchet, Weapon::Maul] {
            // At 16:9, and at 4:3 and 21:9 for the pictures and the same rules.
            for (aspect, size) in [("16x9", SIZE), ("4x3", (720, 540)), ("21x9", (1260, 540))] {
                let frame = rest_weapon_frame("ravine-start", weapon);
                let rest = draw(gpu, &frame, size);
                save(&format!("weapon-rest-{weapon:?}-{aspect}.png"), &rest);
                let bare = Frame {
                    actors: kf5::render::Actors::default(),
                    ..frame
                };
                let at_rest = spread(&draw(gpu, &bare, size), &rest).expect("the weapon is drawn");
                let area = size.0 as usize * size.1 as usize;
                assert!(
                    at_rest.count > area / 100,
                    "{weapon:?} at {aspect}: {} pixels",
                    at_rest.count
                );
                assert!(
                    at_rest.centre.0 > 0.55,
                    "{weapon:?} at {aspect}: its middle is at {:?}, not at the right",
                    at_rest.centre
                );
                // It stands at the right half of the picture with its head high and wholly in it
                // (the top row is clear), and the arm leaves through the right or the lower edge
                // (the sleeve runs on past the picture, so the last column or row has some of it);
                // it does not fill the view.
                assert!(
                    at_rest.left > size.0 as usize / 2,
                    "{weapon:?} at {aspect}: left {}",
                    at_rest.left
                );
                assert!(
                    at_rest.top > 0 && at_rest.top < size.1 as usize / 4,
                    "{weapon:?} at {aspect}: top {}",
                    at_rest.top
                );
                assert!(
                    at_rest.right + 1 == size.0 as usize || at_rest.bottom + 1 == size.1 as usize,
                    "{weapon:?} at {aspect}: the arm reaches neither the right nor the lower edge"
                );
                assert!(
                    at_rest.count < area / 6,
                    "{weapon:?} at {aspect}: {} pixels",
                    at_rest.count
                );
            }
            let rest = draw(gpu, &rest_weapon_frame("ravine-start", weapon), SIZE);
            let at_rest = spread(&plain, &rest).expect("the weapon is drawn");

            // Mid-swing it is somewhere else: lower, and reaching farther left (the arm, which runs
            // out through the right edge, keeps the middle of what is drawn toward the right).
            let kind = match weapon {
                Weapon::Hatchet => WeaponKind::Hatchet,
                Weapon::Maul => WeaponKind::Maul,
            };
            let mut swinging = rest_weapon_frame("ravine-start", weapon);
            swinging.actors.weapon = Some(kf5::render::WeaponDraw {
                kind,
                pose: swing_pose(kind, SwingStage::Active, 0.5, 0.0, 0.0),
            });
            let swing = draw(gpu, &swinging, SIZE);
            save(&format!("weapon-swing-{weapon:?}.png"), &swing);
            let through = spread(&plain, &swing).expect("the weapon is drawn");
            assert!(
                through.centre.1 > at_rest.centre.1 + 0.15,
                "{weapon:?}: the swing's middle is {:?}, the rest's {:?}",
                through.centre,
                at_rest.centre
            );
            assert!(
                through.left + SIZE.0 as usize / 5 < at_rest.left,
                "{weapon:?}: the swing reaches {} from the left, the rest {}",
                through.left,
                at_rest.left
            );
            assert_ne!(rest.rgba, swing.rgba);
        }
    });
}

/// The moments of a swing of `weapon` that the swing sheet draws, in reading order: rest; the
/// startup at a quarter, a half and its end; held; the strike one, two and four steps after the
/// release, at the impact, a third and two thirds of the way through the follow-through and at its
/// end; the return at a quarter, a half, three quarters and its end. Each is a name, a stage and a
/// progress.
fn swing_moments(weapon: Weapon) -> Vec<(String, kf5::art::items::SwingStage, f32)> {
    use kf5::art::items::SwingStage;
    use kf5::game::tuning::STEP;
    let stats = weapon.stats();
    let crossing = stats.impact / stats.active;
    let follow = |share: f32| crossing + (1.0 - crossing) * share;
    let step = |steps: f32| steps * STEP / stats.active;
    vec![
        ("rest".into(), SwingStage::Rest, 0.0),
        ("startup 0.25".into(), SwingStage::Startup, 0.25),
        ("startup 0.5".into(), SwingStage::Startup, 0.5),
        ("startup end".into(), SwingStage::Startup, 1.0),
        ("held".into(), SwingStage::Held, 0.0),
        ("one step".into(), SwingStage::Active, step(1.0)),
        ("two steps".into(), SwingStage::Active, step(2.0)),
        ("four steps".into(), SwingStage::Active, step(4.0)),
        ("impact".into(), SwingStage::Active, crossing),
        ("follow 1/3".into(), SwingStage::Active, follow(1.0 / 3.0)),
        ("follow 2/3".into(), SwingStage::Active, follow(2.0 / 3.0)),
        ("active end".into(), SwingStage::Active, 1.0),
        ("return 0.25".into(), SwingStage::Return, 0.25),
        ("return 0.5".into(), SwingStage::Return, 0.5),
        ("return 0.75".into(), SwingStage::Return, 0.75),
        ("return end".into(), SwingStage::Return, 1.0),
    ]
}

/// The size of a cell of the swing sheet: 16:9.
const CELL: (u32, u32) = (480, 270);

#[test]
fn the_swing_sheet_draws_each_weapon_through_its_stages_in_the_picture() {
    use kf5::actors::kind_of;
    use kf5::art::items::swing_pose;
    with_gpu(|gpu| {
        let camera = view_camera("ravine-start");
        let plain = draw(gpu, &Frame::new(camera, CELL.1), CELL);
        for weapon in Weapon::ALL {
            let kind = kind_of(weapon);
            let mut cells = Vec::new();
            for (name, stage, progress) in swing_moments(weapon) {
                let mut frame = Frame::new(camera, CELL.1);
                frame.actors.weapon = Some(kf5::render::WeaponDraw {
                    kind,
                    pose: swing_pose(kind, stage, progress, 0.0, 0.0),
                });
                let mut cell = draw(gpu, &frame, CELL);
                let shown = spread(&plain, &cell).map_or(0, |s| s.count);
                assert!(
                    shown > 200,
                    "{weapon:?}, {name}: {shown} pixels of the weapon in the picture"
                );
                // A small cross at the middle of each cell, to judge the crossing by.
                let (cx, cy) = (cell.width / 2, cell.height / 2);
                for d in 0..9 {
                    for (x, y) in [(cx + d - 4, cy), (cx, cy + d - 4)] {
                        let at = (y * cell.width + x) * 4;
                        cell.rgba[at..at + 4].copy_from_slice(&[255, 60, 60, 255]);
                    }
                }
                cells.push(cell);
            }
            save(&format!("swing-sheet-{weapon:?}.png"), &sheet(&cells, 4));
        }
    });
}

#[test]
fn the_weapon_does_not_clip_into_the_ground_it_stands_close_to() {
    with_gpu(|gpu| {
        let normal = rest_weapon_frame("ravine-start", Weapon::Hatchet);
        let plain = draw_view(gpu, "ravine-start", 0.0);
        let shown = spread(&plain, &draw(gpu, &normal, SIZE))
            .expect("drawn")
            .count;
        // The eye 0.25 m above the ground and looking down: the ground is nearer than the weapon,
        // and the view-model's own depth keeps it in front all the same.
        let mut low = normal.clone();
        let ground = shared_scene()
            .world
            .terrain
            .height(low.camera.eye.x, low.camera.eye.z);
        low.camera.eye.y = ground + 0.25;
        low.camera.pitch = -60.0_f32.to_radians();
        let mut low_plain = low.clone();
        low_plain.actors.weapon = None;
        let seen = spread(&draw(gpu, &low_plain, SIZE), &draw(gpu, &low, SIZE))
            .expect("drawn")
            .count;
        assert!(
            seen * 10 >= shown * 9,
            "{seen} pixels of the weapon at the ground, {shown} in the open"
        );
    });
}

/// The mean of each channel of `image`, from 0 to 255.
fn channel_means(image: &Image) -> [f32; 3] {
    let mut sum = [0.0_f64; 3];
    for pixel in image.pixels() {
        for c in 0..3 {
            sum[c] += f64::from(pixel[c]);
        }
    }
    sum.map(|total| (total / image.pixels().len() as f64) as f32)
}

/// The share of `image`'s light that is in channel `c`.
fn channel_share(image: &Image, c: usize) -> f32 {
    let means = channel_means(image);
    means[c] / means.iter().sum::<f32>()
}

#[test]
fn the_hurt_flash_reddens_the_picture_and_the_waystones_touch_makes_it_bluer() {
    with_gpu(|gpu| {
        let frame = Frame::new(view_camera("ravine-start"), LINES);
        let clear = draw(gpu, &frame, SIZE);
        let hurt = draw(
            gpu,
            &Frame {
                hurt: 1.0,
                ..frame.clone()
            },
            SIZE,
        );
        let half = draw(
            gpu,
            &Frame {
                hurt: 0.5,
                ..frame.clone()
            },
            SIZE,
        );
        let touched = draw(
            gpu,
            &Frame {
                touch: 1.0,
                ..frame.clone()
            },
            SIZE,
        );
        save("flash-hurt.png", &hurt);
        save("flash-touch.png", &touched);
        let (before, after, middle) = (
            channel_share(&clear, 0),
            channel_share(&hurt, 0),
            channel_share(&half, 0),
        );
        assert!(
            after > before + 0.2,
            "red is {before} of the light, then {after}"
        );
        assert!(
            before < middle && middle < after,
            "{before} {middle} {after}"
        );
        // The flash tints; it does not light the scene: the red it adds is bounded.
        assert!(
            channel_means(&hurt)[0] < 140.0,
            "{:?}",
            channel_means(&hurt)
        );
        let blue = (channel_share(&clear, 2), channel_share(&touched, 2));
        assert!(
            blue.1 > blue.0 + 0.05,
            "blue is {} of the light, then {}",
            blue.0,
            blue.1
        );
        // Zero is no flash at all.
        let none = draw(
            gpu,
            &Frame {
                hurt: 0.0,
                touch: 0.0,
                ..frame
            },
            SIZE,
        );
        assert_eq!(none.rgba, clear.rgba);
    });
}

#[test]
fn a_flash_tints_the_picture_and_leaves_the_overlay_alone() {
    with_gpu(|gpu| {
        let shot = Shot {
            hud: true,
            ..Shot::new(SIZE, LINES, 1)
        };
        let overlay = shot.overlay(shared_scene()).expect("the view");
        let frame = Frame::new(view_camera("ravine-start"), LINES);
        let draw_with = |frame: &Frame| {
            let pixels =
                render_image(gpu, shared_scene(), frame, SIZE, overlay.as_ref()).expect("drawn");
            Image::new(SIZE, pixels)
        };
        let calm = draw_with(&frame);
        let flashed = draw_with(&Frame {
            hurt: 1.0,
            touch: 0.5,
            ..frame
        });
        // The orb of the HUD (at about a tenth of the width and an eighth of the height) is
        // opaque overlay: the flash does not reach it. The picture beside it is tinted.
        let (cx, cy) = (SIZE.0 as usize / 10 + 2, SIZE.1 as usize / 8 + 2);
        for y in cy - 3..=cy + 3 {
            for x in cx - 3..=cx + 3 {
                assert_eq!(
                    calm.pixel(x, y),
                    flashed.pixel(x, y),
                    "overlay pixel {x} {y}"
                );
            }
        }
        let far = ((SIZE.0 / 2) as usize, (SIZE.1 / 2) as usize);
        assert_ne!(calm.pixel(far.0, far.1), flashed.pixel(far.0, far.1));
    });
}

#[test]
fn the_fade_turns_the_picture_black_and_dims_it_on_the_way() {
    with_gpu(|gpu| {
        let frame = Frame::new(view_camera("forest-clearing"), LINES);
        let full = draw(gpu, &frame, SIZE);
        let black = draw(
            gpu,
            &Frame {
                fade: 0.0,
                ..frame.clone()
            },
            SIZE,
        );
        assert!(
            black
                .pixels()
                .iter()
                .all(|p| p[..3] == [0, 0, 0] && p[3] == 255),
            "a faded-out picture is black"
        );
        let half = draw(gpu, &Frame { fade: 0.5, ..frame }, SIZE);
        let (a, b) = (channel_means(&full), channel_means(&half));
        for c in 0..3 {
            assert!(
                (b[c] - a[c] * 0.5).abs() < 1.5,
                "channel {c}: {} then {}",
                a[c],
                b[c]
            );
        }
    });
}

#[test]
fn a_worm_far_in_the_fog_is_not_seen() {
    use kf5::art::creatures::Act;
    with_gpu(|gpu| {
        // Beyond the fog's end (60 m in the ravine) a worm is the sky's colour, as the world is.
        let post = shared_scene().world.markers.monsters[0].post;
        let mut far = Frame::new(
            Camera {
                eye: post + Vec3::new(0.0, 1.6, 80.0),
                yaw: 0.0,
                pitch: 0.0,
            },
            LINES,
        );
        let plain = draw(gpu, &far, SIZE);
        far.actors.creatures = vec![worm_draw(&far.camera, Act::Idle)];
        let with = draw(gpu, &far, SIZE);
        let seen = spread(&plain, &with).map_or(0, |s| s.count);
        assert!(seen < 40, "{seen} pixels of a worm 80 m away in the fog");
    });
}

/// The view `name` from 200 m up, looking at the sky, with nine worms hung in the air `distance`
/// metres from the eye: each has the sky and its clouds behind it, as a tree on a cliff has.
fn worms_before_the_sky(name: &str, distance: f32) -> Frame {
    let mut frame = high_above(name, 200.0, 27.0);
    let Camera { eye, yaw, pitch } = frame.camera;
    for up in [-0.2, 0.0, 0.2] {
        for right in [-0.4, 0.0, 0.4] {
            let camera = Camera {
                eye,
                yaw: yaw + right,
                pitch: pitch + up,
            };
            let mut worm = worm_draw(&camera, kf5::art::creatures::Act::Idle);
            worm.position = eye + camera.direction() * distance;
            worm.yaw = yaw_of(Vec2::new(eye.x - worm.position.x, eye.z - worm.position.z));
            frame.actors.creatures.push(worm);
        }
    }
    frame
}

/// The largest difference between the channels of two pixels, in levels.
fn levels_apart(a: [u8; 4], b: [u8; 4]) -> u8 {
    (0..3).map(|c| a[c].abs_diff(b[c])).max().unwrap_or(0)
}

#[test]
fn what_the_fog_swallows_shows_the_clouds_in_the_ravine_and_stays_a_pale_shape_in_the_forest() {
    with_gpu(|gpu| {
        // Four metres past each fog's end, so that every part of a worm is past it.
        for (name, air) in [("ravine-start", RAVINE), ("forest-clearing", FOREST)] {
            let frame = worms_before_the_sky(name, air.fog_end + 4.0);
            let image = draw(gpu, &frame, SIZE);
            save(&format!("fog-clouds-{name}.png"), &image);
            let sky = without_creatures(gpu, &frame);
            let pairs = image.pixels().iter().zip(sky.pixels());
            let seen = pairs.filter(|(a, b)| levels_apart(**a, **b) > 1).count();
            if name == "ravine-start" {
                assert_eq!(seen, 0, "{name}: pixels of a flat shape over the clouds");
            } else {
                assert!(seen > 500, "{name}: {seen} pixels of the pale shapes");
            }
        }
    });
}

#[test]
fn no_cloud_drifts_across_what_is_only_half_lost_in_the_ravines_fog() {
    with_gpu(|gpu| {
        // 40 m off the fog hides 7 tenths of a surface.
        let mut frame = worms_before_the_sky("ravine-start", 40.0);
        let (early, bare) = (draw(gpu, &frame, SIZE), without_creatures(gpu, &frame));
        frame.time = 60.0;
        let (late, late_bare) = (draw(gpu, &frame, SIZE), without_creatures(gpu, &frame));
        let mut worms = 0;
        let mut drifted = 0;
        for (at, (a, b)) in early.pixels().iter().zip(late.pixels()).enumerate() {
            let covered = levels_apart(*a, bare.pixels()[at]) > 0
                && levels_apart(*b, late_bare.pixels()[at]) > 0;
            if covered {
                worms += 1;
                assert!(levels_apart(*a, *b) <= 1, "pixel {at}: {a:?} then {b:?}");
            } else if levels_apart(*a, *b) > 3 {
                drifted += 1;
            }
        }
        assert!(worms > 2000, "{worms} pixels of the worms");
        assert!(drifted > 10_000, "{drifted} pixels of the sky moved");
    });
}

// ---- The items lying in the world and the item of the pickup cue -------------------------------

/// The frame of the `item-get` view without its cue: the player before the hatchet, the world alone.
fn item_get_without_the_cue() -> Frame {
    let mut frame = scripted_frame("item-get", LINES, 0.0, None);
    assert!(frame.actors.cue.take().is_some(), "the view holds a cue");
    frame
}

/// The cue of `shape`, from where the hatchet lay, floated into view and turned a little.
fn cue_of(shape: ItemShape) -> CueDraw {
    let cue = scripted_frame("item-get", LINES, 0.0, None)
        .actors
        .cue
        .expect("the view holds a cue");
    CueDraw {
        item: ItemDraw { shape, ..cue.item },
        float: 1.0,
        turn: 20.0_f32.to_radians(),
        stow: 0.0,
    }
}

#[test]
fn the_item_get_view_holds_the_hatchet_in_the_middle_of_the_picture_beside_the_world() {
    with_gpu(|gpu| {
        let frame = scripted_frame("item-get", LINES, 0.0, None);
        let with = draw(gpu, &frame, SIZE);
        save("item-get.png", &with);
        let without = draw(gpu, &item_get_without_the_cue(), SIZE);
        assert!(with.distinct_colours() > 1000, "a picture, not a blank");
        let held = spread(&without, &with).expect("the item is drawn");
        eprintln!(
            "measured: the held hatchet covers {} pixels, its middle at {:?}, rows {} to {} of {}",
            held.count, held.centre, held.top, held.bottom, SIZE.1
        );
        // It fills a patch at the middle: about 45 % of the picture's height, a little above the
        // middle, and the world's picture there is another.
        let height = (held.bottom - held.top) as f32 / SIZE.1 as f32;
        assert!(
            (0.38..0.52).contains(&height),
            "it is {height} of the height"
        );
        assert!(held.count > 4000, "{} pixels", held.count);
        assert!(
            (held.centre.0 - 0.5).abs() < 0.08,
            "its middle is {} of the width",
            held.centre.0
        );
        let middle = (held.top + held.bottom) as f32 / 2.0 / SIZE.1 as f32;
        assert!(
            (0.38..0.5).contains(&middle),
            "its middle is at {middle} of the height"
        );
        let patch = (
            (SIZE.0 as usize * 2 / 5, SIZE.1 as usize / 4),
            (SIZE.0 as usize * 3 / 5, SIZE.1 as usize * 3 / 4),
        );
        assert!(changed(&without, &with, patch.0, patch.1) > 3000);
        // The ravine is dark and the item is lit to be seen: it is not as dark as the ground.
        let mut sum = 0.0;
        let mut count = 0.0;
        for y in 0..SIZE.1 as usize {
            for x in 0..SIZE.0 as usize {
                if with.pixel(x, y) != without.pixel(x, y) {
                    sum += f64::from(with.luminance(x, y));
                    count += 1.0;
                }
            }
        }
        eprintln!(
            "measured: the held hatchet's mean luminance is {:.1}",
            sum / count
        );
        assert!(
            sum / count > 30.0,
            "the hatchet is {:.1} levels",
            sum / count
        );
    });
}

/// The picture of `frame` with the overlay of a player at full health, whose item cue shows `name`
/// when there is one.
fn draw_with_overlay(gpu: &Gpu, frame: &Frame, name: Option<&'static str>) -> Image {
    let hud = Hud::new(PictureSize::new(SIZE, OVERLAY_LINES));
    let state = OverlayState {
        hud: HudState::new(1.0, 1.0, 0.0, 0.0, 0.0),
        item_name: name,
        ..OverlayState::default()
    };
    let overlay = state.image(&hud);
    let pixels = render_image(gpu, shared_scene(), frame, SIZE, Some(&overlay)).expect("drawn");
    Image::new(SIZE, pixels)
}

#[test]
fn the_cue_shows_the_items_name_under_the_held_item_across_the_middle_of_the_picture() {
    with_gpu(|gpu| {
        // The picture `--screenshot --view item-get --hud` makes.
        let shot = Shot {
            hud: true,
            view: "item-get".to_owned(),
            ..Shot::new(SIZE, LINES, 1)
        };
        let frame = shot.frame(shared_scene()).expect("the view");
        let overlay = shot
            .overlay(shared_scene())
            .expect("the view")
            .expect("a shot with the HUD has an overlay");
        let pixels =
            render_image(gpu, shared_scene(), &frame, SIZE, Some(&overlay)).expect("drawn");
        let with = Image::new(SIZE, pixels);
        save("item-get-name.png", &with);

        // The same picture with the HUD alone differs from it in the name and nothing else.
        let hud_only = draw_with_overlay(gpu, &frame, None);
        let name = spread(&hud_only, &with).expect("the name is drawn");
        let held = spread(
            &draw(gpu, &item_get_without_the_cue(), SIZE),
            &draw(gpu, &frame, SIZE),
        )
        .expect("the item is drawn");
        eprintln!(
            "measured: the name covers {} pixels, columns {} to {}, rows {} to {}; the item ends \
             at row {}",
            name.count, name.left, name.right, name.top, name.bottom, held.bottom
        );
        // It lies under the item, which ends above it.
        assert!(
            held.bottom + 10 < name.top,
            "the item ends at row {}, the name starts at row {}",
            held.bottom,
            name.top
        );
        // It is centred across the picture: the letters' own sides and the shadow move the box of
        // its pixels by a few pixels at most.
        let middle = (name.left + name.right) as f32 / 2.0 / SIZE.0 as f32;
        assert!((middle - 0.5).abs() < 0.01, "its middle is at {middle}");
        // It is a line of the text of the overlay: 36 of its 720 lines, with the tails and the shadow
        // a little more.
        let height = (name.bottom + 1 - name.top) as f32 / SIZE.1 as f32;
        assert!((0.04..0.075).contains(&height), "it is {height} high");
        // It is where the overlay puts it, in the picture's pixels (the overlay is 720 lines).
        let overlay_size = PictureSize::new(SIZE, OVERLAY_LINES);
        let put = cue::bounds("Rusted Hatchet", overlay_size).expect("a box");
        let across = SIZE.0 as f32 / overlay_size.width as f32;
        let expected = (
            (put.x as f32 * across) as usize,
            ((put.x + put.w) as f32 * across) as usize,
            (put.y as f32 * across) as usize,
            ((put.y + put.h) as f32 * across) as usize,
        );
        assert!(
            name.left + 4 >= expected.0
                && name.right <= expected.1 + 6
                && name.top + 4 >= expected.2
                && name.bottom <= expected.3 + 6,
            "the name's pixels are columns {} to {}, rows {} to {}; the overlay puts its box at \
             {expected:?}",
            name.left,
            name.right,
            name.top,
            name.bottom
        );
    });
}

/// How bright the text of `name` is in `frame`'s picture and how bright the ground under it is, in
/// levels from 0 to 255: the mean of the pixels the name makes at least nine tenths as bright as the
/// brightest of them, and the mean of the picture without the name over the box of those pixels.
fn name_over(gpu: &Gpu, frame: &Frame, name: &'static str) -> (f32, f32) {
    let bare = draw_with_overlay(gpu, frame, None);
    let named = draw_with_overlay(gpu, frame, Some(name));
    let spot = spread(&bare, &named).expect("the name is drawn");
    let (mut ground, mut count) = (0.0, 0.0);
    let mut brightest = 0.0_f32;
    for y in spot.top..=spot.bottom {
        for x in spot.left..=spot.right {
            ground += bare.luminance(x, y);
            count += 1.0;
            brightest = brightest.max(named.luminance(x, y));
        }
    }
    let (mut text, mut inked) = (0.0, 0.0);
    for y in spot.top..=spot.bottom {
        for x in spot.left..=spot.right {
            if named.luminance(x, y) >= 0.9 * brightest {
                text += named.luminance(x, y);
                inked += 1.0;
            }
        }
    }
    (text / inked, ground / count)
}

#[test]
fn the_name_reads_over_the_dark_ravine_and_over_the_pale_forest_sky() {
    with_gpu(|gpu| {
        let ravine = scripted_frame("item-get", LINES, 0.0, None);
        // The palest ground the cue can have: the forest's sky, looking up.
        let mut sky = Frame::new(
            Camera {
                pitch: 70.0_f32.to_radians(),
                ..view_camera("forest-clearing")
            },
            LINES,
        );
        sky.actors.cue = Some(cue_of(ItemShape::WrappedBoots));
        save(
            "item-cue-name-over-the-sky.png",
            &draw_with_overlay(gpu, &sky, Some("Wrapped Boots")),
        );
        for (place, frame, name) in [
            ("ravine", &ravine, "Rusted Hatchet"),
            ("forest sky", &sky, "Wrapped Boots"),
        ] {
            let (text, ground) = name_over(gpu, frame, name);
            eprintln!(
                "measured: over the {place} the text is {text:.0} levels, the ground {ground:.0}"
            );
            assert!(
                text >= ground + 90.0,
                "over the {place} the text is {text:.0} levels and the ground {ground:.0}"
            );
        }
    });
}

/// What each view's overlay holds with `--hud`, found with no GPU: the shot, the moment of the view
/// and the overlay's state are all on the CPU, so this runs where the pictures above skip. The
/// overlay of every view but `item-get` and `stranger` is the HUD at full health and nothing more,
/// byte for byte; the overlay of `item-get` adds the item's name under the item and that of
/// `stranger` the panel of what he says, and neither changes a pixel elsewhere.
#[test]
fn only_the_item_view_and_the_conversations_add_to_the_hud_and_only_in_their_boxes() {
    let overlay_size = PictureSize::new(SIZE, OVERLAY_LINES);
    let plain = Hud::new(overlay_size).overlay(&HudState::new(1.0, 1.0, 0.0, 0.0, 0.0));
    for view in views::NAMES {
        let shot = Shot {
            hud: true,
            view: view.to_owned(),
            ..Shot::new(SIZE, LINES, 1)
        };
        let overlay = shot
            .overlay(shared_scene())
            .expect("the view")
            .expect("a shot with the HUD has an overlay");
        assert_eq!(overlay.size, overlay_size, "{view}");
        let name = match view {
            views::ITEM_GET => cue::bounds("Rusted Hatchet", overlay_size).expect("a box"),
            views::TALK => conversation::layout(overlay_size).panel,
            _ => {
                assert!(overlay == plain, "{view}: its overlay is the HUD's own");
                continue;
            }
        };
        let width = overlay_size.width as usize;
        let pixels = overlay.rgba.chunks(4).zip(plain.rgba.chunks(4));
        let mut changed = 0;
        for (index, (with, without)) in pixels.enumerate() {
            if with == without {
                continue;
            }
            changed += 1;
            // The text and its shadow lie in the name's box and a few pixels past its right and
            // bottom (the shadow is offset down and to the right).
            let (x, y) = ((index % width) as i32, (index / width) as i32);
            assert!(
                (name.x - 3..name.x + name.w + 6).contains(&x)
                    && (name.y - 3..name.y + name.h + 6).contains(&y),
                "{view}: ({x}, {y}) differs from the HUD's own overlay, outside {name:?}"
            );
        }
        assert!(changed > 100, "{view}: {changed} pixels hold the text");
    }
}

#[test]
fn every_item_is_drawn_in_the_cue_and_no_two_look_alike() {
    with_gpu(|gpu| {
        let bare = draw(gpu, &item_get_without_the_cue(), SIZE);
        let mut pictures = Vec::new();
        for shape in ItemShape::ALL {
            let mut frame = item_get_without_the_cue();
            frame.actors.cue = Some(cue_of(shape));
            let image = draw(gpu, &frame, SIZE);
            save(&format!("item-cue-{shape:?}.png"), &image);
            let held = spread(&bare, &image).unwrap_or_else(|| panic!("{shape:?} is drawn"));
            eprintln!(
                "measured: the held {shape:?} covers {} pixels, its middle at {:?}",
                held.count, held.centre
            );
            assert!(held.count > 3000, "{shape:?}: {} pixels", held.count);
            assert!(
                (held.centre.0 - 0.5).abs() < 0.1 && (0.3..0.55).contains(&held.centre.1),
                "{shape:?}: its middle is at {:?}",
                held.centre
            );
            pictures.push(image);
        }
        for (a, first) in pictures.iter().enumerate() {
            for (b, second) in pictures.iter().enumerate().skip(a + 1) {
                assert_ne!(
                    first.rgba,
                    second.rgba,
                    "{:?} and {:?}",
                    ItemShape::ALL[a],
                    ItemShape::ALL[b]
                );
            }
        }
    });
}

/// The held item is sized by the window's shape: in a narrow one it is held farther off, so that
/// it is whole inside the picture at every turn of its slow turn.
#[test]
fn a_held_item_is_whole_inside_a_narrow_window_and_a_wide_one() {
    with_gpu(|gpu| {
        for size in [(450, 1000), (1000, 450), (1600, 400), (960, 540)] {
            let bare = draw(gpu, &item_get_without_the_cue(), size);
            for shape in ItemShape::ALL {
                for degrees in [0.0_f32, 50.0, 100.0, 150.0] {
                    let mut frame = item_get_without_the_cue();
                    frame.actors.cue = Some(CueDraw {
                        turn: degrees.to_radians(),
                        ..cue_of(shape)
                    });
                    let held = spread(&bare, &draw(gpu, &frame, size))
                        .unwrap_or_else(|| panic!("{shape:?} at {size:?} is drawn"));
                    let (columns, rows) = ((held.left, held.right), (held.top, held.bottom));
                    assert!(
                        held.count > 200
                            && columns.0 > 0
                            && columns.1 + 1 < size.0 as usize
                            && rows.0 > 0
                            && rows.1 + 1 < size.1 as usize,
                        "{shape:?} turned {degrees} degrees in {size:?}: {} pixels, columns {} to \
                         {}, rows {} to {}",
                        held.count,
                        columns.0,
                        columns.1,
                        rows.0,
                        rows.1
                    );
                }
            }
        }
    });
}

#[test]
fn the_cue_turns_the_item_and_floats_it_in() {
    with_gpu(|gpu| {
        let frame_at = |float: f32, turn: f32| {
            let mut frame = item_get_without_the_cue();
            frame.actors.cue = Some(CueDraw {
                float,
                turn,
                ..cue_of(ItemShape::Hatchet)
            });
            draw(gpu, &frame, SIZE)
        };
        let bare = draw(gpu, &item_get_without_the_cue(), SIZE);
        let held = frame_at(1.0, 0.0);
        let turned = frame_at(1.0, 60.0_f32.to_radians());
        assert_ne!(held.rgba, turned.rgba, "the item turns");
        // The same pose is the same picture, and where it lay it is drawn at its place, low in the
        // picture, not at the middle.
        assert_eq!(held.rgba, frame_at(1.0, 0.0).rgba);
        let lying = spread(&bare, &frame_at(0.0, 0.0)).expect("it is drawn where it lay");
        let floating = spread(&bare, &frame_at(0.5, 0.0)).expect("it is drawn on its way");
        let middle = spread(&bare, &held).expect("it is drawn when held");
        assert!(
            lying.centre.1 > floating.centre.1 && floating.centre.1 > middle.centre.1,
            "it rises: {} then {} then {} of the height",
            lying.centre.1,
            floating.centre.1,
            middle.centre.1
        );
    });
}

/// At the end of the cue the item flies into the player's stomach: down and out of the picture's
/// bottom edge, getting small, and never across the middle of the picture where the face is.
#[test]
fn the_cue_flies_the_item_down_out_of_the_pictures_bottom_edge() {
    with_gpu(|gpu| {
        let bare = draw(gpu, &item_get_without_the_cue(), SIZE);
        let frame_at = |stow: f32| {
            let mut frame = item_get_without_the_cue();
            frame.actors.cue = Some(CueDraw {
                stow,
                ..cue_of(ItemShape::Hatchet)
            });
            draw(gpu, &frame, SIZE)
        };
        let held = spread(&bare, &frame_at(0.0)).expect("it is drawn when held");
        let mut last = held.centre.1;
        for stow in [0.4, 0.6, 0.8] {
            let image = frame_at(stow);
            save(&format!("item-stow-{stow}.png"), &image);
            let now = spread(&bare, &image).unwrap_or_else(|| panic!("drawn at {stow}"));
            assert!(
                now.centre.1 > last,
                "it goes down: {last} then {} of the height at {stow}",
                now.centre.1
            );
            assert!(
                (now.centre.0 - 0.5).abs() < 0.15,
                "it stays in the middle across: {} of the width at {stow}",
                now.centre.0
            );
            last = now.centre.1;
            if stow == 0.8 {
                assert!(
                    now.bottom + 2 >= SIZE.1 as usize,
                    "by four fifths of the flight it is going out by the bottom edge: its lowest \
                     row is {} of {}",
                    now.bottom,
                    SIZE.1
                );
            }
        }
        assert!(
            spread(&bare, &frame_at(1.0)).is_none(),
            "at the end of the flight it is out of the picture"
        );
    });
}

/// The cue's item has the view-model's own depth, so the ground at the eye never cuts it.
#[test]
fn the_cue_item_is_not_clipped_by_the_ground_close_to_the_eye() {
    with_gpu(|gpu| {
        let frame = scripted_frame("item-get", LINES, 0.0, None);
        let bare = item_get_without_the_cue();
        let shown = spread(&draw(gpu, &bare, SIZE), &draw(gpu, &frame, SIZE))
            .expect("drawn")
            .count;
        let ground = shared_scene()
            .world
            .terrain
            .height(frame.camera.eye.x, frame.camera.eye.z);
        let (mut low, mut low_bare) = (frame.clone(), bare.clone());
        for each in [&mut low, &mut low_bare] {
            each.camera.eye.y = ground + 0.25;
            each.camera.pitch = -60.0_f32.to_radians();
        }
        let seen = spread(&draw(gpu, &low_bare, SIZE), &draw(gpu, &low, SIZE))
            .expect("drawn")
            .count;
        assert!(
            seen * 10 >= shown * 9,
            "{seen} pixels of the item at the ground, {shown} in the open"
        );
    });
}

/// The hatchet's place and a camera that looks down at it from where `item-get` stands.
fn hatchet_camera() -> Camera {
    Camera {
        pitch: -0.5,
        ..view_camera("item-get")
    }
}

#[test]
fn a_lying_item_is_drawn_where_it_lies_and_not_drawn_once_it_is_taken() {
    use kf5::actors::frame_of;
    use kf5::game::items::Loadout;
    use kf5::game::{Game, Input};
    use kf5::input::{Action, Actions};
    use kf5::world::markers::Placement;
    with_gpu(|gpu| {
        let world = &shared_scene().world;
        let camera = hatchet_camera();
        let mut game = Game::placed(
            world,
            Placement {
                position: world.terrain.ground(camera.eye.x, camera.eye.z),
                yaw: camera.yaw,
            },
            world.markers.start,
            Loadout::default(),
        );
        game.look(0.0, camera.pitch);
        let lying = frame_of(&game, LINES, 1.0, 0.0);
        let hatchet = *lying
            .actors
            .items
            .iter()
            .find(|item| item.shape == ItemShape::Hatchet)
            .expect("the hatchet lies in the world");
        let mut bare = lying.clone();
        bare.actors.items.clear();
        let (with, without) = (draw(gpu, &lying, SIZE), draw(gpu, &bare, SIZE));
        save("item-lying-hatchet.png", &with);
        // It is drawn on its place, as a thing about the height of a haft.
        let shown = spread(&without, &with).expect("the hatchet is drawn");
        let (foot_x, foot_y) = screen_of(&lying.camera, hatchet.position).expect("in view");
        eprintln!(
            "measured: the lying hatchet covers {} pixels, its middle at {:?}, rows {} to {}, \
             its foot at ({foot_x}, {foot_y})",
            shown.count, shown.centre, shown.top, shown.bottom
        );
        assert!(shown.count > 60, "{} pixels", shown.count);
        assert!(
            (shown.centre.0 * SIZE.0 as f32 - foot_x as f32).abs() < 40.0,
            "its middle is {} of the width, its foot is at column {foot_x}",
            shown.centre.0
        );
        assert!(
            shown.bottom.abs_diff(foot_y) <= 12 && shown.bottom - shown.top > 50,
            "rows {} to {}, its foot is at row {foot_y}",
            shown.top,
            shown.bottom
        );

        // The action key takes it: after the cue it is in the pack, and is drawn no more.
        let mut press = Actions::default();
        press.insert(Action::Act);
        game.update(
            world,
            &Input {
                held: press,
                pressed: press,
            },
        );
        for _ in 0..220 {
            game.update(world, &Input::default());
        }
        let taken = frame_of(&game, LINES, 1.0, 0.0);
        assert!(taken.actors.cue.is_none(), "the cue is over");
        assert!(
            taken
                .actors
                .items
                .iter()
                .all(|item| item.shape != ItemShape::Hatchet),
            "the hatchet no longer lies"
        );
        assert_eq!(taken.camera, lying.camera, "the player stood still");
        assert_eq!(draw(gpu, &taken, SIZE).rgba, without.rgba);
    });
}

/// The lying item of the level that is `kind`, as the game gives it to the renderer.
fn lying_item(kind: ItemKind) -> ItemDraw {
    let spawn = shared_scene()
        .world
        .markers
        .items
        .iter()
        .find(|item| item.kind == kind)
        .expect("the level has the item");
    item_draw(spawn)
}

/// The camera of a player on the path `back` metres before the nearest point of the path to
/// `target`, the eye at the usual height, looking at `target` with `pitch`.
fn camera_on_the_path(target: Vec3, back: f32, pitch: f32) -> Camera {
    let world = &shared_scene().world;
    let at = world
        .path
        .at(world.path.project(target.x, target.z).s - back);
    let eye = world.terrain.ground(at.position.x, at.position.y) + Vec3::Y * 1.6;
    Camera {
        eye,
        yaw: kf5::art::trig::yaw_of(Vec2::new(target.x - eye.x, target.z - eye.z)),
        pitch,
    }
}

/// How the pixels that `item` changes in a picture from `camera` compare with the ground round
/// them: their mean luminance, the mean luminance of the ring of 16 pixels round their box that
/// the item leaves as it is, how many pixels the item changes and how many of those have a channel
/// at 255. The picture with the item is saved as `item-lit-{name}.png`.
fn against_the_ground(
    gpu: &Gpu,
    name: &str,
    camera: Camera,
    item: ItemDraw,
) -> (f32, f32, usize, usize) {
    let bare = Frame::new(camera, LINES);
    let mut lying = bare.clone();
    lying.actors.items = vec![item];
    let (with, without) = (draw(gpu, &lying, SIZE), draw(gpu, &bare, SIZE));
    save(&format!("item-lit-{name}.png"), &with);
    let differs = |x: usize, y: usize| with.pixel(x, y) != without.pixel(x, y);
    let mut box_ = (usize::MAX, usize::MAX, 0, 0);
    let (mut sum, mut count, mut blown) = (0.0, 0, 0);
    for y in 0..with.height {
        for x in 0..with.width {
            if differs(x, y) {
                sum += f64::from(with.luminance(x, y));
                count += 1;
                blown += usize::from(with.pixel(x, y)[..3].contains(&255));
                box_ = (box_.0.min(x), box_.1.min(y), box_.2.max(x), box_.3.max(y));
            }
        }
    }
    assert!(count > 0, "the item is drawn");
    let (x0, y0) = (box_.0.saturating_sub(16), box_.1.saturating_sub(16));
    let (x1, y1) = (
        (box_.2 + 16).min(with.width - 1),
        (box_.3 + 16).min(with.height - 1),
    );
    let (mut ring_sum, mut ring_count) = (0.0, 0);
    for y in y0..=y1 {
        for x in x0..=x1 {
            if !differs(x, y) {
                ring_sum += f64::from(without.luminance(x, y));
                ring_count += 1;
            }
        }
    }
    (
        (sum / count as f64) as f32,
        (ring_sum / f64::from(ring_count)) as f32,
        count,
        blown,
    )
}

#[test]
fn a_lying_item_reads_against_the_ground_by_its_brightness_in_the_ravine_and_glows_nowhere() {
    with_gpu(|gpu| {
        let world = &shared_scene().world;
        let hatchet = lying_item(ItemKind::RustedHatchet);
        // The ravine's herb is the one nearer the start of the path.
        let ravine_herb = world
            .markers
            .items
            .iter()
            .filter(|item| item.kind == ItemKind::HealingHerb)
            .min_by(|a, b| {
                let s = |item: &ItemSpawn| world.path.project(item.position.x, item.position.z).s;
                s(a).total_cmp(&s(b))
            })
            .map(item_draw)
            .expect("the level has herbs");
        let maul = lying_item(ItemKind::GraveMaul);
        let cases = [
            (
                "hatchet-1.7m",
                "hatchet from 1.7 m",
                hatchet_camera(),
                hatchet,
                true,
            ),
            (
                "hatchet-8m",
                "hatchet from 8 m down the path",
                camera_on_the_path(hatchet.position, 8.0, -0.08),
                hatchet,
                true,
            ),
            (
                "ravine-herb-3m",
                "ravine herb from 3 m",
                camera_on_the_path(ravine_herb.position, 3.0, -0.15),
                ravine_herb,
                true,
            ),
            (
                "forest-maul-3m",
                "forest maul from 3 m",
                camera_on_the_path(maul.position, 3.0, -0.12),
                maul,
                false,
            ),
        ];
        for (name, label, camera, item, lifted) in cases {
            let (mean, round, count, blown) = against_the_ground(gpu, name, camera, item);
            eprintln!(
                "measured: {label}: {count} pixels, luminance {mean:.1} against {round:.1} round \
                 them, {blown} blown"
            );
            // In the ravine it stands out from the ground by its brightness and not by its hue alone
            // (the ravine's own light left the hatchet at 1.03 times the ground's). The forest's
            // items keep the forest's own light, which the user judged enough: on lit ground the
            // maul reads by its hue (45.2 against 47.5), and in a tree's shadow by its brightness
            // too. Nowhere does an item glow.
            if lifted {
                assert!(mean >= round * 1.3, "{label}: {mean:.1} against {round:.1}");
            }
            assert!(mean <= round * 2.0, "{label}: {mean:.1} against {round:.1}");
            assert_eq!(blown, 0, "{label}: pixels at full white");
        }
    });
}

#[test]
fn the_cue_starts_in_the_light_of_the_lying_item_with_no_jump_and_ends_in_the_held_ones() {
    with_gpu(|gpu| {
        let ravine = view_camera("item-get");
        let maul = lying_item(ItemKind::GraveMaul);
        let cases = [
            (
                "hatchet in the ravine",
                ravine,
                lying_item(ItemKind::RustedHatchet),
            ),
            (
                "maul in the forest",
                camera_on_the_path(maul.position, 2.5, -0.5),
                maul,
            ),
        ];
        for (label, camera, item) in cases {
            let bare = Frame::new(camera, LINES);
            let cue_at = |float: f32| {
                let mut frame = bare.clone();
                frame.actors.cue = Some(CueDraw {
                    item,
                    float,
                    turn: 0.0,
                    stow: 0.0,
                });
                draw(gpu, &frame, SIZE)
            };
            let mut lying = bare.clone();
            lying.actors.items = vec![item];
            let (lying, bare, start) =
                (draw(gpu, &lying, SIZE), draw(gpu, &bare, SIZE), cue_at(0.0));
            let mean_of = |image: &Image| {
                let (mut sum, mut count) = (0.0, 0);
                for y in 0..image.height {
                    for x in 0..image.width {
                        if image.pixel(x, y) != bare.pixel(x, y) {
                            sum += f64::from(image.luminance(x, y));
                            count += 1;
                        }
                    }
                }
                (sum / f64::from(count.max(1))) as f32
            };
            // The item of the cue at float 0 is the lying item, drawn by the other pass: the same
            // pixels but at its edges, where the world's ground hid a little of it, and the same
            // light, so that taking it shows no jump.
            let (lit_lying, lit_start) = (mean_of(&lying), mean_of(&start));
            let loose = (0..lying.width * lying.height)
                .filter(|&k| {
                    let (a, b) = (lying.pixels()[k], start.pixels()[k]);
                    (0..3).any(|c| a[c].abs_diff(b[c]) > 8)
                })
                .count();
            let drawn = (0..lying.width * lying.height)
                .filter(|&k| lying.pixels()[k] != bare.pixels()[k])
                .count();
            eprintln!(
                "measured: {label}: lying {lit_lying:.1}, cue at float 0 {lit_start:.1}, \
                 {loose} of {drawn} pixels differ by over 8 levels"
            );
            assert!(
                (lit_lying - lit_start).abs() < 1.5,
                "{label}: lying {lit_lying:.1}, cue at float 0 {lit_start:.1}"
            );
            assert!(loose * 10 <= drawn, "{label}: {loose} of {drawn} pixels");
            // From there the light rises with the float, with no step, and ends over where it began.
            let mut before = lit_start;
            for step in 1..=20 {
                let now = mean_of(&cue_at(step as f32 / 20.0));
                assert!(
                    now > before - 1.5 && now < before + 7.0,
                    "{label}: {before:.1} then {now:.1} at {step} twentieths"
                );
                before = now;
            }
            assert!(
                before > lit_start * 1.2,
                "{label}: {lit_start:.1} to {before:.1}"
            );
        }
    });
}

#[test]
fn items_behind_the_camera_change_nothing() {
    with_gpu(|gpu| {
        let plain = draw_view(gpu, "forest-clearing", 0.7);
        let mut behind = Frame::new(view_camera("forest-clearing"), LINES);
        behind.time = 0.7;
        let ahead = kf5::art::trig::forward_of(behind.camera.yaw);
        behind.actors.items = ItemShape::ALL
            .iter()
            .enumerate()
            .map(|(k, &shape)| ItemDraw {
                shape,
                position: behind.camera.eye - Vec3::new(ahead.x, 1.6, ahead.y) * (3.0 + k as f32),
                yaw: k as f32,
                leaning: false,
            })
            .collect();
        assert_eq!(draw(gpu, &behind, SIZE).rgba, plain.rgba);
    });
}

// ---- The lamps' shadows ------------------------------------------------------------------------

/// The size the places of the lamps are drawn at: big enough to see a dot or a stripe.
const PLACE: (u32, u32) = (2560, 1440);

/// The prop of `kind`: the first of it, in the order of the path.
fn prop_of(kind: PropKind) -> Prop {
    *shared_scene()
        .world
        .props
        .iter()
        .find(|prop| prop.kind == kind)
        .expect("the level has it")
}

/// The point `up` metres over the ground at `plan`.
fn above(plan: Vec2, up: f32) -> Vec3 {
    shared_scene().world.terrain.ground(plan.x, plan.y) + Vec3::Y * up
}

/// A camera at `eye` that looks at `target`.
fn looking(eye: Vec3, target: Vec3) -> Camera {
    let to = target - eye;
    let flat = Vec2::new(to.x, to.z);
    Camera {
        eye,
        yaw: yaw_of(flat),
        pitch: to.y.atan2(flat.length()),
    }
}

/// The places a lamp's shadow shows that no view of `--screenshot` frames: the doorway, the
/// stranger's fire and rock, the ground behind the rock and the gate's torches.
fn lamp_places() -> [(&'static str, Camera); 4] {
    let world = &shared_scene().world;
    let door = prop_of(PropKind::RavineDoorway);
    let front = forward_of(door.yaw);
    let mouth = door.plan() + front * DOORWAY_HALF.y;
    let (rock, fire) = (prop_of(PropKind::StrangerRock), prop_of(PropKind::Campfire));
    let behind = (rock.plan() - fire.plan()).normalize();
    let gate = world.path.at(GATE_S);
    let torches: Vec<Vec2> = world
        .props
        .iter()
        .filter(|prop| prop.kind == PropKind::Torch)
        .skip(2)
        .map(Prop::plan)
        .collect();
    let between = (torches[0] + torches[1]) * 0.5;
    [
        (
            "doorway",
            looking(
                above(mouth + front * 6.0 - right_of(front) * 1.0, 1.6),
                above(mouth, 1.8),
            ),
        ),
        (
            "fire",
            looking(
                above(world.path.at(STRANGER_S - 8.0).position, 1.6),
                above((rock.plan() + fire.plan()) * 0.5, 0.5),
            ),
        ),
        (
            "behind-the-rock",
            looking(
                above(world.path.at(STRANGER_S + 4.0).offset(1.0), 2.4),
                above(rock.plan() + behind * 1.2, 0.2),
            ),
        ),
        (
            "gate",
            looking(
                above(between - gate.forward * 6.0, 1.6),
                above(between, 1.6),
            ),
        ),
    ]
}

#[test]
fn the_places_of_the_lamps_are_drawn_to_look_at() {
    with_gpu(|gpu| {
        for (name, camera) in lamp_places() {
            let picture = draw(gpu, &Frame::new(camera, PLACE.1), PLACE);
            save(&format!("lamps-{name}.png"), &picture);
            assert!(picture.distinct_colours() > 1000, "{name}");
        }
    });
}

// Two measures, both taken clear of flames, halos, sparks and sky. A pixel of still stone gets a
// lamp's light when it differs between two times of the clock, since only the flicker changes it.
// Its kept share is its brightness over that of the same pixel of the same frame drawn with lamps
// that cast no shadows, so that the texture does not count.

/// The shared level with lamps that cast no shadows.
fn open_scene() -> &'static Scene {
    static SCENE: OnceLock<Scene> = OnceLock::new();
    SCENE.get_or_init(|| {
        let mut scene = shared_scene().clone();
        scene.world.lights = scene.world.lights.without_shadows();
        scene
    })
}

fn draw_of(gpu: &Gpu, scene: &Scene, frame: &Frame) -> Image {
    let pixels = render_image(gpu, scene, frame, SIZE, None).expect("drawn");
    Image::new(SIZE, pixels)
}

/// `frame` of `scene` at two moments between which every flame's strength changes.
fn twice(gpu: &Gpu, scene: &Scene, frame: &Frame) -> (Image, Image) {
    let later = Frame {
        time: 0.45,
        ..frame.clone()
    };
    (draw_of(gpu, scene, frame), draw_of(gpu, scene, &later))
}

/// The share of its brightness without shadows that the pixel at `(x, y)` keeps.
fn kept(shadowed: &Image, open: &Image, x: usize, y: usize) -> f32 {
    shadowed.luminance(x, y) / open.luminance(x, y).max(1.0)
}

/// A frame at time 0 seen straight down from `height` metres over `point`.
fn from_above(point: Vec3, height: f32) -> Frame {
    let eye = point + Vec3::Y * height;
    let camera = Camera {
        eye,
        yaw: 0.0,
        pitch: -1.55,
    };
    Frame::new(camera, LINES)
}

/// A point of the doorway's own frame: `across` to the right of the way it faces, `up` over its
/// foot and `out` along that way, from the middle of its box.
fn doorway_at(across: f32, up: f32, out: f32) -> Vec3 {
    let door = prop_of(PropKind::RavineDoorway);
    let front = forward_of(door.yaw);
    let plan = front * out + right_of(front) * across;
    door.position + Vec3::new(plan.x, up, plan.y)
}

/// Where the doorway's torches stand in that frame: how far to each side, and how far out.
fn doorway_torch() -> (f32, f32) {
    let door = prop_of(PropKind::RavineDoorway);
    let front = forward_of(door.yaw);
    let torch = prop_of(PropKind::Torch).position - door.position;
    let flat = Vec2::new(torch.x, torch.z);
    (flat.dot(right_of(front)).abs(), flat.dot(front))
}

#[test]
fn a_torchs_light_does_not_pass_through_the_doorways_wall_to_the_cliff_beside_it() {
    with_gpu(|gpu| {
        // The cliff beside the outer side of the left wall, just past the wall's end, seen from
        // above and before it.
        let point = doorway_at(-4.85, 0.0, DOORWAY_HALF.y + 0.45);
        let front = forward_of(prop_of(PropKind::RavineDoorway).yaw);
        let eye = point + Vec3::new(front.x, 0.0, front.y) * 1.2 + Vec3::Y * 2.0;
        let frame = Frame::new(looking(eye, point), LINES);
        let (from, to) = ((290, 60), (360, 190));
        let (open, open_later) = twice(gpu, open_scene(), &frame);
        let through = changed(&open, &open_later, from, to);
        assert!(through > 300, "only {through} pixels face the torch at all");
        let (shadowed, later) = twice(gpu, shared_scene(), &frame);
        save("lamps-wall.png", &shadowed);
        let lit = changed(&shadowed, &later, from, to);
        assert_eq!(lit, 0, "pixels lit through the wall");
    });
}

#[test]
fn the_strangers_rock_keeps_the_fires_light_off_the_ground_behind_it() {
    with_gpu(|gpu| {
        let (rock, fire) = (prop_of(PropKind::StrangerRock), prop_of(PropKind::Campfire));
        let to_rock = rock.plan() - fire.plan();
        let distance = to_rock.length() + 1.7;
        let path = shared_scene().world.path.at(STRANGER_S);
        let (from, to) = ((460, 250), (500, 290));
        for (name, toward, shaded) in [
            ("behind the rock", to_rock.normalize(), true),
            ("on the open side", -path.right(), false),
        ] {
            let point = above(fire.plan() + toward * distance, 0.0);
            let eye = point + Vec3::new(toward.x, 0.0, toward.y) * 1.0 + Vec3::Y * 2.5;
            let frame = Frame::new(looking(eye, point), LINES);
            let (open, open_later) = twice(gpu, open_scene(), &frame);
            let near = changed(&open, &open_later, from, to);
            assert!(near > 300, "{name}: the fire reaches only {near} pixels");
            let (shadowed, later) = twice(gpu, shared_scene(), &frame);
            let lit = changed(&shadowed, &later, from, to);
            if shaded {
                assert_eq!(lit, 0, "{name}: pixels lit through the rock");
            } else {
                assert!(lit > 300, "{name}: only {lit} pixels are lit");
            }
        }
    });
}

#[test]
fn a_lamps_own_stand_and_the_floors_bumps_throw_no_shadow_across_what_it_lights() {
    with_gpu(|gpu| {
        let fire = prop_of(PropKind::Campfire);
        let path = shared_scene().world.path.at(STRANGER_S);
        // The open side of the fire: toward the path, clear of the rock and the cliff.
        let open_side = -path.right();
        let torch = prop_of(PropKind::Torch);
        // The side of the torch away from the wall it stands by: toward the doorway's middle.
        let door = prop_of(PropKind::RavineDoorway);
        let across = right_of(forward_of(door.yaw));
        let from_wall = -across * (torch.plan() - door.plan()).dot(across).signum();
        for (name, foot, height, radius, middle, half_arc) in [
            ("the fire at 0.8 m", fire.plan(), 6.0, 0.8, open_side, 70.0),
            ("the fire at 3 m", fire.plan(), 6.0, 3.0, open_side, 60.0),
            ("a torch at 0.8 m", torch.plan(), 4.5, 0.8, from_wall, 90.0),
        ] {
            let frame = from_above(above(foot, 0.0), height);
            let (shadowed, open) = (
                draw_of(gpu, shared_scene(), &frame),
                draw_of(gpu, open_scene(), &frame),
            );
            let dark = draw_of(gpu, dark_scene(), &frame);
            let slug = name.replace(' ', "-");
            save(&format!("lamps-ring-{slug}.png"), &shadowed);
            let mut least = (f32::MAX, 0.0);
            let mut step = -half_arc;
            while step <= half_arc {
                let (sin, cos) = f32::to_radians(step).sin_cos();
                let toward = middle * cos + middle.perp() * sin;
                let point = above(foot + toward * radius, 0.0);
                let (x, y) = screen_of(&frame.camera, point).expect("in the picture");
                assert_ne!(
                    open.pixel(x, y),
                    dark.pixel(x, y),
                    "{name}: no light to lose at {step} degrees"
                );
                let share = kept(&shadowed, &open, x, y);
                if share < least.0 {
                    least = (share, step);
                }
                step += 0.5;
            }
            assert!(
                least.0 >= 0.9,
                "{name}: the ground keeps only {} of its light at {} degrees",
                least.0,
                least.1
            );
        }
    });
}

#[test]
fn a_wall_that_faces_a_torch_is_as_bright_as_without_shadows() {
    with_gpu(|gpu| {
        let inner = DOORWAY_HALF.x - LINING_THICK;
        let (_, torch_out) = doorway_torch();
        // Beside the right torch, a metre toward the door from it and above its flame.
        let point = doorway_at(inner, 2.3, torch_out - 1.0);
        let eye = doorway_at(-0.5, 1.8, torch_out - 1.0);
        let frame = Frame::new(looking(eye, point), LINES);
        let shadowed = draw_of(gpu, shared_scene(), &frame);
        let open = draw_of(gpu, open_scene(), &frame);
        save("lamps-inner-wall.png", &shadowed);
        let inside: Vec<(usize, usize)> = (220..320)
            .flat_map(|y| (430..530).map(move |x| (x, y)))
            .collect();
        let dark = draw_of(gpu, dark_scene(), &frame);
        let unlit = inside
            .iter()
            .filter(|&&(x, y)| open.pixel(x, y) == dark.pixel(x, y))
            .count();
        assert_eq!(unlit, 0, "pixels of the box that the torch does not light");
        let least = inside
            .into_iter()
            .map(|(x, y)| kept(&shadowed, &open, x, y))
            .fold(f32::MAX, f32::min);
        assert!(least >= 0.97, "a pixel keeps only {least} of its light");
    });
}

/// The shared level with the stranger's shadow far from the lamps, so that his rock throws its own
/// alone: the light comes between his boots and the rock.
fn rock_scene() -> &'static Scene {
    static SCENE: OnceLock<Scene> = OnceLock::new();
    SCENE.get_or_init(|| {
        let mut scene = shared_scene().clone();
        scene.world.markers.stranger.position.y += 500.0;
        scene
    })
}

/// The kept share of the ground along a line across the edge of the rock's shadow, `radius`
/// metres from the fire, from the open side into the shadow, a value for each pixel of the line,
/// with the length of ground a pixel covers.
fn across_the_edge(gpu: &Gpu, radius: f32) -> (Vec<f32>, f32) {
    let (rock, fire) = (prop_of(PropKind::StrangerRock), prop_of(PropKind::Campfire));
    let path = shared_scene().world.path.at(STRANGER_S);
    let to_rock = (rock.plan() - fire.plan()).normalize();
    // The side of the shadow toward the path, where the ground is flat.
    let side = if to_rock.perp().dot(path.right()) < 0.0 {
        to_rock.perp()
    } else {
        -to_rock.perp()
    };
    let turned = |degrees: f32| {
        let (sin, cos) = degrees.to_radians().sin_cos();
        to_rock * cos + side * sin
    };
    // The edge of a disc of the rock's footprint seen from the fire.
    let half = (1.1 / rock.plan().distance(fire.plan()))
        .asin()
        .to_degrees();
    let middle = fire.plan() + turned(half) * radius;
    let outward = turned(half + 90.0);
    let frame = from_above(above(middle, 0.0), 3.0);
    let shadowed = draw_of(gpu, rock_scene(), &frame);
    let open = draw_of(gpu, open_scene(), &frame);
    save(&format!("lamps-edge-{radius}.png"), &shadowed);
    let at = |along: f32| {
        screen_of(&frame.camera, above(middle + outward * along, 0.0)).expect("in the picture")
    };
    let (lit, dark) = (at(0.8), at(-0.8));
    let step = Vec2::new(dark.0 as f32 - lit.0 as f32, dark.1 as f32 - lit.1 as f32);
    let pixels = step.length() as usize;
    // Each value is the mean of a short row along the edge, so that rounding to whole levels of
    // the dark ground does not show as a rise.
    let row = step.normalize().perp();
    let values = (0..=pixels)
        .map(|k| {
            let centre = Vec2::new(lit.0 as f32, lit.1 as f32) + step * (k as f32 / pixels as f32);
            (-4..=4)
                .map(|offset| {
                    let at = centre + row * offset as f32;
                    kept(&shadowed, &open, at.x as usize, at.y as usize)
                })
                .sum::<f32>()
                / 9.0
        })
        .collect();
    (values, 1.6 / pixels as f32)
}

#[test]
fn the_edge_of_the_rocks_shadow_is_soft_and_wider_farther_from_the_fire() {
    with_gpu(|gpu| {
        let widths: Vec<f32> = [3.4, 5.0]
            .into_iter()
            .map(|radius| {
                let (values, metres) = across_the_edge(gpu, radius);
                let dark = values.iter().copied().fold(f32::MAX, f32::min);
                assert!(dark < 0.9, "at {radius} m no shadow: {dark}");
                let fall = 1.0 - dark;
                let first = values
                    .iter()
                    .position(|&v| v < 1.0 - 0.1 * fall)
                    .expect("the light falls");
                let last = first
                    + values[first..]
                        .iter()
                        .position(|&v| v < dark + 0.1 * fall)
                        .expect("it reaches the shadow");
                assert!(
                    last - first >= 4,
                    "at {radius} m the edge is {} pixels",
                    last - first
                );
                let mut lowest = f32::MAX;
                for &value in &values[..=last] {
                    assert!(
                        value <= lowest + 0.03,
                        "at {radius} m the light rises from {lowest} to {value}: {values:?}"
                    );
                    lowest = lowest.min(value);
                }
                (last - first) as f32 * metres
            })
            .collect();
        assert!(widths[1] > 1.3 * widths[0], "{widths:?} m");
    });
}

/// The pixels that `with` changes of `without`: those of what stands in the one and not in the
/// other.
fn pixels_of(with: &Image, without: &Image) -> Vec<(usize, usize)> {
    (0..with.height)
        .flat_map(|y| (0..with.width).map(move |x| (x, y)))
        .filter(|&(x, y)| with.pixel(x, y) != without.pixel(x, y))
        .collect()
}

/// The shared level with no lamps at all.
fn dark_scene() -> &'static Scene {
    static SCENE: OnceLock<Scene> = OnceLock::new();
    SCENE.get_or_init(|| {
        let mut scene = shared_scene().clone();
        scene.world.lights = Lights::build(&[]);
        scene
    })
}

/// How many of the pixels that `frame` draws and `bare` does not get a lamp's light, in `scene`:
/// those that are not as they are with no lamps at all. Two times of the clock would not tell,
/// since a monster moves with it.
fn lit_pixels(gpu: &Gpu, scene: &Scene, bare: &Frame, frame: &Frame) -> usize {
    let drawn = draw_of(gpu, scene, frame);
    let shape = pixels_of(&drawn, &draw_of(gpu, scene, bare));
    assert!(shape.len() > 1000, "only {} pixels drawn", shape.len());
    let dark = draw_of(gpu, dark_scene(), frame);
    shape
        .into_iter()
        .filter(|&(x, y)| drawn.pixel(x, y) != dark.pixel(x, y))
        .count()
}

/// A camera behind the doorway's left wall, level with its torch and `up` over the floor,
/// `across` from the doorway's middle, that looks at `target`.
fn behind_the_wall(across: f32, up: f32, target: Vec3) -> Camera {
    let (_, torch_out) = doorway_torch();
    looking(doorway_at(-across, up, torch_out), target)
}

#[test]
fn an_item_and_a_monster_behind_the_doorways_wall_get_no_torchlight() {
    with_gpu(|gpu| {
        let (_, torch_out) = doorway_torch();
        let item_at = doorway_at(-5.3, 0.8, torch_out);
        let worm_at = doorway_at(-5.9, 0.6, torch_out);
        for (name, target) in [("item", item_at), ("monster", worm_at)] {
            let camera = behind_the_wall(4.65, 1.6, target);
            let bare = Frame::new(camera, LINES);
            let mut frame = bare.clone();
            if name == "item" {
                frame.actors.items = vec![ItemDraw {
                    position: target,
                    ..lying_item(ItemKind::PaddedCoat)
                }];
            } else {
                frame.actors.creatures = vec![kf5::render::CreatureDraw {
                    position: target,
                    ..worm_draw(&camera, kf5::art::creatures::Act::Idle)
                }];
            }
            let open = lit_pixels(gpu, open_scene(), &bare, &frame);
            assert!(
                open > 100,
                "the {name}: the torch reaches only {open} pixels"
            );
            let lit = lit_pixels(gpu, shared_scene(), &bare, &frame);
            assert_eq!(lit, 0, "the {name}: pixels lit through the wall");
        }
    });
}

/// The middle of the stranger's chest, where he sits.
fn strangers_chest() -> Vec3 {
    let seat = shared_scene().world.markers.stranger;
    let ahead = forward_of(seat.yaw);
    seat.position + Vec3::new(ahead.x * 0.70, 0.85, ahead.y * 0.70)
}

#[test]
fn the_stranger_is_lit_by_his_fire_and_keeps_its_light_off_what_is_behind_him() {
    with_gpu(|gpu| {
        let fire = prop_of(PropKind::Campfire).position + Vec3::Y * 0.3;
        let chest = strangers_chest();
        let seated = scripted_frame("ravine-stranger", LINES, 0.0, None);
        let mut empty = seated.clone();
        empty.actors.stranger = None;
        let lit = lit_pixels(gpu, shared_scene(), &empty, &seated);
        assert!(lit > 1000, "the fire lights only {lit} of his pixels");

        // A coat held in the air behind him as the fire sees him, and one well over his head.
        for (name, over, shaded) in [("behind him", 0.0, true), ("over his head", 1.6, false)] {
            let at = fire + (chest + Vec3::Y * over - fire) * 1.35;
            let back = (chest - fire).normalize() * 1.6;
            let camera = looking(at + Vec3::new(back.x, 0.3, back.z), at);
            let bare = Frame::new(camera, LINES);
            let mut frame = bare.clone();
            frame.actors.items = vec![ItemDraw {
                position: at,
                ..lying_item(ItemKind::HideCap)
            }];
            let open = lit_pixels(gpu, open_scene(), &bare, &frame);
            assert!(open > 100, "{name}: the fire reaches only {open} pixels");
            let lit = lit_pixels(gpu, shared_scene(), &bare, &frame);
            assert_eq!(lit < open / 10, shaded, "{name}: {lit} of {open} are lit");
        }
    });
}

/// `bare` with each thing that can be held before the eye: the hatchet at rest in hand, and the
/// item of a pickup cue once it is held. Both reach a wall a step ahead.
fn held_things(bare: &Frame) -> [(&'static str, Frame); 2] {
    let mut weapon = bare.clone();
    weapon.actors.weapon = Some(WeaponDraw {
        kind: WeaponKind::Hatchet,
        pose: swing_pose(WeaponKind::Hatchet, SwingStage::Rest, 0.0, 0.0, 0.0),
    });
    let mut cue = bare.clone();
    cue.actors.cue = Some(cue_of(ItemShape::PaddedCoat));
    [("weapon", weapon), ("cue's item", cue)]
}

#[test]
fn what_is_held_gets_no_torchlight_when_the_eye_is_behind_the_doorways_wall() {
    with_gpu(|gpu| {
        let (_, torch_out) = doorway_torch();
        // Looking away from the wall, so that the torch is behind the eye and lights what faces it.
        let camera = behind_the_wall(5.0, 1.6, doorway_at(-7.0, 1.6, torch_out));
        let bare = Frame::new(camera, LINES);
        for (name, frame) in held_things(&bare) {
            let open = lit_pixels(gpu, open_scene(), &bare, &frame);
            assert!(
                open > 100,
                "the {name}: the torch reaches only {open} pixels"
            );
            let lit = lit_pixels(gpu, shared_scene(), &bare, &frame);
            assert_eq!(lit, 0, "the {name}: pixels lit through the wall");
        }
    });
}

#[test]
fn what_is_held_into_the_lit_wall_does_not_go_dark() {
    with_gpu(|gpu| {
        let (_, torch_out) = doorway_torch();
        // The player's radius from the left wall's inner face, facing it: the hatchet's head is in
        // the stone, and the cue's item beyond it.
        let inner = DOORWAY_HALF.x - LINING_THICK;
        let eye = doorway_at(-(inner - 0.35), 1.6, torch_out - 0.8);
        let target = doorway_at(-inner, 1.6, torch_out - 0.8);
        let bare = Frame::new(looking(eye, target), LINES);
        for (name, frame) in held_things(&bare) {
            let open = draw_of(gpu, open_scene(), &frame);
            let shadowed = draw_of(gpu, shared_scene(), &frame);
            save(&format!("lamps-{name}-in-the-wall.png"), &shadowed);
            let shape = pixels_of(&open, &draw_of(gpu, open_scene(), &bare));
            assert!(shape.len() > 1000, "only {} pixels drawn", shape.len());
            let least = shape
                .into_iter()
                .map(|(x, y)| kept(&shadowed, &open, x, y))
                .fold(f32::MAX, f32::min);
            assert!(least >= 0.9, "a pixel of the {name} keeps only {least}");
        }
    });
}

/// How much of the moss rock shows at each pixel of `frame`, from 0 to 1, or `None` where the
/// picture is not the ground: the picture with the moss painted white and the five other ground
/// textures black, measured between the one with all six black and the one with all six white, so
/// that neither the light nor the fog counts.
fn moss_shares(gpu: &Gpu, frame: &Frame) -> Vec<Option<f32>> {
    let painted = |white: &[TextureId]| {
        let mut scene = shared_scene().clone();
        for id in TextureId::ALL.iter().take(6) {
            let value = if white.contains(id) { 255 } else { 0 };
            for level in &mut scene.textures[id.layer() as usize] {
                for texel in level.rgba.as_chunks_mut::<4>().0 {
                    *texel = [value, value, value, 255];
                }
            }
        }
        let pixels = render_image(gpu, &scene, frame, SIZE, None).expect("drawn");
        Image::new(SIZE, pixels)
    };
    let (moss, none, all) = (
        painted(&[TextureId::MossRock]),
        painted(&[]),
        painted(&TextureId::ALL[..6]),
    );
    (0..none.height)
        .flat_map(|y| (0..none.width).map(move |x| (x, y)))
        .map(|(x, y)| {
            let (low, high) = (none.luminance(x, y), all.luminance(x, y));
            // The sky, the trees and the leaves show none of the six, so nothing changes there.
            (high - low > 20.0).then(|| (moss.luminance(x, y) - low) / (high - low))
        })
        .collect()
}

#[test]
fn the_edge_at_the_foot_of_a_bank_shows_no_row_of_teeth() {
    with_gpu(|gpu| {
        let camera = Camera {
            yaw: std::f32::consts::PI,
            ..view_camera("forest-clearing")
        };
        let shares = moss_shares(gpu, &Frame::new(camera, LINES));
        // The foot of the bank runs across these columns, the wall above it and the floor below.
        let (columns, rows) = (380..760, 200..400);
        let mut picture = Vec::new();
        for y in rows.clone() {
            for x in 0..SIZE.0 as usize {
                let share = shares[y * SIZE.0 as usize + x].map_or(0, |s| (s * 255.0) as u8);
                picture.extend([share, share, share, 255]);
            }
        }
        save(
            "bank-foot-shares.png",
            &Image::new((SIZE.0, rows.len() as u32), picture),
        );
        // A tooth's side is a crease: along a row the share bends all at once. Measured as the most
        // sharply bent hundredth of the pixels where the two textures mix.
        let mut bends: Vec<f32> = Vec::new();
        for y in rows {
            let share = |x: usize| shares[y * SIZE.0 as usize + x];
            for x in columns.clone() {
                if let (Some(a), Some(b), Some(c)) = (share(x - 2), share(x), share(x + 2))
                    && (0.05..0.95).contains(&b)
                {
                    bends.push((a - 2.0 * b + c).abs());
                }
            }
        }
        bends.sort_by(f32::total_cmp);
        assert!(bends.len() > 2000, "only {} pixels mix", bends.len());
        let sharp = bends[bends.len() * 99 / 100];
        eprintln!(
            "measured: {} pixels mix, the sharpest hundredth bends by {sharp}",
            bends.len()
        );
        // (Measured: 0.047; 0.112 with a mix smooth on the plan alone, 0.275 with one interpolated
        // over the triangles.)
        assert!(sharp < 0.08, "the edge has creases of {sharp}");
    });
}

/// A game whose player stands `metres` in front of monster `index` of the level and looks at it,
/// stepped with no key down until `seen` says so of that monster.
fn walker_moment(index: usize, metres: f32, seen: impl Fn(&MonsterView, f32) -> bool) -> Game {
    let world = &shared_scene().world;
    let spawn = &world.markers.monsters[index];
    let ahead = forward_of(spawn.yaw);
    let at = Vec2::new(spawn.post.x, spawn.post.z) + ahead * metres;
    let stand = Placement {
        position: world.terrain.ground(at.x, at.y),
        yaw: yaw_of(-ahead),
    };
    let mut game = Game::placed(world, stand, world.markers.start, Loadout::default());
    for _ in 0..900 {
        let view = game.monsters()[index];
        let apart = Vec2::new(view.position.x, view.position.z).distance(at);
        if seen(&view, apart) {
            return game;
        }
        game.update(world, &Input::default());
    }
    panic!("monster {index} from {metres} m: not seen in 900 steps");
}

/// The frame of the moment, and how many of its pixels the monsters are.
fn walker_picture(gpu: &Gpu, frame: Frame) -> (Image, usize) {
    let image = draw(gpu, &frame, SIZE);
    let mut empty = frame;
    empty.actors.creatures.clear();
    let shown = spread(&draw(gpu, &empty, SIZE), &image).map_or(0, |s| s.count);
    (image, shown)
}

#[test]
fn the_walkers_walk_and_strike_in_the_game() {
    // The level's husk that stands, its husk that walks a loop, and the warden.
    const HUSK: usize = 2;
    const LOOP_HUSK: usize = 3;
    const WARDEN: usize = 4;
    with_gpu(|gpu| {
        let striking = |from: f32| {
            move |view: &MonsterView, _: f32| {
                view.phase == MonsterPhase::Strike && view.elapsed >= from
            }
        };
        let walking = |within: f32| {
            move |view: &MonsterView, apart: f32| {
                view.phase == MonsterPhase::Alert && view.gait > 0.99 && apart < within
            }
        };
        let moments = [
            ("husk-standing", walker_moment(HUSK, 9.0, |_, _| true)),
            ("husk-walking", walker_moment(HUSK, 9.0, walking(4.5))),
            (
                "husk-winding-up",
                walker_moment(HUSK, 2.0, |view, _| {
                    view.phase == MonsterPhase::Windup && view.elapsed >= 0.7
                }),
            ),
            ("husk-striking", walker_moment(HUSK, 2.0, striking(0.2))),
            ("warden-walking", walker_moment(WARDEN, 10.0, walking(6.0))),
            (
                "warden-winding-up",
                walker_moment(WARDEN, 2.2, |view, _| {
                    view.phase == MonsterPhase::Windup && view.elapsed >= 1.0
                }),
            ),
            (
                "warden-smashing",
                walker_moment(WARDEN, 2.2, striking(0.25)),
            ),
            (
                "warden-sweeping",
                walker_moment(WARDEN, 2.9, striking(0.13)),
            ),
        ];
        let mut cells = Vec::new();
        for (name, game) in &moments {
            let (image, shown) = walker_picture(gpu, frame_of(game, LINES, 1.0, 0.0));
            assert!(shown > 500, "{name}: {shown} pixels of a monster");
            cells.push(image);
        }
        // The husk on its loop, seen from 6 m to its left as it walks.
        let world = &shared_scene().world;
        let mut game = Game::new(world, Start::Ravine, Loadout::default());
        for _ in 0..200 {
            game.update(world, &Input::default());
        }
        let husk = game.monsters()[LOOP_HUSK];
        assert_eq!(husk.phase, MonsterPhase::Sleeping);
        assert!(husk.gait > 0.99, "it walks: {}", husk.gait);
        let left = forward_of(husk.yaw - std::f32::consts::FRAC_PI_2) * 6.0;
        let eye = world
            .terrain
            .ground(husk.position.x + left.x, husk.position.z + left.y)
            + Vec3::Y * views::EYE_HEIGHT;
        let mut frame = frame_of(&game, LINES, 1.0, 0.0);
        frame.camera = Camera::from(views::View {
            name: "loop-husk",
            eye,
            yaw: yaw_of(-left),
            pitch: -0.1,
        });
        frame.actors.weapon = None;
        let (image, shown) = walker_picture(gpu, frame);
        assert!(shown > 500, "the husk on its loop: {shown} pixels");
        cells.push(image);
        save("walkers-in-game.png", &sheet(&cells, 3));
    });
}

/// The open gate shows a way into the dark where the shut one shows its slab: nothing of the slab
/// is left in the doorway, which is darker than the slab was, and the picture changes nowhere
/// outside it, and from inside the doorway nothing but the dark shows. The pictures are for the eye,
/// under `target/shots/gate-*.png`.
#[test]
fn the_slab_sinks_out_of_the_doorway_and_leaves_a_dark_way() {
    with_gpu(|gpu| {
        let gate = shared_scene().world.path.at(GATE_S);
        let camera = looking(
            above(gate.position - gate.forward * 8.0, 1.7),
            above(gate.position, 2.0),
        );
        let at = |sunk: f32| {
            let mut frame = Frame {
                time: 1.0,
                ..Frame::new(camera, LINES)
            };
            frame.actors.gate_sunk = sunk;
            draw(gpu, &frame, SIZE)
        };
        let (shut, half, open) = (at(0.0), at(0.5), at(1.0));
        save("gate-shut.png", &shut);
        save("gate-half.png", &half);
        save("gate-open.png", &open);
        let spot = |height: f32| {
            screen_of(&camera, above(gate.position, height)).expect("the doorway is in the picture")
        };
        let ((x, top), (_, bottom)) = (spot(3.0), spot(1.0));
        let mean = |image: &Image| {
            let pixels: Vec<f32> = (top..bottom)
                .flat_map(|y| (x - 40..x + 40).map(move |x| (x, y)))
                .map(|(x, y)| image.luminance(x, y))
                .collect();
            pixels.iter().sum::<f32>() / pixels.len() as f32
        };
        let (shut_mean, open_mean) = (mean(&shut), mean(&open));
        assert!(
            open_mean < 0.6 * shut_mean && open_mean < 25.0,
            "the doorway is {open_mean} open and {shut_mean} shut"
        );
        assert!(changed(&shut, &half, (x - 40, top), (x + 40, bottom)) > 500);
        // The left edge of the picture is wing and courtyard, far from the slab.
        assert_eq!(changed(&shut, &open, (0, 0), (x / 3, SIZE.1 as usize)), 0);
        // Where the ending's fade begins: inside the doorway, nothing but the dark way ahead.
        let at = shared_scene().world.markers.gate.trigger.centre;
        let inside = looking(above(at, 1.7), above(at + gate.forward * 4.0, 1.7));
        let mut frame = Frame {
            time: 1.0,
            ..Frame::new(inside, LINES)
        };
        frame.actors.gate_sunk = 1.0;
        let passage = draw(gpu, &frame, SIZE);
        save("gate-inside.png", &passage);
        let brightest = (0..SIZE.1 as usize)
            .flat_map(|y| (0..SIZE.0 as usize).map(move |x| (x, y)))
            .map(|(x, y)| passage.luminance(x, y))
            .fold(0.0, f32::max);
        assert!(brightest < 40.0, "a gap lets {brightest} into the passage");
    });
}
