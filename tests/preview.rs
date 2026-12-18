//! Draws the equipment screen's preview in-process through the library and checks what it shows:
//! that the picture under it is the dark backdrop and the two models in their windows and nothing
//! of the world, that each model is whole in its window at every turn, every gear and every shape of
//! picture (the item centred, and the figure centred in what it wears), that wearing a piece changes
//! the figure's window and no other pixel, that wearing a weapon leaves the figure where it stands
//! and as large as it was, and that a window that is outside the picture, empty or tiny draws
//! nothing and raises no error. The tests that draw need a GPU adapter and skip, with a message, on
//! a machine that has none. The pictures they draw go under `target/shots/`.

mod common;

use std::f32::consts::TAU;

use kf5::art::humanoid::{Gear, Humanoid};
use kf5::art::items::ItemShape;
use kf5::game::combat::Weapon;
use kf5::pixels::{Canvas, OVERLAY_LINES, Rect};
use kf5::render::{
    BACKDROP, Camera, Frame, Gpu, ITEM_SHARE, LEAST_SIDE, Offscreen, PictureSize, Preview,
    PreviewItem, PreviewWindow,
};
use kf5::script;
use kf5::world::views;

use common::{Image, save, shared_scene, with_gpu};

/// Rough boxes such as an equipment screen's: the item's on the left, the figure's, taller, on the
/// right. A screen takes its own from its layout; these need only be of that size and shape.
const ITEM_WINDOW: PreviewWindow = PreviewWindow {
    x: 0.05,
    y: 0.16,
    width: 0.42,
    height: 0.62,
};
const FIGURE_WINDOW: PreviewWindow = PreviewWindow {
    x: 0.53,
    y: 0.10,
    width: 0.42,
    height: 0.80,
};
const BOTH: (PreviewWindow, PreviewWindow) = (ITEM_WINDOW, FIGURE_WINDOW);
/// A window with nothing in it: a preview whose windows are both this draws the backdrop alone.
const NOTHING: PreviewWindow = PreviewWindow {
    x: 0.0,
    y: 0.0,
    width: 0.0,
    height: 0.0,
};
const NO_WINDOWS: (PreviewWindow, PreviewWindow) = (NOTHING, NOTHING);

/// A picture's shape and size in pixels, drawn 1:1 into a target of the same size: 16 to 9, 4 to 3
/// and a tall one 0.45 wide.
const SHAPES: [(&str, (u32, u32)); 3] = [
    ("16:9", (1280, 720)),
    ("4:3", (1024, 768)),
    ("tall", (450, 1000)),
];
const WIDE: (u32, u32) = (1280, 720);
/// Turns of the item the checks draw, in radians, spread round the circle.
const TURNS: [f32; 8] = [0.0, 0.7, 1.4, 2.1, 2.8, 3.5, 4.2, 5.6];
/// How far the middle of what is drawn of the item may lie from its window's middle, in the
/// window's heights (the item's size is tied to the window's height, so a window of any shape
/// has the same swing as it turns, a share of what the item covers), and the figure's, in each
/// side of its window.
const ITEM_CENTRED: f32 = ITEM_SHARE * 0.17;
const FIGURE_CENTRED: f32 = 0.03;

/// Any camera of the level: a preview does not read it.
fn camera() -> Camera {
    Camera::from(views::named(&shared_scene().world, views::DEFAULT).expect("the default view"))
}

fn preview(
    item: Option<(ItemShape, f32)>,
    gear: Gear,
    windows: (PreviewWindow, PreviewWindow),
) -> Preview {
    Preview {
        item: item.map(|(shape, turn)| PreviewItem { shape, turn }),
        gear,
        item_window: windows.0,
        figure_window: windows.1,
    }
}

fn frame(preview: Preview, lines: u32) -> Frame {
    Frame {
        preview: Some(preview),
        ..Frame::new(camera(), lines)
    }
}

/// What the figure wears, `None` for a slot with nothing in it.
fn worn(
    weapon: Option<ItemShape>,
    head: Option<ItemShape>,
    body: Option<ItemShape>,
    legs: Option<ItemShape>,
) -> Gear {
    Gear {
        weapon,
        head,
        body,
        legs,
    }
}

/// The cap, the coat and the boots worn, and nothing in the hand.
fn clothed() -> Gear {
    worn(
        None,
        Some(ItemShape::HideCap),
        Some(ItemShape::PaddedCoat),
        Some(ItemShape::WrappedBoots),
    )
}

/// Everything worn, with `weapon` in the hand.
fn dressed(weapon: ItemShape) -> Gear {
    Gear {
        weapon: Some(weapon),
        ..clothed()
    }
}

/// Each piece of gear alone.
fn pieces() -> [(&'static str, Gear); 5] {
    [
        ("cap", worn(None, Some(ItemShape::HideCap), None, None)),
        ("coat", worn(None, None, Some(ItemShape::PaddedCoat), None)),
        (
            "boots",
            worn(None, None, None, Some(ItemShape::WrappedBoots)),
        ),
        ("hatchet", worn(Some(ItemShape::Hatchet), None, None, None)),
        ("maul", worn(Some(ItemShape::Maul), None, None, None)),
    ]
}

/// The gear the figure is drawn in: bare, each piece alone, the cloth without a weapon and all of it
/// with each weapon.
fn gears() -> Vec<(&'static str, Gear)> {
    let mut gears = vec![("bare", Gear::NONE)];
    gears.extend(pieces());
    gears.push(("clothed", clothed()));
    gears.push(("dressed with the hatchet", dressed(ItemShape::Hatchet)));
    gears.push(("dressed with the maul", dressed(ItemShape::Maul)));
    gears
}

/// A box of whole pixels of a picture, its right and bottom edges not in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Area {
    left: usize,
    top: usize,
    right: usize,
    bottom: usize,
}

impl Area {
    /// The window as the pass cuts it to the picture and rounds it to the nearest pixel edges.
    fn of(window: PreviewWindow, size: (u32, u32)) -> Area {
        let edge = |share: f32, whole: u32| (share.clamp(0.0, 1.0) * whole as f32).round() as usize;
        Area {
            left: edge(window.x, size.0),
            top: edge(window.y, size.1),
            right: edge(window.x + window.width, size.0),
            bottom: edge(window.y + window.height, size.1),
        }
    }

    fn width(self) -> usize {
        self.right - self.left
    }

    fn height(self) -> usize {
        self.bottom - self.top
    }

    fn contains(self, x: usize, y: usize) -> bool {
        (self.left..self.right).contains(&x) && (self.top..self.bottom).contains(&y)
    }

    /// Whether `inner` lies inside this box without touching its edges.
    fn holds_whole(self, inner: Area) -> bool {
        inner.left > self.left
            && inner.top > self.top
            && inner.right < self.right
            && inner.bottom < self.bottom
    }

    /// How far the middle of `inner` lies from this box's middle, across and down, in pixels.
    fn middle_to(self, inner: Area) -> (f32, f32) {
        (
            ((inner.left + inner.right) as f32 - (self.left + self.right) as f32) / 2.0,
            ((inner.top + inner.bottom) as f32 - (self.top + self.bottom) as f32) / 2.0,
        )
    }

    /// This box grown by `by` pixels on every side, inside a picture of `size`.
    fn grown(self, by: usize, size: (u32, u32)) -> Area {
        Area {
            left: self.left.saturating_sub(by),
            top: self.top.saturating_sub(by),
            right: (self.right + by).min(size.0 as usize),
            bottom: (self.bottom + by).min(size.1 as usize),
        }
    }
}

/// The box of the pixels of `image` inside `area` that are not the backdrop's (`backdrop` is the
/// same picture with no model), `None` when there are none.
fn drawn(image: &Image, backdrop: &Image, area: Area) -> Option<Area> {
    let mut found: Option<Area> = None;
    for y in area.top..area.bottom {
        for x in area.left..area.right {
            if image.pixel(x, y) != backdrop.pixel(x, y) {
                let at = found.get_or_insert(Area {
                    left: x,
                    top: y,
                    right: x + 1,
                    bottom: y + 1,
                });
                at.left = at.left.min(x);
                at.top = at.top.min(y);
                at.right = at.right.max(x + 1);
                at.bottom = at.bottom.max(y + 1);
            }
        }
    }
    found
}

/// The first pixel, row by row, where two pictures differ outside every one of `areas`.
fn first_difference_outside(a: &Image, b: &Image, areas: &[Area]) -> Option<(usize, usize)> {
    (0..a.height)
        .flat_map(|y| (0..a.width).map(move |x| (x, y)))
        .find(|&(x, y)| {
            a.pixel(x, y) != b.pixel(x, y) && !areas.iter().any(|area| area.contains(x, y))
        })
}

/// How many pixels of `area` differ between two pictures.
fn differences_inside(a: &Image, b: &Image, area: Area) -> usize {
    (area.top..area.bottom)
        .flat_map(|y| (area.left..area.right).map(move |x| (x, y)))
        .filter(|&(x, y)| a.pixel(x, y) != b.pixel(x, y))
        .count()
}

/// The most that any channel of any pixel differs between two pictures of one size.
fn largest_difference(a: &Image, b: &Image) -> u8 {
    a.rgba
        .iter()
        .zip(&b.rgba)
        .map(|(a, b)| a.abs_diff(*b))
        .max()
        .unwrap_or(0)
}

/// A target of one size that the checks draw into, with the backdrop as the present pass grades
/// it: the picture of a preview with nothing in either window.
struct Rig {
    target: Offscreen,
    size: (u32, u32),
    lines: u32,
    backdrop: Image,
}

impl Rig {
    fn new(gpu: &Gpu, size: (u32, u32), lines: u32) -> Rig {
        let mut target = Offscreen::new(gpu, size, shared_scene());
        let pixels = target
            .render(gpu, &frame(preview(None, Gear::NONE, NO_WINDOWS), lines))
            .expect("drawn");
        Rig {
            target,
            size,
            lines,
            backdrop: Image::new(size, pixels),
        }
    }

    fn draw(&mut self, gpu: &Gpu, frame: &Frame) -> Image {
        Image::new(self.size, self.target.render(gpu, frame).expect("drawn"))
    }

    fn show(
        &mut self,
        gpu: &Gpu,
        item: Option<(ItemShape, f32)>,
        gear: Gear,
        windows: (PreviewWindow, PreviewWindow),
    ) -> Image {
        let frame = frame(preview(item, gear, windows), self.lines);
        self.draw(gpu, &frame)
    }

    /// How many pixels the enlarging of the picture into the target may carry a model's edge
    /// beyond its window: none when the picture is the target's size.
    fn filter_reach(&self) -> usize {
        let scale = self.size.1 as f32 / self.lines as f32;
        if scale > 1.0 {
            scale.ceil() as usize + 1
        } else {
            0
        }
    }

    fn areas(&self) -> (Area, Area) {
        (
            Area::of(ITEM_WINDOW, self.size),
            Area::of(FIGURE_WINDOW, self.size),
        )
    }
}

#[test]
fn the_scene_holds_the_mannequin_for_the_pass_to_draw() {
    let figure = &shared_scene().figure;
    assert_eq!(*figure, Humanoid::mannequin());
    assert_eq!(figure.parts.len(), 16);
    assert!(!figure.pieces.is_empty());
}

#[test]
fn the_windows_the_checks_use_are_the_boxes_they_say() {
    // The checks measure by their own rounding: it agrees with the pass's, whose own tests pin the
    // numbers, on the screen's rough boxes.
    let (item, figure) = (Area::of(ITEM_WINDOW, WIDE), Area::of(FIGURE_WINDOW, WIDE));
    assert_eq!(
        (item.left, item.top, item.right, item.bottom),
        (64, 115, 602, 562)
    );
    assert_eq!(
        (figure.left, figure.top, figure.right, figure.bottom),
        (678, 72, 1216, 648)
    );
}

#[test]
fn a_preview_draws_the_backdrop_and_the_two_models_and_nothing_else() {
    with_gpu(|gpu| {
        for (name, size) in SHAPES {
            let mut rig = Rig::new(gpu, size, size.1);
            // The backdrop as the present pass grades it is the backdrop's colour, everywhere.
            let [r, g, b] = BACKDROP;
            assert!(
                rig.backdrop
                    .pixels()
                    .iter()
                    .all(|pixel| *pixel == [r, g, b, 255]),
                "{name}: the picture of an empty preview is not the backdrop"
            );
            let (item_area, figure_area) = rig.areas();
            for (shape, gear) in [
                (ItemShape::Hatchet, Gear::NONE),
                (ItemShape::HealingHerb, dressed(ItemShape::Maul)),
            ] {
                let image = rig.show(gpu, Some((shape, 1.0)), gear, BOTH);
                // Every pixel outside both windows is the backdrop's.
                assert_eq!(
                    first_difference_outside(&image, &rig.backdrop, &[item_area, figure_area]),
                    None,
                    "{name}: {shape:?} is drawn outside its window"
                );
                // And a model is drawn in each window.
                assert!(
                    differences_inside(&image, &rig.backdrop, item_area) > 500,
                    "{name}: {shape:?} is not drawn"
                );
                assert!(
                    differences_inside(&image, &rig.backdrop, figure_area) > 2000,
                    "{name}: the figure is not drawn"
                );
            }
        }
    });
}

#[test]
fn a_picture_enlarged_into_a_bigger_target_keeps_the_backdrop_outside_the_windows() {
    with_gpu(|gpu| {
        // 540 lines enlarged to 720 (a third), and 360 to 768 (more than twice).
        for (size, lines) in [(WIDE, 540), ((1024, 768), 360)] {
            let mut rig = Rig::new(gpu, size, lines);
            let [r, g, b] = BACKDROP;
            for pixel in rig.backdrop.pixels() {
                for (found, expected) in pixel.iter().zip([r, g, b, 255]) {
                    assert!(
                        found.abs_diff(expected) <= 1,
                        "{size:?} at {lines}: {pixel:?}"
                    );
                }
            }
            let (item_area, figure_area) = rig.areas();
            let reach = rig.filter_reach();
            let image = rig.show(
                gpu,
                Some((ItemShape::Maul, 2.0)),
                dressed(ItemShape::Hatchet),
                BOTH,
            );
            assert_eq!(
                first_difference_outside(
                    &image,
                    &rig.backdrop,
                    &[item_area.grown(reach, size), figure_area.grown(reach, size)]
                ),
                None,
                "{size:?} at {lines} lines"
            );
            for (what, area) in [("item", item_area), ("figure", figure_area)] {
                let found = drawn(&image, &rig.backdrop, area).expect(what);
                assert!(
                    area.holds_whole(found),
                    "{size:?} at {lines}: the {what} is cut"
                );
            }
        }
    });
}

/// A frame of the game at a moment with something in every part of it, and the same frame with
/// the preview: the picture must not read the camera, the clock, the creatures, the items lying,
/// the weapon in hand or the cue.
#[test]
fn nothing_of_the_world_the_actors_or_the_camera_is_drawn_under_a_preview() {
    with_gpu(|gpu| {
        let world = &shared_scene().world;
        let mut rig = Rig::new(gpu, WIDE, WIDE.1);
        let shown = preview(
            Some((ItemShape::HideCap, 0.4)),
            dressed(ItemShape::Maul),
            BOTH,
        );
        let plain = rig.draw(gpu, &frame(shown.clone(), WIDE.1));
        // The weapon, a creature and a flash of hurt in the fight, and the item of the cue.
        for (name, weapon) in [
            ("ravine-fight", Some(Weapon::Hatchet)),
            ("item-get", None),
            ("forest-clearing", Some(Weapon::Maul)),
            ("forest-gate", None),
        ] {
            let view = views::named(world, name).expect("the view exists");
            let stuffed = script::frame(world, &view, WIDE.1, 3.7, weapon);
            if name == "ravine-fight" {
                assert!(!stuffed.actors.creatures.is_empty() && stuffed.actors.weapon.is_some());
            }
            if name == "item-get" {
                assert!(stuffed.actors.cue.is_some());
            }
            // The picture is graded as a frame of the game is: only the flashes are put back to
            // none, so that the two frames' present passes are the same.
            let under = Frame {
                preview: Some(shown.clone()),
                hurt: 0.0,
                touch: 0.0,
                fade: 1.0,
                dim: 1.0,
                ..stuffed.clone()
            };
            // The renderer has drawn the moment itself first, so that all it has kept of the
            // moment (the camera's numbers, the lights, the creatures' and the weapon's poses)
            // is there to be drawn again.
            let _ = rig.draw(gpu, &stuffed);
            let image = rig.draw(gpu, &under);
            assert!(
                image.rgba == plain.rgba,
                "{name}: the frame's world shows through its preview"
            );
        }
        // The world does draw without one: the same frame is not the backdrop.
        let world_frame = script::frame(
            world,
            &views::named(world, "forest-gate").expect("the view exists"),
            WIDE.1,
            0.0,
            None,
        );
        assert!(rig.draw(gpu, &world_frame).distinct_colours() > 1000);
    });
}

#[test]
fn each_item_is_present_whole_and_centred_in_its_window_at_every_turn_in_every_shape_of_picture() {
    with_gpu(|gpu| {
        // The three shapes drawn 1:1, and a 16:9 picture enlarged by a third.
        let mut rigs: Vec<(String, Rig)> = SHAPES
            .iter()
            .map(|&(name, size)| (name.to_string(), Rig::new(gpu, size, size.1)))
            .collect();
        rigs.push(("16:9 at 540 lines".into(), Rig::new(gpu, WIDE, 540)));
        for (name, rig) in &mut rigs {
            let (item_area, _) = rig.areas();
            for shape in ItemShape::ALL {
                for turn in TURNS {
                    let image =
                        rig.show(gpu, Some((shape, turn)), dressed(ItemShape::Hatchet), BOTH);
                    let found = drawn(&image, &rig.backdrop, item_area)
                        .unwrap_or_else(|| panic!("{name}: {shape:?} at {turn} is not drawn"));
                    assert!(
                        item_area.holds_whole(found),
                        "{name}: {shape:?} at {turn} reaches {found:?} in {item_area:?}"
                    );
                    let (across, down) = item_area.middle_to(found);
                    let height = item_area.height() as f32;
                    assert!(
                        across.abs() <= ITEM_CENTRED * height
                            && down.abs() <= ITEM_CENTRED * height,
                        "{name}: {shape:?} at {turn} is {across} across and {down} down from the \
                         middle of a window {height} high"
                    );
                    // The window as the screen has it in a 16:9 picture is wider than high, and the
                    // middle is within the share of its width as well.
                    if item_area.width() >= item_area.height() {
                        assert!(across.abs() <= ITEM_CENTRED * item_area.width() as f32);
                    }
                }
            }
        }
    });
}

#[test]
fn the_figure_is_present_whole_and_centred_in_its_window_and_fills_it_in_every_shape_of_picture() {
    with_gpu(|gpu| {
        let mut rigs: Vec<(String, Rig)> = SHAPES
            .iter()
            .map(|&(name, size)| (name.to_string(), Rig::new(gpu, size, size.1)))
            .collect();
        rigs.push(("16:9 at 540 lines".into(), Rig::new(gpu, WIDE, 540)));
        for (name, rig) in &mut rigs {
            let (_, figure_area) = rig.areas();
            for (gear_name, gear) in gears() {
                let image = rig.show(gpu, None, gear, (NOTHING, FIGURE_WINDOW));
                let found = drawn(&image, &rig.backdrop, figure_area)
                    .unwrap_or_else(|| panic!("{name}: the figure with {gear_name} is not drawn"));
                assert!(
                    figure_area.holds_whole(found),
                    "{name}: the figure with {gear_name} reaches {found:?} in {figure_area:?}"
                );
                // A weapon in the hand reaches out to one side, so the middle of what is drawn is the
                // middle of the figure's own extent only where the hand holds none.
                if gear.weapon.is_none() {
                    let (across, down) = figure_area.middle_to(found);
                    assert!(
                        across.abs() <= FIGURE_CENTRED * figure_area.width() as f32
                            && down.abs() <= FIGURE_CENTRED * figure_area.height() as f32,
                        "{name}: the figure with {gear_name} is {across} across and {down} down \
                         from the middle of {figure_area:?}"
                    );
                }
                // In a window that is not too narrow, the height is what sets the size: the figure
                // fills about two thirds of it, and a maul's head stands above its cap.
                let span = found.height() as f32 / figure_area.height() as f32;
                if figure_area.width() as f32 > 0.6 * figure_area.height() as f32 {
                    let most = if gear.weapon == Some(ItemShape::Maul) {
                        0.85
                    } else {
                        0.70
                    };
                    assert!(
                        (0.62..=most).contains(&span),
                        "{name}: the figure with {gear_name} spans {span} of its window's height"
                    );
                }
            }
        }
    });
}

#[test]
fn wearing_a_piece_changes_the_figures_window_and_no_other_pixel() {
    with_gpu(|gpu| {
        for (name, size) in SHAPES {
            let mut rig = Rig::new(gpu, size, size.1);
            let (item_area, figure_area) = rig.areas();
            let item = Some((ItemShape::PaddedCoat, 1.2));
            let bare = rig.show(gpu, item, Gear::NONE, BOTH);
            let mut all = pieces().to_vec();
            all.push(("dressed", dressed(ItemShape::Maul)));
            for (piece, gear) in all {
                let image = rig.show(gpu, item, gear, BOTH);
                assert_eq!(
                    first_difference_outside(&image, &bare, &[figure_area]),
                    None,
                    "{name}: wearing the {piece} changes a pixel outside the figure's window"
                );
                assert!(
                    differences_inside(&image, &bare, figure_area) > 100,
                    "{name}: wearing the {piece} changes next to nothing"
                );
                assert_eq!(
                    differences_inside(&image, &bare, item_area),
                    0,
                    "{name}: wearing the {piece} changes the item's window"
                );
            }
        }
    });
}

/// The figure holds a weapon in its right hand, which is at the viewer's left, and nothing it
/// wears moves it: with the weapon in the hand or out of it, every pixel of the figure's window from
/// the middle to the right is the same, which a figure that was moved, or made smaller to hold the
/// maul whole, would not leave.
#[test]
fn wearing_a_weapon_leaves_the_figure_where_it_stands_and_as_large_as_it_was() {
    with_gpu(|gpu| {
        for (name, size) in SHAPES {
            let mut rig = Rig::new(gpu, size, size.1);
            let (_, figure_area) = rig.areas();
            let windows = (NOTHING, FIGURE_WINDOW);
            let empty_handed = rig.show(gpu, None, clothed(), windows);
            let right_side = Area {
                left: (figure_area.left + figure_area.right) / 2,
                ..figure_area
            };
            for weapon in [ItemShape::Hatchet, ItemShape::Maul] {
                let armed = rig.show(gpu, None, dressed(weapon), windows);
                assert!(
                    differences_inside(&armed, &empty_handed, figure_area) > 100,
                    "{name}: the {weapon:?} is not drawn in the hand"
                );
                assert_eq!(
                    differences_inside(&armed, &empty_handed, right_side),
                    0,
                    "{name}: the {weapon:?} moves or changes the side of the figure away from its hand"
                );
                assert_eq!(
                    first_difference_outside(&armed, &empty_handed, &[figure_area]),
                    None,
                    "{name}: the {weapon:?} changes a pixel outside the figure's window"
                );
            }
        }
    });
}

/// The middle value of `values`, which are not empty.
fn median(mut values: Vec<f32>) -> f32 {
    values.sort_by(f32::total_cmp);
    values[values.len() / 2]
}

/// The luminance of each pixel of `area` that a model drew and whose neighbours, `depth` pixels
/// each way, were drawn too: the inside of a shape, where its edge, blended with the backdrop, does
/// not count.
fn inside_luminances(image: &Image, backdrop: &Image, area: Area, depth: usize) -> Vec<f32> {
    let is_drawn = |x: usize, y: usize| image.pixel(x, y) != backdrop.pixel(x, y);
    let mut found = Vec::new();
    for y in area.top + depth..area.bottom - depth {
        for x in area.left + depth..area.right - depth {
            if (y - depth..=y + depth).all(|ny| (x - depth..=x + depth).all(|nx| is_drawn(nx, ny)))
            {
                found.push(image.luminance(x, y));
            }
        }
    }
    found
}

/// The median luminance of the bare figure's skin, from 0 to 255: the mannequin's mid grey, painted
/// 0.47, lit by the pickup cue's ambient light shows as 127 (0.50). The band is about a tenth of that
/// either way; an ambient light of 0.9 (67) and a fog from 1 m (39) both fall far below it.
const SKIN: std::ops::RangeInclusive<f32> = 117.0..=138.0;
/// How far above the backdrop's luminance the median of the coat's pixels must lie: the coat's cloth
/// is 48 at the cue's light against the backdrop's 20, and 26 at an ambient light of 0.9.
const CLOTH_ABOVE_BACKDROP: f32 = 15.0;

#[test]
fn the_models_are_lit_as_the_cue_lights_an_item_and_no_fog_hazes_them() {
    with_gpu(|gpu| {
        let mut rig = Rig::new(gpu, WIDE, WIDE.1);
        let (_, figure_area) = rig.areas();
        let backdrop = rig.backdrop.luminance(5, 5);
        let figure_alone = (NOTHING, FIGURE_WINDOW);
        let bare = rig.show(gpu, None, Gear::NONE, figure_alone);
        // The skin: the inside of the bare figure, three pixels in from its edge.
        let skin = median(inside_luminances(&bare, &rig.backdrop, figure_area, 3));
        assert!(
            SKIN.contains(&skin),
            "the figure's skin is {skin} of 255 against {SKIN:?}"
        );
        // The coat: the pixels it adds to the bare figure, the cloth, which a dim light or a fog
        // takes to the backdrop's own brightness.
        let coat = rig.show(
            gpu,
            None,
            worn(None, None, Some(ItemShape::PaddedCoat), None),
            figure_alone,
        );
        let cloth = median(
            (figure_area.top..figure_area.bottom)
                .flat_map(|y| (figure_area.left..figure_area.right).map(move |x| (x, y)))
                .filter(|&(x, y)| coat.pixel(x, y) != bare.pixel(x, y))
                .map(|(x, y)| coat.luminance(x, y))
                .collect(),
        );
        assert!(
            cloth >= backdrop + CLOTH_ABOVE_BACKDROP,
            "the coat's cloth is {cloth} against the backdrop's {backdrop}"
        );
        assert!(
            cloth < skin,
            "the cloth {cloth} is darker than the skin {skin}"
        );
    });
}

#[test]
fn an_empty_item_window_draws_only_the_backdrop() {
    with_gpu(|gpu| {
        for (name, size) in SHAPES {
            let mut rig = Rig::new(gpu, size, size.1);
            let (item_area, figure_area) = rig.areas();
            let image = rig.show(gpu, None, dressed(ItemShape::Hatchet), BOTH);
            assert_eq!(
                differences_inside(&image, &rig.backdrop, item_area),
                0,
                "{name}: the empty slot shows something"
            );
            // The figure still is drawn.
            assert!(
                drawn(&image, &rig.backdrop, figure_area).is_some(),
                "{name}"
            );
        }
    });
}

#[test]
fn a_turn_of_a_whole_circle_draws_what_turn_0_draws_and_a_turn_does_turn_the_item() {
    with_gpu(|gpu| {
        let mut rig = Rig::new(gpu, WIDE, WIDE.1);
        let (item_area, _) = rig.areas();
        for shape in ItemShape::ALL {
            let at = |rig: &mut Rig, turn: f32| {
                rig.show(gpu, Some((shape, turn)), Gear::NONE, (ITEM_WINDOW, NOTHING))
            };
            let start = at(&mut rig, 0.0);
            for turn in [TAU, -TAU, 2.0 * TAU, 4.0 * TAU, 8.0 * TAU, f32::NAN] {
                let image = at(&mut rig, turn);
                assert!(
                    largest_difference(&start, &image) <= 1,
                    "{shape:?}: a turn of {turn} is not a turn of 0"
                );
            }
            // A turn that does not end is the same, still, and so is the same turn a circle on.
            let some = at(&mut rig, 1.0);
            let circle_on = at(&mut rig, 1.0 + TAU);
            assert!(largest_difference(&some, &circle_on) <= 1, "{shape:?}");
            // And the picture does turn: a turn of 1 radian is another picture than 0.
            assert!(
                differences_inside(&start, &some, item_area) > 200,
                "{shape:?} does not turn"
            );
        }
    });
}

#[test]
fn a_window_that_shows_nothing_draws_nothing_and_raises_no_error() {
    with_gpu(|gpu| {
        let (width, height) = (1280.0_f32, 720.0_f32);
        let window = |x: f32, y: f32, w: f32, h: f32| PreviewWindow {
            x,
            y,
            width: w,
            height: h,
        };
        let mut rig = Rig::new(gpu, WIDE, WIDE.1);
        let cases = [
            ("beyond the right edge", window(1.2, 0.1, 0.3, 0.5)),
            ("at the right edge", window(1.0, 0.1, 0.3, 0.5)),
            ("beyond the bottom edge", window(0.1, 1.5, 0.3, 0.3)),
            ("before the left edge", window(-0.5, 0.1, 0.3, 0.5)),
            ("before the top edge", window(0.1, -0.5, 0.3, 0.3)),
            ("empty", window(0.2, 0.2, 0.0, 0.0)),
            ("no width", window(0.2, 0.2, 0.0, 0.5)),
            ("no height", window(0.2, 0.2, 0.5, 0.0)),
            ("negative width", window(0.6, 0.2, -0.3, 0.5)),
            ("negative height", window(0.2, 0.6, 0.3, -0.5)),
            ("x not a number", window(f32::NAN, 0.2, 0.3, 0.5)),
            ("y not a number", window(0.2, f32::NAN, 0.3, 0.5)),
            ("width not a number", window(0.2, 0.2, f32::NAN, 0.5)),
            ("height not a number", window(0.2, 0.2, 0.3, f32::NAN)),
            ("width infinite", window(0.2, 0.2, f32::INFINITY, 0.5)),
            ("x minus infinity", window(f32::NEG_INFINITY, 0.2, 0.3, 0.5)),
            ("7 pixels wide", window(0.2, 0.2, 7.0 / width, 0.5)),
            ("7 pixels high", window(0.2, 0.2, 0.5, 7.0 / height)),
            ("1 pixel", window(0.2, 0.2, 1.0 / width, 1.0 / height)),
            ("a hair of the picture", window(0.9999, 0.2, 0.5, 0.5)),
        ];
        for (what, case) in cases {
            let image = rig.show(
                gpu,
                Some((ItemShape::Maul, 0.5)),
                dressed(ItemShape::Maul),
                (case, case),
            );
            assert!(image.rgba == rig.backdrop.rgba, "{what} draws something");
        }
        // One window that shows nothing leaves the other as it would be alone.
        let alone = rig.show(
            gpu,
            Some((ItemShape::Maul, 0.5)),
            dressed(ItemShape::Maul),
            BOTH,
        );
        let item_alone = rig.show(
            gpu,
            Some((ItemShape::Maul, 0.5)),
            dressed(ItemShape::Maul),
            (ITEM_WINDOW, NOTHING),
        );
        let figure_alone = rig.show(
            gpu,
            Some((ItemShape::Maul, 0.5)),
            dressed(ItemShape::Maul),
            (NOTHING, FIGURE_WINDOW),
        );
        let (item_area, figure_area) = rig.areas();
        for (what, case) in cases {
            let image = rig.show(
                gpu,
                Some((ItemShape::Maul, 0.5)),
                dressed(ItemShape::Maul),
                (ITEM_WINDOW, case),
            );
            assert!(
                image.rgba == item_alone.rgba,
                "{what} beside the item's window"
            );
            let image = rig.show(
                gpu,
                Some((ItemShape::Maul, 0.5)),
                dressed(ItemShape::Maul),
                (case, FIGURE_WINDOW),
            );
            assert!(
                image.rgba == figure_alone.rgba,
                "{what} beside the figure's window"
            );
        }
        // The two alone make the two together: the windows do not disturb one another.
        for y in 0..alone.height {
            for x in 0..alone.width {
                let from = if item_area.contains(x, y) {
                    &item_alone
                } else if figure_area.contains(x, y) {
                    &figure_alone
                } else {
                    &rig.backdrop
                };
                assert_eq!(alone.pixel(x, y), from.pixel(x, y), "at {x}, {y}");
            }
        }
        // The smallest a window may be is drawn into, with nothing leaking beyond it.
        let least = LEAST_SIDE as f32;
        let small = window(0.3, 0.3, least / width, least / height);
        let image = rig.show(
            gpu,
            Some((ItemShape::Maul, 0.5)),
            Gear::NONE,
            (small, NOTHING),
        );
        let area = Area::of(small, WIDE);
        assert_eq!((area.width(), area.height()), (8, 8));
        assert_eq!(
            first_difference_outside(&image, &rig.backdrop, &[area]),
            None
        );
        assert!(
            drawn(&image, &rig.backdrop, area).is_some(),
            "8 pixels is drawn into"
        );
    });
}

#[test]
fn a_window_beyond_the_picture_is_cut_to_it() {
    with_gpu(|gpu| {
        let mut rig = Rig::new(gpu, WIDE, WIDE.1);
        for (what, window) in [
            (
                "past the left and the top",
                PreviewWindow {
                    x: -0.2,
                    y: -0.1,
                    width: 0.6,
                    height: 0.7,
                },
            ),
            (
                "past the right and the bottom",
                PreviewWindow {
                    x: 0.5,
                    y: 0.4,
                    width: 0.9,
                    height: 0.9,
                },
            ),
            (
                "the whole picture and more",
                PreviewWindow {
                    x: -1.0,
                    y: -1.0,
                    width: 3.0,
                    height: 3.0,
                },
            ),
            (
                "far past everything",
                PreviewWindow {
                    x: -1e30,
                    y: -1e30,
                    width: 2e30,
                    height: 2e30,
                },
            ),
            (
                "a hair too wide",
                PreviewWindow {
                    x: 0.5,
                    y: 0.0,
                    width: 0.5 + 1e-6,
                    height: 1.0,
                },
            ),
        ] {
            let area = Area::of(window, WIDE);
            for (name, windows) in [("item", (window, NOTHING)), ("figure", (NOTHING, window))] {
                let image = rig.show(
                    gpu,
                    Some((ItemShape::Hatchet, 0.5)),
                    dressed(ItemShape::Maul),
                    windows,
                );
                assert_eq!(
                    first_difference_outside(&image, &rig.backdrop, &[area]),
                    None,
                    "{what}: the {name} leaves its window"
                );
                let found = drawn(&image, &rig.backdrop, area).expect("drawn");
                assert!(
                    area.holds_whole(found),
                    "{what}: the {name} is cut: {found:?}"
                );
            }
        }
    });
}

#[test]
fn a_frame_without_a_preview_is_drawn_as_it_was_whatever_came_between() {
    with_gpu(|gpu| {
        let world = &shared_scene().world;
        let size = WIDE;
        let lines = 540;
        let draw = |target: &mut Offscreen, frame: &Frame| {
            Image::new(size, target.render(gpu, frame).expect("drawn"))
        };
        // Another moment of the game, in another place: what a renderer keeps of it, were a preview
        // to leave it as it is, would show in the next frame of the game.
        let elsewhere = script::frame(
            world,
            &views::named(world, "forest-clearing").expect("the view exists"),
            lines,
            4.1,
            Some(Weapon::Hatchet),
        );
        for (name, weapon) in [("ravine-fight", Some(Weapon::Maul)), ("item-get", None)] {
            let view = views::named(world, name).expect("the view exists");
            let game = script::frame(world, &view, lines, 1.3, weapon);
            assert!(game.preview.is_none());
            let shown = Frame {
                preview: Some(preview(
                    Some((ItemShape::Maul, 1.0)),
                    dressed(ItemShape::Hatchet),
                    BOTH,
                )),
                ..game.clone()
            };
            let mut fresh = Offscreen::new(gpu, size, shared_scene());
            let alone = draw(&mut fresh, &game);
            assert!(alone.distinct_colours() > 1000, "{name} draws a world");
            let shown_alone = draw(&mut fresh, &shown);
            // A renderer that drew another moment and then a preview draws the game's moment as one
            // that never did.
            let mut used = Offscreen::new(gpu, size, shared_scene());
            let _ = draw(&mut used, &elsewhere);
            let between = draw(&mut used, &shown);
            let after = draw(&mut used, &game);
            assert!(
                after.rgba == alone.rgba,
                "{name}: a preview left its mark on the world"
            );
            assert!(
                between.rgba != alone.rgba,
                "{name}: the preview is the world"
            );
            // And a preview is the same after a world as after none, and after a second preview.
            assert!(
                between.rgba == shown_alone.rgba,
                "{name}: a preview after a world differs"
            );
            let again = draw(&mut used, &shown);
            assert!(
                again.rgba == between.rgba,
                "{name}: a second preview differs"
            );
        }
    });
}

#[test]
fn a_preview_is_graded_and_laid_over_like_any_other_picture() {
    with_gpu(|gpu| {
        let mut rig = Rig::new(gpu, WIDE, WIDE.1);
        let (item_area, figure_area) = rig.areas();
        let shown = preview(
            Some((ItemShape::Maul, 0.5)),
            dressed(ItemShape::Hatchet),
            BOTH,
        );
        let plain = rig.draw(gpu, &frame(shown.clone(), WIDE.1));

        // The dim multiplies the picture, models and backdrop alike.
        let dimmed = rig.draw(
            gpu,
            &Frame {
                dim: 0.5,
                ..frame(shown.clone(), WIDE.1)
            },
        );
        let [r, g, b] = BACKDROP;
        let backdrop = dimmed.pixel(5, 5);
        for (found, expected) in backdrop.into_iter().zip([r, g, b]) {
            assert!(
                (f32::from(found) - f32::from(expected) / 2.0).abs() <= 1.0,
                "{found} against half of {expected}"
            );
        }
        // The brightest pixel of the figure's window is half as bright.
        let (x, y) = (figure_area.top..figure_area.bottom)
            .flat_map(|y| (figure_area.left..figure_area.right).map(move |x| (x, y)))
            .max_by(|&(ax, ay), &(bx, by)| {
                plain.luminance(ax, ay).total_cmp(&plain.luminance(bx, by))
            })
            .expect("a window of pixels");
        let (lit, dim) = (plain.luminance(x, y), dimmed.luminance(x, y));
        assert!(
            lit > 100.0 && (dim - lit / 2.0).abs() <= 1.5,
            "{dim} against half of {lit}"
        );

        // A fade to black leaves nothing but black.
        let black = rig.draw(
            gpu,
            &Frame {
                fade: 0.0,
                ..frame(shown.clone(), WIDE.1)
            },
        );
        assert!(black.pixels().iter().all(|pixel| pixel[..3] == [0, 0, 0]));

        // A hurt reddens the backdrop.
        let hurt = rig.draw(
            gpu,
            &Frame {
                hurt: 1.0,
                ..frame(shown, WIDE.1)
            },
        );
        assert!(hurt.pixel(5, 5)[0] > plain.pixel(5, 5)[0] + 20);

        // The overlay goes over the picture: a panel all round a hole where the item's window is
        // hides the backdrop and the figure and leaves the item as it is.
        let mut canvas = Canvas::new(PictureSize::new(WIDE, OVERLAY_LINES));
        let panel = [200, 30, 30, 255];
        let (left, top) = (item_area.left as i32, item_area.top as i32);
        let (right, bottom) = (item_area.right as i32, item_area.bottom as i32);
        for rect in [
            Rect {
                x: 0,
                y: 0,
                w: 1280,
                h: top,
            },
            Rect {
                x: 0,
                y: bottom,
                w: 1280,
                h: 720 - bottom,
            },
            Rect {
                x: 0,
                y: top,
                w: left,
                h: bottom - top,
            },
            Rect {
                x: right,
                y: top,
                w: 1280 - right,
                h: bottom - top,
            },
        ] {
            canvas.fill(rect, panel);
        }
        let overlay = canvas.finish();
        rig.target.set_overlay(gpu, Some(&overlay));
        let covered = rig.draw(
            gpu,
            &frame(
                preview(
                    Some((ItemShape::Maul, 0.5)),
                    dressed(ItemShape::Hatchet),
                    BOTH,
                ),
                WIDE.1,
            ),
        );
        rig.target.set_overlay(gpu, None);
        for y in 0..720 {
            for x in 0..1280 {
                if item_area.contains(x, y) {
                    assert_eq!(
                        covered.pixel(x, y),
                        plain.pixel(x, y),
                        "the hole at {x}, {y}"
                    );
                } else {
                    assert_eq!(covered.pixel(x, y), panel, "the panel at {x}, {y}");
                }
            }
        }
    });
}

/// The pixels of `area` of `image` as a picture of their own.
fn crop(image: &Image, area: Area) -> Image {
    let mut rgba = Vec::with_capacity(area.width() * area.height() * 4);
    for y in area.top..area.bottom {
        let row = (y * image.width + area.left) * 4;
        rgba.extend_from_slice(&image.rgba[row..row + area.width() * 4]);
    }
    Image::new((area.width() as u32, area.height() as u32), rgba)
}

/// `cells`, all of one size, in rows of `columns` with a pale line of 4 pixels between them.
fn sheet(cells: &[Image], columns: usize) -> Image {
    const GAP: usize = 4;
    let (cell_width, cell_height) = (cells[0].width, cells[0].height);
    let rows = cells.len().div_ceil(columns);
    let width = columns * cell_width + (columns - 1) * GAP;
    let height = rows * cell_height + (rows - 1) * GAP;
    let mut rgba = [90, 90, 96, 255].repeat(width * height);
    for (index, cell) in cells.iter().enumerate() {
        let (left, top) = (
            (index % columns) * (cell_width + GAP),
            (index / columns) * (cell_height + GAP),
        );
        for y in 0..cell_height {
            let to = ((top + y) * width + left) * 4;
            let from = y * cell_width * 4;
            rgba[to..to + cell_width * 4].copy_from_slice(&cell.rgba[from..from + cell_width * 4]);
        }
    }
    Image::new((width as u32, height as u32), rgba)
}

/// Writes the pictures to look at under `target/shots/`: each item in the item window of a frame
/// like the screen's, the six together as `preview-items.png` in the order of `ItemShape::ALL`
/// (the hatchet, the maul, the cap, the coat, the boots, the herb; three to a row), and the figure
/// bare, dressed with the hatchet and dressed with the maul as `preview-figure.png`.
#[test]
fn the_pictures_of_the_preview_are_written_to_target_shots() {
    with_gpu(|gpu| {
        let mut rig = Rig::new(gpu, WIDE, WIDE.1);
        let (item_area, figure_area) = rig.areas();
        let mut items = Vec::new();
        for shape in ItemShape::ALL {
            let image = rig.show(gpu, Some((shape, 0.5)), Gear::NONE, BOTH);
            save(&format!("preview-item-{shape:?}.png"), &image);
            items.push(crop(&image, item_area));
        }
        let sheet_of_items = sheet(&items, 3);
        save("preview-items.png", &sheet_of_items);
        let mut figures = Vec::new();
        for (name, gear) in [
            ("bare", Gear::NONE),
            ("hatchet", dressed(ItemShape::Hatchet)),
            ("maul", dressed(ItemShape::Maul)),
        ] {
            let image = rig.show(gpu, Some((ItemShape::Maul, 0.5)), gear, BOTH);
            save(&format!("preview-figure-{name}.png"), &image);
            figures.push(crop(&image, figure_area));
        }
        let sheet_of_figures = sheet(&figures, 3);
        save("preview-figure.png", &sheet_of_figures);
        // The sheets are made of what was drawn: they hold more than the backdrop.
        assert!(sheet_of_items.distinct_colours() > 500);
        assert!(sheet_of_figures.distinct_colours() > 500);
    });
}
