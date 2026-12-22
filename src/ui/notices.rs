//! The two short texts of the game over its own picture: the prompt, which says what the action key
//! does at the thing before the player, and the hint, which tells a new player a key the first time
//! it is of use. Pure: no GPU, no window and no clock; when each shows is the game's
//! (`src/game/story.rs`).
//!
//! **The idea.** They lie low in the view and across its middle, the prompt over the hint, with no
//! panel: the player walks and fights under them. The prompt is the action key's cap, as the
//! equipment screen draws it, and one word; the hint is a line or two. Both are in the pale text
//! with its soft shadow, which reads over every ground the item cue's name was scored on (`super::cue`).
//!
//! **The layout** is drawn for an overlay of 1280 x 720 and scaled whole to fit it against its foot
//! ([`Fit`]). `docs/design/look.md` has the boxes under Screens.

use super::equipment::{Align, FACE, MUTED, PALE, colour, label, plate};
use super::fit::Fit;
use super::text::{self, Style};
use crate::game::story::{Hint, Prompt};
use crate::game::texts;
use crate::pixels::{Canvas, Rect};
use crate::render::PictureSize;

/// The boxes at 1280 x 720, in pixels: left, top, width, height. The prompt's is as high as its
/// key's cap, and the hint's holds two rows.
const PROMPT: [f32; 4] = [440.0, 540.0, 400.0, 36.0];
const HINT: [f32; 4] = [190.0, 600.0, 900.0, 80.0];
/// The room between the prompt's cap and its word at 720 lines.
const GAP: f32 = 10.0;
/// The text's size at 720 lines: 4 canvas pixels for each pixel of the font, as the screens' text.
const TEXT_SCALE: f32 = 4.0;

/// The boxes of the two on an overlay, in its pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoticesLayout {
    /// Canvas pixels for each pixel of the 1280 x 720 design.
    pub scale: f32,
    /// Where the prompt is centred.
    pub prompt: Rect,
    /// Where the hint's rows are centred, the first at its top.
    pub hint: Rect,
}

impl NoticesLayout {
    /// The text's scale.
    pub fn text_scale(&self) -> f32 {
        TEXT_SCALE * self.scale
    }

    /// The action key's cap and the box of the word after it, for `word`: the two together stand in
    /// the middle of the prompt's box.
    pub fn prompt_parts(&self, word: &str) -> (Rect, Rect) {
        let side = self.prompt.h;
        let gap = (GAP * self.scale).round() as i32;
        let width = text::size(word, self.text_scale()).0;
        let left = self.prompt.x + (self.prompt.w - side - gap - width) / 2;
        (
            Rect {
                x: left,
                w: side,
                ..self.prompt
            },
            Rect {
                x: left + side + gap,
                w: width,
                ..self.prompt
            },
        )
    }

    /// The rows of `hint` and the corner of each one's cell.
    pub fn hint_rows(&self, hint: &'static str) -> Vec<(&'static str, i32, i32)> {
        let scale = self.text_scale();
        text::wrap(hint, self.hint.w, scale)
            .into_iter()
            .enumerate()
            .map(|(index, row)| {
                let x = self.hint.x + (self.hint.w - text::size(row, scale).0) / 2;
                (
                    row,
                    x,
                    self.hint.y + index as i32 * text::line_height(scale),
                )
            })
            .collect()
    }
}

/// The boxes on an overlay of `size`.
pub fn layout(size: PictureSize) -> NoticesLayout {
    let fit = Fit::foot(size);
    NoticesLayout {
        scale: fit.scale,
        prompt: fit.place(PROMPT),
        hint: fit.place(HINT),
    }
}

fn layout_of(canvas: &Canvas) -> NoticesLayout {
    let bounds = canvas.bounds();
    layout(PictureSize {
        width: bounds.w as u32,
        height: bounds.h as u32,
    })
}

/// Draws `prompt` over what `canvas` holds.
pub fn draw_prompt(canvas: &mut Canvas, prompt: Prompt) {
    let layout = layout_of(canvas);
    let (s, scale) = (layout.scale, layout.text_scale());
    let (cap, word) = layout.prompt_parts(prompt.word());
    plate(canvas, cap, 6.0 * s, FACE, MUTED, 1.5 * s);
    label(canvas, texts::KEY_ACT, cap, Align::Centre, PALE, scale);
    label(canvas, prompt.word(), word, Align::Left, PALE, scale);
}

/// Draws `hint` over what `canvas` holds.
pub fn draw_hint(canvas: &mut Canvas, hint: Hint) {
    let layout = layout_of(canvas);
    let style = Style {
        colour: colour(PALE),
        scale: layout.text_scale(),
    };
    for (row, x, y) in layout.hint_rows(hint.text()) {
        text::draw(canvas, row, x, y, style);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pixels::OVERLAY_LINES;
    use crate::ui::{cue, equipment, menu};

    /// 16:9, 21:9, 4:3, a tall window and a small one.
    const SIZES: [(u32, u32); 5] = [(1280, 720), (1680, 720), (960, 720), (400, 720), (320, 180)];

    fn size(window: (u32, u32)) -> PictureSize {
        PictureSize::new(window, OVERLAY_LINES)
    }

    /// Whether `inner` lies in `outer`.
    fn within(inner: Rect, outer: Rect) -> bool {
        inner.x >= outer.x
            && inner.y >= outer.y
            && inner.x + inner.w <= outer.x + outer.w
            && inner.y + inner.h <= outer.y + outer.h
    }

    #[test]
    fn every_prompt_and_hint_fits_its_box_and_the_boxes_are_apart_at_any_shape() {
        for window in SIZES {
            let canvas = size(window);
            let layout = layout(canvas);
            let whole = Canvas::new(canvas).bounds();
            assert!(within(layout.prompt, whole) && within(layout.hint, whole));
            assert!(layout.prompt.y + layout.prompt.h < layout.hint.y);
            for prompt in Prompt::ALL {
                let (cap, word) = layout.prompt_parts(prompt.word());
                assert!(within(cap, layout.prompt) && within(word, layout.prompt));
                assert!(cap.x + cap.w < word.x);
                let (left, right) = (cap.x - layout.prompt.x, {
                    layout.prompt.x + layout.prompt.w - word.x - word.w
                });
                assert!((left - right).abs() <= 1, "{window:?}: {prompt:?}");
            }
            let height = text::size("E", layout.text_scale()).1;
            for hint in Hint::ALL {
                let rows = layout.hint_rows(hint.text());
                assert!((1..=2).contains(&rows.len()), "{window:?}: {rows:?}");
                let words: Vec<&str> = rows.iter().map(|row| row.0).collect();
                assert_eq!(words.join(" "), hint.text(), "no word is lost or cut");
                for (row, x, y) in rows {
                    let width = text::size(row, layout.text_scale()).0;
                    let cell = Rect {
                        x,
                        y,
                        w: width,
                        h: height,
                    };
                    assert!(within(cell, layout.hint), "{window:?}: {row:?}");
                }
            }
        }
    }

    #[test]
    fn at_16_9_the_boxes_stand_where_the_look_puts_them() {
        let doc = include_str!("../../docs/design/look.md");
        let layout = layout(size((1280, 720)));
        for (name, rect) in [("Prompt", layout.prompt), ("Hint", layout.hint)] {
            let share = |pixels: i32, whole: f32| pixels as f32 / whole;
            let row = format!(
                "| {name} | {:.3} to {:.3} | {:.3} to {:.3} |",
                share(rect.x, 1280.0),
                share(rect.x + rect.w, 1280.0),
                share(rect.y, 720.0),
                share(rect.y + rect.h, 720.0)
            );
            assert!(doc.contains(&row), "the look has no row {row}");
        }
    }

    #[test]
    fn they_lie_under_the_pause_menu() {
        let canvas = size((1280, 720));
        let menu = menu::layout(canvas).panel;
        assert!(layout(canvas).prompt.y > menu.y + menu.h);
    }

    #[test]
    fn their_text_is_the_colour_that_was_scored_on_the_worlds_grounds() {
        assert_eq!(colour(equipment::PALE), cue::NAME_COLOUR);
    }

    #[test]
    fn each_draws_in_its_own_box_alone() {
        let canvas = size((1280, 720));
        let layout = layout(canvas);
        type Draw = fn(&mut Canvas);
        let cases: [(Draw, Rect); 2] = [
            (|canvas| draw_prompt(canvas, Prompt::Talk), layout.prompt),
            (|canvas| draw_hint(canvas, Hint::Strike), layout.hint),
        ];
        for (draw, area) in cases {
            let mut drawn = Canvas::new(canvas);
            draw(&mut drawn);
            // The soft shadow falls a few pixels down and to the right.
            let around = area.inset(-6);
            let mut painted = 0;
            for y in 0..canvas.height as i32 {
                for x in 0..canvas.width as i32 {
                    if drawn.pixel(x, y).unwrap()[3] != 0 {
                        painted += 1;
                        assert!(around.contains(x, y), "({x}, {y})");
                    }
                }
            }
            assert!(painted > 500, "{painted} pixels");
        }
    }
}
