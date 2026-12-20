//! The pixel font of every text the game draws. A glyph is a cell of 5 columns and 9 rows: seven
//! rows above the baseline, which the capitals, the digits and the tall lower-case letters fill,
//! and two below it, for the tails of the descenders. A lower-case letter without an ascender has
//! an x-height of five rows (rows 2 to 6), so a capital stands two rows over it.
//!
//! The capitals and the digits are the 5 x 7 ones of the sibling project `Dungeon`, in rows 0 to 6;
//! the lower case and the marks are drawn here. Each glyph is written in the table as a picture, a
//! `#` for a lit pixel, so a glyph is changed by editing its picture. A glyph is as wide as its ink:
//! the text places each glyph one empty column after the one before it, so the thin ones (`i l j t f`
//! and the marks) take little room and a space takes [`SPACE_ADVANCE`] columns. No font file exists
//! (`tests/assets.rs` keeps checking): the pixels are drawn smooth by `src/ui/text.rs`. Pure.

pub mod strokes;

/// Pixels across a glyph's cell.
pub const GLYPH_WIDTH: i32 = 5;
/// Rows above the baseline: a capital, a digit or an ascender fills them.
pub const ASCENT: i32 = 7;
/// Rows below the baseline, for the tail of a descender.
pub const DESCENT: i32 = 2;
/// Rows of a glyph's cell: [`ASCENT`] above the baseline and [`DESCENT`] below it.
pub const GLYPH_HEIGHT: i32 = ASCENT + DESCENT;
/// Rows from the top of one line of text to the top of the next: the cell and two empty rows, so
/// the tails of one line never touch the ascenders of the next.
pub const LINE_HEIGHT: i32 = 11;
/// Columns a space takes, and a character that has no glyph.
pub const SPACE_ADVANCE: i32 = 3;
/// The empty columns between the ink of two glyphs.
const GAP: i32 = 1;

/// A glyph: nine rows, top first, the low 5 bits of each with the leftmost pixel in bit 4.
pub type Glyph = [u8; GLYPH_HEIGHT as usize];

/// A glyph from its picture: nine rows of five characters, `#` for a lit pixel and `.` for an empty
/// one. A picture that is not so fails to compile.
const fn from_picture(rows: [&str; GLYPH_HEIGHT as usize]) -> Glyph {
    let mut glyph = [0; GLYPH_HEIGHT as usize];
    let mut y = 0;
    while y < rows.len() {
        let row = rows[y].as_bytes();
        assert!(
            row.len() == GLYPH_WIDTH as usize,
            "a row of a glyph is 5 pixels"
        );
        let mut x = 0;
        while x < row.len() {
            match row[x] {
                b'#' => glyph[y] |= 1 << (GLYPH_WIDTH as usize - 1 - x),
                b'.' => {}
                _ => panic!("a pixel of a glyph is # or ."),
            }
            x += 1;
        }
        y += 1;
    }
    glyph
}

/// Every glyph and the character it draws: the space, the capitals, the lower case, the digits and
/// `. , : ; / ' ! ? ( ) -`. A string the game shows holds no other character (`src/game/texts.rs`
/// lists them, and a test finds a missing one).
#[rustfmt::skip]
pub static GLYPHS: &[(char, Glyph)] = &[
    (' ', from_picture([
        ".....",
        ".....",
        ".....",
        ".....",
        ".....",
        ".....",
        ".....",
        ".....",
        ".....",
    ])),
    ('A', from_picture([
        ".###.",
        "#...#",
        "#...#",
        "#####",
        "#...#",
        "#...#",
        "#...#",
        ".....",
        ".....",
    ])),
    ('B', from_picture([
        "####.",
        "#...#",
        "#...#",
        "####.",
        "#...#",
        "#...#",
        "####.",
        ".....",
        ".....",
    ])),
    ('C', from_picture([
        ".###.",
        "#...#",
        "#....",
        "#....",
        "#....",
        "#...#",
        ".###.",
        ".....",
        ".....",
    ])),
    ('D', from_picture([
        "####.",
        "#...#",
        "#...#",
        "#...#",
        "#...#",
        "#...#",
        "####.",
        ".....",
        ".....",
    ])),
    ('E', from_picture([
        "#####",
        "#....",
        "#....",
        "####.",
        "#....",
        "#....",
        "#####",
        ".....",
        ".....",
    ])),
    ('F', from_picture([
        "#####",
        "#....",
        "#....",
        "####.",
        "#....",
        "#....",
        "#....",
        ".....",
        ".....",
    ])),
    ('G', from_picture([
        ".###.",
        "#...#",
        "#....",
        "#.###",
        "#...#",
        "#...#",
        ".####",
        ".....",
        ".....",
    ])),
    ('H', from_picture([
        "#...#",
        "#...#",
        "#...#",
        "#####",
        "#...#",
        "#...#",
        "#...#",
        ".....",
        ".....",
    ])),
    ('I', from_picture([
        ".###.",
        "..#..",
        "..#..",
        "..#..",
        "..#..",
        "..#..",
        ".###.",
        ".....",
        ".....",
    ])),
    ('J', from_picture([
        "..###",
        "...#.",
        "...#.",
        "...#.",
        "...#.",
        "#..#.",
        ".##..",
        ".....",
        ".....",
    ])),
    ('K', from_picture([
        "#...#",
        "#..#.",
        "#.#..",
        "##...",
        "#.#..",
        "#..#.",
        "#...#",
        ".....",
        ".....",
    ])),
    ('L', from_picture([
        "#....",
        "#....",
        "#....",
        "#....",
        "#....",
        "#....",
        "#####",
        ".....",
        ".....",
    ])),
    ('M', from_picture([
        "#...#",
        "##.##",
        "#.#.#",
        "#.#.#",
        "#...#",
        "#...#",
        "#...#",
        ".....",
        ".....",
    ])),
    ('N', from_picture([
        "#...#",
        "##..#",
        "#.#.#",
        "#..##",
        "#...#",
        "#...#",
        "#...#",
        ".....",
        ".....",
    ])),
    ('O', from_picture([
        ".###.",
        "#...#",
        "#...#",
        "#...#",
        "#...#",
        "#...#",
        ".###.",
        ".....",
        ".....",
    ])),
    ('P', from_picture([
        "####.",
        "#...#",
        "#...#",
        "####.",
        "#....",
        "#....",
        "#....",
        ".....",
        ".....",
    ])),
    ('Q', from_picture([
        ".###.",
        "#...#",
        "#...#",
        "#...#",
        "#.#.#",
        "#..#.",
        ".##.#",
        ".....",
        ".....",
    ])),
    ('R', from_picture([
        "####.",
        "#...#",
        "#...#",
        "####.",
        "#.#..",
        "#..#.",
        "#...#",
        ".....",
        ".....",
    ])),
    ('S', from_picture([
        ".####",
        "#....",
        "#....",
        ".###.",
        "....#",
        "....#",
        "####.",
        ".....",
        ".....",
    ])),
    ('T', from_picture([
        "#####",
        "..#..",
        "..#..",
        "..#..",
        "..#..",
        "..#..",
        "..#..",
        ".....",
        ".....",
    ])),
    ('U', from_picture([
        "#...#",
        "#...#",
        "#...#",
        "#...#",
        "#...#",
        "#...#",
        ".###.",
        ".....",
        ".....",
    ])),
    ('V', from_picture([
        "#...#",
        "#...#",
        "#...#",
        "#...#",
        "#...#",
        ".#.#.",
        "..#..",
        ".....",
        ".....",
    ])),
    ('W', from_picture([
        "#...#",
        "#...#",
        "#...#",
        "#.#.#",
        "#.#.#",
        "##.##",
        "#...#",
        ".....",
        ".....",
    ])),
    ('X', from_picture([
        "#...#",
        "#...#",
        ".#.#.",
        "..#..",
        ".#.#.",
        "#...#",
        "#...#",
        ".....",
        ".....",
    ])),
    ('Y', from_picture([
        "#...#",
        "#...#",
        ".#.#.",
        "..#..",
        "..#..",
        "..#..",
        "..#..",
        ".....",
        ".....",
    ])),
    ('Z', from_picture([
        "#####",
        "....#",
        "...#.",
        "..#..",
        ".#...",
        "#....",
        "#####",
        ".....",
        ".....",
    ])),
    ('a', from_picture([
        ".....",
        ".....",
        ".###.",
        "....#",
        ".####",
        "#...#",
        ".####",
        ".....",
        ".....",
    ])),
    ('b', from_picture([
        "#....",
        "#....",
        "####.",
        "#...#",
        "#...#",
        "#...#",
        "####.",
        ".....",
        ".....",
    ])),
    ('c', from_picture([
        ".....",
        ".....",
        ".###.",
        "#...#",
        "#....",
        "#...#",
        ".###.",
        ".....",
        ".....",
    ])),
    ('d', from_picture([
        "....#",
        "....#",
        ".####",
        "#...#",
        "#...#",
        "#...#",
        ".####",
        ".....",
        ".....",
    ])),
    ('e', from_picture([
        ".....",
        ".....",
        ".###.",
        "#...#",
        "#####",
        "#....",
        ".###.",
        ".....",
        ".....",
    ])),
    ('f', from_picture([
        "..##.",
        ".#...",
        "###..",
        ".#...",
        ".#...",
        ".#...",
        ".#...",
        ".....",
        ".....",
    ])),
    ('g', from_picture([
        ".....",
        ".....",
        ".####",
        "#...#",
        "#...#",
        "#...#",
        ".####",
        "....#",
        ".###.",
    ])),
    ('h', from_picture([
        "#....",
        "#....",
        "#.##.",
        "##..#",
        "#...#",
        "#...#",
        "#...#",
        ".....",
        ".....",
    ])),
    ('i', from_picture([
        "..#..",
        ".....",
        "..#..",
        "..#..",
        "..#..",
        "..#..",
        "..#..",
        ".....",
        ".....",
    ])),
    ('j', from_picture([
        "..#..",
        ".....",
        "..#..",
        "..#..",
        "..#..",
        "..#..",
        "..#..",
        "..#..",
        "##...",
    ])),
    ('k', from_picture([
        "#....",
        "#....",
        "#..#.",
        "#.#..",
        "##...",
        "#.#..",
        "#..#.",
        ".....",
        ".....",
    ])),
    ('l', from_picture([
        "..#..",
        "..#..",
        "..#..",
        "..#..",
        "..#..",
        "..#..",
        "..#..",
        ".....",
        ".....",
    ])),
    ('m', from_picture([
        ".....",
        ".....",
        "##.#.",
        "#.#.#",
        "#.#.#",
        "#.#.#",
        "#.#.#",
        ".....",
        ".....",
    ])),
    ('n', from_picture([
        ".....",
        ".....",
        "#.##.",
        "##..#",
        "#...#",
        "#...#",
        "#...#",
        ".....",
        ".....",
    ])),
    ('o', from_picture([
        ".....",
        ".....",
        ".###.",
        "#...#",
        "#...#",
        "#...#",
        ".###.",
        ".....",
        ".....",
    ])),
    ('p', from_picture([
        ".....",
        ".....",
        "####.",
        "#...#",
        "#...#",
        "#...#",
        "####.",
        "#....",
        "#....",
    ])),
    ('q', from_picture([
        ".....",
        ".....",
        ".####",
        "#...#",
        "#...#",
        "#...#",
        ".####",
        "....#",
        "....#",
    ])),
    ('r', from_picture([
        ".....",
        ".....",
        "#.##.",
        "##...",
        "#....",
        "#....",
        "#....",
        ".....",
        ".....",
    ])),
    ('s', from_picture([
        ".....",
        ".....",
        ".####",
        "#....",
        ".###.",
        "....#",
        "####.",
        ".....",
        ".....",
    ])),
    ('t', from_picture([
        ".....",
        ".#...",
        "###..",
        ".#...",
        ".#...",
        ".#...",
        "..##.",
        ".....",
        ".....",
    ])),
    ('u', from_picture([
        ".....",
        ".....",
        "#...#",
        "#...#",
        "#...#",
        "#..##",
        ".##.#",
        ".....",
        ".....",
    ])),
    ('v', from_picture([
        ".....",
        ".....",
        "#...#",
        "#...#",
        "#...#",
        ".#.#.",
        "..#..",
        ".....",
        ".....",
    ])),
    ('w', from_picture([
        ".....",
        ".....",
        "#...#",
        "#...#",
        "#.#.#",
        "#.#.#",
        ".#.#.",
        ".....",
        ".....",
    ])),
    ('x', from_picture([
        ".....",
        ".....",
        "#...#",
        ".#.#.",
        "..#..",
        ".#.#.",
        "#...#",
        ".....",
        ".....",
    ])),
    ('y', from_picture([
        ".....",
        ".....",
        "#...#",
        "#...#",
        ".#.#.",
        ".#.#.",
        "..#..",
        ".#...",
        "#....",
    ])),
    ('z', from_picture([
        ".....",
        ".....",
        "#####",
        "...#.",
        "..#..",
        ".#...",
        "#####",
        ".....",
        ".....",
    ])),
    ('0', from_picture([
        ".###.",
        "#...#",
        "#..##",
        "#.#.#",
        "##..#",
        "#...#",
        ".###.",
        ".....",
        ".....",
    ])),
    ('1', from_picture([
        "..#..",
        ".##..",
        "..#..",
        "..#..",
        "..#..",
        "..#..",
        ".###.",
        ".....",
        ".....",
    ])),
    ('2', from_picture([
        ".###.",
        "#...#",
        "....#",
        "...#.",
        "..#..",
        ".#...",
        "#####",
        ".....",
        ".....",
    ])),
    ('3', from_picture([
        "####.",
        "....#",
        "....#",
        ".###.",
        "....#",
        "....#",
        "####.",
        ".....",
        ".....",
    ])),
    ('4', from_picture([
        "...#.",
        "..##.",
        ".#.#.",
        "#..#.",
        "#####",
        "...#.",
        "...#.",
        ".....",
        ".....",
    ])),
    ('5', from_picture([
        "#####",
        "#....",
        "####.",
        "....#",
        "....#",
        "#...#",
        ".###.",
        ".....",
        ".....",
    ])),
    ('6', from_picture([
        "..##.",
        ".#...",
        "#....",
        "####.",
        "#...#",
        "#...#",
        ".###.",
        ".....",
        ".....",
    ])),
    ('7', from_picture([
        "#####",
        "....#",
        "...#.",
        "..#..",
        ".#...",
        ".#...",
        ".#...",
        ".....",
        ".....",
    ])),
    ('8', from_picture([
        ".###.",
        "#...#",
        "#...#",
        ".###.",
        "#...#",
        "#...#",
        ".###.",
        ".....",
        ".....",
    ])),
    ('9', from_picture([
        ".###.",
        "#...#",
        "#...#",
        ".####",
        "....#",
        "...#.",
        ".##..",
        ".....",
        ".....",
    ])),
    ('.', from_picture([
        ".....",
        ".....",
        ".....",
        ".....",
        ".....",
        ".....",
        "..#..",
        ".....",
        ".....",
    ])),
    (',', from_picture([
        ".....",
        ".....",
        ".....",
        ".....",
        ".....",
        ".....",
        "..#..",
        ".#...",
        ".....",
    ])),
    (':', from_picture([
        ".....",
        ".....",
        ".....",
        "..#..",
        ".....",
        ".....",
        "..#..",
        ".....",
        ".....",
    ])),
    (';', from_picture([
        ".....",
        ".....",
        ".....",
        "..#..",
        ".....",
        ".....",
        "..#..",
        ".#...",
        ".....",
    ])),
    ('/', from_picture([
        "....#",
        "....#",
        "...#.",
        "..#..",
        ".#...",
        "#....",
        "#....",
        ".....",
        ".....",
    ])),
    ('\'', from_picture([
        "..#..",
        "..#..",
        "..#..",
        ".....",
        ".....",
        ".....",
        ".....",
        ".....",
        ".....",
    ])),
    ('!', from_picture([
        "..#..",
        "..#..",
        "..#..",
        "..#..",
        "..#..",
        ".....",
        "..#..",
        ".....",
        ".....",
    ])),
    ('?', from_picture([
        ".###.",
        "#...#",
        "....#",
        "...#.",
        "..#..",
        ".....",
        "..#..",
        ".....",
        ".....",
    ])),
    ('(', from_picture([
        "..#..",
        ".#...",
        "#....",
        "#....",
        "#....",
        "#....",
        "#....",
        ".#...",
        "..#..",
    ])),
    (')', from_picture([
        "#....",
        ".#...",
        "..#..",
        "..#..",
        "..#..",
        "..#..",
        "..#..",
        ".#...",
        "#....",
    ])),
    ('-', from_picture([
        ".....",
        ".....",
        ".....",
        ".....",
        ".###.",
        ".....",
        ".....",
        ".....",
        ".....",
    ])),
];

/// The glyph that draws `character`, or `None` for one the font lacks.
pub fn glyph(character: char) -> Option<&'static Glyph> {
    GLYPHS
        .iter()
        .find(|(drawn, _)| *drawn == character)
        .map(|(_, glyph)| glyph)
}

/// Whether every character of `text` has a glyph.
pub fn has_glyphs(text: &str) -> bool {
    text.chars().all(|character| glyph(character).is_some())
}

/// Whether the glyph has a pixel at (`x`, `y`), counted from its top left corner.
pub fn lit(glyph: &Glyph, x: i32, y: i32) -> bool {
    (0..GLYPH_WIDTH).contains(&x)
        && (0..GLYPH_HEIGHT).contains(&y)
        && (glyph[y as usize] >> (GLYPH_WIDTH - 1 - x)) & 1 == 1
}

/// The first and the last column of `glyph` that hold a pixel, or `None` for a glyph with none.
pub fn ink(glyph: &Glyph) -> Option<(i32, i32)> {
    let all = glyph.iter().fold(0u8, |all, row| all | row);
    // The row's low 5 bits hold the columns, the leftmost in bit 4: 3 of the byte's 8 bits are above.
    (all != 0).then(|| {
        (
            all.leading_zeros() as i32 - (8 - GLYPH_WIDTH),
            GLYPH_WIDTH - 1 - all.trailing_zeros() as i32,
        )
    })
}

/// The columns from where `character`'s glyph starts to where the next one does: its ink and one
/// empty column. A space, and a character with no glyph, take [`SPACE_ADVANCE`].
pub fn advance(character: char) -> i32 {
    glyph(character)
        .and_then(ink)
        .map_or(SPACE_ADVANCE, |(first, last)| last - first + 1 + GAP)
}

/// The width of `text` in pixels: its glyphs' advances without the empty column after the last.
pub fn text_width(text: &str) -> i32 {
    (text.chars().map(advance).sum::<i32>() - GAP).max(0)
}

/// A string laid out as one grid of pixels, [`GLYPH_HEIGHT`] rows high: each glyph's ink starts at
/// its advance, so the grid is what a line of text is made of before it is drawn at a size.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bitmap {
    width: i32,
    /// The pixels, row by row.
    lit: Vec<bool>,
}

impl Bitmap {
    /// The grid of `text`. A character with no glyph leaves the room of a space.
    pub fn new(text: &str) -> Bitmap {
        let width = text_width(text);
        let mut pixels = vec![false; (width * GLYPH_HEIGHT) as usize];
        let mut origin = 0;
        for character in text.chars() {
            if let Some(glyph) = glyph(character)
                && let Some((first, _)) = ink(glyph)
            {
                for y in 0..GLYPH_HEIGHT {
                    for x in first..GLYPH_WIDTH {
                        if lit(glyph, x, y) {
                            pixels[(y * width + origin + x - first) as usize] = true;
                        }
                    }
                }
            }
            origin += advance(character);
        }
        Bitmap { width, lit: pixels }
    }

    /// The columns of the grid: [`text_width`] of the string.
    pub fn width(&self) -> i32 {
        self.width
    }

    /// Whether the pixel at (`x`, `y`) is lit; none outside the grid is.
    pub fn lit(&self, x: i32, y: i32) -> bool {
        (0..self.width).contains(&x)
            && (0..GLYPH_HEIGHT).contains(&y)
            && self.lit[(y * self.width + x) as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::texts;

    /// What a glyph holds below the baseline, besides the tails of these letters: the comma's and the
    /// semicolon's tail and the ends of the brackets.
    const BELOW: &str = "gjpqy,;()";

    /// Every character the table is to hold.
    fn wanted() -> Vec<char> {
        [' ']
            .into_iter()
            .chain('A'..='Z')
            .chain('a'..='z')
            .chain('0'..='9')
            .chain(".,:;/'!?()-".chars())
            .collect()
    }

    fn picture(character: char) -> &'static Glyph {
        glyph(character).unwrap_or_else(|| panic!("{character:?} has no glyph"))
    }

    /// The first and the last row of `character`'s glyph that hold a pixel.
    fn rows(character: char) -> (usize, usize) {
        let glyph = picture(character);
        let used: Vec<usize> = (0..glyph.len()).filter(|&y| glyph[y] != 0).collect();
        (used[0], used[used.len() - 1])
    }

    #[test]
    fn the_font_has_the_space_the_letters_the_digits_and_the_marks_and_no_more() {
        let wanted = wanted();
        for &character in &wanted {
            assert!(glyph(character).is_some(), "{character:?}");
        }
        assert_eq!(wanted.len(), 1 + 26 + 26 + 10 + 11);
        assert_eq!(GLYPHS.len(), wanted.len());
        // Characters that no text of the game will use: an accent, a line break, a symbol.
        assert!(glyph('\u{e9}').is_none() && glyph('\n').is_none() && glyph('\u{263a}').is_none());
    }

    #[test]
    fn no_two_glyphs_are_equal_and_no_character_has_two_glyphs() {
        for (i, (character, picture)) in GLYPHS.iter().enumerate() {
            for (other, other_picture) in &GLYPHS[i + 1..] {
                assert_ne!(character, other);
                assert_ne!(picture, other_picture, "{character:?} and {other:?}");
            }
        }
    }

    #[test]
    fn every_glyph_fits_5_columns_and_only_the_space_is_empty() {
        for (character, glyph) in GLYPHS {
            assert!(
                glyph.iter().all(|row| *row < 1 << GLYPH_WIDTH),
                "{character:?}"
            );
            assert_eq!(
                glyph.iter().all(|row| *row == 0),
                *character == ' ',
                "{character:?}"
            );
        }
    }

    #[test]
    fn only_the_descenders_the_commas_and_the_brackets_use_the_rows_below_the_baseline() {
        for &(character, glyph) in GLYPHS {
            let below = glyph[ASCENT as usize..].iter().any(|row| *row != 0);
            assert_eq!(below, BELOW.contains(character), "{character:?}");
        }
        // The tails of the four letters fill both rows below; a comma and a semicolon go one down.
        for character in "gjpqy()".chars() {
            assert_eq!(
                rows(character).1,
                GLYPH_HEIGHT as usize - 1,
                "{character:?}"
            );
        }
        for character in ",;".chars() {
            assert_eq!(rows(character).1, ASCENT as usize, "{character:?}");
        }
    }

    #[test]
    fn capitals_and_digits_fill_the_seven_rows_above_the_baseline() {
        for character in ('A'..='Z').chain('0'..='9') {
            assert_eq!(rows(character), (0, ASCENT as usize - 1), "{character}");
        }
    }

    #[test]
    fn lower_case_has_an_x_height_of_five_rows_with_ascenders_and_descenders_beyond() {
        let (x_top, base) = (2, ASCENT as usize - 1);
        for character in "acemnorsuvwxz".chars() {
            assert_eq!(rows(character), (x_top, base), "{character}");
        }
        for character in "bdfhkl".chars() {
            assert_eq!(rows(character), (0, base), "{character}");
        }
        assert_eq!(
            rows('t'),
            (1, base),
            "t is one row lower than the other ascenders"
        );
        for character in "gpqy".chars() {
            assert_eq!(
                rows(character),
                (x_top, GLYPH_HEIGHT as usize - 1),
                "{character}"
            );
        }
        // The dots of i and j hang over their stems with a row between.
        for character in "ij".chars() {
            let glyph = picture(character);
            assert!(
                glyph[0] != 0 && glyph[1] == 0 && glyph[2] != 0,
                "{character}"
            );
        }
        assert_eq!(rows('i').1, base);
        assert_eq!(rows('j').1, GLYPH_HEIGHT as usize - 1);
    }

    #[test]
    fn a_glyph_takes_the_width_of_its_ink_and_one_empty_column() {
        assert_eq!(ink(picture('A')), Some((0, 4)));
        assert_eq!(ink(picture('I')), Some((1, 3)));
        assert_eq!(ink(picture('i')), Some((2, 2)));
        assert_eq!(ink(picture(' ')), None);
        assert_eq!(advance('A'), 6);
        assert_eq!(advance('I'), 4);
        assert_eq!(advance('i'), 2);
        assert_eq!(advance('.'), 2);
        assert_eq!(advance(' '), SPACE_ADVANCE);
        assert_eq!(
            advance('\u{e9}'),
            SPACE_ADVANCE,
            "no glyph, the room of a space"
        );
        for &(character, _) in GLYPHS {
            assert!((2..=GLYPH_WIDTH + 1).contains(&advance(character)) || character == ' ');
        }
    }

    #[test]
    fn a_text_is_its_glyphs_one_empty_column_apart() {
        assert_eq!(text_width(""), 0);
        assert_eq!(text_width("A"), 5);
        assert_eq!(text_width("AB"), 11);
        assert_eq!(text_width("i"), 1);
        assert_eq!(text_width("il"), 3);
        assert_eq!(text_width("A B"), 6 + SPACE_ADVANCE + 5);
        assert_eq!(text_width("A\u{e9}"), 6 + SPACE_ADVANCE - 1);
    }

    #[test]
    fn a_bitmap_has_the_pixels_of_its_glyphs_at_their_advances() {
        let bitmap = Bitmap::new("Hi");
        assert_eq!(bitmap.width(), text_width("Hi"));
        assert_eq!(bitmap.width(), 6 + 1);
        let h = picture('H');
        for y in 0..GLYPH_HEIGHT {
            for x in 0..GLYPH_WIDTH {
                assert_eq!(bitmap.lit(x, y), lit(h, x, y), "H at {x} {y}");
            }
            // The empty column between, then the stem of the i, which starts where it is drawn.
            assert!(!bitmap.lit(5, y), "the gap at row {y}");
            assert_eq!(bitmap.lit(6, y), lit(picture('i'), 2, y), "i at row {y}");
        }
        assert!(!bitmap.lit(-1, 0) && !bitmap.lit(7, 2) && !bitmap.lit(0, -1) && !bitmap.lit(0, 9));
        assert_eq!(Bitmap::new("").width(), 0);
        assert!(!Bitmap::new("").lit(0, 0));
        // A space is room and no pixel.
        let spaced = Bitmap::new("A A");
        assert_eq!(spaced.width(), text_width("A A"));
        assert!((6..6 + SPACE_ADVANCE).all(|x| (0..GLYPH_HEIGHT).all(|y| !spaced.lit(x, y))));
        assert!(
            spaced.lit(6 + SPACE_ADVANCE + 2, 0),
            "the second A's top, over its middle"
        );
    }

    #[test]
    fn lit_reads_the_leftmost_pixel_from_bit_4() {
        let l = picture('L');
        assert!(lit(l, 0, 0) && !lit(l, 1, 0) && lit(l, 4, 6));
        assert!(!lit(l, -1, 0) && !lit(l, 5, 0) && !lit(l, 0, 9) && !lit(l, 0, -1));
    }

    #[test]
    fn every_character_of_every_string_the_game_shows_has_a_glyph() {
        assert!(!texts::ALL.is_empty());
        for text in texts::ALL {
            assert!(!text.is_empty());
            for character in text.chars() {
                assert!(
                    glyph(character).is_some(),
                    "{character:?} of {text:?} has no glyph"
                );
            }
            assert!(has_glyphs(text), "{text:?}");
        }
        assert!(!has_glyphs("a\u{e9}"));
        assert!(has_glyphs(""));
    }
}
