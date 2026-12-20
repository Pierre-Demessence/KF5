//! The stroke font: each glyph is a short list of strokes in font units (straight lines, quadratic
//! curves, arcs of an oval, serifs and dots), and a face is the pens that sweep them. A pen is an
//! oval of a width and a height, turned by an angle: a flat one (wide and low) gives thick stems
//! and thin horizontals, the contrast of a book face, and a round one gives even strokes. The
//! faces share the strokes; a face is its metrics, the pens of its main and thin strokes, the pen
//! and the length of its serifs and the size of its dots (`docs/plans/b9-smooth-text.md`).
//!
//! A font unit is a pixel of the pixel font (`super`): the cell is [`super::ASCENT`] units above
//! the baseline and [`super::DESCENT`] below it, and a line [`super::LINE_HEIGHT`]. The strokes are written on one
//! design grid, with the cap height [`CAP`], the x-height [`X_HEIGHT`] and the descenders' depth
//! [`DEPTH`]; a point on one of those lines is where the ink ends. A face moves each point so that
//! the ink of its own pen ends on its own lines: a stem from the baseline to the cap height has its
//! ink from the face's baseline to the face's cap height, whatever the pen's height. Round letters
//! pass those lines by [`OVERSHOOT`], as they do in print, so that they look as tall as the flat
//! ones. The y axis points up from the baseline.
//!
//! Pure, like `src/art/` (`tests/layers.rs`): arithmetic and `sqrt` only, so the pen's angle is
//! written as its cosine and sine. Drawn by `src/ui/text.rs`.

use glam::Vec2;

/// The cap height of the design grid, in font units: the flat capitals, the digits and the
/// ascenders end there.
pub const CAP: f32 = 6.6;
/// The x-height of the design grid: the lower case without ascenders ends there.
pub const X_HEIGHT: f32 = 4.5;
/// The depth of the descenders on the design grid (below the baseline, so negative).
pub const DEPTH: f32 = -1.9;
/// How far a round letter passes the line it stands on or reaches, in font units.
pub const OVERSHOOT: f32 = 0.12;

/// A round letter's top at the cap height.
const CO: f32 = CAP + OVERSHOOT;
/// A round letter's top at the x-height.
const XO: f32 = X_HEIGHT + OVERSHOOT;
/// A round letter's bottom at the baseline.
const BO: f32 = -OVERSHOOT;
/// Shorter names for the lines of the grid, for the tables.
const C: f32 = CAP;
const X: f32 = X_HEIGHT;
const D: f32 = DEPTH;

/// An oval pen: its width along its own axis, its height across it, and that axis turned from the
/// horizontal by an angle, counterclockwise, given as its cosine and sine.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pen {
    pub width: f32,
    pub height: f32,
    pub cos: f32,
    pub sin: f32,
}

impl Pen {
    /// A round pen of `diameter`.
    pub const fn round(diameter: f32) -> Pen {
        Pen::oval(diameter, diameter)
    }

    /// An oval pen, not turned.
    pub const fn oval(width: f32, height: f32) -> Pen {
        Pen::turned(width, height, 1.0, 0.0)
    }

    /// An oval pen whose width runs along (`cos`, `sin`).
    pub const fn turned(width: f32, height: f32, cos: f32, sin: f32) -> Pen {
        Pen {
            width,
            height,
            cos,
            sin,
        }
    }

    /// How far the pen's ink reaches from its centre, across and up, in font units.
    pub fn reach(&self) -> Vec2 {
        let (a, b) = (self.width * 0.5, self.height * 0.5);
        let (c, s) = (self.cos, self.sin);
        Vec2::new(
            (a * a * c * c + b * b * s * s).sqrt(),
            (a * a * s * s + b * b * c * c).sqrt(),
        )
    }

    /// `p` in the pen's space: turned back by the pen's angle and divided by its width and height,
    /// so the pen is a circle of diameter 1 there and a point is inked where its distance to the
    /// stroke is at most one half.
    pub fn to_pen_space(&self, p: Vec2) -> Vec2 {
        Vec2::new(
            (p.x * self.cos + p.y * self.sin) / self.width,
            (p.y * self.cos - p.x * self.sin) / self.height,
        )
    }

    /// How fast the distance in the pen's space grows for each font unit moved, along a unit
    /// `normal` of the pen's space: the length of the normal taken back to font units.
    pub fn stretch(&self, normal: Vec2) -> f32 {
        let (x, y) = (normal.x / self.width, normal.y / self.height);
        (x * x + y * y).sqrt()
    }
}

/// A face: the metrics its ink keeps to and the pens that draw the strokes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Face {
    pub name: &'static str,
    /// The flat capitals' and the digits' height, and the ascenders', in font units.
    pub cap: f32,
    /// The height of the lower case without ascenders.
    pub x_height: f32,
    /// How far the descenders go below the baseline (positive).
    pub descender: f32,
    /// The pen of the main strokes: stems, bowls and the thick diagonals.
    pub main: Pen,
    /// The pen of the thin strokes: the thin diagonals, the ticks at the ends of arms.
    pub thin: Pen,
    /// The pen of the serifs.
    pub serif: Pen,
    /// A serif's length on each side of its stem.
    pub serif_length: f32,
    /// The diameter of a dot (the i's, the full stop's).
    pub dot: f32,
    /// The room a space takes.
    pub space: f32,
}

/// The cap height the faces stand to: the grid's, raised so a capital with its overshoot nearly
/// fills the 7 units the pixel font's capitals fill, and a line of text is as tall on screen
/// (the cue's name keeps to the height `tests/views.rs` holds it to).
const FACE_CAP: f32 = 6.8;
/// The faces' x-height: 0.68 of their cap height, a little under the pixel font's 5 of 7.
const FACE_X_HEIGHT: f32 = 4.65;

/// The candidate with the contrast of a book face: a flat pen with vertical stress, thick stems,
/// thin horizontals and thin serifs.
pub const BOOK: Face = Face {
    name: "Book",
    cap: FACE_CAP,
    x_height: FACE_X_HEIGHT,
    descender: -DEPTH,
    main: Pen::oval(0.95, 0.3),
    thin: Pen::round(0.3),
    serif: Pen::round(0.28),
    serif_length: 0.5,
    dot: 1.0,
    space: 2.4,
};

/// The even candidate: a round pen, so every stroke has the same weight, with slab serifs of
/// that weight. Proportional, not one width for every letter.
pub const TYPEWRITER: Face = Face {
    name: "Typewriter",
    cap: FACE_CAP,
    x_height: FACE_X_HEIGHT,
    descender: -DEPTH,
    main: Pen::round(0.7),
    thin: Pen::round(0.7),
    serif: Pen::round(0.7),
    serif_length: 0.5,
    dot: 1.0,
    space: 2.6,
};

/// The cosine and the sine of 30 degrees: the broad nib's angle of the calligraphic face.
const NIB: (f32, f32) = (0.866_025_4, 0.5);

/// The hand-made candidate: an oval pen turned 30 degrees, as a broad nib is held, so the stress
/// is diagonal and the contrast medium, with short serifs of the same nib.
pub const CALLIGRAPHIC: Face = Face {
    name: "Calligraphic",
    cap: FACE_CAP,
    x_height: FACE_X_HEIGHT,
    descender: -DEPTH,
    main: Pen::turned(1.0, 0.26, NIB.0, NIB.1),
    thin: Pen::turned(0.45, 0.2, NIB.0, NIB.1),
    serif: Pen::turned(0.6, 0.22, NIB.0, NIB.1),
    serif_length: 0.3,
    dot: 0.95,
    space: 2.4,
};

/// The candidate faces, for the user to choose one from (`docs/plans/b9-smooth-text.md`).
pub const FACES: [Face; 3] = [BOOK, TYPEWRITER, CALLIGRAPHIC];

/// Which of a face's two stroke pens draws a stroke.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weight {
    Main,
    Thin,
}

/// A stroke of a glyph, on the design grid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stroke {
    Line(Weight, [Vec2; 2]),
    /// A quadratic curve: its start, its control point and its end.
    Quad(Weight, [Vec2; 3]),
    /// An arc of the oval of `radii` round `centre`, from eighth `from` to eighth `to`
    /// counterclockwise: eighth 0 is the oval's right end, 2 its top, 4 its left and 6 its bottom,
    /// and `to` may go past 8 to wrap round.
    Arc {
        weight: Weight,
        centre: Vec2,
        radii: Vec2,
        from: u8,
        to: u8,
    },
    /// A horizontal serif at `at`, from `from` to `to` times the face's serif length along x.
    Serif {
        at: Vec2,
        from: f32,
        to: f32,
    },
    /// A dot of the face's dot size, centred on `at`: the design grid's place, kept in every face.
    Dot(Vec2),
}

/// A glyph: its character, its strokes, and the room left of and right of its ink.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glyph {
    pub character: char,
    pub left: f32,
    pub right: f32,
    pub strokes: &'static [Stroke],
}

/// What a face makes of a stroke: a line or a quadratic curve in font units, swept by a pen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Line([Vec2; 2]),
    Quad([Vec2; 3]),
}

impl Shape {
    /// The shape moved by `by`.
    pub fn moved(self, by: Vec2) -> Shape {
        match self {
            Shape::Line(points) => Shape::Line(points.map(|p| p + by)),
            Shape::Quad(points) => Shape::Quad(points.map(|p| p + by)),
        }
    }

    /// The least and the greatest x and y the shape's centreline reaches.
    fn bounds(&self) -> (Vec2, Vec2) {
        match *self {
            Shape::Line([a, b]) => (a.min(b), a.max(b)),
            Shape::Quad([a, c, b]) => {
                let (mut low, mut high) = (a.min(b), a.max(b));
                let bend = a - 2.0 * c + b;
                for axis in 0..2 {
                    if bend[axis] != 0.0 {
                        let t = (a[axis] - c[axis]) / bend[axis];
                        if t > 0.0 && t < 1.0 {
                            let u = 1.0 - t;
                            let at = u * u * a[axis] + 2.0 * u * t * c[axis] + t * t * b[axis];
                            low[axis] = low[axis].min(at);
                            high[axis] = high[axis].max(at);
                        }
                    }
                }
                (low, high)
            }
        }
    }
}

/// A shape and the pen that sweeps it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    pub pen: Pen,
    pub shape: Shape,
}

/// The box of a glyph's or a line's ink, in font units, y up from the baseline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ink {
    pub left: f32,
    pub right: f32,
    pub bottom: f32,
    pub top: f32,
}

/// The ink of `pieces`: each shape's bounds widened by its pen's reach. `None` for no piece.
pub fn ink_of(pieces: &[Piece]) -> Option<Ink> {
    pieces
        .iter()
        .map(|piece| {
            let (low, high) = piece.shape.bounds();
            let reach = piece.pen.reach();
            (low - reach, high + reach)
        })
        .reduce(|(low, high), (l, h)| (low.min(l), high.max(h)))
        .map(|(low, high)| Ink {
            left: low.x,
            right: high.x,
            bottom: low.y,
            top: high.y,
        })
}

/// The cosine and sine of each sixteenth of a turn, counterclockwise from the right.
const SIXTEENTHS: [(f32, f32); 16] = [
    (1.0, 0.0),
    (0.923_879_5, 0.382_683_43),
    (0.707_106_77, 0.707_106_77),
    (0.382_683_43, 0.923_879_5),
    (0.0, 1.0),
    (-0.382_683_43, 0.923_879_5),
    (-0.707_106_77, 0.707_106_77),
    (-0.923_879_5, 0.382_683_43),
    (-1.0, 0.0),
    (-0.923_879_5, -0.382_683_43),
    (-0.707_106_77, -0.707_106_77),
    (-0.382_683_43, -0.923_879_5),
    (0.0, -1.0),
    (0.382_683_43, -0.923_879_5),
    (0.707_106_77, -0.707_106_77),
    (0.923_879_5, -0.382_683_43),
];

/// One over the cosine of a sixteenth of a turn: the control point of a quadratic curve that
/// follows an eighth of a circle lies on the eighth's middle direction at this times the radius.
const EIGHTH_CONTROL: f32 = 1.082_392_2;

/// The point of the oval of `radii` round `centre` in the direction of sixteenth `index`, `out`
/// times as far as the oval.
fn on_oval(centre: Vec2, radii: Vec2, index: usize, out: f32) -> Vec2 {
    let (c, s) = SIXTEENTHS[index % 16];
    centre + Vec2::new(c, s) * radii * out
}

impl Face {
    fn pen_of(&self, weight: Weight) -> Pen {
        match weight {
            Weight::Main => self.main,
            Weight::Thin => self.thin,
        }
    }

    /// Where the design grid's height `y` lies in this face for a pen that reaches `inset` up and
    /// down: the grid's lines (the descenders' depth, the baseline, the x-height and the cap
    /// height) go to the face's own, moved in by `inset` so the ink ends on them, the heights
    /// between are spread in proportion, and those past the depth or the cap height keep their
    /// distance to it (an overshoot, the top of a bracket).
    fn height(&self, y: f32, inset: f32) -> f32 {
        let grid = [DEPTH, 0.0, X_HEIGHT, CAP];
        let face = [
            -self.descender + inset,
            inset,
            self.x_height - inset,
            self.cap - inset,
        ];
        if y <= grid[0] {
            return face[0] + (y - grid[0]);
        }
        if y >= grid[3] {
            return face[3] + (y - grid[3]);
        }
        let i = (0..3).find(|&i| y <= grid[i + 1]).unwrap_or(2);
        let t = (y - grid[i]) / (grid[i + 1] - grid[i]);
        face[i] + (face[i + 1] - face[i]) * t
    }

    /// `p` of the design grid in this face, for a pen that reaches `inset` up and down.
    fn point(&self, p: Vec2, inset: f32) -> Vec2 {
        Vec2::new(p.x, self.height(p.y, inset))
    }

    /// The pieces this face draws `glyph` with, in font units, x as the glyph's strokes give it.
    pub fn pieces(&self, glyph: &Glyph) -> Vec<Piece> {
        let mut pieces = Vec::new();
        for stroke in glyph.strokes {
            match *stroke {
                Stroke::Line(weight, points) => {
                    let pen = self.pen_of(weight);
                    let inset = pen.reach().y;
                    let shape = Shape::Line(points.map(|p| self.point(p, inset)));
                    pieces.push(Piece { pen, shape });
                }
                Stroke::Quad(weight, points) => {
                    let pen = self.pen_of(weight);
                    let inset = pen.reach().y;
                    let shape = Shape::Quad(points.map(|p| self.point(p, inset)));
                    pieces.push(Piece { pen, shape });
                }
                Stroke::Arc {
                    weight,
                    centre,
                    radii,
                    from,
                    to,
                } => {
                    let pen = self.pen_of(weight);
                    let inset = pen.reach().y;
                    for eighth in usize::from(from)..usize::from(to) {
                        let points = [
                            on_oval(centre, radii, 2 * eighth, 1.0),
                            on_oval(centre, radii, 2 * eighth + 1, EIGHTH_CONTROL),
                            on_oval(centre, radii, 2 * eighth + 2, 1.0),
                        ];
                        let shape = Shape::Quad(points.map(|p| self.point(p, inset)));
                        pieces.push(Piece { pen, shape });
                    }
                }
                Stroke::Serif { at, from, to } => {
                    let pen = self.serif;
                    let inset = pen.reach().y;
                    let at = self.point(at, inset);
                    let shape = Shape::Line([
                        at + Vec2::new(from * self.serif_length, 0.0),
                        at + Vec2::new(to * self.serif_length, 0.0),
                    ]);
                    pieces.push(Piece { pen, shape });
                }
                Stroke::Dot(at) => {
                    let at = self.point(at, 0.0);
                    pieces.push(Piece {
                        pen: Pen::round(self.dot),
                        shape: Shape::Line([at, at]),
                    });
                }
            }
        }
        pieces
    }
}

/// A string laid out in a face: the pieces of its glyphs, moved so the first ink is at x 0 (after
/// the room of any spaces the string starts with), and its width from there to its last ink (with
/// the room of any spaces at its end).
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub pieces: Vec<Piece>,
    pub width: f32,
}

/// `text` laid out in `face`: each glyph's ink starts its left bearing after where the one before
/// ended its right bearing, the first glyph's ink at the start. A space, and a character with no
/// glyph, takes the face's space.
pub fn lay_out(face: &Face, text: &str) -> Line {
    let mut pieces = Vec::new();
    let mut cursor = 0.0_f32;
    let mut end = 0.0_f32;
    for (index, character) in text.chars().enumerate() {
        let glyph = glyph(character);
        let drawn = glyph.map(|glyph| (glyph, face.pieces(glyph)));
        match drawn.and_then(|(glyph, own)| ink_of(&own).map(|ink| (glyph, own, ink))) {
            Some((glyph, own, ink)) => {
                let left = if index == 0 { 0.0 } else { glyph.left };
                let shift = cursor + left - ink.left;
                pieces.extend(own.into_iter().map(|piece| Piece {
                    pen: piece.pen,
                    shape: piece.shape.moved(Vec2::new(shift, 0.0)),
                }));
                end = ink.right + shift;
                cursor = end + glyph.right;
            }
            None => {
                cursor += face.space;
                end = cursor;
            }
        }
    }
    Line { pieces, width: end }
}

/// The width of `text` in `face`, in font units, from its first ink to its last.
pub fn width(face: &Face, text: &str) -> f32 {
    lay_out(face, text).width
}

/// The glyph of `character`, or `None` for one the font lacks.
pub fn glyph(character: char) -> Option<&'static Glyph> {
    GLYPHS.iter().find(|glyph| glyph.character == character)
}

/// Whether every character of `text` has a glyph.
pub fn has_glyphs(text: &str) -> bool {
    text.chars().all(|character| glyph(character).is_some())
}

const fn p(x: f32, y: f32) -> Vec2 {
    Vec2::new(x, y)
}

/// A main stroke from (`x0`, `y0`) to (`x1`, `y1`).
const fn line(x0: f32, y0: f32, x1: f32, y1: f32) -> Stroke {
    Stroke::Line(Weight::Main, [p(x0, y0), p(x1, y1)])
}

/// A thin stroke from (`x0`, `y0`) to (`x1`, `y1`).
const fn hair(x0: f32, y0: f32, x1: f32, y1: f32) -> Stroke {
    Stroke::Line(Weight::Thin, [p(x0, y0), p(x1, y1)])
}

/// A main curve from (`x0`, `y0`) to (`x1`, `y1`), pulled toward (`cx`, `cy`).
const fn curve(x0: f32, y0: f32, cx: f32, cy: f32, x1: f32, y1: f32) -> Stroke {
    Stroke::Quad(Weight::Main, [p(x0, y0), p(cx, cy), p(x1, y1)])
}

/// A thin curve, as [`curve`].
const fn hair_curve(x0: f32, y0: f32, cx: f32, cy: f32, x1: f32, y1: f32) -> Stroke {
    Stroke::Quad(Weight::Thin, [p(x0, y0), p(cx, cy), p(x1, y1)])
}

/// A main arc of the oval of radii (`rx`, `ry`) round (`cx`, `cy`), from eighth `from` to `to`.
const fn arc(cx: f32, cy: f32, rx: f32, ry: f32, from: u8, to: u8) -> Stroke {
    Stroke::Arc {
        weight: Weight::Main,
        centre: p(cx, cy),
        radii: p(rx, ry),
        from,
        to,
    }
}

/// A serif at (`x`, `y`), from `from` to `to` serif lengths along x.
const fn serif(x: f32, y: f32, from: f32, to: f32) -> Stroke {
    Stroke::Serif {
        at: p(x, y),
        from,
        to,
    }
}

const fn dot(x: f32, y: f32) -> Stroke {
    Stroke::Dot(p(x, y))
}

const fn g(character: char, left: f32, right: f32, strokes: &'static [Stroke]) -> Glyph {
    Glyph {
        character,
        left,
        right,
        strokes,
    }
}

/// The comma's tail, from the right of a dot at the baseline down and to the left.
const COMMA_TAIL: Stroke = hair_curve(0.95, 0.55, 0.95, -0.5, 0.1, -1.1);

/// Every glyph: the space, the capitals, the lower case, the digits and `. , : ; / ' ! ? ( ) -`.
/// A string the game shows holds no other character (`src/game/texts.rs`, and a test).
pub static GLYPHS: &[Glyph] = &[
    g(' ', 0.0, 0.0, &[]),
    g(
        'A',
        0.25,
        0.25,
        &[
            hair(0.3, 0.0, 2.4, C),
            line(2.4, C, 4.5, 0.0),
            line(0.97, 2.1, 3.83, 2.1),
            serif(0.3, 0.0, -1.0, 1.0),
            serif(4.5, 0.0, -1.0, 1.0),
        ],
    ),
    g(
        'B',
        0.4,
        0.55,
        &[
            line(0.5, 0.0, 0.5, C),
            line(0.5, C, 2.5, C),
            arc(2.5, 4.98, 1.35, 1.62, 6, 10),
            line(0.5, 3.36, 2.7, 3.36),
            arc(2.7, 1.68, 1.55, 1.68, 6, 10),
            line(0.5, 0.0, 2.7, 0.0),
            serif(0.5, C, -1.0, 0.0),
            serif(0.5, 0.0, -1.0, 0.0),
        ],
    ),
    g('C', 0.55, 0.45, &[arc(2.55, 3.3, 2.15, 3.42, 1, 7)]),
    g(
        'D',
        0.4,
        0.55,
        &[
            line(0.5, 0.0, 0.5, C),
            line(0.5, C, 1.9, C),
            arc(1.9, 3.3, 2.5, 3.3, 6, 10),
            line(0.5, 0.0, 1.9, 0.0),
            serif(0.5, C, -1.0, 0.0),
            serif(0.5, 0.0, -1.0, 0.0),
        ],
    ),
    g(
        'E',
        0.4,
        0.4,
        &[
            line(0.5, 0.0, 0.5, C),
            line(0.5, C, 3.8, C),
            line(0.5, 3.4, 3.1, 3.4),
            line(0.5, 0.0, 4.0, 0.0),
            hair(3.8, C, 3.8, 5.6),
            hair(3.1, 2.9, 3.1, 3.9),
            hair(4.0, 0.0, 4.0, 1.1),
            serif(0.5, C, -1.0, 0.0),
            serif(0.5, 0.0, -1.0, 0.0),
        ],
    ),
    g(
        'F',
        0.4,
        0.4,
        &[
            line(0.5, 0.0, 0.5, C),
            line(0.5, C, 3.8, C),
            line(0.5, 3.3, 3.0, 3.3),
            hair(3.8, C, 3.8, 5.6),
            hair(3.0, 2.8, 3.0, 3.8),
            serif(0.5, C, -1.0, 0.0),
            serif(0.5, 0.0, -1.0, 1.0),
        ],
    ),
    g(
        'G',
        0.55,
        0.4,
        &[
            arc(2.55, 3.3, 2.15, 3.42, 1, 6),
            curve(2.55, BO, 4.45, BO, 4.45, 1.5),
            line(4.45, 1.5, 4.45, 2.9),
            line(3.2, 2.9, 4.9, 2.9),
        ],
    ),
    g(
        'H',
        0.4,
        0.4,
        &[
            line(0.5, 0.0, 0.5, C),
            line(4.3, 0.0, 4.3, C),
            line(0.5, 3.4, 4.3, 3.4),
            serif(0.5, C, -1.0, 1.0),
            serif(0.5, 0.0, -1.0, 1.0),
            serif(4.3, C, -1.0, 1.0),
            serif(4.3, 0.0, -1.0, 1.0),
        ],
    ),
    g(
        'I',
        0.4,
        0.4,
        &[
            line(0.8, 0.0, 0.8, C),
            serif(0.8, C, -1.4, 1.4),
            serif(0.8, 0.0, -1.4, 1.4),
        ],
    ),
    g(
        'J',
        0.3,
        0.4,
        &[
            line(2.6, C, 2.6, 1.3),
            curve(2.6, 1.3, 2.6, BO, 1.4, BO),
            curve(1.4, BO, 0.45, BO, 0.3, 0.9),
            serif(2.6, C, -1.0, 1.0),
        ],
    ),
    g(
        'K',
        0.4,
        0.25,
        &[
            line(0.5, 0.0, 0.5, C),
            hair(4.1, C, 0.55, 2.4),
            line(1.72, 3.79, 4.4, 0.0),
            serif(0.5, C, -1.0, 1.0),
            serif(0.5, 0.0, -1.0, 1.0),
            serif(4.1, C, -1.0, 1.0),
            serif(4.4, 0.0, -1.0, 1.0),
        ],
    ),
    g(
        'L',
        0.4,
        0.4,
        &[
            line(0.5, 0.0, 0.5, C),
            line(0.5, 0.0, 3.9, 0.0),
            hair(3.9, 0.0, 3.9, 1.2),
            serif(0.5, C, -1.0, 1.0),
            serif(0.5, 0.0, -1.0, 0.0),
        ],
    ),
    g(
        'M',
        0.4,
        0.4,
        &[
            hair(0.5, 0.0, 0.5, C),
            line(0.5, C, 2.9, 0.0),
            hair(2.9, 0.0, 5.3, C),
            line(5.3, C, 5.3, 0.0),
            serif(0.5, 0.0, -1.0, 1.0),
            serif(0.5, C, -1.0, 0.0),
            serif(5.3, C, 0.0, 1.0),
            serif(5.3, 0.0, -1.0, 1.0),
        ],
    ),
    g(
        'N',
        0.4,
        0.4,
        &[
            hair(0.5, 0.0, 0.5, C),
            line(0.5, C, 4.4, 0.0),
            hair(4.4, 0.0, 4.4, C),
            serif(0.5, 0.0, -1.0, 1.0),
            serif(0.5, C, -1.0, 0.0),
            serif(4.4, C, -1.0, 1.0),
        ],
    ),
    g('O', 0.55, 0.55, &[arc(2.55, 3.3, 2.2, 3.42, 0, 8)]),
    g(
        'P',
        0.4,
        0.5,
        &[
            line(0.5, 0.0, 0.5, C),
            line(0.5, C, 2.5, C),
            arc(2.5, 4.85, 1.5, 1.75, 6, 10),
            line(0.5, 3.1, 2.5, 3.1),
            serif(0.5, C, -1.0, 0.0),
            serif(0.5, 0.0, -1.0, 1.0),
        ],
    ),
    g(
        'Q',
        0.55,
        0.3,
        &[
            arc(2.55, 3.3, 2.2, 3.42, 0, 8),
            curve(2.3, 0.1, 3.2, -1.1, 4.8, -1.3),
        ],
    ),
    g(
        'R',
        0.4,
        0.25,
        &[
            line(0.5, 0.0, 0.5, C),
            line(0.5, C, 2.5, C),
            arc(2.5, 4.85, 1.5, 1.75, 6, 10),
            line(0.5, 3.1, 2.5, 3.1),
            line(2.3, 3.1, 4.3, 0.0),
            serif(0.5, C, -1.0, 0.0),
            serif(0.5, 0.0, -1.0, 1.0),
            serif(4.3, 0.0, -0.4, 1.0),
        ],
    ),
    g(
        'S',
        0.55,
        0.55,
        &[
            curve(3.95, 5.75, 3.75, CO, 2.3, CO),
            curve(2.3, CO, 0.6, CO, 0.6, 5.1),
            curve(0.6, 5.1, 0.6, 4.66, 2.3, 3.3),
            curve(2.3, 3.3, 4.05, 1.9, 4.05, 1.5),
            curve(4.05, 1.5, 4.05, BO, 2.3, BO),
            curve(2.3, BO, 0.5, BO, 0.3, 1.2),
        ],
    ),
    g(
        'T',
        0.3,
        0.3,
        &[
            line(2.4, 0.0, 2.4, C),
            line(0.3, C, 4.5, C),
            hair(0.3, C, 0.3, 5.5),
            hair(4.5, C, 4.5, 5.5),
            serif(2.4, 0.0, -1.0, 1.0),
        ],
    ),
    g(
        'U',
        0.4,
        0.4,
        &[
            line(0.6, C, 0.6, 1.9),
            curve(0.6, 1.9, 0.6, BO, 2.45, BO),
            curve(2.45, BO, 4.3, BO, 4.3, 1.9),
            hair(4.3, 1.9, 4.3, C),
            serif(0.6, C, -1.0, 1.0),
            serif(4.3, C, -1.0, 1.0),
        ],
    ),
    g(
        'V',
        0.25,
        0.25,
        &[
            line(0.3, C, 2.4, 0.0),
            hair(2.4, 0.0, 4.5, C),
            serif(0.3, C, -1.0, 1.0),
            serif(4.5, C, -1.0, 1.0),
        ],
    ),
    g(
        'W',
        0.25,
        0.25,
        &[
            line(0.2, C, 1.5, 0.0),
            hair(1.5, 0.0, 2.9, C),
            line(2.9, C, 4.2, 0.0),
            hair(4.2, 0.0, 5.6, C),
            serif(0.2, C, -1.0, 1.0),
            serif(5.6, C, -1.0, 1.0),
        ],
    ),
    g(
        'X',
        0.25,
        0.25,
        &[
            line(0.4, C, 4.3, 0.0),
            hair(4.3, C, 0.4, 0.0),
            serif(0.4, C, -1.0, 1.0),
            serif(4.3, C, -1.0, 1.0),
            serif(0.4, 0.0, -1.0, 1.0),
            serif(4.3, 0.0, -1.0, 1.0),
        ],
    ),
    g(
        'Y',
        0.25,
        0.25,
        &[
            line(0.3, C, 2.35, 3.2),
            hair(4.4, C, 2.35, 3.2),
            line(2.35, 3.2, 2.35, 0.0),
            serif(0.3, C, -1.0, 1.0),
            serif(4.4, C, -1.0, 1.0),
            serif(2.35, 0.0, -1.0, 1.0),
        ],
    ),
    g(
        'Z',
        0.5,
        0.5,
        &[
            line(0.5, C, 4.0, C),
            line(4.0, C, 0.4, 0.0),
            line(0.4, 0.0, 4.2, 0.0),
            hair(0.5, C, 0.5, 5.5),
            hair(4.2, 0.0, 4.2, 1.1),
        ],
    ),
    g(
        'a',
        0.5,
        0.35,
        &[
            curve(0.75, 3.75, 0.95, XO, 2.0, XO),
            curve(2.0, XO, 3.35, XO, 3.35, 3.3),
            line(3.35, 3.3, 3.35, 0.0),
            serif(3.35, 0.0, 0.0, 1.0),
            curve(3.35, 2.6, 0.4, 2.45, 0.4, 1.1),
            curve(0.4, 1.1, 0.4, BO, 1.55, BO),
            curve(1.55, BO, 2.75, BO, 3.35, 0.8),
        ],
    ),
    g(
        'b',
        0.4,
        0.55,
        &[
            line(0.5, 0.0, 0.5, C),
            serif(0.5, C, -1.0, 0.0),
            arc(2.4, 2.25, 1.75, 2.37, 5, 11),
        ],
    ),
    g('c', 0.55, 0.45, &[arc(2.1, 2.25, 1.75, 2.37, 1, 7)]),
    g(
        'd',
        0.55,
        0.35,
        &[
            arc(1.95, 2.25, 1.75, 2.37, 1, 7),
            line(3.6, 0.0, 3.6, C),
            serif(3.6, C, -1.0, 0.0),
            serif(3.6, 0.0, 0.0, 1.0),
        ],
    ),
    g(
        'e',
        0.55,
        0.5,
        &[
            arc(2.1, 2.25, 1.75, 2.37, 0, 7),
            line(0.35, 2.25, 3.85, 2.25),
        ],
    ),
    g(
        'f',
        0.4,
        0.2,
        &[
            line(1.5, 0.0, 1.5, 5.4),
            curve(1.5, 5.4, 1.5, C, 2.6, C),
            curve(2.6, C, 3.2, C, 3.5, 6.15),
            line(0.3, X, 2.9, X),
            serif(1.5, 0.0, -1.0, 1.0),
        ],
    ),
    g(
        'g',
        0.55,
        0.35,
        &[
            arc(1.95, 2.25, 1.7, 2.37, 1, 7),
            line(3.6, X, 3.6, -0.7),
            curve(3.6, -0.7, 3.6, D, 2.0, D),
            curve(2.0, D, 0.9, D, 0.5, -1.2),
            serif(3.6, X, 0.0, 1.0),
        ],
    ),
    g(
        'h',
        0.4,
        0.4,
        &[
            line(0.5, 0.0, 0.5, C),
            serif(0.5, C, -1.0, 0.0),
            serif(0.5, 0.0, -1.0, 1.0),
            curve(0.5, 3.5, 1.1, X, 2.25, X),
            curve(2.25, X, 3.6, X, 3.6, 3.2),
            line(3.6, 3.2, 3.6, 0.0),
            serif(3.6, 0.0, -1.0, 1.0),
        ],
    ),
    g(
        'i',
        0.4,
        0.4,
        &[
            line(0.7, 0.0, 0.7, X),
            serif(0.7, X, -1.0, 0.0),
            serif(0.7, 0.0, -1.0, 1.0),
            dot(0.7, 5.75),
        ],
    ),
    g(
        'j',
        0.2,
        0.4,
        &[
            line(1.7, X, 1.7, -1.0),
            curve(1.7, -1.0, 1.7, D, 0.8, D),
            curve(0.8, D, 0.3, D, 0.1, -1.5),
            serif(1.7, X, -1.0, 0.0),
            dot(1.7, 5.75),
        ],
    ),
    g(
        'k',
        0.4,
        0.25,
        &[
            line(0.5, 0.0, 0.5, C),
            serif(0.5, C, -1.0, 0.0),
            serif(0.5, 0.0, -1.0, 1.0),
            hair(3.3, X, 0.6, 1.6),
            line(1.55, 2.62, 3.6, 0.0),
            serif(3.3, X, -0.7, 0.9),
            serif(3.6, 0.0, -0.8, 0.8),
        ],
    ),
    g(
        'l',
        0.4,
        0.4,
        &[
            line(0.7, C, 0.7, 0.9),
            curve(0.7, 0.9, 0.7, 0.0, 1.55, 0.0),
            hair(0.7, C, -0.15, 6.15),
        ],
    ),
    g(
        'm',
        0.4,
        0.4,
        &[
            line(0.5, 0.0, 0.5, X),
            serif(0.5, X, -1.0, 0.0),
            serif(0.5, 0.0, -1.0, 1.0),
            curve(0.5, 3.5, 1.0, X, 1.8, X),
            curve(1.8, X, 2.85, X, 2.85, 3.2),
            line(2.85, 3.2, 2.85, 0.0),
            serif(2.85, 0.0, -1.0, 1.0),
            curve(2.85, 3.5, 3.35, X, 4.15, X),
            curve(4.15, X, 5.2, X, 5.2, 3.2),
            line(5.2, 3.2, 5.2, 0.0),
            serif(5.2, 0.0, -1.0, 1.0),
        ],
    ),
    g(
        'n',
        0.4,
        0.4,
        &[
            line(0.5, 0.0, 0.5, X),
            serif(0.5, X, -1.0, 0.0),
            serif(0.5, 0.0, -1.0, 1.0),
            curve(0.5, 3.5, 1.1, X, 2.25, X),
            curve(2.25, X, 3.6, X, 3.6, 3.2),
            line(3.6, 3.2, 3.6, 0.0),
            serif(3.6, 0.0, -1.0, 1.0),
        ],
    ),
    g('o', 0.55, 0.55, &[arc(2.05, 2.25, 1.75, 2.37, 0, 8)]),
    g(
        'p',
        0.4,
        0.55,
        &[
            line(0.5, X, 0.5, D),
            serif(0.5, X, -1.0, 0.0),
            serif(0.5, D, -1.0, 1.0),
            arc(2.4, 2.25, 1.75, 2.37, 5, 11),
        ],
    ),
    g(
        'q',
        0.55,
        0.4,
        &[
            arc(1.95, 2.25, 1.75, 2.37, 1, 7),
            line(3.6, X, 3.6, D),
            serif(3.6, D, -1.0, 1.0),
        ],
    ),
    g(
        'r',
        0.4,
        0.25,
        &[
            line(0.5, 0.0, 0.5, X),
            serif(0.5, X, -1.0, 0.0),
            serif(0.5, 0.0, -1.0, 1.3),
            curve(0.5, 3.5, 1.1, X, 2.2, X),
            curve(2.2, X, 2.8, X, 3.0, 4.0),
        ],
    ),
    g(
        's',
        0.55,
        0.55,
        &[
            curve(3.29, 3.95, 3.13, XO, 1.94, XO),
            curve(1.94, XO, 0.55, XO, 0.55, 3.5),
            curve(0.55, 3.5, 0.55, 3.19, 1.94, 2.25),
            curve(1.94, 2.25, 3.38, 1.3, 3.38, 1.0),
            curve(3.38, 1.0, 3.38, BO, 1.94, BO),
            curve(1.94, BO, 0.46, BO, 0.3, 0.8),
        ],
    ),
    g(
        't',
        0.3,
        0.3,
        &[
            line(1.3, 5.6, 1.3, 0.9),
            curve(1.3, 0.9, 1.3, BO, 2.3, BO),
            curve(2.3, BO, 2.9, BO, 3.15, 0.5),
            line(0.3, X, 2.8, X),
        ],
    ),
    g(
        'u',
        0.4,
        0.35,
        &[
            line(0.5, X, 0.5, 1.2),
            curve(0.5, 1.2, 0.5, BO, 1.85, BO),
            curve(1.85, BO, 3.15, BO, 3.5, 1.1),
            line(3.5, X, 3.5, 0.0),
            serif(0.5, X, -1.0, 0.0),
            serif(3.5, X, -1.0, 0.0),
            serif(3.5, 0.0, 0.0, 1.0),
        ],
    ),
    g(
        'v',
        0.25,
        0.25,
        &[
            line(0.3, X, 2.0, 0.0),
            hair(2.0, 0.0, 3.7, X),
            serif(0.3, X, -1.0, 1.0),
            serif(3.7, X, -1.0, 1.0),
        ],
    ),
    g(
        'w',
        0.25,
        0.25,
        &[
            line(0.2, X, 1.45, 0.0),
            hair(1.45, 0.0, 2.7, X),
            line(2.7, X, 3.95, 0.0),
            hair(3.95, 0.0, 5.2, X),
            serif(0.2, X, -1.0, 1.0),
            serif(5.2, X, -1.0, 1.0),
        ],
    ),
    g(
        'x',
        0.3,
        0.3,
        &[
            line(0.4, X, 3.5, 0.0),
            hair(3.5, X, 0.4, 0.0),
            serif(0.4, X, -1.0, 1.0),
            serif(3.5, X, -1.0, 1.0),
            serif(0.4, 0.0, -1.0, 1.0),
            serif(3.5, 0.0, -1.0, 1.0),
        ],
    ),
    g(
        'y',
        0.25,
        0.25,
        &[
            line(0.3, X, 1.95, 0.05),
            hair(3.75, X, 1.4, -1.3),
            hair_curve(1.4, -1.3, 1.1, D, 0.4, D),
            serif(0.3, X, -1.0, 1.0),
            serif(3.75, X, -1.0, 1.0),
        ],
    ),
    g(
        'z',
        0.5,
        0.5,
        &[
            line(0.5, X, 3.4, X),
            line(3.4, X, 0.4, 0.0),
            line(0.4, 0.0, 3.5, 0.0),
            hair(0.5, X, 0.5, 3.8),
            hair(3.5, 0.0, 3.5, 0.8),
        ],
    ),
    g('0', 0.55, 0.55, &[arc(1.95, 3.3, 1.6, 3.42, 0, 8)]),
    g(
        '1',
        0.45,
        0.45,
        &[
            line(1.9, 0.0, 1.9, C),
            hair(1.9, C, 0.5, 5.3),
            serif(1.9, 0.0, -1.9, 1.9),
        ],
    ),
    g(
        '2',
        0.5,
        0.5,
        &[
            curve(0.55, 5.3, 0.75, CO, 2.2, CO),
            curve(2.2, CO, 3.85, CO, 3.85, 5.0),
            curve(3.85, 5.0, 3.85, 3.6, 0.4, 0.0),
            line(0.4, 0.0, 4.0, 0.0),
            hair(4.0, 0.0, 4.0, 1.0),
        ],
    ),
    g(
        '3',
        0.5,
        0.5,
        &[
            curve(0.55, 5.6, 0.8, CO, 2.15, CO),
            curve(2.15, CO, 3.65, CO, 3.65, 5.15),
            curve(3.65, 5.15, 3.65, 3.6, 1.6, 3.6),
            curve(1.6, 3.6, 4.0, 3.6, 4.0, 1.75),
            curve(4.0, 1.75, 4.0, BO, 2.1, BO),
            curve(2.1, BO, 0.6, BO, 0.3, 1.1),
        ],
    ),
    g(
        '4',
        0.3,
        0.4,
        &[
            line(3.1, 0.0, 3.1, C),
            hair(3.1, C, 0.2, 1.9),
            line(0.2, 1.9, 4.2, 1.9),
            serif(3.1, 0.0, -1.0, 1.0),
        ],
    ),
    g(
        '5',
        0.5,
        0.5,
        &[
            line(1.0, C, 3.85, C),
            line(1.0, C, 0.8, 3.75),
            curve(0.8, 3.75, 1.6, 4.25, 2.35, 4.25),
            curve(2.35, 4.25, 4.0, 4.25, 4.0, 2.1),
            curve(4.0, 2.1, 4.0, BO, 2.1, BO),
            curve(2.1, BO, 0.6, BO, 0.3, 1.1),
        ],
    ),
    g(
        '6',
        0.55,
        0.5,
        &[
            curve(3.75, 5.95, 3.35, CO, 2.3, CO),
            curve(2.3, CO, 0.4, CO, 0.4, 3.3),
            line(0.4, 3.3, 0.4, 2.05),
            arc(2.15, 2.05, 1.75, 2.17, 0, 8),
        ],
    ),
    g(
        '7',
        0.5,
        0.3,
        &[
            line(0.4, C, 4.1, C),
            line(4.1, C, 1.55, 0.0),
            hair(0.4, C, 0.4, 5.5),
        ],
    ),
    g(
        '8',
        0.55,
        0.55,
        &[
            arc(2.2, 4.97, 1.5, 1.75, 0, 8),
            arc(2.2, 1.6, 1.8, 1.72, 0, 8),
        ],
    ),
    g(
        '9',
        0.5,
        0.55,
        &[
            arc(2.05, 4.55, 1.75, 2.17, 0, 8),
            line(3.8, 4.55, 3.8, 3.2),
            curve(3.8, 3.2, 3.8, BO, 1.95, BO),
            curve(1.95, BO, 0.85, BO, 0.45, 0.75),
        ],
    ),
    g('.', 0.5, 0.5, &[dot(0.5, 0.5)]),
    g(',', 0.5, 0.5, &[dot(0.5, 0.5), COMMA_TAIL]),
    g(':', 0.5, 0.5, &[dot(0.5, 0.5), dot(0.5, X - 0.5)]),
    g(
        ';',
        0.5,
        0.5,
        &[dot(0.5, 0.5), dot(0.5, X - 0.5), COMMA_TAIL],
    ),
    g('/', 0.3, 0.3, &[line(0.3, -0.4, 2.9, C)]),
    g('\'', 0.5, 0.5, &[line(0.55, C, 0.45, 4.9)]),
    g('!', 0.6, 0.6, &[line(0.6, C, 0.6, 1.9), dot(0.6, 0.5)]),
    g(
        '?',
        0.5,
        0.5,
        &[
            curve(0.45, 5.5, 0.65, CO, 2.0, CO),
            curve(2.0, CO, 3.5, CO, 3.5, 5.35),
            curve(3.5, 5.35, 3.5, 4.15, 2.05, 3.45),
            line(2.05, 3.45, 2.05, 1.95),
            dot(2.05, 0.5),
        ],
    ),
    g('(', 0.55, 0.3, &[curve(1.9, 6.65, 0.1, 2.5, 1.9, -1.65)]),
    g(')', 0.3, 0.55, &[curve(0.3, 6.65, 2.1, 2.5, 0.3, -1.65)]),
    g('-', 0.5, 0.5, &[line(0.3, 2.45, 2.1, 2.45)]),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::texts;

    /// How far a measured line may lie from the one a face declares.
    const TOLERANCE: f32 = 0.1;
    /// How far past its line a round letter may go.
    const MOST_OVERSHOOT: f32 = 0.15;

    /// Every character the font is to hold.
    fn wanted() -> Vec<char> {
        [' ']
            .into_iter()
            .chain('A'..='Z')
            .chain('a'..='z')
            .chain('0'..='9')
            .chain(".,:;/'!?()-".chars())
            .collect()
    }

    fn ink(face: &Face, character: char) -> Ink {
        let glyph = glyph(character).unwrap_or_else(|| panic!("{character:?} has no glyph"));
        ink_of(&face.pieces(glyph)).unwrap_or_else(|| panic!("{character:?} has no ink"))
    }

    #[test]
    fn the_font_has_the_space_the_letters_the_digits_and_the_marks_and_no_more() {
        let wanted = wanted();
        assert_eq!(wanted.len(), 74);
        for &character in &wanted {
            assert!(glyph(character).is_some(), "{character:?}");
        }
        assert_eq!(GLYPHS.len(), wanted.len());
        for (i, glyph) in GLYPHS.iter().enumerate() {
            assert!(
                GLYPHS[i + 1..]
                    .iter()
                    .all(|other| other.character != glyph.character),
                "{:?} has two glyphs",
                glyph.character
            );
            assert_eq!(
                glyph.strokes.is_empty(),
                glyph.character == ' ',
                "{:?}: only the space has no stroke",
                glyph.character
            );
        }
        assert!(glyph('\u{e9}').is_none() && glyph('\n').is_none() && glyph('\u{263a}').is_none());
    }

    #[test]
    fn every_character_of_every_string_the_game_shows_has_a_glyph() {
        assert!(!texts::ALL.is_empty());
        for text in texts::ALL {
            for character in text.chars() {
                assert!(
                    glyph(character).is_some(),
                    "{character:?} of {text:?} has no glyph"
                );
            }
            assert!(has_glyphs(text), "{text:?}");
        }
        assert!(has_glyphs("88.8 / 18.0"));
        assert!(!has_glyphs("a\u{e9}"));
        assert!(has_glyphs(""));
    }

    /// The ink of each glyph keeps to the face's lines, and none leaves the cell.
    #[test]
    fn the_ink_of_every_glyph_keeps_to_the_faces_metrics() {
        // The characters whose top, or whose bottom, is a curve that passes its line.
        const ROUND_TOP: &str = "CGOQS023689acdegopqs?";
        const ROUND_BOTTOM: &str = "CGJOQSU035689abcdegopqstu";
        const ASCENDERS: &str = "bdfhkl";
        const DESCENDERS: &str = "gjpqy";
        // Where `found` may lie for a line at `level`: on it, or past it by an overshoot when
        // `round`; `up` says which way is past.
        let check = |what: String, found: f32, level: f32, round: bool, up: bool| {
            let past = if round { MOST_OVERSHOOT } else { TOLERANCE };
            let (low, high) = if up {
                (level - TOLERANCE, level + past)
            } else {
                (level - past, level + TOLERANCE)
            };
            assert!(
                (low..=high).contains(&found),
                "{what}: {found} is not in {low}..{high}"
            );
        };
        let ascent = super::super::ASCENT as f32;
        let descent = super::super::DESCENT as f32;
        for face in &FACES {
            assert!(face.cap + MOST_OVERSHOOT <= ascent, "{}", face.name);
            for glyph in GLYPHS.iter().filter(|glyph| glyph.character != ' ') {
                let character = glyph.character;
                let ink = ink(face, character);
                let what = |side: &str| format!("{} {character:?} {side}", face.name);
                assert!(
                    ink.top <= ascent && ink.bottom >= -descent,
                    "{}: {ink:?} leaves the cell",
                    what("ink")
                );
                let top = if character.is_ascii_uppercase()
                    || character.is_ascii_digit()
                    || ASCENDERS.contains(character)
                {
                    Some(face.cap)
                } else if character.is_ascii_lowercase() && !"ijt".contains(character) {
                    Some(face.x_height)
                } else {
                    None
                };
                if let Some(level) = top {
                    check(
                        what("top"),
                        ink.top,
                        level,
                        ROUND_TOP.contains(character),
                        true,
                    );
                }
                let bottom = if DESCENDERS.contains(character) {
                    Some(-face.descender)
                } else if character.is_ascii_alphanumeric() && character != 'Q' {
                    Some(0.0)
                } else {
                    None
                };
                if let Some(level) = bottom {
                    let round = ROUND_BOTTOM.contains(character);
                    check(what("bottom"), ink.bottom, level, round, false);
                }
            }
            // The t and the dotted letters stand between the x-height and the cap height.
            for character in "ijt".chars() {
                let top = ink(face, character).top;
                assert!(
                    top > face.x_height + 0.5 && top <= face.cap,
                    "{} {character}: {top}",
                    face.name
                );
            }
            // The Q's tail goes under the baseline.
            assert!(ink(face, 'Q').bottom < -0.5, "{}", face.name);
        }
    }

    #[test]
    fn a_string_is_its_glyphs_side_by_side_from_its_first_ink_to_its_last() {
        for face in &FACES {
            let alone = |character: char| {
                let ink = ink(face, character);
                ink.right - ink.left
            };
            assert_eq!(width(face, ""), 0.0);
            assert!((width(face, "H") - alone('H')).abs() < 1e-5);
            // Two glyphs: the first's ink, its right bearing, the second's left bearing and ink.
            let (h, i) = (glyph('H').unwrap(), glyph('i').unwrap());
            let expected = alone('H') + h.right + i.left + alone('i');
            assert!((width(face, "Hi") - expected).abs() < 1e-4, "{}", face.name);
            // A space is the face's room, and so is a character with no glyph.
            let spaced = width(face, "H H");
            let room = alone('H') + h.right + face.space + h.left + alone('H');
            assert!((spaced - room).abs() < 1e-4, "{}", face.name);
            assert!((width(face, "H\u{e9}H") - spaced).abs() < 1e-4);
            // The line's pieces start at its first ink and end at its last.
            let line = lay_out(face, "Wrapped Boots");
            let ink = ink_of(&line.pieces).unwrap();
            assert!(ink.left.abs() < 1e-5 && (ink.right - line.width).abs() < 1e-4);
            assert!(lay_out(face, "   ").pieces.is_empty());
        }
    }

    #[test]
    fn the_pen_reaches_as_far_as_its_turned_oval() {
        let flat = Pen::oval(1.0, 0.4);
        assert_eq!(flat.reach(), Vec2::new(0.5, 0.2));
        let upright = Pen::turned(1.0, 0.4, 0.0, 1.0);
        assert!((upright.reach() - Vec2::new(0.2, 0.5)).length() < 1e-6);
        // In the pen's space the pen is a circle of diameter 1: the end of its width is half a
        // unit from its centre.
        for pen in [flat, upright, Pen::turned(0.9, 0.3, 0.866_025_4, 0.5)] {
            let along = Vec2::new(pen.cos, pen.sin) * pen.width * 0.5;
            let across = Vec2::new(-pen.sin, pen.cos) * pen.height * 0.5;
            assert!(
                (pen.to_pen_space(along).length() - 0.5).abs() < 1e-5,
                "{pen:?}"
            );
            assert!(
                (pen.to_pen_space(across).length() - 0.5).abs() < 1e-5,
                "{pen:?}"
            );
        }
    }
}
