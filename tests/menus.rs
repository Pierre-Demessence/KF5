//! Draws the title, the pause menu, the closing screen and the conversation in-process through the
//! library, as `--screenshot --menu title`, `--menu pause`, `--menu ending` and
//! `--view stranger --hud` do, and checks the pictures: that the forest under the title, the game under the menu and the stranger over what he
//! says are dimmed as `docs/design/gameplay.md` says, that the name and the prompt
//! read over it, that the closing screen's lines stand on black, that each screen draws only its
//! own boxes over the picture, and that the title
//! keeps its shape from 21:9 to 4:3. It also draws the prompts and the hints over three views, and
//! the waking as a sheet of six moments. The tests need a GPU adapter and skip, with a message, on a
//! machine that has none. The pictures go under `target/shots/`.

mod common;

use kf5::actors::{TITLE_DIM, frame_of, title_frame, title_view};
use kf5::app::PAUSE_DIM;
use kf5::game::story::{Hint, Prompt};
use kf5::game::tuning::TALK_LIGHT;
use kf5::game::{Game, Input, Start};
use kf5::headless::{Menu, Shot};
use kf5::menu::Row;
use kf5::pixels::{OVERLAY_LINES, Rect};
use kf5::render::{Frame, Gpu, OverlayImage, PictureSize, render_image};
use kf5::ui::hud::Hud;
use kf5::ui::menu::MenuState;
use kf5::ui::overlay::OverlayState;
use kf5::ui::title::TitleState;

use common::{Image, save, shared_scene, sheet, with_gpu};

const WIDE: (u32, u32) = (1280, 720);
const LINES: u32 = 540;
/// The seconds the title has been up in the pictures.
const TIME: f32 = 1.0;
/// How far round a box the screen's soft shadow and edges can reach, in pixels at 720 lines.
const MARGIN: i32 = 12;

fn shot(menu: Menu, size: (u32, u32)) -> Shot {
    Shot {
        menu: Some(menu),
        time: TIME,
        ..Shot::new(size, LINES, 1)
    }
}

/// The picture of `frame` under `overlay`, or under nothing.
fn picture(gpu: &Gpu, frame: &Frame, overlay: Option<&OverlayImage>, size: (u32, u32)) -> Image {
    let pixels = render_image(gpu, shared_scene(), frame, size, overlay).expect("drawn");
    Image::new(size, pixels)
}

/// The frame and the overlay `--screenshot --menu` draws, and the picture the frame makes alone.
fn drawn(gpu: &Gpu, menu: Menu, size: (u32, u32)) -> (Image, Image, Frame) {
    let shot = shot(menu, size);
    let frame = shot.frame(shared_scene()).expect("a frame");
    let overlay = shot
        .overlay(shared_scene())
        .expect("an overlay")
        .expect("a menu always has one");
    let with = picture(gpu, &frame, Some(&overlay), size);
    let bare = picture(gpu, &frame, None, size);
    (with, bare, frame)
}

fn mean_luminance(image: &Image) -> f32 {
    let total: f32 = (0..image.height)
        .flat_map(|y| (0..image.width).map(move |x| (x, y)))
        .map(|(x, y)| image.luminance(x, y))
        .sum();
    total / (image.width * image.height) as f32
}

/// The pixels of `area`, clipped to the picture, as (x, y).
fn pixels_of(area: Rect, image: &Image) -> impl Iterator<Item = (usize, usize)> {
    let (left, top) = (area.x.max(0) as usize, area.y.max(0) as usize);
    let right = ((area.x + area.w).max(0) as usize).min(image.width);
    let bottom = ((area.y + area.h).max(0) as usize).min(image.height);
    (top..bottom).flat_map(move |y| (left..right).map(move |x| (x, y)))
}

/// Whether two pictures hold the same pixel at (`x`, `y`), give or take one level of a channel.
fn same_at(a: &Image, b: &Image, x: usize, y: usize) -> bool {
    a.pixel(x, y)[..3]
        .iter()
        .zip(&b.pixel(x, y)[..3])
        .all(|(&p, &q)| p.abs_diff(q) <= 1)
}

/// How many pixels of `area` the screen changes: the picture with it differs from the picture
/// without.
fn changed(with: &Image, bare: &Image, area: Rect) -> usize {
    pixels_of(area, with)
        .filter(|&(x, y)| !same_at(with, bare, x, y))
        .count()
}

fn overlay_size(size: (u32, u32)) -> PictureSize {
    PictureSize::new(size, OVERLAY_LINES)
}

#[test]
fn the_title_dims_the_forest_and_reads_over_it() {
    with_gpu(|gpu| {
        let (with, bare, frame) = drawn(gpu, Menu::Title, WIDE);
        save("menu-title.png", &with);
        let layout = kf5::ui::title::layout(overlay_size(WIDE));
        // The forest is dimmed to the title's share of its light.
        let undimmed = picture(gpu, &Frame { dim: 1.0, ..frame }, None, WIDE);
        let share = mean_luminance(&bare) / mean_luminance(&undimmed);
        assert!(
            (share - TITLE_DIM).abs() < 0.06,
            "the forest is at {share} of its light, the dim says {TITLE_DIM}"
        );
        // The name and the prompt are pale and the ground under them is not: the text is at least
        // 90 levels brighter than the brightest of the picture there, as the cue's name is.
        for (name, rect) in layout.boxes() {
            let area = rect.inset(-MARGIN);
            let brightest_ground = pixels_of(area, &bare)
                .map(|(x, y)| bare.luminance(x, y))
                .fold(0.0, f32::max);
            let ink = pixels_of(area, &with)
                .filter(|&(x, y)| with.luminance(x, y) > 200.0)
                .count();
            assert!(ink > 300, "{name}: {ink} pixels of ink");
            assert!(
                brightest_ground < 110.0,
                "{name}: the ground is as bright as {brightest_ground}"
            );
        }
        // Nothing else is drawn: the picture is the forest's everywhere else.
        let boxes = layout.boxes().map(|(_, rect)| rect.inset(-MARGIN));
        let stray = (0..WIDE.1 as usize)
            .flat_map(|y| (0..WIDE.0 as usize).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                !boxes.iter().any(|rect| rect.contains(x as i32, y as i32))
                    && !same_at(&with, &bare, x, y)
            })
            .count();
        assert_eq!(
            stray, 0,
            "the overlay draws outside the name and the prompt"
        );
    });
}

#[test]
fn the_cursor_over_the_prompt_lights_its_plate_and_nothing_else() {
    with_gpu(|gpu| {
        let scene = shared_scene();
        let size = overlay_size(WIDE);
        let frame = title_frame(&title_view(&scene.world), LINES, TIME);
        let image = |hover: bool| {
            let state = OverlayState {
                title: Some(TitleState { hover }),
                ..OverlayState::default()
            };
            picture(gpu, &frame, Some(&state.image(&Hud::new(size))), WIDE)
        };
        let (plain, lit) = (image(false), image(true));
        save("menu-title-lit.png", &lit);
        let prompt = kf5::ui::title::layout(size).prompt;
        let everywhere = Rect {
            x: 0,
            y: 0,
            w: WIDE.0 as i32,
            h: WIDE.1 as i32,
        };
        let in_plate = changed(&lit, &plain, prompt.inset(-2));
        assert!(in_plate > 8000, "the plate lights {in_plate} pixels");
        assert_eq!(
            changed(&lit, &plain, everywhere),
            in_plate,
            "only the plate changes"
        );
    });
}

#[test]
fn the_title_keeps_its_shape_and_its_name_from_21_to_9_to_4_to_3() {
    with_gpu(|gpu| {
        for (size, file) in [
            ((1680, 720), "menu-title-21x9.png"),
            ((960, 720), "menu-title-4x3.png"),
            ((1920, 1080), "menu-title-1080.png"),
        ] {
            let (with, bare, _) = drawn(gpu, Menu::Title, size);
            save(file, &with);
            let layout = kf5::ui::title::layout(overlay_size(size));
            // The overlay is made for the picture's shape and enlarged to it, so the boxes, in
            // overlay pixels, are scaled by the picture's height over the overlay's.
            let enlarge = size.1 as f32 / OVERLAY_LINES as f32;
            let name = Rect {
                x: (layout.name.x as f32 * enlarge) as i32,
                y: (layout.name.y as f32 * enlarge) as i32,
                w: (layout.name.w as f32 * enlarge) as i32,
                h: (layout.name.h as f32 * enlarge) as i32,
            };
            assert!(
                changed(&with, &bare, name.inset(-MARGIN)) > 3000,
                "{file}: the name is drawn"
            );
            assert!(
                name.x >= 0 && name.x + name.w <= size.0 as i32,
                "{file}: the name is inside the picture"
            );
        }
    });
}

#[test]
fn the_stranger_talks_over_a_panel_that_leaves_his_face_clear_in_the_dimmed_scene() {
    with_gpu(|gpu| {
        for (name, size) in [
            ("conversation-21x9.png", (1680, 720)),
            ("conversation-4x3.png", (960, 720)),
            ("conversation.png", WIDE),
        ] {
            let shot = Shot {
                hud: true,
                view: "stranger".to_owned(),
                ..Shot::new(size, LINES, 1)
            };
            let frame = shot.frame(shared_scene()).expect("a frame");
            let overlay = shot.overlay(shared_scene()).expect("an overlay");
            let with = picture(gpu, &frame, overlay.as_ref(), size);
            save(name, &with);
            let bare = picture(gpu, &frame, None, size);
            let panel = kf5::ui::conversation::layout(overlay_size(size)).panel;
            let inside = panel.inset(6);
            assert!(
                changed(&with, &bare, inside) * 10 > (inside.w * inside.h) as usize * 9,
                "{size:?}: the panel covers the scene where it stands"
            );
            // He is over the panel, his face at the middle of the picture and clear of it: the
            // rows of the pixels that are his, down the middle of the picture.
            let mut empty = frame.clone();
            empty.actors.stranger = None;
            let without = picture(gpu, &empty, None, size);
            let middle = size.0 as usize / 2;
            let head = (0..size.1 as usize)
                .find(|&y| !same_at(&bare, &without, middle, y))
                .expect("he is in the middle of the picture");
            let high = size.1 as usize;
            assert!(
                (high / 6..high * 2 / 5).contains(&head),
                "{size:?}: his hood starts at row {head}"
            );
            assert!(head + high / 5 < panel.y as usize, "{size:?}: his face");
        }
        let shot = Shot {
            view: "stranger".to_owned(),
            ..Shot::new(WIDE, LINES, 1)
        };
        let frame = shot.frame(shared_scene()).expect("a frame");
        let bare = picture(gpu, &frame, None, WIDE);
        let undimmed = picture(gpu, &Frame { dim: 1.0, ..frame }, None, WIDE);
        let share = mean_luminance(&bare) / mean_luminance(&undimmed);
        assert!(
            (share - TALK_LIGHT).abs() < 0.06,
            "the scene is at {share} of its light, the dim says {TALK_LIGHT}"
        );
    });
}

/// How bright what `state` adds to the HUD is in the picture of `frame`, and how bright the picture
/// is under it, in levels from 0 to 255: the brightest tenth of the pixels it changes in `area`,
/// and the mean of the picture there without it.
fn text_over(gpu: &Gpu, name: &str, frame: &Frame, state: &OverlayState, area: Rect) -> (f32, f32) {
    let with = picture(
        gpu,
        frame,
        Some(&state.image(&Hud::new(overlay_size(WIDE)))),
        WIDE,
    );
    save(name, &with);
    let bare = picture(gpu, frame, None, WIDE);
    let mut text: Vec<f32> = pixels_of(area, &with)
        .filter(|&(x, y)| !same_at(&with, &bare, x, y))
        .map(|(x, y)| with.luminance(x, y))
        .collect();
    text.sort_by(f32::total_cmp);
    assert!(text.len() > 500, "{name}: {} pixels of text", text.len());
    let bright = &text[text.len() * 9 / 10..];
    let under: Vec<f32> = pixels_of(area, &bare)
        .map(|(x, y)| bare.luminance(x, y))
        .collect();
    let mean = |levels: &[f32]| levels.iter().sum::<f32>() / levels.len() as f32;
    (mean(bright), mean(&under))
}

#[test]
fn the_prompt_and_the_hints_read_over_the_ravine_and_the_forest() {
    with_gpu(|gpu| {
        let layout = kf5::ui::notices::layout(overlay_size(WIDE));
        for (view, prompt, hint) in [
            ("ravine-start", Prompt::Talk, Hint::Walk),
            ("ravine-stranger", Prompt::Take, Hint::Pack),
            ("forest-clearing", Prompt::Touch, Hint::Strike),
        ] {
            let shot = Shot {
                view: view.to_owned(),
                ..Shot::new(WIDE, LINES, 1)
            };
            let frame = shot.frame(shared_scene()).expect("a frame");
            let state = OverlayState {
                hud: kf5::ui::hud::HudState::new(1.0, 1.0, 0.0, 0.0, 0.0),
                prompt: Some(prompt),
                hint: Some(hint),
                ..OverlayState::default()
            };
            for (area, what) in [(layout.prompt, "prompt"), (layout.hint, "hint")] {
                let name = format!("notices-{view}.png");
                let (text, ground) = text_over(gpu, &name, &frame, &state, area);
                eprintln!("measured: {view}: the {what} is at {text:.0} over {ground:.0}");
                assert!(text > ground + 90.0, "{view}: {what} {text} over {ground}");
            }
        }
    });
}

#[test]
fn the_waking_comes_out_of_the_black_from_the_ground_up() {
    with_gpu(|gpu| {
        let world = &shared_scene().world;
        let mut game = Game::new(world, Start::Ravine, Start::Ravine.loadout(None));
        game.wake_up();
        let mut cells = Vec::new();
        for step in 0..=120 {
            if step % 24 == 0 {
                let frame = frame_of(&game, LINES, 1.0, step as f32 / 60.0);
                cells.push(picture(gpu, &frame, None, WIDE));
            }
            game.update(world, &Input::default());
        }
        save("waking.png", &sheet(&cells, 3));
        let light: Vec<f32> = cells.iter().map(mean_luminance).collect();
        assert_eq!(light[0], 0.0, "it begins black");
        assert!(light[5] > 15.0 && light[1] < light[5], "{light:?}");
    });
}

#[test]
fn the_pause_menu_dims_the_game_and_stands_in_the_middle_over_it() {
    with_gpu(|gpu| {
        let (with, bare, frame) = drawn(gpu, Menu::Pause, WIDE);
        save("menu-pause.png", &with);
        let layout = kf5::ui::menu::layout(overlay_size(WIDE));
        let undimmed = picture(gpu, &Frame { dim: 1.0, ..frame }, None, WIDE);
        let share = mean_luminance(&bare) / mean_luminance(&undimmed);
        assert!(
            (share - PAUSE_DIM).abs() < 0.06,
            "the game is at {share} of its light, the dim says {PAUSE_DIM}"
        );
        // The panel covers the picture where it stands: its inside is the overlay's own.
        let inside = layout.panel.inset(6);
        let covered = pixels_of(inside, &with)
            .filter(|&(x, y)| !same_at(&with, &bare, x, y))
            .count();
        assert!(
            covered * 10 > (inside.w * inside.h) as usize * 9,
            "the panel covers {covered} of {} pixels",
            inside.w * inside.h
        );
        // Right of the HUD and outside the panel the picture is the game's, dimmed.
        let panel = layout.panel.inset(-MARGIN);
        let stray = (500..WIDE.0 as usize)
            .flat_map(|x| (0..WIDE.1 as usize).map(move |y| (x, y)))
            .filter(|&(x, y)| !panel.contains(x as i32, y as i32) && !same_at(&with, &bare, x, y))
            .count();
        assert_eq!(stray, 0, "the menu draws outside its panel");
        // The HUD is drawn under it, as in a pause.
        let hud = Hud::new(overlay_size(WIDE)).layout().whole;
        assert!(changed(&with, &bare, hud) > 2000, "the HUD shows");
    });
}

#[test]
fn the_chosen_row_and_the_row_under_the_cursor_are_lit_in_the_picture() {
    with_gpu(|gpu| {
        let scene = shared_scene();
        let size = overlay_size(WIDE);
        let layout = kf5::ui::menu::layout(size);
        let shot = shot(Menu::Pause, WIDE);
        let frame = shot.frame(scene).expect("a frame");
        let image = |state: MenuState| {
            let state = OverlayState {
                menu: Some(state),
                ..OverlayState::default()
            };
            picture(gpu, &frame, Some(&state.image(&Hud::new(size))), WIDE)
        };
        let plain = image(MenuState {
            chosen: Row::Resume,
            vsync: false,
            hover: None,
        });
        let pointed = image(MenuState {
            chosen: Row::Resume,
            vsync: false,
            hover: Some(Row::Quit),
        });
        save("menu-pause-pointer.png", &pointed);
        let (quit, resume) = (layout.rows[2], layout.rows[0]);
        assert!(changed(&pointed, &plain, quit) > 3000, "Quit is lit");
        assert_eq!(
            changed(&pointed, &plain, resume.inset(-MARGIN)),
            0,
            "and the chosen row is as it was"
        );
        let everywhere = Rect {
            x: 0,
            y: 0,
            w: WIDE.0 as i32,
            h: WIDE.1 as i32,
        };
        assert_eq!(
            changed(&pointed, &plain, everywhere),
            changed(&pointed, &plain, quit.inset(-MARGIN)),
            "only the row under the cursor changes"
        );
    });
}

#[test]
fn the_closing_screen_is_its_lines_and_prompt_on_black() {
    with_gpu(|gpu| {
        let (with, bare, _) = drawn(gpu, Menu::Ending, WIDE);
        save("menu-ending.png", &with);
        assert!(mean_luminance(&bare) < 1.0, "the picture has faded out");
        let layout = kf5::ui::ending::layout(overlay_size(WIDE));
        for (name, rect) in layout.boxes() {
            let ink = pixels_of(rect.inset(-MARGIN), &with)
                .filter(|&(x, y)| with.luminance(x, y) > 200.0)
                .count();
            assert!(ink > 300, "{name}: {ink} pixels of ink");
        }
        // No HUD and nothing else: the picture is black everywhere else.
        let boxes = layout.boxes().map(|(_, rect)| rect.inset(-MARGIN));
        let stray = (0..WIDE.1 as usize)
            .flat_map(|y| (0..WIDE.0 as usize).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                !boxes.iter().any(|rect| rect.contains(x as i32, y as i32))
                    && !same_at(&with, &bare, x, y)
            })
            .count();
        assert_eq!(
            stray, 0,
            "the overlay draws outside the lines and the prompt"
        );
    });
}
