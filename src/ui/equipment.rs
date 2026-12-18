//! The equipment screen on the overlay: what it shows ([`EquipmentState`], made from the player's
//! [`Choice`] and the [`Loadout`]), where everything stands ([`layout`]) and its drawing
//! ([`draw`]). Pure: no GPU, no window and no clock.
//!
//! **The idea.** Two framed windows hold the 3D, the mannequin on the left and the chosen item on
//! the right, and between them the four slots stand in a column, the chosen one lit and pointing at
//! the item. Under the item are its name, between arrows when the slot holds more than one, a mark
//! when it is the one worn, a pip for each item of the slot and what E will do; under the figure is
//! the load, its number and a gauge with a notch at the running limit. The screen is opaque
//! everywhere but the two windows, which it leaves transparent (alpha 0) so the picture's models
//! show through them (`docs/technical/rendering.md`, The equipment screen).
//!
//! **The layout** is drawn for an overlay of 1280 x 720 (the boxes of `docs/design/look.md`,
//! Screens) and scaled whole to fit the overlay: by its height at 16:9 and wider, where it stands
//! in the middle with more ground at its sides, and by its width in a narrower one (4:3), where it
//! stands in the middle with more ground above and below. So nothing overlaps or leaves the canvas
//! at any shape, and the windows the preview draws in are the layout's own boxes
//! ([`EquipmentLayout::item_window`]), so a hole and its window cannot disagree.

use glam::Vec2;

use super::shape::{coverage, sd_box, sd_convex, smoothstep};
use super::text::{self, Style};
use crate::art::noise::{hash, plane, unit};
use crate::art::paint::{Ramp, hex};
use crate::font::ASCENT;
use crate::game::items::{Loadout, Slot};
use crate::game::texts;
use crate::game::tuning::{LOAD_CAPACITY, RUN_LOAD_LIMIT};
use crate::pixels::{Canvas, Colour, Rect};
use crate::render::{PictureSize, PreviewWindow};
use crate::world::markers::ItemKind;

/// The slot the screen shows and which of its items, by its place among the things of the pack
/// that go in the slot, in the order they were taken (`Pack::things_for`). What the window keeps
/// while the screen is open; the moves are pure and wrap round at both ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choice {
    pub slot: Slot,
    pub index: usize,
}

impl Choice {
    /// The screen as it opens: the weapon slot, on the weapon worn.
    pub fn open(loadout: &Loadout) -> Choice {
        Choice::at(Slot::Weapon, loadout)
    }

    /// `slot`, on the item it wears, or on its first item when it wears none.
    pub fn at(slot: Slot, loadout: &Loadout) -> Choice {
        let worn = loadout.worn().item(slot);
        let index = loadout
            .pack()
            .things_for(slot)
            .position(|kind| Some(kind) == worn)
            .unwrap_or(0);
        Choice { slot, index }
    }

    /// The slot under this one (the legs go round to the weapon), on its worn item.
    pub fn next_slot(self, loadout: &Loadout) -> Choice {
        Choice::at(
            Slot::ALL[(self.slot.index() + 1) % Slot::ALL.len()],
            loadout,
        )
    }

    /// The slot above this one (the weapon goes round to the legs), on its worn item.
    pub fn previous_slot(self, loadout: &Loadout) -> Choice {
        let count = Slot::ALL.len();
        Choice::at(Slot::ALL[(self.slot.index() + count - 1) % count], loadout)
    }

    /// The slot's next item (the last goes round to the first); an empty slot stays as it is.
    pub fn next_item(self, loadout: &Loadout) -> Choice {
        self.step(loadout, 1)
    }

    /// The slot's item before this one (the first goes round to the last).
    pub fn previous_item(self, loadout: &Loadout) -> Choice {
        self.step(loadout, -1)
    }

    /// The item shown, or `None` for a slot with nothing in the pack.
    pub fn shown(self, loadout: &Loadout) -> Option<ItemKind> {
        let count = count(self.slot, loadout);
        loadout
            .pack()
            .things_for(self.slot)
            .nth(self.index.min(count.saturating_sub(1)))
    }

    fn step(self, loadout: &Loadout, by: isize) -> Choice {
        let count = count(self.slot, loadout) as isize;
        if count == 0 {
            return self;
        }
        let index = (self.index as isize).min(count - 1);
        Choice {
            slot: self.slot,
            index: (index + by).rem_euclid(count) as usize,
        }
    }
}

/// How many things of the pack go in `slot`.
fn count(slot: Slot, loadout: &Loadout) -> usize {
    loadout.pack().things_for(slot).count()
}

/// What E does on the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// Wear the shown item in its slot, in place of what the slot wears.
    Wear,
    /// Take off the shown item, which is the one worn.
    TakeOff,
    /// Nothing: the slot is empty.
    Nothing,
}

/// The item the screen shows: which, its place among the slot's items and how many there are, and
/// whether it is the one worn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shown {
    pub item: ItemKind,
    pub index: usize,
    pub count: usize,
    pub worn: bool,
}

/// Everything the screen shows. Two equal states draw the same pixels, so the window makes the
/// overlay again only when it changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EquipmentState {
    pub slot: Slot,
    /// The item shown, or `None` when the slot has nothing to choose.
    pub shown: Option<Shown>,
    /// The load in tenths, as the screen writes it.
    pub load_tenths: u32,
    /// Whether the load is over the running limit, where the player cannot run.
    pub too_heavy: bool,
}

impl EquipmentState {
    /// What the screen shows of `loadout` on `choice`.
    pub fn new(choice: Choice, loadout: &Loadout) -> EquipmentState {
        let count = count(choice.slot, loadout);
        let shown = choice.shown(loadout).map(|item| Shown {
            item,
            index: choice.index.min(count - 1),
            count,
            worn: loadout.worn().item(choice.slot) == Some(item),
        });
        let load = loadout.worn().load();
        EquipmentState {
            slot: choice.slot,
            shown,
            load_tenths: (load * 10.0).round() as u32,
            // The rule of `player::running`: a load at the limit still runs.
            too_heavy: load > RUN_LOAD_LIMIT,
        }
    }

    /// What E does.
    pub fn act(&self) -> Act {
        match self.shown {
            None => Act::Nothing,
            Some(Shown { worn: true, .. }) => Act::TakeOff,
            Some(_) => Act::Wear,
        }
    }

    /// The load as the screen writes it: `x.x / 18.0`.
    pub fn load_text(&self) -> String {
        format!(
            "{}.{} / {:.1}",
            self.load_tenths / 10,
            self.load_tenths % 10,
            LOAD_CAPACITY
        )
    }
}

/// The width and height of the overlay the boxes are drawn for, in pixels.
pub const DESIGN: (f32, f32) = (1280.0, 720.0);

/// The boxes at 1280 x 720, in pixels: left, top, width, height.
const FIGURE: [f32; 4] = [52.0, 56.0, 456.0, 460.0];
const ITEM: [f32; 4] = [740.0, 56.0, 488.0, 460.0];
/// The four slots' plates: a column of plates 60 high with 16 between, round the windows' middle.
const SLOT_LEFT: f32 = 536.0;
const SLOT_WIDTH: f32 = 176.0;
const SLOT_HEIGHT: f32 = 60.0;
const SLOT_STEP: f32 = 76.0;
const SLOT_TOP: f32 = 142.0;
const NAME: [f32; 4] = [740.0, 544.0, 488.0, 52.0];
const WORN: [f32; 4] = [740.0, 612.0, 136.0, 36.0];
const PIPS: [f32; 4] = [888.0, 612.0, 108.0, 36.0];
const PROMPT: [f32; 4] = [1008.0, 612.0, 220.0, 36.0];
const LOAD: [f32; 4] = [52.0, 544.0, 456.0, 52.0];
const GAUGE: [f32; 4] = [52.0, 620.0, 456.0, 20.0];
const HEAVY: [f32; 4] = [52.0, 652.0, 456.0, 36.0];
/// The width of the metal frame round each window, outside it, at 720 lines.
pub const FRAME: f32 = 14.0;
/// How far the chosen slot's pointer reaches beyond its plate toward the item, at 720 lines.
pub const POINTER: f32 = 10.0;

/// The text's size at 720 lines: 4 canvas pixels for each pixel of the font, as the cue's name.
const TEXT_SCALE: f32 = 4.0;

/// Every box of the screen on an overlay, in its pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EquipmentLayout {
    /// Canvas pixels for each pixel of the 1280 x 720 design.
    pub scale: f32,
    /// The figure's window and the item's: the holes.
    pub figure: Rect,
    pub item: Rect,
    /// The four slots' plates, in [`Slot::ALL`]'s order.
    pub slots: [Rect; 4],
    /// The item's name, between its arrows.
    pub name: Rect,
    /// The worn mark, at the left under the name.
    pub worn: Rect,
    /// The pips, one for each item of the slot, under the name's middle.
    pub pips: Rect,
    /// What E does, at the right under the name.
    pub prompt: Rect,
    /// The load's label and number.
    pub load: Rect,
    /// The load's gauge.
    pub gauge: Rect,
    /// The line that says the load is too heavy to run.
    pub heavy: Rect,
}

impl EquipmentLayout {
    /// The item's window for the preview, as shares of the overlay of `size`.
    pub fn item_window(&self, size: PictureSize) -> PreviewWindow {
        share(self.item, size)
    }

    /// The figure's window for the preview, as shares of the overlay of `size`.
    pub fn figure_window(&self, size: PictureSize) -> PreviewWindow {
        share(self.figure, size)
    }

    /// The box of `window`'s frame, the window included.
    pub fn frame_of(&self, window: Rect) -> Rect {
        let width = self.px(FRAME);
        Rect {
            x: window.x - width,
            y: window.y - width,
            w: window.w + 2 * width,
            h: window.h + 2 * width,
        }
    }

    /// The text's scale.
    pub fn text_scale(&self) -> f32 {
        TEXT_SCALE * self.scale
    }

    /// Every box by its name in `docs/design/look.md`'s table, the windows with their frames.
    pub fn boxes(&self) -> [(&'static str, Rect); 13] {
        [
            ("Figure window", self.figure),
            ("Item window", self.item),
            ("Weapon slot", self.slots[0]),
            ("Head slot", self.slots[1]),
            ("Body slot", self.slots[2]),
            ("Legs slot", self.slots[3]),
            ("Name", self.name),
            ("Worn mark", self.worn),
            ("Pips", self.pips),
            ("Prompt", self.prompt),
            ("Load", self.load),
            ("Gauge", self.gauge),
            ("Too heavy", self.heavy),
        ]
    }

    /// `length` design pixels in canvas pixels, rounded.
    fn px(&self, length: f32) -> i32 {
        (length * self.scale).round() as i32
    }
}

/// `rect` as shares of `size`.
fn share(rect: Rect, size: PictureSize) -> PreviewWindow {
    let (width, height) = (size.width as f32, size.height as f32);
    PreviewWindow {
        x: rect.x as f32 / width,
        y: rect.y as f32 / height,
        width: rect.w as f32 / width,
        height: rect.h as f32 / height,
    }
}

/// The boxes on an overlay of `size`: the design of 1280 x 720 scaled to fit it whole and set in
/// its middle.
pub fn layout(size: PictureSize) -> EquipmentLayout {
    let (width, height) = (size.width as f32, size.height as f32);
    let scale = (height / DESIGN.1).min(width / DESIGN.0);
    let origin = Vec2::new(
        (width - DESIGN.0 * scale) / 2.0,
        (height - DESIGN.1 * scale) / 2.0,
    );
    // Each edge is rounded on its own, so two boxes that touch in the design still touch.
    let place = |[x, y, w, h]: [f32; 4]| {
        let left = (origin.x + x * scale).round() as i32;
        let top = (origin.y + y * scale).round() as i32;
        let right = (origin.x + (x + w) * scale).round() as i32;
        let bottom = (origin.y + (y + h) * scale).round() as i32;
        Rect {
            x: left,
            y: top,
            w: right - left,
            h: bottom - top,
        }
    };
    let slot = |index: usize| {
        place([
            SLOT_LEFT,
            SLOT_TOP + index as f32 * SLOT_STEP,
            SLOT_WIDTH,
            SLOT_HEIGHT,
        ])
    };
    EquipmentLayout {
        scale,
        figure: place(FIGURE),
        item: place(ITEM),
        slots: [slot(0), slot(1), slot(2), slot(3)],
        name: place(NAME),
        worn: place(WORN),
        pips: place(PIPS),
        prompt: place(PROMPT),
        load: place(LOAD),
        gauge: place(GAUGE),
        heavy: place(HEAVY),
    }
}

/// The colours, as display values. Their scores with the `color-pairs` script are in the test that
/// pins them and in `docs/design/look.md`, Screens.
///
/// The ground's tone at its middle: a dark warm brown grey, as the HUD's metal is warm.
pub const GROUND: u32 = 0x1c1916;
/// The pale text: the cue's name's colour.
pub const PALE: u32 = 0xe6dcc3;
/// The text of what is not chosen, and the load's label.
pub const MUTED: u32 = 0x8a8170;
/// The wells: the name's plate and the plates of the slots not chosen.
pub const WELL: u32 = 0x0e0d0c;
/// The lit gold of the chosen slot's rim and pointer, and of the worn mark.
pub const GOLD_LIT: u32 = 0xc9a24a;
/// The gauge's empty part.
pub const GAUGE_EMPTY: u32 = 0x2b2622;
/// The gauge's filled part while the player can run, and over the limit.
pub const LOAD_UNDER: u32 = 0xb3a684;
pub const LOAD_OVER: u32 = 0xb4482a;
/// The line that says the load is too heavy to run.
pub const WARNING: u32 = 0xd86a45;
/// The dim gold of the rims that carry no meaning: the name's plate, the gauge, the keycap.
const GOLD_DIM: u32 = 0x6e5f40;
/// The rim of a slot not chosen.
const RIM_DIM: u32 = 0x3a332a;
/// The face of the chosen slot's plate and of the keycap.
const FACE: u32 = 0x2e2822;

/// The pairs that carry meaning: what must be told apart, with the user's colour vision.
pub const PAIRS: [(&str, u32, u32); 11] = [
    ("pale text on the ground", PALE, GROUND),
    ("pale text on a well", PALE, WELL),
    ("pale text on the chosen slot's face", PALE, FACE),
    ("muted text on a well", MUTED, WELL),
    ("chosen text against the others", PALE, MUTED),
    ("chosen rim against the others", GOLD_LIT, RIM_DIM),
    ("worn mark on the ground", GOLD_LIT, GROUND),
    (
        "load under the limit, filled and empty",
        LOAD_UNDER,
        GAUGE_EMPTY,
    ),
    (
        "load over the limit, filled and empty",
        LOAD_OVER,
        GAUGE_EMPTY,
    ),
    ("load under against over the limit", LOAD_UNDER, LOAD_OVER),
    ("too heavy on the ground", WARNING, GROUND),
];

const SEED_GROUND: u32 = 0x4752_4e44;
const SEED_GRAIN: u32 = 0x4752_4e47;
const SEED_FRAME: u32 = 0x4652_4d45;

fn colour(rgb: u32) -> Colour {
    [(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8, 255]
}

fn with_alpha(rgb: u32, alpha: f32) -> Colour {
    let [r, g, b, _] = colour(rgb);
    [r, g, b, (alpha.clamp(0.0, 1.0) * 255.0).round() as u8]
}

fn to_colour(rgb: [f32; 3], alpha: f32) -> Colour {
    let byte = |value: f32| value.round().clamp(0.0, 255.0) as u8;
    [
        byte(rgb[0]),
        byte(rgb[1]),
        byte(rgb[2]),
        (alpha.clamp(0.0, 1.0) * 255.0).round() as u8,
    ]
}

fn scaled(rgb: [f32; 3], by: f32) -> [f32; 3] {
    rgb.map(|channel| channel * by)
}

fn mixed(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

/// Draws the screen of `state` over the whole of `canvas`, the windows left transparent.
pub fn draw(canvas: &mut Canvas, state: &EquipmentState) {
    let bounds = canvas.bounds();
    let size = PictureSize {
        width: bounds.w as u32,
        height: bounds.h as u32,
    };
    let layout = layout(size);
    ground(canvas, &layout);
    for window in [layout.figure, layout.item] {
        frame(canvas, &layout, window);
    }
    slots(canvas, &layout, state.slot);
    shown(canvas, &layout, state.shown);
    load(canvas, &layout, state);
    for window in [layout.figure, layout.item] {
        canvas.fill(window, [0; 4]);
    }
}

/// The ground under everything: a dark warm tone, mottled in broad patches, darker toward the
/// corners, with a faint grain so that its slow ramps show no steps.
fn ground(canvas: &mut Canvas, layout: &EquipmentLayout) {
    let bounds = canvas.bounds();
    let ramp = Ramp::new(&[(0.0, 0x100e0c), (0.5, GROUND), (1.0, 0x2a2520)]);
    // The mottle is read on a coarse grid and mixed between its points, which is all its broad
    // patches need, at a small share of the cost.
    const CELL: i32 = 8;
    let (columns, rows) = (bounds.w / CELL + 2, bounds.h / CELL + 2);
    let design = 1.0 / layout.scale.max(0.01);
    let grid: Vec<f32> = (0..rows)
        .flat_map(|row| (0..columns).map(move |column| (column, row)))
        .map(|(column, row)| {
            let (x, y) = (
                (column * CELL) as f32 * design,
                (row * CELL) as f32 * design,
            );
            plane::fractal(SEED_GROUND, x / 150.0, y / 150.0, 3, 0.5)
        })
        .collect();
    let middle = Vec2::new(bounds.w as f32, bounds.h as f32) * 0.5;
    for y in 0..bounds.h {
        let (row, down) = (y / CELL, (y % CELL) as f32 / CELL as f32);
        for x in 0..bounds.w {
            let (column, across) = (x / CELL, (x % CELL) as f32 / CELL as f32);
            let at = |c: i32, r: i32| grid[(r * columns + c) as usize];
            let top = at(column, row) + (at(column + 1, row) - at(column, row)) * across;
            let bottom =
                at(column, row + 1) + (at(column + 1, row + 1) - at(column, row + 1)) * across;
            let mottle = top + (bottom - top) * down;
            let from_middle = ((Vec2::new(x as f32, y as f32) - middle) / middle).length();
            let shade = 1.0 - 0.35 * smoothstep(0.55, 1.45, from_middle);
            let grain = (unit(hash(SEED_GRAIN, x, y)) - 0.5) * 2.0;
            let tone = ramp.at(0.5 + 1.5 * (mottle - 0.5));
            let rgb = scaled(tone, shade).map(|channel| channel + grain);
            canvas.set(x, y, to_colour(rgb, 1.0));
        }
    }
}

/// The metal frame round `window`: a raised band of the HUD's mottled metal, lit from the upper
/// left, with a gold line along its outer edge and a dark lip along the hole.
fn frame(canvas: &mut Canvas, layout: &EquipmentLayout, window: Rect) {
    let s = layout.scale;
    let width = FRAME * s;
    let outer = layout.frame_of(window);
    let metal = Ramp::new(&[
        (0.0, 0x0f0d0c),
        (0.30, 0x1c1a18),
        (0.5, crate::ui::hud::METAL),
        (0.70, 0x313633),
        (0.90, 0x3e4642),
        (1.0, 0x55605b),
    ]);
    let centre = Vec2::new(
        window.x as f32 + window.w as f32 / 2.0,
        window.y as f32 + window.h as f32 / 2.0,
    );
    let hole_half = Vec2::new(window.w as f32, window.h as f32) / 2.0;
    let outer_half = Vec2::new(outer.w as f32, outer.h as f32) / 2.0;
    let light = Vec2::new(-0.6, -0.8);
    let gold = hex(GOLD_DIM);
    let lip = hex(0x070605);
    for y in outer.y - 1..outer.y + outer.h + 1 {
        for x in outer.x - 1..outer.x + outer.w + 1 {
            if window.contains(x, y) {
                continue;
            }
            let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
            let edge = sd_box(p, centre, outer_half, 7.0 * s);
            let alpha = coverage(edge);
            if alpha <= 0.0 {
                continue;
            }
            let from_hole = sd_box(p, centre, hole_half, 0.0);
            let along = (from_hole / width).clamp(0.0, 1.0);
            // Which way the band faces: out from the hole, so the light falls on the outer bevel
            // of the top and left and on the inner bevel of the bottom and right.
            let nearest = p.clamp(centre - hole_half, centre + hole_half);
            let facing = (p - nearest).normalize_or_zero().dot(light);
            let bevel = if along < 0.3 {
                -facing * (1.0 - along / 0.3)
            } else if along > 0.7 {
                facing * (along - 0.7) / 0.3
            } else {
                0.0
            };
            let u = (p.x - centre.x) / s;
            let v = (p.y - centre.y) / s;
            let tone = 0.5 + 1.6 * (plane::fractal(SEED_FRAME, u / 9.0, v / 9.0, 4, 0.55) - 0.5);
            let mut rgb = scaled(metal.at(tone), 1.0 + 0.45 * bevel);
            let rim = coverage((edge + 2.2 * s).abs() - 0.9 * s);
            rgb = mixed(rgb, gold, rim);
            let shadow = 1.0 - smoothstep(0.0, 3.0 * s, from_hole);
            rgb = mixed(rgb, lip, 0.85 * shadow);
            canvas.blend(x, y, to_colour(rgb, alpha));
        }
    }
}

/// A plate: a box with round corners, its face shaded a little from top to bottom and a rim of
/// `rim_width` along its edge.
fn plate(canvas: &mut Canvas, rect: Rect, radius: f32, face: u32, rim: u32, rim_width: f32) {
    let centre = Vec2::new(
        rect.x as f32 + rect.w as f32 / 2.0,
        rect.y as f32 + rect.h as f32 / 2.0,
    );
    let half = Vec2::new(rect.w as f32, rect.h as f32) / 2.0;
    let (face, rim) = (hex(face), hex(rim));
    for y in rect.y - 1..rect.y + rect.h + 1 {
        let down = (y - rect.y) as f32 / rect.h.max(1) as f32;
        let face = scaled(face, 1.08 - 0.16 * down);
        for x in rect.x - 1..rect.x + rect.w + 1 {
            let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
            let edge = sd_box(p, centre, half, radius);
            let alpha = coverage(edge);
            if alpha <= 0.0 {
                continue;
            }
            let inside = coverage(edge + rim_width);
            canvas.blend(x, y, to_colour(mixed(rim, face, inside), alpha));
        }
    }
}

/// A convex shape of `corners`, filled with `rgb`.
fn polygon(canvas: &mut Canvas, corners: &[Vec2], rgb: u32) {
    let (low, high) = corners.iter().fold(
        (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN)),
        |(low, high), &corner| (low.min(corner), high.max(corner)),
    );
    for y in low.y.floor() as i32 - 1..high.y.ceil() as i32 + 1 {
        for x in low.x.floor() as i32 - 1..high.x.ceil() as i32 + 1 {
            let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
            let alpha = coverage(sd_convex(p, corners));
            if alpha > 0.0 {
                canvas.blend(x, y, with_alpha(rgb, alpha));
            }
        }
    }
}

/// A disc of `radius` round `centre`, or a ring `ring` wide when `ring` is given.
fn disc(canvas: &mut Canvas, centre: Vec2, radius: f32, ring: Option<f32>, rgb: u32) {
    let reach = radius.ceil() as i32 + 1;
    let (cx, cy) = (centre.x.floor() as i32, centre.y.floor() as i32);
    for y in cy - reach..cy + reach + 1 {
        for x in cx - reach..cx + reach + 1 {
            let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
            let d = (p - centre).length() - radius;
            let d = match ring {
                Some(width) => (d + width / 2.0).abs() - width / 2.0,
                None => d,
            };
            let alpha = coverage(d);
            if alpha > 0.0 {
                canvas.blend(x, y, with_alpha(rgb, alpha));
            }
        }
    }
}

/// Where a string stands in a box.
#[derive(Clone, Copy)]
enum Align {
    Left,
    Centre,
    Right,
}

/// The left edge and the top of the cell of `text` in `rect`: its capitals are centred down the
/// box.
fn place_text(text: &str, rect: Rect, align: Align, scale: f32) -> (i32, i32) {
    let width = text::size(text, scale).0;
    let x = match align {
        Align::Left => rect.x,
        Align::Centre => rect.x + (rect.w - width) / 2,
        Align::Right => rect.x + rect.w - width,
    };
    let caps = (ASCENT as f32 * scale).round() as i32;
    (x, rect.y + (rect.h - caps) / 2)
}

fn label(canvas: &mut Canvas, text: &str, rect: Rect, align: Align, rgb: u32, scale: f32) {
    let (x, y) = place_text(text, rect, align, scale);
    let style = Style {
        colour: colour(rgb),
        scale,
    };
    text::draw(canvas, text, x, y, style);
}

/// The four slots: the chosen one lit, with a gold rim, pale text and a pointer toward the item;
/// the others dim wells with muted text.
fn slots(canvas: &mut Canvas, layout: &EquipmentLayout, chosen: Slot) {
    let s = layout.scale;
    for (slot, rect) in Slot::ALL.into_iter().zip(layout.slots) {
        let name = texts::slot_name(slot);
        if slot == chosen {
            plate(canvas, rect, 6.0 * s, FACE, GOLD_LIT, 2.0 * s);
            label(canvas, name, rect, Align::Centre, PALE, layout.text_scale());
            let right = (rect.x + rect.w) as f32;
            let middle = rect.y as f32 + rect.h as f32 / 2.0;
            let half = 9.0 * s;
            polygon(
                canvas,
                &[
                    Vec2::new(right - 1.0, middle - half),
                    Vec2::new(right + POINTER * s, middle),
                    Vec2::new(right - 1.0, middle + half),
                ],
                GOLD_LIT,
            );
        } else {
            plate(canvas, rect, 6.0 * s, WELL, RIM_DIM, 1.25 * s);
            label(
                canvas,
                name,
                rect,
                Align::Centre,
                MUTED,
                layout.text_scale(),
            );
        }
    }
}

/// The arrows of the name's plate: where the left one's tip and the right one's are, and their half
/// height.
fn arrows(layout: &EquipmentLayout) -> (Vec2, Vec2, f32) {
    let s = layout.scale;
    let name = layout.name;
    let middle = name.y as f32 + name.h as f32 / 2.0;
    (
        Vec2::new(name.x as f32 + 16.0 * s, middle),
        Vec2::new((name.x + name.w) as f32 - 16.0 * s, middle),
        11.0 * s,
    )
}

/// How far an arrow reaches into the name's plate from its tip, at 720 lines.
const ARROW_LENGTH: f32 = 14.0;

/// The room between the arrows that the name may take.
pub fn name_room(layout: &EquipmentLayout) -> Rect {
    let (left, right, _) = arrows(layout);
    let gap = ((ARROW_LENGTH + 10.0) * layout.scale).round() as i32;
    let (from, to) = (left.x.round() as i32 + gap, right.x.round() as i32 - gap);
    Rect {
        x: from,
        y: layout.name.y,
        w: to - from,
        h: layout.name.h,
    }
}

/// The keycap of the prompt and where the word after it starts, for the word `verb`.
pub fn prompt_parts(layout: &EquipmentLayout, verb: &str) -> (Rect, i32) {
    let s = layout.scale;
    let rect = layout.prompt;
    let side = rect.h;
    let gap = (10.0 * s).round() as i32;
    let width = text::size(verb, layout.text_scale()).0;
    let cap_x = rect.x + rect.w - width - gap - side;
    (
        Rect {
            x: cap_x,
            y: rect.y,
            w: side,
            h: side,
        },
        cap_x + side + gap,
    )
}

/// The diamond of the worn mark and the box of its word.
pub fn worn_parts(layout: &EquipmentLayout) -> (Rect, Rect) {
    let rect = layout.worn;
    let side = rect.h;
    let gap = (10.0 * layout.scale).round() as i32;
    (
        Rect {
            x: rect.x,
            y: rect.y,
            w: side,
            h: side,
        },
        Rect {
            x: rect.x + side + gap,
            y: rect.y,
            w: rect.w - side - gap,
            h: rect.h,
        },
    )
}

/// Under the item: its name on its plate, between arrows when there is more than one; the worn
/// mark; the pips; and what E does. An empty slot shows only "Nothing" on the plate.
fn shown(canvas: &mut Canvas, layout: &EquipmentLayout, shown: Option<Shown>) {
    let s = layout.scale;
    let scale = layout.text_scale();
    plate(canvas, layout.name, 6.0 * s, WELL, GOLD_DIM, 1.5 * s);
    let Some(shown) = shown else {
        label(
            canvas,
            texts::NOTHING,
            name_room(layout),
            Align::Centre,
            MUTED,
            scale,
        );
        return;
    };
    let name = texts::item_name(shown.item);
    label(canvas, name, name_room(layout), Align::Centre, PALE, scale);
    if shown.count > 1 {
        let (left, right, half) = arrows(layout);
        let length = ARROW_LENGTH * s;
        polygon(
            canvas,
            &[
                left,
                left + Vec2::new(length, -half),
                left + Vec2::new(length, half),
            ],
            PALE,
        );
        polygon(
            canvas,
            &[
                right,
                right + Vec2::new(-length, half),
                right + Vec2::new(-length, -half),
            ],
            PALE,
        );
        let pips = layout.pips;
        let step = 26.0 * s;
        let middle = Vec2::new(
            pips.x as f32 + pips.w as f32 / 2.0,
            pips.y as f32 + pips.h as f32 / 2.0,
        );
        for index in 0..shown.count {
            let offset = (index as f32 - (shown.count - 1) as f32 / 2.0) * step;
            let at = middle + Vec2::new(offset, 0.0);
            if index == shown.index {
                disc(canvas, at, 7.0 * s, None, PALE);
            } else {
                disc(canvas, at, 7.0 * s, Some(1.8 * s), MUTED);
            }
        }
    }
    if shown.worn {
        let (mark, word) = worn_parts(layout);
        let centre = Vec2::new(
            mark.x as f32 + mark.w as f32 / 2.0,
            mark.y as f32 + mark.h as f32 / 2.0,
        );
        let half = 11.0 * s;
        polygon(
            canvas,
            &[
                centre + Vec2::new(0.0, -half),
                centre + Vec2::new(half, 0.0),
                centre + Vec2::new(0.0, half),
                centre + Vec2::new(-half, 0.0),
            ],
            GOLD_LIT,
        );
        label(canvas, texts::WORN, word, Align::Left, GOLD_LIT, scale);
    }
    let verb = if shown.worn {
        texts::TAKE_OFF
    } else {
        texts::WEAR
    };
    let (cap, word_x) = prompt_parts(layout, verb);
    plate(canvas, cap, 6.0 * s, FACE, MUTED, 1.5 * s);
    label(canvas, texts::KEY_ACT, cap, Align::Centre, PALE, scale);
    let word = Rect {
        x: word_x,
        ..layout.prompt
    };
    label(canvas, verb, word, Align::Left, PALE, scale);
}

/// The share of the gauge's length where its notch stands: the running limit.
pub fn notch_share() -> f32 {
    RUN_LOAD_LIMIT / LOAD_CAPACITY
}

/// Under the figure: the load's label and number, its gauge with a notch at the running limit, and
/// over the limit the gauge in rust and the line that says the load is too heavy to run.
fn load(canvas: &mut Canvas, layout: &EquipmentLayout, state: &EquipmentState) {
    let s = layout.scale;
    let scale = layout.text_scale();
    label(canvas, texts::LOAD, layout.load, Align::Left, MUTED, scale);
    let number = state.load_text();
    label(canvas, &number, layout.load, Align::Right, PALE, scale);
    let gauge = layout.gauge;
    plate(canvas, gauge, 4.0 * s, GAUGE_EMPTY, GOLD_DIM, 1.25 * s);
    let inset = (2.0 * s).round() as i32;
    let inner = gauge.inset(inset);
    let load = state.load_tenths as f32 / 10.0;
    let filled = ((load / LOAD_CAPACITY).clamp(0.0, 1.0) * inner.w as f32).round() as i32;
    if filled > 0 {
        let fill = if state.too_heavy {
            LOAD_OVER
        } else {
            LOAD_UNDER
        };
        plate(
            canvas,
            Rect { w: filled, ..inner },
            2.5 * s,
            fill,
            fill,
            0.0,
        );
    }
    let notch_x = inner.x as f32 + notch_share() * inner.w as f32;
    let reach = 5.0 * s;
    let half = 1.2 * s;
    polygon(
        canvas,
        &[
            Vec2::new(notch_x - half, gauge.y as f32 - reach),
            Vec2::new(notch_x + half, gauge.y as f32 - reach),
            Vec2::new(notch_x + half, (gauge.y + gauge.h) as f32 + reach),
            Vec2::new(notch_x - half, (gauge.y + gauge.h) as f32 + reach),
        ],
        PALE,
    );
    if state.too_heavy {
        label(
            canvas,
            texts::TOO_HEAVY,
            layout.heavy,
            Align::Left,
            WARNING,
            scale,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::combat::Weapon;
    use crate::world::markers::ItemKind::{
        GraveMaul, HealingHerb, HideCap, PaddedCoat, RustedHatchet, WrappedBoots,
    };

    const WIDE: PictureSize = PictureSize {
        width: 1280,
        height: 720,
    };

    /// Overlays from 21:9 to 4:3: every shape a window of the game has, at the overlay's 720
    /// lines (`PictureSize::new(size, OVERLAY_LINES)`).
    fn shapes() -> Vec<PictureSize> {
        [
            (2560, 1080),
            (1920, 800),
            (2048, 1080),
            (1920, 1080),
            (1366, 768),
            (1680, 1050),
            (1920, 1200),
            (1600, 1200),
            (1024, 768),
            (800, 600),
        ]
        .into_iter()
        .map(|size| PictureSize::new(size, crate::pixels::OVERLAY_LINES))
        .collect()
    }

    /// The fixed loadout of `--menu equipment`: all six taken, the cap, the coat and the boots
    /// worn, and `weapon`.
    fn dressed(weapon: Weapon) -> Loadout {
        Loadout::new(
            &[
                RustedHatchet,
                GraveMaul,
                HideCap,
                PaddedCoat,
                WrappedBoots,
                HealingHerb,
            ],
            &[HideCap, PaddedCoat, WrappedBoots],
        )
        .with_weapon(Some(weapon))
    }

    #[test]
    fn the_screen_opens_on_the_weapon_slot_on_the_weapon_worn() {
        let hatchet = dressed(Weapon::Hatchet);
        assert_eq!(
            Choice::open(&hatchet),
            Choice {
                slot: Slot::Weapon,
                index: 0
            }
        );
        let maul = dressed(Weapon::Maul);
        let open = Choice::open(&maul);
        assert_eq!(open.index, 1, "the maul was taken second");
        assert_eq!(open.shown(&maul), Some(GraveMaul));
        // A slot with items but none worn starts on the first taken.
        let unworn = Loadout::new(&[GraveMaul, RustedHatchet], &[]);
        assert_eq!(Choice::open(&unworn).shown(&unworn), Some(GraveMaul));
    }

    #[test]
    fn the_slots_go_down_and_up_in_order_and_round_and_each_starts_on_what_it_wears() {
        let loadout = dressed(Weapon::Maul);
        let mut choice = Choice::open(&loadout);
        let mut seen = vec![choice.slot];
        for _ in 0..4 {
            choice = choice.next_slot(&loadout);
            seen.push(choice.slot);
            assert_eq!(choice, Choice::at(choice.slot, &loadout));
        }
        assert_eq!(
            seen,
            [
                Slot::Weapon,
                Slot::Head,
                Slot::Body,
                Slot::Legs,
                Slot::Weapon
            ]
        );
        assert_eq!(choice.shown(&loadout), Some(GraveMaul), "back on the worn");
        let mut up = vec![];
        for _ in 0..4 {
            choice = choice.previous_slot(&loadout);
            up.push(choice.slot);
        }
        assert_eq!(up, [Slot::Legs, Slot::Body, Slot::Head, Slot::Weapon]);
        // Leaving a slot on an unworn item and coming back starts on the worn one again.
        let away = Choice::open(&loadout).next_item(&loadout);
        assert_eq!(away.shown(&loadout), Some(RustedHatchet));
        let back = away.next_slot(&loadout).previous_slot(&loadout);
        assert_eq!(back.shown(&loadout), Some(GraveMaul));
    }

    #[test]
    fn the_items_go_round_both_ways_and_an_empty_or_single_slot_stays() {
        let loadout = dressed(Weapon::Hatchet);
        let first = Choice::open(&loadout);
        let second = first.next_item(&loadout);
        assert_eq!(second.shown(&loadout), Some(GraveMaul));
        assert_eq!(
            second.next_item(&loadout),
            first,
            "the last goes round to the first"
        );
        assert_eq!(
            first.previous_item(&loadout),
            second,
            "and the first to the last"
        );
        assert_eq!(second.previous_item(&loadout), first);
        let head = Choice::at(Slot::Head, &loadout);
        assert_eq!(head.next_item(&loadout), head);
        assert_eq!(head.previous_item(&loadout), head);
        let bare = Loadout::default();
        let empty = Choice::at(Slot::Legs, &bare);
        assert_eq!(empty.next_item(&bare), empty);
        assert_eq!(empty.previous_item(&bare), empty);
        assert_eq!(empty.shown(&bare), None);
    }

    #[test]
    fn the_state_says_what_e_does_for_a_worn_an_unworn_and_an_empty_slot() {
        let loadout = dressed(Weapon::Hatchet);
        let worn = EquipmentState::new(Choice::open(&loadout), &loadout);
        assert_eq!(
            worn.shown,
            Some(Shown {
                item: RustedHatchet,
                index: 0,
                count: 2,
                worn: true
            })
        );
        assert_eq!(worn.act(), Act::TakeOff);
        let other = EquipmentState::new(Choice::open(&loadout).next_item(&loadout), &loadout);
        assert_eq!(
            other.shown,
            Some(Shown {
                item: GraveMaul,
                index: 1,
                count: 2,
                worn: false
            })
        );
        assert_eq!(other.act(), Act::Wear);
        let bare = Loadout::new(&[HideCap], &[]);
        let empty = EquipmentState::new(Choice::at(Slot::Legs, &bare), &bare);
        assert_eq!(empty.shown, None);
        assert_eq!(empty.act(), Act::Nothing);
        let unworn_cap = EquipmentState::new(Choice::at(Slot::Head, &bare), &bare);
        assert_eq!(unworn_cap.act(), Act::Wear);
        // A choice past the slot's items, as a pack can never shrink to, shows the last.
        let far = Choice {
            slot: Slot::Weapon,
            index: 9,
        };
        assert_eq!(EquipmentState::new(far, &loadout).shown, other.shown);
    }

    #[test]
    fn the_load_is_written_in_tenths_out_of_the_capacity_and_heavy_only_over_the_limit() {
        let hatchet = EquipmentState::new(
            Choice::open(&dressed(Weapon::Hatchet)),
            &dressed(Weapon::Hatchet),
        );
        assert_eq!(hatchet.load_tenths, 81);
        assert_eq!(hatchet.load_text(), "8.1 / 18.0");
        assert!(!hatchet.too_heavy);
        let maul =
            EquipmentState::new(Choice::open(&dressed(Weapon::Maul)), &dressed(Weapon::Maul));
        assert_eq!(maul.load_text(), "14.7 / 18.0");
        assert!(maul.too_heavy);
        // Either side of the limit of 10.8: the maul and the boots (10.6) run, the maul, the cap
        // and the boots (11.5) do not, as `player::running` decides.
        let under = Loadout::new(&[], &[GraveMaul, WrappedBoots]);
        let over = Loadout::new(&[], &[GraveMaul, WrappedBoots, HideCap]);
        let state = |loadout: &Loadout| EquipmentState::new(Choice::open(loadout), loadout);
        assert_eq!(state(&under).load_text(), "10.6 / 18.0");
        assert!(!state(&under).too_heavy);
        assert_eq!(state(&over).load_text(), "11.5 / 18.0");
        assert!(state(&over).too_heavy);
        assert_eq!(state(&Loadout::default()).load_text(), "0.0 / 18.0");
    }

    /// The boxes of the table "Equipment screen element" in the section "Screens" of
    /// `docs/design/look.md`, read from the document, as shares of a 16:9 overlay's width and
    /// height: each element's left and right edges, then its top and bottom.
    fn table() -> Vec<(String, [f64; 4])> {
        let doc = include_str!("../../docs/design/look.md");
        let section = doc
            .split("\n## ")
            .find(|part| part.starts_with("Screens"))
            .expect("a Screens section in look.md");
        let range = |cell: &str| -> (f64, f64) {
            let (from, to) = cell.split_once(" to ").expect("a range `a to b`");
            (
                from.parse().expect("a number"),
                to.parse().expect("a number"),
            )
        };
        section
            .lines()
            .skip_while(|line| !line.starts_with("| Equipment screen element"))
            .take_while(|line| line.starts_with('|'))
            .skip(2)
            .map(|line| {
                let row: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
                let (left, right) = range(row[1]);
                let (top, bottom) = range(row[2]);
                (row[0].to_owned(), [left, right, top, bottom])
            })
            .collect()
    }

    #[test]
    fn the_layout_follows_the_table_of_look_md() {
        let boxes = layout(WIDE).boxes();
        let table = table();
        assert_eq!(table.len(), boxes.len(), "a row for each box");
        for ((name, [left, right, top, bottom]), (box_name, rect)) in table.iter().zip(boxes) {
            assert_eq!(name, box_name, "the table's rows are in the layout's order");
            let (width, height) = (f64::from(WIDE.width), f64::from(WIDE.height));
            let centre = (
                (f64::from(rect.x) + f64::from(rect.w) / 2.0) / width,
                (f64::from(rect.y) + f64::from(rect.h) / 2.0) / height,
            );
            let want = ((left + right) / 2.0, (top + bottom) / 2.0);
            assert!(
                (centre.0 - want.0).abs() <= 0.03 && (centre.1 - want.1).abs() <= 0.03,
                "{name}: centre {centre:?}, the table's {want:?}"
            );
            let size = (f64::from(rect.w) / width, f64::from(rect.h) / height);
            let want = (right - left, bottom - top);
            assert!(
                (size.0 / want.0 - 1.0).abs() <= 0.15 && (size.1 / want.1 - 1.0).abs() <= 0.15,
                "{name}: size {size:?}, the table's {want:?}"
            );
        }
    }

    fn overlaps(a: Rect, b: Rect) -> bool {
        a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
    }

    fn inside(inner: Rect, outer: Rect) -> bool {
        inner.x >= outer.x
            && inner.y >= outer.y
            && inner.x + inner.w <= outer.x + outer.w
            && inner.y + inner.h <= outer.y + outer.h
    }

    /// What the screen draws, box by box: the windows with their frames, the chosen slot's plate
    /// with its pointer, and the other boxes as they are.
    fn drawn_boxes(layout: &EquipmentLayout) -> Vec<(&'static str, Rect)> {
        layout
            .boxes()
            .into_iter()
            .map(|(name, rect)| match name {
                "Figure window" | "Item window" => (name, layout.frame_of(rect)),
                _ if name.ends_with("slot") => (
                    name,
                    Rect {
                        w: rect.w + layout.px(POINTER) + 1,
                        ..rect
                    },
                ),
                _ => (name, rect),
            })
            .collect()
    }

    #[test]
    fn from_21_9_to_4_3_no_box_overlaps_another_or_leaves_the_canvas() {
        for size in shapes() {
            let layout = layout(size);
            let canvas = Rect {
                x: 0,
                y: 0,
                w: size.width as i32,
                h: size.height as i32,
            };
            let boxes = drawn_boxes(&layout);
            for (i, &(name, rect)) in boxes.iter().enumerate() {
                assert!(rect.w > 0 && rect.h > 0, "{name} in {size:?}");
                assert!(inside(rect, canvas), "{name} leaves {size:?}: {rect:?}");
                for &(other, other_rect) in &boxes[i + 1..] {
                    assert!(
                        !overlaps(rect, other_rect),
                        "{name} {rect:?} overlaps {other} {other_rect:?} in {size:?}"
                    );
                }
            }
            // The layout keeps its shape: it is scaled whole, by the height from 16:9 up.
            if size.width * 9 >= size.height * 16 {
                assert_eq!(layout.scale, size.height as f32 / 720.0, "{size:?}");
            }
        }
    }

    #[test]
    fn the_preview_windows_are_the_layouts_boxes_over_the_canvas() {
        for size in shapes() {
            let layout = layout(size);
            for (window, rect) in [
                (layout.item_window(size), layout.item),
                (layout.figure_window(size), layout.figure),
            ] {
                let back = |share: f32, side: u32| (share * side as f32).round() as i32;
                assert_eq!(back(window.x, size.width), rect.x);
                assert_eq!(back(window.y, size.height), rect.y);
                assert_eq!(back(window.width, size.width), rect.w);
                assert_eq!(back(window.height, size.height), rect.h);
            }
        }
    }

    /// Every string the screen draws fits its box at every shape, on one line.
    #[test]
    fn every_string_of_the_screen_fits_its_box_on_one_line() {
        let names =
            [RustedHatchet, GraveMaul, HideCap, PaddedCoat, WrappedBoots].map(texts::item_name);
        for size in shapes().into_iter().chain([WIDE]) {
            let layout = layout(size);
            let scale = layout.text_scale();
            let fits = |text: &str, room: i32| {
                text::wrap(text, room, scale) == [text] && text::size(text, scale).0 <= room
            };
            let pad = layout.px(12.0);
            for (slot, rect) in Slot::ALL.into_iter().zip(layout.slots) {
                assert!(fits(texts::slot_name(slot), rect.w - 2 * pad), "{slot:?}");
            }
            let room = name_room(&layout);
            for name in names.into_iter().chain([texts::NOTHING]) {
                assert!(fits(name, room.w), "{name} in {room:?} at {size:?}");
            }
            let (_, word) = worn_parts(&layout);
            assert!(fits(texts::WORN, word.w));
            for verb in [texts::WEAR, texts::TAKE_OFF] {
                let (cap, word_x) = prompt_parts(&layout, verb);
                assert!(cap.x >= layout.prompt.x, "{verb} at {size:?}: {cap:?}");
                assert!(word_x + text::size(verb, scale).0 <= layout.prompt.x + layout.prompt.w);
                assert!(fits(texts::KEY_ACT, cap.w));
            }
            // The label and the widest number the load can have, with room between.
            let label = text::size(texts::LOAD, scale).0;
            let number = text::size("88.8 / 18.0", scale).0;
            assert!(
                label + pad + number <= layout.load.w,
                "the load at {size:?}"
            );
            assert!(fits(texts::TOO_HEAVY, layout.heavy.w));
            for text in [texts::LOAD, "88.8 / 18.0"] {
                assert!(crate::font::has_glyphs(text), "{text}");
            }
        }
    }

    fn image(state: &EquipmentState, size: PictureSize) -> Canvas {
        let mut canvas = Canvas::new(size);
        draw(&mut canvas, state);
        canvas
    }

    #[test]
    fn the_windows_are_transparent_and_everything_else_is_opaque() {
        let loadout = dressed(Weapon::Hatchet);
        let state = EquipmentState::new(Choice::open(&loadout), &loadout);
        for size in [WIDE, shapes()[0], shapes()[8]] {
            let canvas = image(&state, size);
            let layout = layout(size);
            for y in 0..size.height as i32 {
                for x in 0..size.width as i32 {
                    let alpha = canvas.pixel(x, y).unwrap()[3];
                    let hole = layout.item.contains(x, y) || layout.figure.contains(x, y);
                    if hole {
                        assert_eq!(alpha, 0, "({x}, {y}) in a window at {size:?}");
                    } else {
                        assert_eq!(alpha, 255, "({x}, {y}) outside the windows at {size:?}");
                    }
                }
            }
        }
    }

    /// The pixels of `rect` that differ between two images.
    fn changed(a: &Canvas, b: &Canvas, rect: Rect) -> usize {
        (rect.y..rect.y + rect.h)
            .flat_map(|y| (rect.x..rect.x + rect.w).map(move |x| (x, y)))
            .filter(|&(x, y)| a.pixel(x, y) != b.pixel(x, y))
            .count()
    }

    #[test]
    fn over_the_limit_the_screen_says_so_in_words_as_well_as_in_colour() {
        let under = Loadout::new(&[], &[GraveMaul, WrappedBoots]);
        let over = Loadout::new(&[], &[GraveMaul, WrappedBoots, HideCap]);
        let state = |loadout: &Loadout| EquipmentState::new(Choice::open(loadout), loadout);
        let (light, heavy) = (image(&state(&under), WIDE), image(&state(&over), WIDE));
        let layout = layout(WIDE);
        let words = changed(&light, &heavy, layout.heavy);
        assert!(words > 500, "the line appears: {words} pixels");
        // The fill's colour: a pixel of the gauge that both fill, left of the notch.
        let at = (
            layout.gauge.x + layout.gauge.w / 4,
            layout.gauge.y + layout.gauge.h / 2,
        );
        let (a, b) = (
            light.pixel(at.0, at.1).unwrap(),
            heavy.pixel(at.0, at.1).unwrap(),
        );
        assert!(a[1] > b[1] + 60, "bone {a:?} against rust {b:?}");
        // Under the limit nothing is written there: the box shows the ground alone.
        let ground_only = {
            let mut canvas = Canvas::new(WIDE);
            ground(&mut canvas, &layout);
            canvas
        };
        assert_eq!(changed(&light, &ground_only, layout.heavy), 0);
    }

    #[test]
    fn the_worn_mark_the_arrows_the_pips_and_the_prompt_show_only_when_they_mean_something() {
        let loadout = dressed(Weapon::Hatchet);
        let layout = layout(WIDE);
        let worn = image(&EquipmentState::new(Choice::open(&loadout), &loadout), WIDE);
        let unworn = image(
            &EquipmentState::new(Choice::open(&loadout).next_item(&loadout), &loadout),
            WIDE,
        );
        assert!(changed(&worn, &unworn, layout.worn) > 300, "the mark goes");
        assert!(
            changed(&worn, &unworn, layout.prompt) > 100,
            "Take off becomes Wear"
        );
        let single = image(
            &EquipmentState::new(Choice::at(Slot::Head, &loadout), &loadout),
            WIDE,
        );
        let bare = Loadout::default();
        let empty = image(
            &EquipmentState::new(Choice::at(Slot::Head, &bare), &bare),
            WIDE,
        );
        let blank = {
            let mut canvas = Canvas::new(WIDE);
            ground(&mut canvas, &layout);
            canvas
        };
        // One item: no pips. An empty slot: no pips, no mark and no prompt.
        assert_eq!(changed(&single, &blank, layout.pips), 0);
        for rect in [layout.pips, layout.worn, layout.prompt] {
            assert_eq!(changed(&empty, &blank, rect), 0, "{rect:?}");
        }
        assert!(
            changed(&worn, &blank, layout.pips) > 100,
            "two items: two pips"
        );
        // The arrows stand at the ends of the name's plate for two items and not for one.
        let (left, right, _) = arrows(&layout);
        for tip in [left, right] {
            let room = Rect {
                x: tip.x as i32 - 2,
                y: tip.y as i32 - 4,
                w: 18,
                h: 8,
            };
            let arrow_box = if tip == right {
                Rect {
                    x: room.x - 14,
                    ..room
                }
            } else {
                room
            };
            assert!(changed(&worn, &single, arrow_box) > 20, "{tip}");
        }
        // The empty slot says so on the plate.
        assert!(changed(&empty, &single, name_room(&layout)) > 100);
    }

    #[test]
    fn the_chosen_slot_is_lit_and_the_others_are_not() {
        let loadout = dressed(Weapon::Hatchet);
        let layout = layout(WIDE);
        let weapon = image(&EquipmentState::new(Choice::open(&loadout), &loadout), WIDE);
        let legs = image(
            &EquipmentState::new(Choice::at(Slot::Legs, &loadout), &loadout),
            WIDE,
        );
        assert!(changed(&weapon, &legs, layout.slots[0]) > 1000);
        assert!(changed(&weapon, &legs, layout.slots[3]) > 1000);
        assert_eq!(changed(&weapon, &legs, layout.slots[1]), 0);
        assert_eq!(changed(&weapon, &legs, layout.slots[2]), 0);
    }

    #[test]
    fn the_same_state_draws_the_same_bytes() {
        let loadout = dressed(Weapon::Maul);
        let state = EquipmentState::new(Choice::open(&loadout), &loadout);
        assert!(image(&state, WIDE).finish() == image(&state, WIDE).finish());
    }

    // The colours that carry meaning, scored with the script of the `color-pairs` skill (the
    // user's colour vision; `node "$HOME/.claude/skills/color-pairs/check.mjs" <a> <b>`):
    //   #e6dcc3 against #1c1916: 79.1, fine (pale text on the ground)
    //   #e6dcc3 against #0e0d0c: 81.8, fine (pale text on a well)
    //   #e6dcc3 against #2e2822: 70.5, fine (pale text on the chosen slot's face)
    //   #8a8170 against #0e0d0c: 39.8, fine (muted text on a well)
    //   #e6dcc3 against #8a8170: 25.7, fine (the chosen slot's text against the others')
    //   #c9a24a against #3a332a: 49.4, fine (the chosen slot's rim against the others')
    //   #c9a24a against #1c1916: 57.0, fine (the worn mark on the ground)
    //   #b3a684 against #2b2622: 49.3, fine (the load's fill under the limit, and empty)
    //   #b4482a against #2b2622: 31.4, fine (over the limit, and empty)
    //   #b3a684 against #b4482a: 22.0, fine (under against over)
    //   #d86a45 against #1c1916: 46.0, fine (too heavy to run, on the ground)
    // The ground is mottled from #100e0c to #2a2520; against its lightest the pale text scores 72.7,
    // the gold 53.6, the warning 42.4 and the muted text 32.7, all fine.
    #[test]
    fn the_colours_that_carry_meaning_are_the_ones_that_were_scored() {
        assert_eq!(
            PAIRS.map(|(_, a, b)| (a, b)),
            [
                (0xe6dcc3, 0x1c1916),
                (0xe6dcc3, 0x0e0d0c),
                (0xe6dcc3, 0x2e2822),
                (0x8a8170, 0x0e0d0c),
                (0xe6dcc3, 0x8a8170),
                (0xc9a24a, 0x3a332a),
                (0xc9a24a, 0x1c1916),
                (0xb3a684, 0x2b2622),
                (0xb4482a, 0x2b2622),
                (0xb3a684, 0xb4482a),
                (0xd86a45, 0x1c1916),
            ]
        );
        assert_eq!(colour(PALE), crate::ui::cue::NAME_COLOUR);
    }
}
