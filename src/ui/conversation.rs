//! A conversation on the overlay: the line being said, as much of it as has typed in. Pure: no GPU,
//! no window and no clock; the typing is the game's (`src/game/dialogue.rs`).
//!
//! **The idea.** The game's own plate and rim, as the menus have them, across the foot of the
//! dimmed view and under the face of the one who talks, which the game has turned the view to. The
//! line is set from the left in the pale text, in two rows at most, and each letter types in where
//! it stays: the rows are broken from the whole line, so no word jumps to the next row as it grows.
//! Once the line is whole the action key's cap shows at the panel's lower right corner: the next
//! press goes on. No colour is new: they are the equipment screen's, scored there.
//!
//! **The layout** is drawn for an overlay of 1280 x 720 and scaled whole to fit it, as the
//! equipment screen's is, so a line breaks at the same word in every window from 4:3 up (in a much
//! narrower one the rounding to whole pixels can move a break by a word).

use super::equipment::{Align, FACE, GOLD_DIM, GROUND, MUTED, PALE, colour, label, plate};
use super::fit::Fit;
use super::text::{self, Style};
use crate::game::dialogue::DialogueView;
use crate::game::texts;
use crate::pixels::{Canvas, Rect};
use crate::render::PictureSize;

/// The boxes at 1280 x 720, in pixels: left, top, width, height.
const PANEL: [f32; 4] = [230.0, 536.0, 820.0, 136.0];
/// The rows of the line: two, one [`text::line_height`] apart, the panel's height round them.
const LINE: [f32; 4] = [266.0, 564.0, 696.0, 80.0];
/// The action key's cap, which shows once the line is whole.
const KEY: [f32; 4] = [986.0, 608.0, 36.0, 36.0];
/// The text's size at 720 lines: 4 canvas pixels for each pixel of the font, as the screens' text.
const TEXT_SCALE: f32 = 4.0;
/// The most rows a line takes.
pub const ROWS: usize = 2;

/// Every box of a conversation on an overlay, in its pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConversationLayout {
    /// Canvas pixels for each pixel of the 1280 x 720 design.
    pub scale: f32,
    /// The panel across the foot of the view.
    pub panel: Rect,
    /// Where the rows of the line stand, the first at its top.
    pub line: Rect,
    /// The action key's cap.
    pub key: Rect,
}

impl ConversationLayout {
    /// The text's scale.
    pub fn text_scale(&self) -> f32 {
        TEXT_SCALE * self.scale
    }

    /// Every box by its name in `docs/design/look.md`'s table.
    pub fn boxes(&self) -> [(&'static str, Rect); 3] {
        [
            ("Panel", self.panel),
            ("Line", self.line),
            ("Key", self.key),
        ]
    }

    /// The rows `line` breaks into, the whole of it.
    pub fn rows<'a>(&self, line: &'a str) -> Vec<&'a str> {
        text::wrap(line, self.line.w, self.text_scale())
    }
}

/// The boxes on an overlay of `size`.
pub fn layout(size: PictureSize) -> ConversationLayout {
    let fit = Fit::foot(size);
    ConversationLayout {
        scale: fit.scale,
        panel: fit.place(PANEL),
        line: fit.place(LINE),
        key: fit.place(KEY),
    }
}

/// The part of each of `rows` that shows when the first `letters` letters of their line have typed
/// in. The space a row breaks at counts as a letter, as it is one of the line's.
fn typed<'a>(rows: &[&'a str], letters: usize) -> Vec<&'a str> {
    let mut left = letters;
    rows.iter()
        .map(|row| {
            let end = row
                .char_indices()
                .nth(left)
                .map_or(row.len(), |(byte, _)| byte);
            left = left.saturating_sub(row.chars().count() + 1);
            &row[..end]
        })
        .collect()
}

/// Draws what is being said over what `canvas` holds.
pub fn draw(canvas: &mut Canvas, said: &DialogueView) {
    let bounds = canvas.bounds();
    let layout = layout(PictureSize {
        width: bounds.w as u32,
        height: bounds.h as u32,
    });
    let s = layout.scale;
    let scale = layout.text_scale();
    plate(canvas, layout.panel, 10.0 * s, GROUND, GOLD_DIM, 2.0 * s);
    let style = Style {
        colour: colour(PALE),
        scale,
    };
    let rows = typed(&layout.rows(said.line), said.letters);
    for (index, row) in rows.into_iter().enumerate() {
        let top = layout.line.y + index as i32 * text::line_height(scale);
        text::draw(canvas, row, layout.line.x, top, style);
    }
    if said.is_whole() {
        plate(canvas, layout.key, 6.0 * s, FACE, MUTED, 1.5 * s);
        label(
            canvas,
            texts::KEY_ACT,
            layout.key,
            Align::Centre,
            PALE,
            scale,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::dialogue::{STRANGER_LATER, STRANGER_LINES};
    use crate::pixels::OVERLAY_LINES;

    /// 16:9, 21:9, 4:3, a tall window and a small one.
    const SIZES: [(u32, u32); 5] = [(1280, 720), (1680, 720), (960, 720), (400, 720), (320, 180)];

    /// Longer than the stranger's lines: the panel holds two rows for what others may say.
    const TWO_ROWS: &str = "A line of more words than he ever says, which takes a second row.";

    fn size(window: (u32, u32)) -> PictureSize {
        PictureSize::new(window, OVERLAY_LINES)
    }

    fn every_line() -> impl Iterator<Item = &'static str> {
        STRANGER_LINES
            .into_iter()
            .chain(STRANGER_LATER)
            .chain([TWO_ROWS])
    }

    fn whole(line: &'static str) -> DialogueView {
        DialogueView {
            line,
            letters: line.len(),
        }
    }

    fn drawn(said: &DialogueView, size: PictureSize) -> Canvas {
        let mut canvas = Canvas::new(size);
        draw(&mut canvas, said);
        canvas
    }

    /// Whether `inner` lies in `outer`.
    fn within(inner: Rect, outer: Rect) -> bool {
        inner.x >= outer.x
            && inner.y >= outer.y
            && inner.x + inner.w <= outer.x + outer.w
            && inner.y + inner.h <= outer.y + outer.h
    }

    /// The `Across` and `Down` shares of the box called `name` in the conversation's table of
    /// `docs/design/look.md`.
    fn designed(name: &str) -> [f32; 4] {
        let doc = include_str!("../../docs/design/look.md");
        let table = doc
            .split("| Conversation element | Across | Down |")
            .nth(1)
            .expect("the look has the conversation's table");
        let row = table
            .lines()
            .skip(2)
            .take_while(|line| line.starts_with('|'))
            .find(|line| line.starts_with(&format!("| {name} |")))
            .unwrap_or_else(|| panic!("no row for {name}"));
        let numbers: Vec<f32> = row
            .split(['|', ' '])
            .filter_map(|word| word.parse().ok())
            .collect();
        numbers.try_into().expect("four shares")
    }

    #[test]
    fn at_16_9_every_box_stands_where_the_look_puts_it() {
        let canvas = size((1280, 720));
        for (name, rect) in layout(canvas).boxes() {
            let [left, right, top, bottom] = designed(name);
            let (w, h) = (canvas.width as f32, canvas.height as f32);
            let across = (rect.x as f32 + rect.w as f32 / 2.0) / w - (left + right) / 2.0;
            let down = (rect.y as f32 + rect.h as f32 / 2.0) / h - (top + bottom) / 2.0;
            assert!(across.abs() < 0.03 && down.abs() < 0.03, "{name} is off");
            let wide = rect.w as f32 / w / (right - left);
            let high = rect.h as f32 / h / (bottom - top);
            assert!(
                (0.85..1.15).contains(&wide) && (0.85..1.15).contains(&high),
                "{name} is {wide} x {high} of its size"
            );
        }
    }

    #[test]
    fn the_line_and_the_key_lie_in_the_panel_apart_and_the_panel_in_the_canvas() {
        for window in SIZES {
            let canvas = size(window);
            let layout = layout(canvas);
            let whole = Canvas::new(canvas).bounds();
            assert!(within(layout.panel, whole), "{window:?}");
            assert!(within(layout.line, layout.panel), "{window:?}");
            assert!(within(layout.key, layout.panel), "{window:?}");
            assert!(layout.line.x + layout.line.w < layout.key.x, "{window:?}");
        }
    }

    #[test]
    fn a_pause_in_a_conversation_shows_both_apart() {
        let canvas = size((1280, 720));
        let menu = crate::ui::menu::layout(canvas).panel;
        assert!(menu.y + menu.h < layout(canvas).panel.y);
    }

    #[test]
    fn every_line_takes_two_rows_at_most_and_breaks_at_the_same_words_from_4_3_up() {
        let wide = layout(size((1280, 720)));
        let mut most = 0;
        for line in every_line() {
            let rows = wide.rows(line);
            assert!((1..=ROWS).contains(&rows.len()), "{line:?}: {rows:?}");
            assert_eq!(rows.join(" "), line, "no word is lost or cut");
            most = most.max(rows.len());
        }
        assert_eq!(most, ROWS, "the long line takes both rows");
        for window in SIZES {
            let layout = layout(size(window));
            let scale = layout.text_scale();
            for line in every_line() {
                let rows = layout.rows(line);
                assert!(rows.len() <= ROWS, "{window:?}: {rows:?}");
                if window != (400, 720) {
                    assert_eq!(rows, wide.rows(line), "{window:?}");
                }
                for (index, row) in rows.iter().enumerate() {
                    let (w, h) = text::size(row, scale);
                    let top = index as i32 * text::line_height(scale);
                    assert!(w <= layout.line.w, "{window:?}: {row:?}");
                    assert!(top + h <= layout.line.h, "{window:?}: {row:?}");
                }
            }
        }
    }

    #[test]
    fn the_letters_type_in_along_the_rows_and_the_break_counts_as_one() {
        let rows = ["ab c", "de"];
        assert_eq!(typed(&rows, 0), ["", ""]);
        assert_eq!(typed(&rows, 3), ["ab ", ""]);
        assert_eq!(typed(&rows, 4), ["ab c", ""]);
        assert_eq!(typed(&rows, 5), ["ab c", ""], "the space of the break");
        assert_eq!(typed(&rows, 6), ["ab c", "d"]);
        assert_eq!(typed(&rows, 7), ["ab c", "de"]);
        assert_eq!(typed(&rows, 99), ["ab c", "de"]);
        // Every letter of every line shows in the end, and no sooner.
        let layout = layout(size((1280, 720)));
        for line in every_line() {
            let rows = layout.rows(line);
            let shown = |letters| typed(&rows, letters).concat().len();
            assert_eq!(shown(line.len()), rows.concat().len());
            assert_eq!(shown(line.len() - 1), rows.concat().len() - 1);
        }
    }

    #[test]
    fn a_letter_never_moves_once_it_has_typed_in() {
        let canvas = size((1280, 720));
        let line = layout(canvas).line;
        let before = drawn(
            &DialogueView {
                line: STRANGER_LINES[0],
                letters: 6,
            },
            canvas,
        );
        let after = drawn(&whole(STRANGER_LINES[0]), canvas);
        // The first six letters, "So the", less the last one's edge, which the next may shade.
        let kept = text::size("So th", TEXT_SCALE).0;
        for y in line.y..line.y + line.h {
            for x in line.x..line.x + kept {
                assert_eq!(before.pixel(x, y), after.pixel(x, y), "({x}, {y})");
            }
        }
    }

    #[test]
    fn the_key_shows_only_once_the_line_is_whole_and_nothing_is_drawn_outside_the_panel() {
        let canvas = size((1280, 720));
        let layout = layout(canvas);
        let said = whole(STRANGER_LINES[1]);
        let whole = drawn(&said, canvas);
        let typing = drawn(
            &DialogueView {
                letters: said.letters - 1,
                ..said
            },
            canvas,
        );
        let cap = |canvas: &Canvas| {
            let key = layout.key;
            canvas.pixel(key.x + key.w / 2, key.y + 1).unwrap()
        };
        assert_ne!(cap(&whole), cap(&typing), "the cap's rim");
        let around = layout.panel.inset(-1);
        for y in 0..canvas.height as i32 {
            for x in 0..canvas.width as i32 {
                if !around.contains(x, y) {
                    assert_eq!(whole.pixel(x, y).unwrap()[3], 0, "({x}, {y})");
                }
            }
        }
    }
}
