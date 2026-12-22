//! The closing screen on the overlay: what the opened gate says, and one prompt under it, over the
//! picture that the ending has faded to black. Pure: no GPU, no window and no clock.
//!
//! **The idea.** The title's own shape, so that the game ends as it began: two short sentences in
//! the pale text high in the middle, and "Press Enter" where the title has its prompt, which under
//! the cursor takes the same plate. The lines show only once the picture is black; the HUD is gone
//! from the moment the player steps through.
//!
//! **The layout** is drawn for an overlay of 1280 x 720 and scaled whole to fit it, as the
//! equipment screen's is.

use glam::Vec2;

use super::equipment::{Align, FACE, GOLD_DIM, PALE, label, plate};
use super::fit::Fit;
use crate::game::texts;
use crate::pixels::{Canvas, Rect};
use crate::render::PictureSize;

/// The boxes at 1280 x 720, in pixels: left, top, width, height.
const GATE_LINE: [f32; 4] = [140.0, 262.0, 1000.0, 48.0];
const BEYOND_LINE: [f32; 4] = [140.0, 318.0, 1000.0, 48.0];
/// The prompt's plate, which the cursor reaches, at the title prompt's height.
const PROMPT: [f32; 4] = [484.0, 456.0, 312.0, 64.0];
/// The text's size at 720 lines: canvas pixels for each pixel of the font, as the screens' text.
const TEXT_SCALE: f32 = 4.0;

/// What the closing screen shows. Two equal states draw the same pixels, so the window makes the
/// overlay again only when it changes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EndingState {
    /// Whether the fade is over and the lines show. Until then the overlay is empty.
    pub lines: bool,
    /// Whether the cursor is over the prompt, which then stands on its plate.
    pub hover: bool,
}

/// The boxes of the closing screen on an overlay, in its pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EndingLayout {
    /// Canvas pixels for each pixel of the 1280 x 720 design.
    pub scale: f32,
    /// The first sentence's line.
    pub gate: Rect,
    /// The second sentence's line.
    pub beyond: Rect,
    /// The plate of the prompt, which the cursor reaches and which is lit when it is over.
    pub prompt: Rect,
}

impl EndingLayout {
    /// The text's scale.
    pub fn text_scale(&self) -> f32 {
        TEXT_SCALE * self.scale
    }

    /// Every box by its name in `docs/design/look.md`'s table.
    pub fn boxes(&self) -> [(&'static str, Rect); 3] {
        [
            ("First line", self.gate),
            ("Second line", self.beyond),
            ("Ending prompt", self.prompt),
        ]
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
pub fn layout(size: PictureSize) -> EndingLayout {
    let fit = Fit::middle(size);
    EndingLayout {
        scale: fit.scale,
        gate: fit.place(GATE_LINE),
        beyond: fit.place(BEYOND_LINE),
        prompt: fit.place(PROMPT),
    }
}

/// Draws the closing screen of `state` over what `canvas` holds: nothing until its lines show.
pub fn draw(canvas: &mut Canvas, state: &EndingState) {
    if !state.lines {
        return;
    }
    let bounds = canvas.bounds();
    let layout = layout(PictureSize {
        width: bounds.w as u32,
        height: bounds.h as u32,
    });
    let scale = layout.text_scale();
    for (line, rect) in [
        (texts::ENDING_GATE, layout.gate),
        (texts::ENDING_BEYOND, layout.beyond),
    ] {
        label(canvas, line, rect, Align::Centre, PALE, scale);
    }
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
        texts::ENDING_PROMPT,
        layout.prompt,
        Align::Centre,
        PALE,
        scale,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pixels::OVERLAY_LINES;
    use crate::ui::text;

    /// 16:9, 21:9, 4:3, a tall window and a small one.
    const SIZES: [(u32, u32); 5] = [(1280, 720), (1680, 720), (960, 720), (400, 720), (320, 180)];

    const SHOWN: EndingState = EndingState {
        lines: true,
        hover: false,
    };

    fn size(window: (u32, u32)) -> PictureSize {
        PictureSize::new(window, OVERLAY_LINES)
    }

    fn drawn(state: &EndingState, canvas_size: PictureSize) -> Canvas {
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
    fn at_16_9_the_boxes_stand_where_the_design_puts_them() {
        let layout = layout(size((1280, 720)));
        assert_eq!(layout.scale, 1.0);
        let table = [
            ("First line", 0.109..0.891, 0.364..0.431),
            ("Second line", 0.109..0.891, 0.442..0.508),
            ("Ending prompt", 0.378..0.622, 0.633..0.722),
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
    fn each_line_fits_its_box_and_the_boxes_stay_in_the_canvas_and_apart_at_any_shape() {
        for window in SIZES {
            let canvas = size(window);
            let layout = layout(canvas);
            for (line, rect) in [
                (texts::ENDING_GATE, layout.gate),
                (texts::ENDING_BEYOND, layout.beyond),
                (texts::ENDING_PROMPT, layout.prompt),
            ] {
                let (width, height) = text::size(line, layout.text_scale());
                assert!(
                    width <= rect.w && height <= rect.h,
                    "{window:?}: {line:?} is {width} x {height} in {rect:?}"
                );
            }
            for (name, rect) in layout.boxes() {
                assert!(
                    rect.x >= 0
                        && rect.y >= 0
                        && rect.x + rect.w <= canvas.width as i32
                        && rect.y + rect.h <= canvas.height as i32,
                    "{window:?}: {name} {rect:?} leaves the canvas"
                );
            }
            assert!(
                layout.gate.y + layout.gate.h <= layout.beyond.y,
                "{window:?}"
            );
            assert!(
                layout.beyond.y + layout.beyond.h < layout.prompt.y,
                "{window:?}"
            );
        }
    }

    #[test]
    fn nothing_is_drawn_until_the_lines_show() {
        let canvas = size((1280, 720));
        let whole = Rect {
            x: 0,
            y: 0,
            w: 1280,
            h: 720,
        };
        let hidden = drawn(
            &EndingState {
                lines: false,
                hover: true,
            },
            canvas,
        );
        assert_eq!(painted(&hidden, whole), 0);
    }

    #[test]
    fn the_lines_and_the_prompt_are_drawn_in_their_boxes_and_nowhere_else() {
        let canvas = size((1280, 720));
        let layout = layout(canvas);
        let shown = drawn(&SHOWN, canvas);
        let boxes = layout.boxes().map(|(_, rect)| rect.inset(-6));
        for rect in boxes {
            assert!(painted(&shown, rect) > 300, "{rect:?}");
        }
        for y in 0..canvas.height as i32 {
            for x in 0..canvas.width as i32 {
                if !boxes.iter().any(|rect| rect.contains(x, y)) {
                    assert_eq!(shown.pixel(x, y).unwrap()[3], 0, "({x}, {y})");
                }
            }
        }
    }

    #[test]
    fn the_cursor_over_the_prompt_lights_its_plate() {
        let canvas = size((1280, 720));
        let layout = layout(canvas);
        let lit = drawn(
            &EndingState {
                hover: true,
                ..SHOWN
            },
            canvas,
        );
        let plain = drawn(&SHOWN, canvas);
        let area = layout.prompt.inset(-2);
        assert!(painted(&lit, area) > painted(&plain, area) + 5000);
        let middle = Vec2::new(640.0, 488.0);
        assert!(layout.over_prompt(middle));
        assert!(!layout.over_prompt(Vec2::new(640.0, 300.0)));
        assert!(!layout.over_prompt(Vec2::new(f32::NAN, 488.0)));
    }
}
