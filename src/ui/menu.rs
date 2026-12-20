//! The pause menu on the overlay: what it shows ([`MenuState`]), where everything stands
//! ([`layout`]) and its drawing ([`draw`]). Pure: no GPU, no window and no clock; its rules are
//! `src/menu/`'s.
//!
//! **The idea.** The game's own plate and rim, as the equipment screen has them, over the dimmed
//! view of the game: a panel in the middle with the heading "Paused" and the three rows, each a
//! plate as the screen's slots are. The chosen row is lit, with a gold rim, pale text and a pointer
//! at its left; the row under the cursor is half lit, with the chosen row's face and a dim gold
//! rim and no pointer; the others are dim wells with muted text. V-Sync shows its state in
//! words, "On" or "Off", at the right of its plate. The pointer lights a row and a click acts on
//! it, as the equipment screen's does (`docs/design/gameplay.md`). No colour is new: they are the
//! equipment screen's, scored there.
//!
//! **The layout** is drawn for an overlay of 1280 x 720 and scaled whole to fit it, as the
//! equipment screen's is: by the height at 16:9 and wider, by the width in a narrower window, in
//! the middle either way, so nothing overlaps or leaves the canvas at any shape.

use glam::Vec2;

use super::equipment::{
    Align, FACE, GOLD_DIM, GOLD_LIT, GROUND, MUTED, PALE, RIM_DIM, WELL, label, plate, polygon,
};
use crate::game::texts;
use crate::menu::Row;
use crate::pixels::{Canvas, Rect};
use crate::render::PictureSize;

/// The width and height of the overlay the boxes are drawn for, in pixels.
const DESIGN: (f32, f32) = (1280.0, 720.0);

/// The boxes at 1280 x 720, in pixels: left, top, width, height.
const PANEL: [f32; 4] = [420.0, 204.0, 440.0, 328.0];
const HEADING: [f32; 4] = [420.0, 232.0, 440.0, 36.0];
/// The rows' plates: a column of plates 60 high with 16 between, as the equipment screen's slots,
/// set so that the middle of the overlay, where the window puts a cursor it has freed, lies in the
/// gap between the first row and the second and lights none.
const ROW_LEFT: f32 = 452.0;
const ROW_WIDTH: f32 = 376.0;
const ROW_HEIGHT: f32 = 60.0;
const ROW_STEP: f32 = 76.0;
const ROW_TOP: f32 = 292.0;
/// How far a row's text stands from the plate's edge, at 720 lines.
const ROW_PADDING: f32 = 24.0;
/// How far the chosen row's pointer reaches beyond its plate, at its left, at 720 lines.
const POINTER: f32 = 10.0;
/// The text's size at 720 lines: 4 canvas pixels for each pixel of the font, as the screens' text.
const TEXT_SCALE: f32 = 4.0;

/// What the menu shows. Two equal states draw the same pixels, so the window makes the overlay
/// again only when it changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuState {
    /// The row the keys have chosen.
    pub chosen: Row,
    /// Whether V-Sync is on.
    pub vsync: bool,
    /// The row the cursor is over, which the menu lights.
    pub hover: Option<Row>,
}

/// Every box of the menu on an overlay, in its pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MenuLayout {
    /// Canvas pixels for each pixel of the 1280 x 720 design.
    pub scale: f32,
    /// The panel the rows stand on.
    pub panel: Rect,
    /// The heading, "Paused", across the panel's top.
    pub heading: Rect,
    /// The rows' plates, in [`Row::ALL`]'s order.
    pub rows: [Rect; 3],
}

impl MenuLayout {
    /// The text's scale.
    pub fn text_scale(&self) -> f32 {
        TEXT_SCALE * self.scale
    }

    /// `design` pixels of the 1280 x 720 design, in canvas pixels.
    fn px(&self, design: f32) -> i32 {
        (design * self.scale).round() as i32
    }

    /// Every box by its name in `docs/design/look.md`'s table.
    pub fn boxes(&self) -> [(&'static str, Rect); 5] {
        [
            ("Menu panel", self.panel),
            ("Menu heading", self.heading),
            ("Resume row", self.rows[0]),
            ("V-Sync row", self.rows[1]),
            ("Quit row", self.rows[2]),
        ]
    }

    /// The row whose plate lies under `at`, a place of the overlay in its pixels. A place is in the
    /// pixel whose top left corner is the nearest one before it, and one that is not a number is
    /// over nothing.
    pub fn row_at(&self, at: Vec2) -> Option<Row> {
        if !at.is_finite() {
            return None;
        }
        let (x, y) = (at.x.floor() as i32, at.y.floor() as i32);
        self.rows
            .iter()
            .position(|plate| plate.contains(x, y))
            .map(|index| Row::ALL[index])
    }
}

/// The boxes on an overlay of `size`: the design of 1280 x 720 scaled to fit it whole and set in
/// its middle.
pub fn layout(size: PictureSize) -> MenuLayout {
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
    let row = |index: usize| {
        place([
            ROW_LEFT,
            ROW_TOP + index as f32 * ROW_STEP,
            ROW_WIDTH,
            ROW_HEIGHT,
        ])
    };
    MenuLayout {
        scale,
        panel: place(PANEL),
        heading: place(HEADING),
        rows: [row(0), row(1), row(2)],
    }
}

/// The word on a row's plate.
pub fn row_label(row: Row) -> &'static str {
    match row {
        Row::Resume => texts::RESUME,
        Row::Vsync => texts::VSYNC,
        Row::Quit => texts::QUIT,
    }
}

/// The word at the right of V-Sync's plate: its state.
pub fn vsync_word(on: bool) -> &'static str {
    if on { texts::ON } else { texts::OFF }
}

/// Draws the menu of `state` over what `canvas` holds: the panel, its heading and its rows.
pub fn draw(canvas: &mut Canvas, state: &MenuState) {
    let bounds = canvas.bounds();
    let layout = layout(PictureSize {
        width: bounds.w as u32,
        height: bounds.h as u32,
    });
    let s = layout.scale;
    let text = layout.text_scale();
    plate(canvas, layout.panel, 10.0 * s, GROUND, GOLD_DIM, 2.0 * s);
    label(
        canvas,
        texts::PAUSED,
        layout.heading,
        Align::Centre,
        PALE,
        text,
    );
    for (row, rect) in Row::ALL.into_iter().zip(layout.rows) {
        let chosen = row == state.chosen;
        let lit = chosen || state.hover == Some(row);
        let (face, rim, rim_width, ink) = match (chosen, lit) {
            (true, _) => (FACE, GOLD_LIT, 2.0 * s, PALE),
            (false, true) => (FACE, GOLD_DIM, 1.5 * s, PALE),
            (false, false) => (WELL, RIM_DIM, 1.25 * s, MUTED),
        };
        plate(canvas, rect, 6.0 * s, face, rim, rim_width);
        let inside = Rect {
            x: rect.x + layout.px(ROW_PADDING),
            w: rect.w - 2 * layout.px(ROW_PADDING),
            ..rect
        };
        label(canvas, row_label(row), inside, Align::Left, ink, text);
        if row == Row::Vsync {
            label(
                canvas,
                vsync_word(state.vsync),
                inside,
                Align::Right,
                ink,
                text,
            );
        }
        if chosen {
            let left = rect.x as f32;
            let middle = rect.y as f32 + rect.h as f32 / 2.0;
            let half = 9.0 * s;
            polygon(
                canvas,
                &[
                    Vec2::new(left - POINTER * s, middle - half),
                    Vec2::new(left + 1.0, middle),
                    Vec2::new(left - POINTER * s, middle + half),
                ],
                GOLD_LIT,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pixels::OVERLAY_LINES;
    use crate::ui::text;

    /// 16:9, 21:9, 4:3, a tall window and a small one.
    const SIZES: [(u32, u32); 5] = [(1280, 720), (1680, 720), (960, 720), (400, 720), (320, 180)];

    fn size(window: (u32, u32)) -> PictureSize {
        PictureSize::new(window, OVERLAY_LINES)
    }

    fn state(chosen: Row, hover: Option<Row>) -> MenuState {
        MenuState {
            chosen,
            vsync: true,
            hover,
        }
    }

    fn drawn(state: &MenuState, canvas_size: PictureSize) -> Canvas {
        let mut canvas = Canvas::new(canvas_size);
        draw(&mut canvas, state);
        canvas
    }

    fn overlap(a: Rect, b: Rect) -> bool {
        a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
    }

    #[test]
    fn at_16_9_the_boxes_stand_where_the_design_puts_them() {
        let layout = layout(PictureSize::new((1280, 720), 720));
        assert_eq!(layout.scale, 1.0);
        let canvas = (1280.0, 720.0);
        let table = [
            ("Menu panel", 0.328..0.672, 0.283..0.739),
            ("Menu heading", 0.328..0.672, 0.322..0.372),
            ("Resume row", 0.353..0.647, 0.406..0.489),
            ("V-Sync row", 0.353..0.647, 0.511..0.594),
            ("Quit row", 0.353..0.647, 0.617..0.700),
        ];
        for ((name, rect), (want, across, down)) in layout.boxes().into_iter().zip(table) {
            assert_eq!(name, want);
            let (left, right) = (
                rect.x as f32 / canvas.0,
                (rect.x + rect.w) as f32 / canvas.0,
            );
            let (top, bottom) = (
                rect.y as f32 / canvas.1,
                (rect.y + rect.h) as f32 / canvas.1,
            );
            assert!(
                (left - across.start).abs() < 0.03 && (right - across.end).abs() < 0.03,
                "{name}: {left}..{right}"
            );
            assert!(
                (top - down.start).abs() < 0.03 && (bottom - down.end).abs() < 0.03,
                "{name}: {top}..{bottom}"
            );
        }
    }

    #[test]
    fn the_panel_holds_the_heading_and_the_rows_and_none_overlap_at_any_shape() {
        for window in SIZES {
            let canvas = size(window);
            let layout = layout(canvas);
            let whole = Rect {
                x: 0,
                y: 0,
                w: canvas.width as i32,
                h: canvas.height as i32,
            };
            let inside = |inner: Rect, outer: Rect| {
                inner.x >= outer.x
                    && inner.y >= outer.y
                    && inner.x + inner.w <= outer.x + outer.w
                    && inner.y + inner.h <= outer.y + outer.h
            };
            assert!(
                inside(layout.panel, whole),
                "{window:?}: the panel is in the canvas"
            );
            assert!(inside(layout.heading, layout.panel), "{window:?}");
            for row in layout.rows {
                assert!(inside(row, layout.panel), "{window:?}: {row:?}");
                assert!(!overlap(row, layout.heading), "{window:?}");
            }
            for pair in layout.rows.windows(2) {
                assert!(!overlap(pair[0], pair[1]), "{window:?}");
                assert!(
                    pair[0].y + pair[0].h < pair[1].y,
                    "{window:?}: a gap between rows"
                );
            }
            // The panel stands in the middle.
            let (left, right) = (layout.panel.x, whole.w - layout.panel.x - layout.panel.w);
            assert!((left - right).abs() <= 1, "{window:?}: {left} and {right}");
        }
    }

    #[test]
    fn a_place_over_a_plate_is_over_that_row_and_the_gaps_and_the_panel_are_over_none() {
        let canvas = size((1280, 720));
        let layout = layout(canvas);
        for (row, rect) in Row::ALL.into_iter().zip(layout.rows) {
            for (x, y) in [
                (rect.x, rect.y),
                (rect.x + rect.w - 1, rect.y + rect.h - 1),
                (rect.x + rect.w / 2, rect.y + rect.h / 2),
            ] {
                assert_eq!(
                    layout.row_at(Vec2::new(x as f32 + 0.4, y as f32 + 0.4)),
                    Some(row)
                );
            }
        }
        let gap = layout.rows[0].y + layout.rows[0].h + 2;
        for at in [
            Vec2::new(640.0, gap as f32),
            Vec2::new(layout.panel.x as f32 + 2.0, 300.0),
            Vec2::new(1.0, 1.0),
            Vec2::new(f32::NAN, 300.0),
            Vec2::new(640.0, f32::INFINITY),
            Vec2::new(-5.0, -5.0),
        ] {
            assert_eq!(layout.row_at(at), None, "{at:?}");
        }
    }

    #[test]
    fn the_middle_of_the_overlay_is_over_no_row_at_any_shape() {
        // The window puts a cursor it has freed in the middle, which must light nothing.
        for window in SIZES {
            let canvas = size(window);
            let middle = Vec2::new(canvas.width as f32 / 2.0, canvas.height as f32 / 2.0);
            assert_eq!(layout(canvas).row_at(middle), None, "{window:?}");
        }
    }

    #[test]
    fn every_row_text_fits_its_plate() {
        for window in SIZES {
            let layout = layout(size(window));
            let text_scale = layout.text_scale();
            let room = layout.rows[1].w - 2 * layout.px(ROW_PADDING);
            let widest_value = [texts::ON, texts::OFF]
                .map(|word| text::size(word, text_scale).0)
                .into_iter()
                .max()
                .unwrap_or(0);
            let label = text::size(row_label(Row::Vsync), text_scale).0;
            assert!(label + widest_value + layout.px(24.0) <= room, "{window:?}");
            for row in Row::ALL {
                assert!(
                    text::size(row_label(row), text_scale).0 <= room,
                    "{window:?}"
                );
            }
            assert!(
                text::size(texts::PAUSED, text_scale).0 <= layout.heading.w,
                "{window:?}"
            );
        }
    }

    #[test]
    fn the_menu_draws_inside_its_panel_and_nothing_else() {
        let canvas = size((1280, 720));
        let layout = layout(canvas);
        let shown = drawn(&state(Row::Resume, None), canvas);
        let panel = layout.panel.inset(-3);
        let mut painted = 0;
        for y in 0..canvas.height as i32 {
            for x in 0..canvas.width as i32 {
                let at = shown.pixel(x, y).expect("in the canvas");
                if at[3] != 0 {
                    painted += 1;
                    assert!(panel.contains(x, y), "({x}, {y}) is outside the panel");
                }
            }
        }
        assert!(painted > 100_000, "{painted} pixels painted");
        let opaque = |x: i32, y: i32| shown.pixel(x, y).map(|colour| colour[3]);
        assert_eq!(opaque(layout.panel.x + 20, layout.panel.y + 20), Some(255));
    }

    #[test]
    fn the_chosen_row_the_row_under_the_cursor_and_the_others_look_different() {
        let canvas = size((1280, 720));
        let layout = layout(canvas);
        let pixels = |state: &MenuState, row: usize| -> Vec<[u8; 4]> {
            let image = drawn(state, canvas);
            let rect = layout.rows[row];
            (rect.y..rect.y + rect.h)
                .flat_map(|y| (rect.x..rect.x + rect.w).map(move |x| (x, y)))
                .map(|(x, y)| image.pixel(x, y).expect("in the canvas"))
                .collect()
        };
        let plain = pixels(&state(Row::Resume, None), 2);
        let pointed = pixels(&state(Row::Resume, Some(Row::Quit)), 2);
        let chosen = pixels(&state(Row::Quit, None), 2);
        let chosen_and_pointed = pixels(&state(Row::Quit, Some(Row::Quit)), 2);
        assert_ne!(plain, pointed, "the cursor lights a row");
        assert_ne!(plain, chosen, "the choice lights a row");
        assert_ne!(pointed, chosen, "pointed at and chosen differ");
        assert_eq!(chosen, chosen_and_pointed, "the chosen row is lit already");
        // What the cursor is over changes that row's plate and nothing of the other rows.
        assert_eq!(
            pixels(&state(Row::Resume, None), 1),
            pixels(&state(Row::Resume, Some(Row::Quit)), 1)
        );
    }

    #[test]
    fn the_chosen_row_has_a_pointer_at_its_left_and_the_others_have_none() {
        let canvas = size((1280, 720));
        let layout = layout(canvas);
        let before = |row: usize, shown: &Canvas| {
            let rect = layout.rows[row];
            let (x, y) = (rect.x - 4, rect.y + rect.h / 2);
            shown.pixel(x, y).expect("in the canvas")
        };
        let shown = drawn(&state(Row::Vsync, Some(Row::Quit)), canvas);
        let gold = crate::ui::equipment::colour(GOLD_LIT);
        assert_eq!(before(1, &shown), gold);
        assert_ne!(before(0, &shown), gold);
        assert_ne!(
            before(2, &shown),
            gold,
            "the row under the cursor has no pointer"
        );
    }

    #[test]
    fn v_sync_says_its_state_in_words() {
        let canvas = size((1280, 720));
        let on = drawn(&state(Row::Resume, None), canvas);
        let off = drawn(
            &MenuState {
                vsync: false,
                ..state(Row::Resume, None)
            },
            canvas,
        );
        let rect = layout(canvas).rows[1];
        let right = Rect {
            x: rect.x + rect.w / 2,
            w: rect.w / 2,
            ..rect
        };
        let differs = |a: &Canvas, b: &Canvas, area: Rect| {
            (area.y..area.y + area.h)
                .flat_map(|y| (area.x..area.x + area.w).map(move |x| (x, y)))
                .any(|(x, y)| a.pixel(x, y) != b.pixel(x, y))
        };
        assert!(
            differs(&on, &off, right),
            "On and Off are drawn differently"
        );
        let left = Rect {
            w: rect.w / 3,
            ..rect
        };
        assert!(!differs(&on, &off, left), "the label does not change");
        assert_eq!((vsync_word(true), vsync_word(false)), ("On", "Off"));
    }

    #[test]
    fn a_menu_drawn_twice_is_the_same_image() {
        let canvas = size((1280, 720));
        let a = drawn(&state(Row::Vsync, Some(Row::Quit)), canvas).finish();
        let b = drawn(&state(Row::Vsync, Some(Row::Quit)), canvas).finish();
        assert!(a == b);
    }
}
