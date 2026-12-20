//! The item cue's name on the overlay: once the item is held, its name stands under it, centred, in
//! the pale text of [`super::text`] with its soft shadow. The 3D picture holds the item large and a
//! little above the picture's middle and leaves the room under it for this (`src/render/cue.rs`,
//! whose tests keep the item above [`NAME_TOP`] at every turn and in every window shape). The name
//! has no fade: a fade would make the overlay's image again at every frame. Pure.

use super::text::{self, Style};
use crate::pixels::{Canvas, Colour, OVERLAY_LINES, Rect};
use crate::render::PictureSize;

/// The name's colour: `#e6dcc3`, a pale warm grey, which reads over the darkest ravine and the
/// palest forest sky alike. It was scored with the `color-pairs` script against every ground the cue
/// is drawn over, [`GROUNDS`]; the scores are in `docs/design/look.md` (Text) and in the test that
/// pins the colours.
pub const NAME_COLOUR: Colour = [0xe6, 0xdc, 0xc3, 0xff];
/// The grounds the name is drawn over, as the colours measured on the pictures of the ravine and of
/// the forest (`docs/design/look.md`, Pictures): what the colour of the name was scored against.
pub const GROUNDS: [(&str, u32); 7] = [
    ("ravine ground", 0x171915),
    ("ravine fog", 0x101511),
    ("ravine sky", 0x3c3d3a),
    ("ravine cliff", 0x1e1e17),
    ("forest ground", 0x241f10),
    ("forest bank", 0x3a4040),
    ("forest sky", 0x697178),
];
/// Canvas pixels for each unit of the font at the overlay's 720 lines, so a line of the name is 36
/// high; it scales with the canvas's height, as the HUD does.
pub const NAME_SCALE: f32 = 4.0;
/// Where the first line of the name starts, as a share of the canvas's height from its top: under
/// the lowest point of the held item (the item's own share of the picture is in `src/render/cue.rs`).
pub const NAME_TOP: f32 = 0.80;
/// How wide a line of the name may be, as a share of the canvas's width: a longer name breaks at its
/// spaces, so in a narrow window the name takes two lines or more instead of going off its edges.
/// A word is never broken, so a canvas narrower than the longest word of any name (`Wrapped`, 152
/// pixels at the overlay's 720 lines, a window 0.21 times as wide as it is high) still cuts that
/// word at its sides.
pub const NAME_WIDTH: f32 = 0.8;

/// One line of the name and the corner of its cell, in canvas pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line<'a> {
    pub text: &'a str,
    pub x: i32,
    pub y: i32,
}

/// The scale of the name's text on a canvas of `size`.
pub fn scale(size: PictureSize) -> f32 {
    NAME_SCALE * size.height as f32 / OVERLAY_LINES as f32
}

/// The lines of `name` on a canvas of `size`: broken at spaces to [`NAME_WIDTH`] of its width, never
/// inside a word (a word wider than that stays whole on its line), each centred across the canvas,
/// the first at [`NAME_TOP`] and the others one line below the one before.
pub fn lines(name: &str, size: PictureSize) -> Vec<Line<'_>> {
    let scale = scale(size);
    let width = (size.width as f32 * NAME_WIDTH) as i32;
    let top = (size.height as f32 * NAME_TOP).round() as i32;
    text::wrap(name, width, scale)
        .into_iter()
        .enumerate()
        .map(|(index, text)| Line {
            text,
            x: (size.width as i32 - text::size(text, scale).0) / 2,
            y: top + index as i32 * text::line_height(scale),
        })
        .collect()
}

/// The box that holds the name's lines on a canvas of `size`, or `None` when there is no text.
pub fn bounds(name: &str, size: PictureSize) -> Option<Rect> {
    let scale = scale(size);
    let lines = lines(name, size);
    let (first, last) = (lines.first()?, lines.last()?);
    let left = lines.iter().map(|line| line.x).min()?;
    let right = lines
        .iter()
        .map(|line| line.x + text::size(line.text, scale).0)
        .max()?;
    Some(Rect {
        x: left,
        y: first.y,
        w: right - left,
        h: last.y + text::size(last.text, scale).1 - first.y,
    })
}

/// Draws the name over `canvas`.
pub fn draw(canvas: &mut Canvas, name: &str) {
    let bounds = canvas.bounds();
    let size = PictureSize {
        width: bounds.w as u32,
        height: bounds.h as u32,
    };
    let style = Style {
        colour: NAME_COLOUR,
        scale: scale(size),
    };
    for line in lines(name, size) {
        text::draw(canvas, line.text, line.x, line.y, style);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::texts;

    const WIDE: PictureSize = PictureSize {
        width: 1280,
        height: 720,
    };

    /// Canvases of the shapes a window takes: 16 to 9, 4 to 3, a phone held upright, and one far
    /// narrower than any window would be.
    fn sizes() -> [PictureSize; 5] {
        [
            WIDE,
            PictureSize {
                width: 960,
                height: 720,
            },
            PictureSize {
                width: 405,
                height: 720,
            },
            PictureSize {
                width: 324,
                height: 720,
            },
            PictureSize {
                width: 120,
                height: 720,
            },
        ]
    }

    /// What the cue shows: the six items' names. Not every string of `texts::ALL`, which also holds
    /// the sentences and the labels that other screens lay out in their own boxes.
    fn names() -> [&'static str; 6] {
        use crate::world::markers::ItemKind::{
            GraveMaul, HealingHerb, HideCap, PaddedCoat, RustedHatchet, WrappedBoots,
        };
        [
            RustedHatchet,
            GraveMaul,
            HideCap,
            PaddedCoat,
            WrappedBoots,
            HealingHerb,
        ]
        .map(texts::item_name)
    }

    // The colour of the name, scored with the script of the `color-pairs` skill (the user's colour
    // vision; `node "$HOME/.claude/skills/color-pairs/check.mjs" <a> <b>`) against every ground it is
    // drawn over, which are the colours measured on the pictures of the ravine and the forest:
    //   #e6dcc3 against #171915: 79.5, fine (the ravine's ground)
    //   #e6dcc3 against #101511: 80.8, fine (the ravine's fog)
    //   #e6dcc3 against #3c3d3a: 58.3, fine (the ravine's sky)
    //   #e6dcc3 against #1e1e17: 77.4, fine (the ravine's cliff)
    //   #e6dcc3 against #241f10: 76.1, fine (the forest's ground)
    //   #e6dcc3 against #3a4040: 57.7, fine (the forest's bank)
    //   #e6dcc3 against #697178: 36.5, fine (the forest's sky, the palest)
    #[test]
    fn the_colour_and_the_grounds_are_the_ones_that_were_scored() {
        assert_eq!(NAME_COLOUR, [0xe6, 0xdc, 0xc3, 0xff]);
        assert_eq!(
            GROUNDS,
            [
                ("ravine ground", 0x171915),
                ("ravine fog", 0x101511),
                ("ravine sky", 0x3c3d3a),
                ("ravine cliff", 0x1e1e17),
                ("forest ground", 0x241f10),
                ("forest bank", 0x3a4040),
                ("forest sky", 0x697178),
            ]
        );
    }

    #[test]
    fn a_name_is_one_line_centred_across_the_canvas_under_the_middle_of_the_picture() {
        let name = texts::item_name(crate::world::markers::ItemKind::RustedHatchet);
        let lines = lines(name, WIDE);
        assert_eq!(lines.len(), 1);
        let line = lines[0];
        assert_eq!(line.text, "Rusted Hatchet");
        let width = text::size(name, NAME_SCALE).0;
        assert_eq!(line.x, (1280 - width) / 2, "centred");
        assert_eq!(line.y, 576, "80 percent of 720");
        let bounds = bounds(name, WIDE).expect("a name has a box");
        assert_eq!(
            bounds,
            Rect {
                x: line.x,
                y: 576,
                w: width,
                h: 36
            }
        );
        assert!(bounds.y > 720 / 2, "under the picture's middle");
        assert!(bounds.y + bounds.h < 720, "and inside the picture");
    }

    #[test]
    fn the_name_scales_with_the_canvas_height() {
        let name = "Healing Herb";
        let half = PictureSize {
            width: 640,
            height: 360,
        };
        assert_eq!(scale(WIDE), 4.0);
        assert_eq!(scale(half), 2.0);
        let (whole, small) = (bounds(name, WIDE).unwrap(), bounds(name, half).unwrap());
        assert!((small.w * 2).abs_diff(whole.w) <= 1, "{small:?} {whole:?}");
        assert_eq!(small.h * 2, whole.h);
        assert_eq!(small.y * 2, whole.y);
    }

    #[test]
    fn every_name_wraps_at_the_width_the_cue_gives_without_cutting_a_word() {
        for name in names() {
            for size in sizes() {
                let scale = scale(size);
                let wrap_width = (size.width as f32 * NAME_WIDTH) as i32;
                let lines = lines(name, size);
                assert!(!lines.is_empty(), "{name:?}");
                // No word is cut or lost: the lines put back with their spaces are the name.
                let texts: Vec<&str> = lines.iter().map(|line| line.text).collect();
                assert_eq!(texts.join(" "), name, "{name:?} in {size:?}");
                for line in &lines {
                    let single_word = !line.text.contains(' ');
                    assert!(
                        text::size(line.text, scale).0 <= wrap_width || single_word,
                        "{:?} is wider than {wrap_width} and has more than a word, in {size:?}",
                        line.text
                    );
                }
                // The name takes as few lines as the width allows: a line and the next word do not fit.
                for pair in lines.windows(2) {
                    let next = pair[1].text.split(' ').next().unwrap();
                    let longer = format!("{} {next}", pair[0].text);
                    assert!(text::size(&longer, scale).0 > wrap_width, "{longer:?}");
                }
                // Each line is centred, and the lines go down one below the other.
                for (index, line) in lines.iter().enumerate() {
                    let width = text::size(line.text, scale).0;
                    assert_eq!(line.x, (size.width as i32 - width) / 2, "{:?}", line.text);
                    assert_eq!(
                        line.y,
                        lines[0].y + index as i32 * text::line_height(scale),
                        "{:?}",
                        line.text
                    );
                }
            }
        }
    }

    #[test]
    fn a_name_that_is_too_wide_for_a_narrow_window_takes_two_lines() {
        let two = lines("Wrapped Boots", sizes()[3]);
        assert_eq!(
            two.iter().map(|line| line.text).collect::<Vec<_>>(),
            ["Wrapped", "Boots"]
        );
        let one = lines("Wrapped Boots", WIDE);
        assert_eq!(one.len(), 1);
    }

    /// The widest word of any name on a canvas of `size`, in canvas pixels. A line breaks at spaces
    /// and never inside a word, so a canvas narrower than this cuts that word at its sides.
    fn widest_word(size: PictureSize) -> i32 {
        names()
            .into_iter()
            .flat_map(|name| name.split(' '))
            .map(|word| text::size(word, scale(size)).0)
            .max()
            .expect("the names have words")
    }

    #[test]
    fn every_name_stays_inside_the_canvas_from_the_top_of_its_room_down() {
        for name in names() {
            for size in sizes() {
                let bounds = bounds(name, size).expect("a name has a box");
                assert_eq!(bounds.y, (size.height as f32 * NAME_TOP).round() as i32);
                assert!(
                    bounds.y + bounds.h < size.height as i32,
                    "{name:?} in {size:?}: {bounds:?}"
                );
                // Across, down to a canvas as wide as the longest word.
                if size.width as i32 >= widest_word(size) {
                    assert!(
                        bounds.x >= 0 && bounds.x + bounds.w <= size.width as i32,
                        "{name:?} in {size:?}: {bounds:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_canvas_as_wide_as_the_longest_word_holds_every_name_and_a_narrower_one_cuts_it() {
        // The figure of `docs/technical/rendering.md`: `Wrapped` at 4 pixels for each font unit.
        assert_eq!(widest_word(WIDE), 152);
        let at = |width: i32| PictureSize {
            width: width as u32,
            height: 720,
        };
        for name in names() {
            let held = bounds(name, at(152)).expect("a name has a box");
            assert!(held.x >= 0 && held.x + held.w <= 152, "{name:?}: {held:?}");
        }
        let cut = bounds("Wrapped Boots", at(151)).expect("a name has a box");
        assert!(cut.x < 0 || cut.x + cut.w > 151, "{cut:?}");
    }

    #[test]
    fn nothing_is_drawn_for_no_text_and_the_name_goes_over_what_the_canvas_holds() {
        assert_eq!(bounds("", WIDE), None);
        assert_eq!(bounds("   ", WIDE), None);
        let mut canvas = Canvas::new(WIDE);
        draw(&mut canvas, "");
        let blank = canvas.finish();
        assert!(blank.rgba.iter().all(|&byte| byte == 0));

        let mut canvas = Canvas::new(WIDE);
        draw(&mut canvas, "Hide Cap");
        let drawn = bounds("Hide Cap", WIDE).unwrap();
        let image = canvas.finish();
        let mut solid = 0;
        for y in 0..720 {
            for x in 0..1280 {
                let at = (y * 1280 + x) * 4;
                let pixel = &image.rgba[at..at + 4];
                if pixel[3] == 0 {
                    continue;
                }
                // The text and its shadow lie in the box and a few pixels beyond its right and
                // bottom (the shadow is offset down and to the right).
                let (x, y) = (x as i32, y as i32);
                assert!(
                    x >= drawn.x - 3
                        && x < drawn.x + drawn.w + 6
                        && y >= drawn.y - 3
                        && y < drawn.y + drawn.h + 6,
                    "a pixel at ({x}, {y}) outside the box {drawn:?}"
                );
                if pixel == NAME_COLOUR {
                    solid += 1;
                }
            }
        }
        assert!(solid > 200, "{solid} pixels have the name's own colour");
    }
}
