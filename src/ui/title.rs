//! The title on the overlay: the game's name, large, and one prompt under it, over the misty forest
//! the picture shows dimmed (`src/actors.rs`, `title_frame`). Pure: no GPU, no window and no
//! clock.
//!
//! **The idea.** Nothing else is drawn: the forest stands in the picture, and the name in pale
//! letters with the text's soft shadow lies over it, high in the middle, with "PRESS ENTER" lower.
//! The prompt is the title's one part to point at: under the cursor it takes the plate that the
//! equipment screen's parts take (the chosen slot's face with a dim gold rim), and a click on it
//! starts the game as Enter does. No colour is new: the name and the prompt are the equipment
//! screen's pale text.
//!
//! **The layout** is drawn for an overlay of 1280 x 720 and scaled whole to fit it, as the
//! equipment screen's is, so the name never leaves the canvas at any shape.

use glam::Vec2;

use super::equipment::{Align, FACE, GOLD_DIM, PALE, colour, label, plate};
use super::text::{self, Style};
use crate::game::texts;
use crate::pixels::{Canvas, Rect};
use crate::render::PictureSize;

/// The width and height of the overlay the boxes are drawn for, in pixels.
const DESIGN: (f32, f32) = (1280.0, 720.0);
/// The name's size at 720 lines: canvas pixels for each pixel of the font. A word of eleven letters
/// is then about 0.6 of the width at 16:9.
const NAME_SCALE: f32 = 12.0;
/// Where the name's cell starts, from the top of the 720-line overlay.
const NAME_TOP: f32 = 190.0;
/// The prompt's size at 720 lines, as the screens' text.
const PROMPT_SCALE: f32 = 4.0;
/// Where the prompt's cell starts, from the top of the 720-line overlay.
const PROMPT_TOP: f32 = 470.0;
/// How far the prompt's plate, which is where the cursor reaches it, stands beyond its text across
/// and down, at 720 lines.
const PROMPT_MARGIN: (f32, f32) = (32.0, 14.0);

/// What the title shows. Two equal states draw the same pixels, so the window makes the overlay
/// again only when it changes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TitleState {
    /// Whether the cursor is over the prompt, which then stands on its plate.
    pub hover: bool,
}

/// The boxes of the title on an overlay, in its pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TitleLayout {
    /// Canvas pixels for each pixel of the 1280 x 720 design.
    pub scale: f32,
    /// The cell of the name's text.
    pub name: Rect,
    /// The plate of the prompt, which the cursor reaches and which is lit when it is over: the
    /// prompt's text and a margin.
    pub prompt: Rect,
}

impl TitleLayout {
    /// The name's text scale.
    pub fn name_scale(&self) -> f32 {
        NAME_SCALE * self.scale
    }

    /// The prompt's text scale.
    pub fn prompt_scale(&self) -> f32 {
        PROMPT_SCALE * self.scale
    }

    /// Every box by its name in `docs/design/look.md`'s table.
    pub fn boxes(&self) -> [(&'static str, Rect); 2] {
        [("Title name", self.name), ("Title prompt", self.prompt)]
    }

    /// Whether `at`, a place of the overlay in its pixels, is over the prompt. A place is in the
    /// pixel whose top left corner is the nearest one before it, and one that is not a number is
    /// over nothing.
    pub fn over_prompt(&self, at: Vec2) -> bool {
        at.is_finite()
            && self
                .prompt
                .contains(at.x.floor() as i32, at.y.floor() as i32)
    }
}

/// The boxes on an overlay of `size`: the design of 1280 x 720 scaled to fit it whole and set in
/// its middle.
pub fn layout(size: PictureSize) -> TitleLayout {
    let (width, height) = (size.width as f32, size.height as f32);
    let scale = (height / DESIGN.1).min(width / DESIGN.0);
    let top = (height - DESIGN.1 * scale) / 2.0;
    let centred = |text: &str, text_scale: f32, design_top: f32| {
        let (text_width, text_height) = text::size(text, text_scale);
        Rect {
            x: ((width - text_width as f32) / 2.0).round() as i32,
            y: (top + design_top * scale).round() as i32,
            w: text_width,
            h: text_height,
        }
    };
    let name = centred(texts::GAME_NAME, NAME_SCALE * scale, NAME_TOP);
    let text = centred(texts::PRESS_ENTER, PROMPT_SCALE * scale, PROMPT_TOP);
    let (across, down) = PROMPT_MARGIN;
    let prompt = Rect {
        x: text.x - (across * scale).round() as i32,
        y: text.y - (down * scale).round() as i32,
        w: text.w + 2 * (across * scale).round() as i32,
        h: text.h + 2 * (down * scale).round() as i32,
    };
    TitleLayout {
        scale,
        name,
        prompt,
    }
}

/// Draws the title of `state` over what `canvas` holds.
pub fn draw(canvas: &mut Canvas, state: &TitleState) {
    let bounds = canvas.bounds();
    let layout = layout(PictureSize {
        width: bounds.w as u32,
        height: bounds.h as u32,
    });
    let style = Style {
        colour: colour(PALE),
        scale: layout.name_scale(),
    };
    text::draw(
        canvas,
        texts::GAME_NAME,
        layout.name.x,
        layout.name.y,
        style,
    );
    if state.hover {
        plate(
            canvas,
            layout.prompt,
            6.0 * layout.scale,
            FACE,
            GOLD_DIM,
            1.5 * layout.scale,
        );
    }
    label(
        canvas,
        texts::PRESS_ENTER,
        layout.prompt,
        Align::Centre,
        PALE,
        layout.prompt_scale(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pixels::OVERLAY_LINES;

    /// 16:9, 21:9, 4:3, a tall window and a small one.
    const SIZES: [(u32, u32); 5] = [(1280, 720), (1680, 720), (960, 720), (400, 720), (320, 180)];

    fn size(window: (u32, u32)) -> PictureSize {
        PictureSize::new(window, OVERLAY_LINES)
    }

    fn drawn(state: &TitleState, canvas_size: PictureSize) -> Canvas {
        let mut canvas = Canvas::new(canvas_size);
        draw(&mut canvas, state);
        canvas
    }

    fn painted(canvas: &Canvas, area: Rect) -> usize {
        (area.y..area.y + area.h)
            .flat_map(|y| (area.x..area.x + area.w).map(move |x| (x, y)))
            .filter(|&(x, y)| canvas.pixel(x, y).is_some_and(|colour| colour[3] != 0))
            .count()
    }

    #[test]
    fn at_16_9_the_name_is_high_in_the_middle_and_the_prompt_under_it() {
        let layout = layout(size((1280, 720)));
        assert_eq!(layout.scale, 1.0);
        let middle = |rect: Rect| (rect.x as f32 + rect.w as f32 / 2.0) / 1280.0;
        let (name, prompt) = (layout.name, layout.prompt);
        assert!((middle(name) - 0.5).abs() < 0.01 && (middle(prompt) - 0.5).abs() < 0.01);
        let name_width = name.w as f32 / 1280.0;
        assert!(
            (0.45..0.75).contains(&name_width),
            "the name is {name_width} of the width"
        );
        let (top, bottom) = (name.y as f32 / 720.0, (name.y + name.h) as f32 / 720.0);
        assert!(
            top > 0.2 && bottom < 0.5,
            "the name lies at {top}..{bottom}"
        );
        assert!(prompt.y > name.y + name.h, "the prompt is under the name");
        assert!(
            prompt.y + prompt.h < 720 * 7 / 10 + 60,
            "and above the foot"
        );
        assert_eq!(layout.boxes()[0].0, "Title name");
    }

    #[test]
    fn at_16_9_the_boxes_stand_where_the_design_puts_them() {
        let layout = layout(size((1280, 720)));
        assert_eq!(layout.scale, 1.0);
        let table = [
            ("Title name", 0.209..0.791, 0.264..0.414),
            ("Title prompt", 0.378..0.622, 0.633..0.722),
        ];
        for ((name, rect), (want, across, down)) in layout.boxes().into_iter().zip(table) {
            assert_eq!(name, want);
            let (left, right) = (rect.x as f32 / 1280.0, (rect.x + rect.w) as f32 / 1280.0);
            let (top, bottom) = (rect.y as f32 / 720.0, (rect.y + rect.h) as f32 / 720.0);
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
    fn the_name_and_the_prompt_stay_in_the_canvas_and_apart_at_any_shape() {
        for window in SIZES {
            let canvas = size(window);
            let layout = layout(canvas);
            let whole = Rect {
                x: 0,
                y: 0,
                w: canvas.width as i32,
                h: canvas.height as i32,
            };
            for (name, rect) in layout.boxes() {
                assert!(
                    rect.x >= 0
                        && rect.y >= 0
                        && rect.x + rect.w <= whole.w
                        && rect.y + rect.h <= whole.h,
                    "{window:?}: {name} {rect:?} leaves the canvas"
                );
            }
            assert!(
                layout.name.y + layout.name.h < layout.prompt.y,
                "{window:?}"
            );
            let (left, right) = (layout.name.x, whole.w - layout.name.x - layout.name.w);
            assert!((left - right).abs() <= 1, "{window:?}: the name is centred");
        }
    }

    #[test]
    fn the_prompt_is_reached_by_its_plate_and_nothing_else_is() {
        let layout = layout(size((1280, 720)));
        let prompt = layout.prompt;
        for (x, y) in [
            (prompt.x, prompt.y),
            (prompt.x + prompt.w - 1, prompt.y + prompt.h - 1),
            (prompt.x + prompt.w / 2, prompt.y + prompt.h / 2),
        ] {
            assert!(layout.over_prompt(Vec2::new(x as f32 + 0.4, y as f32 + 0.4)));
        }
        for at in [
            Vec2::new(prompt.x as f32 - 1.0, prompt.y as f32 + 5.0),
            Vec2::new(prompt.x as f32 + 5.0, (prompt.y + prompt.h) as f32),
            Vec2::new(layout.name.x as f32 + 5.0, layout.name.y as f32 + 5.0),
            Vec2::new(0.0, 0.0),
            Vec2::new(f32::NAN, 500.0),
            Vec2::new(640.0, f32::NEG_INFINITY),
        ] {
            assert!(!layout.over_prompt(at), "{at:?}");
        }
    }

    #[test]
    fn the_title_draws_the_name_and_the_prompt_and_leaves_the_rest_clear() {
        let canvas = size((1280, 720));
        let layout = layout(canvas);
        let shown = drawn(&TitleState::default(), canvas);
        let name = layout.name.inset(-6);
        let prompt = layout.prompt.inset(-6);
        assert!(painted(&shown, name) > 2000, "the name is drawn");
        assert!(painted(&shown, prompt) > 300, "the prompt is drawn");
        let mut elsewhere = 0;
        for y in 0..canvas.height as i32 {
            for x in 0..canvas.width as i32 {
                if !name.contains(x, y)
                    && !prompt.contains(x, y)
                    && shown.pixel(x, y).is_some_and(|colour| colour[3] != 0)
                {
                    elsewhere += 1;
                }
            }
        }
        assert_eq!(elsewhere, 0, "the forest shows through everywhere else");
    }

    #[test]
    fn the_cursor_over_the_prompt_lights_its_plate_and_changes_nothing_else() {
        let canvas = size((1280, 720));
        let layout = layout(canvas);
        let plain = drawn(&TitleState { hover: false }, canvas);
        let lit = drawn(&TitleState { hover: true }, canvas);
        let plate_area = layout.prompt.inset(-2);
        assert!(painted(&lit, plate_area) > painted(&plain, plate_area) + 5000);
        let name = layout.name.inset(-6);
        for y in name.y..name.y + name.h {
            for x in name.x..name.x + name.w {
                assert_eq!(plain.pixel(x, y), lit.pixel(x, y), "({x}, {y})");
            }
        }
    }

    #[test]
    fn a_title_drawn_twice_is_the_same_image() {
        let canvas = size((1280, 720));
        let a = drawn(&TitleState { hover: true }, canvas).finish();
        let b = drawn(&TitleState { hover: true }, canvas).finish();
        assert!(a == b);
    }
}
