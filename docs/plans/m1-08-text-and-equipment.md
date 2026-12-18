# M1.8 Text and the equipment screen

A step of [M1 Playable prototype](prototype.md): its goal, acceptance criteria (`AC<n>`) and design apply to this step, and the checks below name the criteria each item answers to.

Status: open, built in four items of one commit each: M1.8a (text) is done and committed; M1.8b (the mannequin), M1.8c (the preview pass) and M1.8d (the equipment screen and its keys) are next, in that order.

Depends on: M1.7

## M1.8a Text

- [x] `src/font.rs` and the text drawing of Design's Text bullet (the item cue's name is its first use), `src/game/texts.rs`.
- [x] Tests for AC23 (every character of the strings has a glyph; wrapping); the name's picture with `--screenshot --view item-get --hud`.
- [x] Check: AC1, AC22 (the name's colour pairs), AC23.

Visible after: the pickup cue shows the item's name under the held item (`--screenshot --view item-get --hud`, or taking the hatchet in the window).
Needs you: nothing (M1.7's look at the cue's picture now shows the name too).
Decided during the run (M1.8a): the font is the game's own 5 by 9 pixel cell with 74 characters and a proportional advance, and I, l and 1 and O and 0 are drawn to differ (`target/shots/text-sheet.png`). Why: a name reads as words, where a fixed advance of 6, as Dungeon's, spreads the thin letters into holes. To change: `advance` in `src/font.rs`.
Decided during the run (M1.8a): text is drawn smooth (D3), with diagonals joined into solid slanted strokes and a soft black shadow down and to the right. Why: plain filtering of the pixel grid made a chain of beads of every diagonal (A, V, W, k, x, 7). To change: `field` and the constants at the top of `src/ui/text.rs`.
Decided during the run (M1.8a): the pickup cue's name is pale (`#e6dcc3`, scored 36.5 to 80.8 by the `color-pairs` check against the seven grounds measured on the pictures), four canvas pixels to a font pixel at 720 lines, centred at 0.80 of the height, wrapped at 0.8 of the width, with no fade. Why: the room under the held item is the name's (the lowest item point is 0.763 of the height), and a fade would make the overlay's image again at every frame. To change: `NAME_COLOUR`, `NAME_SCALE`, `NAME_TOP` and `NAME_WIDTH` in `src/ui/cue.rs`.
Decided during the run (M1.8a): the name shows from the end of the item's float (the 42nd step after the press) to the end of the cue. Why: a name under a moving item labels nothing; the alternatives are from the press, or fading in. To change: `CueView::name` in `src/game/items.rs`.

## M1.8b The mannequin

- [ ] The humanoid rig as a grey mannequin wearing the worn pieces (`src/art/creatures.rs`: the Hide Cap, the Padded Coat, the Wrapped Boots and the weapon in hand), with its tests (AC3: the same bytes every build; the budgets; the standing figure; each piece sits on it) and a picture sheet to look at.
- [ ] Check: AC1, AC3.

Visible after: nothing: only the test's picture sheet draws it, until M1.8d.
Needs you: nothing.

## M1.8c The preview pass

- [ ] `src/render/preview.rs`: a frame that draws, in place of the world, a dark backdrop with the item (turning) and the mannequin in two windows of the picture; a frame with no preview draws exactly as before.
- [ ] Check: AC1.

Visible after: nothing: only a test draws it, until M1.8d.
Needs you: nothing.

## M1.8d The equipment screen and its keys

- [ ] `src/ui/equipment.rs` and its overlay (the equipment screen, its layout designed here and not copied from `07-equipment-weapon.png`: the item turning, the choice of slot and of item, a mark on the worn item, the load; its boxes go into `docs/design/look.md`, in a new Screens section), the keys of `docs/design/gameplay.md` (the screen pauses the game's clock), `--screenshot --menu equipment [--slot ...]`.
- [ ] Tests for the equipment part of AC22 (the layout function against its boxes; the screen's colour pairs) and the equipment screen's pause of AC8; pictures of the weapon and legs slots, looked at beside `07-equipment-weapon.png` and `08-equipment-legs.png` for the feel.
- [ ] Check: AC1, AC8 (equipment), AC22 (equipment).

Visible after: Tab opens the equipment screen; E wears and takes off; a heavy load stops your running.
Needs you: look at the screen's pictures beside `07` and `08` (at the end).
