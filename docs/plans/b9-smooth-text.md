# B9 Smooth text

Status: B9.1a, B9.1b and B9.2 are done (the Book face is in the game; the pixel font and the other faces are gone). Next: the user looks at the pickup cue, the equipment screen and the model viewer, and says "finish".

## Goal

Every text of the game is drawn in a smooth serif face made by code, closer to the serif text of the user's pictures (`04-dialogue-line.png`, `07-equipment-weapon.png`) than the 5 x 9 pixel font drawn large with smoothing. The user chooses the face from three drawn candidates before the game uses it. The look is the game's own (D4): no face of the original or of an existing font is traced.

## Acceptance criteria

- AC1 WHEN the faces' sheet test runs, it SHALL write `target/shots/font-faces.png`: for each of the three candidate faces, and for today's pixel font beside them, every glyph, then every string of `src/game/texts.rs` and the samples of today's text sheet at scales 2.5, 3, 4 and 6, over the HUD's dark metal and over the forest sky. Check: the test (`cargo test font_faces`), then the user looks at the picture.
- AC2 WHEN any string the game shows is checked, EVERY character SHALL have a glyph (the space, A to Z, a to z, 0 to 9 and `. , : ; / ' ! ? ( ) -`, as today) and no other character SHALL. Check: unit tests in `src/font/`.
- AC3 WHEN two glyphs are drawn at scale 4, I, l and 1 SHALL each differ from the others, and O from 0, in at least 8 % of the pixels either of the two inks (the union of their inks), and every other pair in at least 2 %. Check: a unit test over every pair.
- AC4 WHEN a glyph's ink is measured from its strokes and its face's pen, it SHALL match the face's declared metrics within 0.1 units: flat capitals and digits from the baseline to the cap height, round ones (O C G Q S 0 3 6 8 9 and their kin) overshooting both by at most 0.15, the letters without ascenders at the x-height, b d f h k l at the ascender height, g j p q y at the descender depth; and no ink SHALL pass the cell, 7 units up and 2 down (so a face's cap height plus overshoot is at most 7). Check: a unit test.
- AC5 WHEN a string is drawn at any scale from 2.25 to 8, a stroke at least 2 canvas pixels wide SHALL be full ink along its middle (no beads, no gaps where strokes join), a thinner one SHALL hold, summed across it, the ink of its width within 0.3 pixels, and each edge SHALL go from no ink to full ink over one to two canvas pixels, on a stem and on a hairline alike. Check: unit tests in `src/ui/text.rs`.
- AC6 WHEN the chosen face is in use, `text::draw`, `text::size`, `text::wrap` and `text::line_height` SHALL keep their signatures and meaning: the scale is canvas pixels per font unit, a line's cell is 9 units high and a line 11, and a string's width runs from its first ink to its last. The tests of `ui::text`, `ui::cue`, `ui::equipment` and `ui::viewer` SHALL keep every behaviour they check (wrapping, centring, bounds, the cut at the canvas's edge, determinism, a bad scale or colour drawing nothing); the numbers that are the pixel font's widths or pixel positions (the cue's widest word, 160, and its 159 cut, "Wrapped Boots" on two lines at 324 pixels, `size("Hi")`, the stem positions of the shadow test) SHALL be recomputed for the chosen face in the same commit, and the tests of the bilinear grid SHALL go with it. Check: `cargo test`.
- AC7 WHEN the chosen face is in use, every string of `texts::ALL` SHALL fit the box the equipment screen gives it on every layout shape its tests use, the tightest being "Worn", "Weapon" and "Take off", with the boxes unchanged; and the cue's name SHALL stay inside the tolerances of `tests/views.rs` (ink centred within 0.01, height 0.04 to 0.075 of the picture, at least 90 levels brighter than its ground). Check: `cargo test`, with `tests/views.rs` and `tests/equipment.rs` on the GPU.
- AC8 WHEN every text of the equipment screen is drawn on overlays of 1280 x 720 and 1707 x 720 in a release build, it SHALL take under 5 ms, the pixel font's cost measured beside it. Check: an ignored timing test, `mise exec -- cargo test --release text_cost -- --ignored`, both numbers written in `docs/technical/rendering.md`.
- AC9 WHEN `cargo test` runs, no font file SHALL exist under `src/` or `assets/` (`tests/assets.rs`), and `tests/layers.rs` SHALL scan `src/font/` as it scans `src/art/` (no `sin`, `cos`, `powf`, `exp`, `ln`, clock, wgpu or winit).
- AC10 WHEN B9 is done, the pixel font's tables, the two faces not chosen and the second drawing function SHALL be gone, and these SHALL describe the stroke font: `docs/design/look.md` (Text: no slashed zero, no pixel font), `docs/technical/rendering.md` (Text, and the cue's `160 / 0.22` figure), the layout and Invariants of `AGENTS.md`, `docs/design/gameplay.md` (Left out), the module docs of `src/ui/text.rs` and `src/game/texts.rs`; B9 SHALL leave `docs/backlog.md`. Check: review of the diff.

## Design

**A stroke font.** Each glyph is a short list of strokes in font units: straight lines, quadratic curves and dots, each marked as a main stroke or a serif, with its left and right side bearings. A pen is swept along each stroke: an oval of a given width and height, turned by a given angle. A flat oval (wide, low) gives thick stems and thin horizontals, the contrast of a book face; a round one gives even strokes. This is far less data than outlines, and the three candidates share the same strokes: a face is its metrics, the pen of the main strokes and the pen and length of the serifs.

**The three candidates** (B9.1b draws them, the user picks one). Their numbers are starting points, tuned by eye on the sheet:

- **Book**: a flat pen with vertical stress, strong contrast (stems about 0.95 units, hairlines about 0.32), thin serifs. Nearest to `07`'s "Timber Club".
- **Typewriter**: a round pen of about 0.6 units, square slab serifs of the same weight, even and plain. Nearest to `04`'s dialogue line, but proportional, not one width for every letter.
- **Calligraphic**: an oval pen turned 30 degrees (diagonal stress, as written with a broad nib), medium contrast, short wedge serifs. Older and more hand-made than either.

**The units stay.** A font unit is today's font pixel: the cell is 7 units above the baseline and 2 below, a line 11, and the screens keep their scales (4 for the cue and the equipment screen at the overlay's 720 lines, 2.25 to 4 for the model viewer), so the layouts do not move; only the widths of words change, and every face is built to fit the tightest boxes (AC7). Each face's cap height plus its overshoot stays inside the 7 units; ascenders stop at the cap height. The x-height is near 0.69 of the cap, a little under today's 5 of 7, as in serif faces. The zero is a narrower oval than the O, not slashed; the I has serifs on both sides, the l a flag on the left, the 1 a flag and a foot. Spacing is each glyph's side bearings; a string's width runs from its first ink to its last, as today, so centred and right-aligned text keeps its place. No kerning: pairs like "Te" may sit a little loose.

**Drawing** (`src/ui/text.rs`). A canvas pixel's ink comes from its distance to the nearest stroke measured in the pen's own space: the offset is turned by the pen's angle and divided by the pen's width and height, so the oval becomes a circle and the stroke's edge lies where that distance is one half. That distance is turned into canvas pixels by dividing its excess over one half by the length of its gradient in canvas pixels, computed for each pixel, so a stem's edge and a hairline's edge both fall over one pixel. Curves are cut into straight pieces with arithmetic only, as many as the drawing's scale needs for a piece to stray under 0.1 canvas pixels from the curve. Each pixel only looks at the glyphs whose box (with the pen and the shadow's reach) holds it. The shadow is the same field read a fraction of the scale up and left with a softer edge, as today. Being a minimum of distances, the ink is continuous by construction, so joins never bead.

**Where the code lives.** `src/font.rs` moves to `src/font/mod.rs` unchanged, which changes no import path; the stroke tables, the faces and a string's layout go in `src/font/strokes.rs`. Pure, and scanned by `tests/layers.rs` like `src/art/` (arithmetic and `sqrt` only; the pen's angle is written as its cosine and sine). In B9.1 the stroke font and its drawing live beside the pixel font and only the tests and the sheet use them; B9.2 swaps them in and deletes the pixel font.

**Edge cases.** A character with no glyph keeps the room of a space. A string of only spaces draws nothing. Large scales (40) draw, with more pieces to each curve; the per-glyph box keeps the cost in proportion to the ink. The colour's alpha scales the text and its shadow together, as today.

## Checklist

### B9.1a The stroke font and its drawing, in the Book face

- [x] `git mv src/font.rs src/font/mod.rs`; `src/font/strokes.rs` with the 74 characters' strokes, the face type and the Book face, and a string's layout; `src/font` added to the scan of `tests/layers.rs`; a second drawing function in `src/ui/text.rs` that takes a face. The game keeps drawing the pixel font.
- [x] Unit tests for AC2 to AC5 on the Book face; the timing test of AC8 with the pixel font's cost beside it.
- [x] Checks of `AGENTS.md` pass; review; commit.

Visible after: nothing in the game: the stroke font exists only for its tests.
Decided during the run: the l ends in a tail turning right, not a foot serif, so that it differs from the I (serifs on both sides) and the 1 (a flag and a foot) by the 8 % of AC3; with a foot like the I's, the two would differ by the I's top right serif alone. To change it, edit the l's strokes in `src/font/strokes.rs`; AC3's test says whether it still differs. The sheet of AC1 is drawn from B9.1a on, with the faces that exist.
Needs you: nothing.

### B9.1b The three faces drawn for the user's choice

Depends on: B9.1a.

- [x] The Typewriter and Calligraphic faces; the tests of AC3 to AC5 and the box widths of AC7 over all three faces; the sheet of AC1.
- [x] The item-get view's name and the equipment screen drawn in each face from a scratch build that switches the face (not committed), into `target/shots/b9/`.
- [x] Checks of `AGENTS.md` pass; review; commit.

Visible after: nothing in the game: the pictures `target/shots/font-faces.png` and `target/shots/b9/`.
Decided during the run: the Typewriter's pen is 0.7 units and its serifs 0.5 long; with serifs of 0.6, "Worn" passed its box by one pixel at 1707 x 720. To change them, edit `TYPEWRITER` in `src/font/strokes.rs`; the equipment's test of the faces says whether every string still fits.
Decided during the run: the three faces stand to a cap height of 6.8 and an x-height of 4.65 (the grid's 6.6 and 4.5, raised): at 6.6 the cue's name was 2 pixels shorter than in the pixel font and near the 0.04 of the picture `tests/views.rs` holds it to; at 6.8, measured on the scratch pictures as that test measures, it is 0.043 to 0.044, the pixel font's 0.042. To change it, edit `FACE_CAP` and `FACE_X_HEIGHT` in `src/font/strokes.rs` (AC4 holds the cap and its overshoot under 7).
Decided during the run: every face's serif is a short stroke of its own pen, so the Typewriter's slabs have round ends and the Calligraphic's serifs are short slanted strokes of the nib, not the square slabs and wedges the Design names; square or wedge ends would need a serif shape of their own. To change it, ask for that shape on the face you choose.
Needs you: choose one of the three faces, or ask for a change to one (stops the run).
Chosen: the Book face, unchanged (the user, at the gate).

### B9.2 The chosen face in the game

Depends on: B9.1b and the user's choice.

- [x] `ui::text::draw` draws the chosen face; the pixel font's tables, `Bitmap`, the bilinear field and their tests, the two other faces and the second drawing function are deleted; the tests of AC6 recomputed; the sheet of AC1 shows the chosen face alone.
- [x] Docs of AC10, with the timing of AC8.
- [x] Checks of `AGENTS.md` pass, with `tests/views.rs` and `tests/equipment.rs` on the GPU; review; commit. Once the user has looked and says "finish", this plan is deleted in a last commit.

Visible after: the item's name in the pickup cue, every text of the equipment screen and the model viewer's text are in the chosen face.
Decided during the run: the sheet of AC1 is `target/shots/text-sheet.png` (the existing text sheet, now at scales 2.5, 3, 4 and 6), not a `font-faces.png`: with one face left a side-by-side sheet has one column, which the text sheet already is. To change it, add the 2.5 scale and the file name to `the_text_sheet_is_drawn_to_target_shots` in `src/ui/text.rs`.
Decided during the run: the test of the faces' fit in the equipment screen went with the faces, since `every_string_of_the_screen_fits_its_box_on_one_line` makes the same checks (the slot names, the item names, "Worn", the prompt's words, the load and "Too heavy") in the Book face.
Decided during the run: the pixel font's cost is the 2.7 ms measured at B9.1b's end, before the font was deleted (2.72 ms at 1280 x 720, 2.74 at 1707 x 720; B9.1a's doc said 2.9, from a busier run); the Book face takes 3.2 ms at both.
Decided during the run: the cue's narrowest window is 0.21 times as wide as it is high (the widest word, `Wrapped`, is 152 canvas pixels at 4 pixels for each unit, was 160), and the cue's width test allows a pixel of rounding between the name at two sizes, since a width that is not a whole number of pixels rounds differently at each.
Needs you: look at the pickup cue, the equipment screen and the model viewer in the game (at the end).
