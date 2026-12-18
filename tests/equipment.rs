//! Draws the equipment screen in-process through the library, as `--screenshot --menu equipment`
//! does, and checks the picture: that the item and the mannequin show through the screen's two
//! holes, that the screen covers everything else, that an empty slot's window shows only the
//! backdrop, and that the screen keeps its shape from 21:9 to 4:3. The tests need a GPU adapter and
//! skip, with a message, on a machine that has none. The pictures go under `target/shots/`.

mod common;

use kf5::game::combat::Weapon;
use kf5::game::items::{Loadout, Slot};
use kf5::headless::{Menu, Shot, equipment, shot_loadout};
use kf5::pixels::OVERLAY_LINES;
use kf5::render::{BACKDROP, Frame, Gpu, OverlayImage, PictureSize, PreviewWindow, render_image};
use kf5::ui::equipment::{Choice, layout};
use kf5::world::markers::ItemKind;

use common::{Image, save, shared_scene, with_gpu};

const WIDE: (u32, u32) = (1280, 720);
const LINES: u32 = 540;
/// The seconds the screen has been open in the pictures: the item has turned a little from its
/// start, so it is seen from an angle.
const TIME: f32 = 1.0;

fn picture(gpu: &Gpu, frame: &Frame, overlay: &OverlayImage, size: (u32, u32)) -> Image {
    let pixels = render_image(gpu, shared_scene(), frame, size, Some(overlay)).expect("drawn");
    Image::new(size, pixels)
}

/// The picture `--screenshot --menu equipment --slot SLOT --weapon WEAPON` draws, with its frame
/// and overlay.
fn shot(gpu: &Gpu, slot: Slot, weapon: Weapon, size: (u32, u32)) -> (Image, Frame, OverlayImage) {
    let shot = Shot {
        menu: Some(Menu::Equipment { slot }),
        weapon: Some(weapon),
        time: TIME,
        ..Shot::new(size, LINES, 1)
    };
    let frame = shot.frame(shared_scene()).expect("a frame");
    let overlay = shot
        .overlay(shared_scene())
        .expect("an overlay")
        .expect("a menu always has one");
    (picture(gpu, &frame, &overlay, size), frame, overlay)
}

/// A box of the picture in its pixels, from a window's shares, shrunk by a pixel on each side so
/// that what the enlarging of the 3D picture does at its edge is left out.
struct Area {
    left: usize,
    top: usize,
    right: usize,
    bottom: usize,
}

impl Area {
    fn of(window: PreviewWindow, (width, height): (u32, u32)) -> Area {
        let at = |share: f32, side: u32| (share * side as f32).round() as usize;
        Area {
            left: at(window.x, width) + 1,
            top: at(window.y, height) + 1,
            right: at(window.x + window.width, width) - 1,
            bottom: at(window.y + window.height, height) - 1,
        }
    }

    fn contains(&self, x: usize, y: usize) -> bool {
        (self.left..self.right).contains(&x) && (self.top..self.bottom).contains(&y)
    }

    /// How many pixels the box holds.
    fn pixels(&self) -> usize {
        (self.right - self.left) * (self.bottom - self.top)
    }

    /// The same box grown by `by` pixels on every side.
    fn grown(&self, by: usize) -> Area {
        Area {
            left: self.left.saturating_sub(by),
            top: self.top.saturating_sub(by),
            right: self.right + by,
            bottom: self.bottom + by,
        }
    }
}

fn is_backdrop(pixel: [u8; 4]) -> bool {
    pixel[..3]
        .iter()
        .zip(BACKDROP)
        .all(|(&channel, backdrop)| channel.abs_diff(backdrop) <= 1)
}

/// How many pixels of `area` are not the backdrop: what is drawn of a model there.
fn model_pixels(image: &Image, area: &Area) -> usize {
    (area.top..area.bottom)
        .flat_map(|y| (area.left..area.right).map(move |x| (x, y)))
        .filter(|&(x, y)| !is_backdrop(image.pixel(x, y)))
        .count()
}

/// Checks that the figure covers more than a twentieth of its window. It covers about a tenth of
/// it in every shape of screen, so this tells a figure that is drawn from one that is missing
/// without holding it to the size it is framed at.
fn assert_figure_drawn(name: &str, image: &Image, window: &Area) {
    let drawn = model_pixels(image, window);
    assert!(
        drawn * 20 > window.pixels(),
        "{name}: the figure covers {drawn} of {} pixels",
        window.pixels()
    );
}

/// The windows the frame hands the renderer.
fn windows(frame: &Frame) -> (PreviewWindow, PreviewWindow) {
    let preview = frame.preview.as_ref().expect("a preview");
    (preview.item_window, preview.figure_window)
}

/// Checks that the screen covers the picture but for its two windows: every pixel outside them
/// (and a pixel round them, where the overlay's edge and the picture's are both rounded) is the
/// overlay's own, so no backdrop or model shows there. Pixel by pixel where the picture is the
/// overlay's size (16:9 at 720 lines); another shape enlarges the overlay, and only its size is
/// checked.
fn covered_but_the_windows(name: &str, image: &Image, overlay: &OverlayImage, frame: &Frame) {
    let size = (image.width as u32, image.height as u32);
    assert_eq!(
        overlay.size,
        PictureSize::new(size, OVERLAY_LINES),
        "{name}: the overlay is made for the picture's shape"
    );
    let (item, figure) = windows(frame);
    let same = image.width == overlay.size.width as usize;
    if same {
        // And the overlay leaves the windows open, so what shows there is the picture's.
        for area in [Area::of(item, size), Area::of(figure, size)] {
            for y in area.top..area.bottom {
                for x in area.left..area.right {
                    let alpha = overlay.rgba[(y * image.width + x) * 4 + 3];
                    assert_eq!(alpha, 0, "{name}: the overlay covers ({x}, {y})");
                }
            }
        }
    }
    let (item, figure) = (
        Area::of(item, size).grown(3),
        Area::of(figure, size).grown(3),
    );
    let mut checked = 0;
    for y in 0..image.height {
        for x in 0..image.width {
            if item.contains(x, y) || figure.contains(x, y) {
                continue;
            }
            let pixel = image.pixel(x, y);
            if same {
                let at = (y * image.width + x) * 4;
                let over = &overlay.rgba[at..at + 3];
                assert!(
                    pixel[..3]
                        .iter()
                        .zip(over)
                        .all(|(&a, &b)| a.abs_diff(b) <= 1),
                    "{name}: ({x}, {y}) is {pixel:?}, the screen's is {over:?}"
                );
            }
            checked += 1;
        }
    }
    assert!(checked > image.width * image.height / 3, "{name}");
}

#[test]
fn the_weapon_and_the_legs_show_their_models_in_the_holes_and_the_screen_covers_the_rest() {
    with_gpu(|gpu| {
        for (slot, file) in [
            (Slot::Weapon, "equipment-weapon.png"),
            (Slot::Legs, "equipment-legs.png"),
        ] {
            let (image, frame, overlay) = shot(gpu, slot, Weapon::Hatchet, WIDE);
            save(file, &image);
            let (item, figure) = windows(&frame);
            // The windows the renderer draws in are the screen's holes.
            let overlay_size = PictureSize::new(WIDE, OVERLAY_LINES);
            let layout = layout(overlay_size);
            assert_eq!(item, layout.item_window(overlay_size), "{file}");
            assert_eq!(figure, layout.figure_window(overlay_size), "{file}");
            let (item, figure) = (Area::of(item, WIDE), Area::of(figure, WIDE));
            let item_drawn = model_pixels(&image, &item);
            assert!(
                item_drawn > 8000,
                "{file}: the item covers {item_drawn} pixels"
            );
            assert_figure_drawn(file, &image, &figure);
            covered_but_the_windows(file, &image, &overlay, &frame);
        }
    });
}

#[test]
fn an_unworn_item_and_an_empty_slot_are_drawn_as_the_window_will() {
    with_gpu(|gpu| {
        // The maul in the weapon slot while the hatchet is worn: the screen offers to wear it.
        let loadout = shot_loadout(Some(Weapon::Hatchet));
        let choice = Choice::open(&loadout).next_item(&loadout);
        assert_eq!(choice.shown(&loadout), Some(ItemKind::GraveMaul));
        let (frame, overlay) = equipment(&loadout, choice, WIDE, LINES, TIME);
        let image = picture(gpu, &frame, &overlay, WIDE);
        save("equipment-unworn.png", &image);
        let (item, _) = windows(&frame);
        assert!(model_pixels(&image, &Area::of(item, WIDE)) > 8000);
        covered_but_the_windows("unworn", &image, &overlay, &frame);
        // No boots taken: the legs slot is empty, its window shows only the backdrop, and the
        // figure stands bare-legged.
        let bare = Loadout::new(
            &[ItemKind::RustedHatchet, ItemKind::PaddedCoat],
            &[ItemKind::RustedHatchet, ItemKind::PaddedCoat],
        );
        let choice = Choice::at(Slot::Legs, &bare);
        let (frame, overlay) = equipment(&bare, choice, WIDE, LINES, TIME);
        let image = picture(gpu, &frame, &overlay, WIDE);
        save("equipment-empty.png", &image);
        let (item, figure) = windows(&frame);
        assert_eq!(model_pixels(&image, &Area::of(item, WIDE)), 0);
        assert_figure_drawn("empty", &image, &Area::of(figure, WIDE));
        covered_but_the_windows("empty", &image, &overlay, &frame);
    });
}

#[test]
fn from_21_9_to_4_3_the_models_show_in_the_holes_of_the_screen() {
    with_gpu(|gpu| {
        for (size, file) in [
            ((1920, 800), "equipment-weapon-21x9.png"),
            ((960, 720), "equipment-weapon-4x3.png"),
        ] {
            let (image, frame, overlay) = shot(gpu, Slot::Weapon, Weapon::Maul, size);
            save(file, &image);
            let (item, figure) = windows(&frame);
            assert!(model_pixels(&image, &Area::of(item, size)) > 4000, "{file}");
            assert_figure_drawn(file, &image, &Area::of(figure, size));
            covered_but_the_windows(file, &image, &overlay, &frame);
        }
    });
}
