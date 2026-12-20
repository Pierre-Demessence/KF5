//! The font of every text the game draws: a serif face made by code (`strokes`), whose glyphs are
//! strokes swept by a pen and drawn smooth by `src/ui/text.rs`. No font file exists
//! (`tests/assets.rs` keeps checking). Pure.
//!
//! A font unit is what the screens' scale multiplies into canvas pixels. The cell of a line is
//! [`GLYPH_HEIGHT`] units high: [`ASCENT`] above the baseline, which the capitals, the digits and
//! the tall lower-case letters fill, and [`DESCENT`] below it, for the tails of the descenders.

pub mod strokes;

/// Units above the baseline: a capital, a digit or an ascender fills them.
pub const ASCENT: i32 = 7;
/// Units below the baseline, for the tail of a descender.
pub const DESCENT: i32 = 2;
/// Units of a line's cell: [`ASCENT`] above the baseline and [`DESCENT`] below it.
pub const GLYPH_HEIGHT: i32 = ASCENT + DESCENT;
/// Units from the top of one line of text to the top of the next: the cell and two empty units, so
/// the tails of one line never touch the ascenders of the next.
pub const LINE_HEIGHT: i32 = 11;
