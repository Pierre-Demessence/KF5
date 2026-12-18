# M1.8 Text and the equipment screen

A step of [M1 Playable prototype](prototype.md): its goal, acceptance criteria (`AC<n>`) and design apply to this step, and the checks below name the criteria each item answers to.

Status: done and committed, in six items of one commit each: M1.8a (text), M1.8b (the mannequin), M1.8c (the preview pass), M1.8d (the equipment screen), M1.8e (its keys) and M1.8f (its mouse). The user's looks wait for the end of the run (the `Needs you:` lines of M1.8d, M1.8e and M1.8f).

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

- [x] The humanoid rig as a grey mannequin wearing the worn pieces (`src/art/humanoid.rs`: the Hide Cap, the Padded Coat, the Wrapped Boots and the weapon in hand), with its tests (AC3: the same bytes every build; the budgets; the standing figure; each piece sits on it) and a picture sheet to look at.
- [x] Check: AC1, AC3.

Visible after: nothing: only the test's picture sheet draws it, until M1.8d.
Needs you: nothing.
Decided during the run (M1.8b): the mannequin is a neutral mid-grey (`#777678`) artist's figure 1.75 m tall, with an ovoid head with no face and mitten hands with a thumb, standing at ease (`target/shots/meshes-mannequin.png`). Why: a plain grey form stands in for any wearer and is the lightest thing on the dark ground, so what is worn reads on it, and a face or fingers are not needed to show gear. To change: the grey in `Look::mannequin` and the ring tables in `src/art/humanoid.rs`.
Decided during the run (M1.8b): a weapon is held upright in the right hand, leaning 24 degrees forward and 4 outward with the flat of its head to the viewer, and its haft passes through a flat mitten, so no fingers close round it. Why: that keeps the head clear of the body and readable from the front, and a gripping hand needs a second pose of the hand that this item does not build. To change: `HOLD_PITCH`, `HOLD_ROLL` and `GRIP_ALONG` in `src/art/humanoid.rs`; closing fingers round the haft would be new work.
Decided during the run (M1.8b): the worn coat is a hip-length quilted jacket with a leather collar, three wooden toggles and sleeves with darker cuffs, the boots rise 0.37 m up the shin, and the cap is the item's own made 12 % narrower with its peak to the front. Why: the items lie folded or flat, so each is given the look it has as an item (its puffs, collar, toggles, bands and peak) wrapped round the body. To change: the tables of the gear section in `src/art/humanoid.rs`.

## M1.8c The preview pass

- [x] `src/render/preview.rs`: a frame that draws, in place of the world, a dark backdrop with the item (turning) and the mannequin in two windows of the picture; a frame with no preview draws exactly as before.
- [x] Check: AC1.

Visible after: nothing: only a test draws it, until M1.8d.
Needs you: nothing.
Decided during the run (M1.8c): the mannequin stands in the middle of its window at one size whatever it wears or holds: it is centred on its own extent (the body and the cap, coat and boots, worn or not), and it is seen from 2.21 m, the distance at which the maul, the largest weapon, reaches 93 % of the window's half height (90 % of its half width in a narrow window), so it fills two thirds of the window's height. Why: the maul's head is held 0.44 m nearer the viewer than the body, and the game's wide angle of view makes it large, so a figure framed without it would lose the head off the window's edge; a figure framed with the weapon it holds moved and shrank when a weapon was worn, which looks unsteady on a screen made for wearing things. To change: `FIGURE_HEIGHT_SHARE` and `figure_view` in `src/render/preview.rs` (dropping the weapons from `FigurePoints::weapons` gives a larger figure and a cut maul).
Decided during the run (M1.8c): the item in its window is held as the pickup cue holds it (tipped and leaning, turning about the middle of its box) but sized for the screen (M1.8d's line on `ITEM_SHARE`) and moved to the middle of the window, where the cue holds it 4 % higher for its name. Why: the screen shows the item as taking it shows it, and a window has no name to leave room for. To change: `held_shift` (the centring) and `ITEM_SHARE` (the size) in `src/render/preview.rs`, `held_rotation` in `src/render/cue.rs` (the tip and the lean, which the pickup cue shares).
Decided during the run (M1.8c): the preview's ground is a flat, very dark, faintly cool grey (`#121415`) and both models are lit as the pickup cue lights its item, by an ambient of 1.7 in each channel and nothing else (no lamp, no fog). Why: at 1.7 the grey mannequin reads as about its own grey and its cloth and leather stay apart from the ground, where an ambient of 0.9 brings the coat close to the ground's own brightness. To change: `BACKDROP` and `AMBIENT` in `src/render/preview.rs`.

## M1.8d The equipment screen

- [x] `src/ui/equipment.rs` and its overlay: the equipment screen's state (the chosen slot and item, from the pack's things of that slot in taking order, the mark on the worn one, the load) and its layout, designed here and not copied from `07-equipment-weapon.png`, drawn on the overlay with a hole where each preview window lies; its boxes go into `docs/design/look.md`, in a new Screens section, and its strings into `src/game/texts.rs`.
- [x] `--screenshot --menu equipment [--slot weapon|head|body|legs]`: the screen drawn through the real preview pass, over a fixed loadout, without a window.
- [x] Tests for the equipment part of AC22 (the layout function against its boxes; the screen's colour pairs) and AC23 (the screen's strings); pictures of the weapon and legs slots, looked at beside `07-equipment-weapon.png` and `08-equipment-legs.png` for the feel.
- [x] Check: AC1, AC22 (equipment), AC23.

Visible after: nothing in the window yet: `--screenshot --menu equipment` draws the screen.
Needs you: look at the screen's pictures beside `07` and `08` (at the end).

Decided during the run (M1.8d): the screen puts the mannequin's window on the left and the item's on the right, the four slots in a column between them (the chosen one with a gold rim and a pointer toward the item), the item's name, worn mark, pips and E prompt under the item, and the load with its gauge under the figure; no title and no key legend (`target/shots/equipment-weapon.png`). Why: the original puts the item left with its slot above it and a legend of buttons below, and this layout is the game's own (D4) with only what the player acts on. To change: the box constants at the top of the layout in `src/ui/equipment.rs` and the Screens table of `docs/design/look.md`.
Decided during the run (M1.8d): both choices go round at their ends (down from the legs is the weapon, right from the last item is the first), a slot opens on the item it wears or its first taken, and an empty slot shows "Nothing" with no prompt, E doing nothing. Why: four slots and one or two items each are quick to cycle, and a stop at the ends would leave a key that does nothing; the alternative is to stop at the ends. To change: `Choice` in `src/ui/equipment.rs`.
Decided during the run (M1.8d): over the running limit the gauge turns from bone (`#b3a684`) to rust (`#b4482a`) and the line "Too heavy to run" appears under it, with a notch at the limit on the gauge; the worn item has a gold diamond and the word "Worn". Why: the user's colour vision must not be the only cue, so each state that carries meaning also has a shape or a word (scores in `docs/design/look.md`, Screens). To change: `load` and `shown` in `src/ui/equipment.rs`.
Decided during the run (M1.8d): the preview holds the item with its longest side at 62 % of its window's height (`ITEM_SHARE`), where the pickup cue's is 45 % of the picture's. Why: at 45 % the item was small in its window, and at 70 % the boots, tipped toward the viewer, reach the window's top as they turn. To change: `ITEM_SHARE` in `src/render/preview.rs`.

## M1.8e The equipment screen's keys

- [x] `src/app.rs`: Tab or I opens the screen; Tab, I or Esc close it; the game's clock and the mouse stand still while it is open; W/S or Up/Down choose the slot, A/D or Left/Right choose the item, E wears the shown item or takes it off when worn (`Game::wear`, `Game::take_off`); the item turns by real time; the screen does not open during an item cue or a death; the title says what the game is doing.
- [x] Tests for the equipment screen's pause of AC8 (the pure screen and clock rules of `src/app.rs`, and `tests/smoke.rs` where the window can show it).
- [x] Check: AC1, AC8 (equipment).

Visible after: Tab opens the equipment screen in the window; E wears and takes off; a heavy load stops your running.
Needs you: try the screen in the window (at the end).

Decided during the run (M1.8e): closing the screen goes straight back to play without a click, and a key still held as it closes (W) counts as held, as after a pause. Why: the screen is worked with the keys, and a click to look again after every visit would be a chore; the alternative is to free the mouse as the pause does. To change: `Session::grabbed` and `Session::open_screen` in `src/app.rs`.
Decided during the run (M1.8e): without the focus the screen stays open and hears nothing, the title says `paused` (with the focus, `equipment`), and its item goes on turning, since the turn counts real time. Why: `paused` already says the window hears nothing, and a stopped item would gain nothing; the alternative is a title of its own and a stopped item. To change: `Session::state` and `Play::frame` in `src/app.rs`.
Decided during the run (M1.8e): a key that changes the screen repaints all of it in one frame, about 25 ms (one or two refreshes of the display), and nothing of it is cached. Why: the hitch is one frame at most, and the item's turn follows real time, so it does not jump. The alternative is to paint the ground and the metal of the frames once for each window size, so that a key costs a few milliseconds; to change: `equipment::draw` in `src/ui/equipment.rs`, if a key press stutters in your try.
Measured (M1.8e): a key that changes the screen repaints its whole overlay in 23 to 24 ms at 1280 x 720 (every 16:9 window) and 27 ms at 2560 x 1080, in a release build, and premultiplying it for the upload takes 1.5 to 2 ms more.

## M1.8f The mouse on the equipment screen

- [x] `src/ui/equipment.rs`, `src/app.rs`: the screen works with the mouse. The cursor is shown and free while it is open; a slot's plate, an arrow of the item's name and the prompt light up under it; a left click chooses the slot, shows the item before or after, or does what E does; closing the screen grabs the mouse again with no click. The pause menu and the title (M1.12) use the same plumbing.
- [x] Tests: the boxes the cursor reaches, the lit look of each and the two new colour pairs (`ui::equipment`); the cursor's place, the clicks and the grab's return (`app`); the lit pictures (`tests/equipment.rs`, `target/shots/equipment-pointer-*.png`).
- [x] Check: AC1, AC8 (equipment), AC22 (equipment).

Visible after: in the window, Tab opens the screen with a cursor; slots, arrows and the prompt light up under it and a click works them.
Needs you: point at and click the screen's parts in the window, and say whether moving the cursor from one part to the next stutters, since each new part repaints the whole screen in about 25 ms (M1.8e's line on caching) (at the end).
Decided during the run (M1.8f): pointing only lights a part, a click acts, and the wheel, the right button and a click on nothing do nothing; the slot that is chosen is lit already and is not a part to point at, so a click on it keeps the item stepped to; the cursor keeps its arrow. Why: a hover that chose would change the item shown whenever the cursor crossed a slot on its way to another part, and a click on the slot the player is looking at should not undo the item stepped to; the alternative is to choose on hover. To change: `Play::screen_state` (what is lit) and `Play::click_on_screen` (what a click does) in `src/app.rs`.
Decided during the run (M1.8f): a part under the cursor is lit less than the chosen slot: a slot takes the chosen slot's face and pale text with a dim gold rim and no pointer, an arrow a small plate of that face with the same rim, and the prompt a dark plate with it round its key and word (`target/shots/equipment-pointer-*.png`). Why: the chosen slot keeps the bright rim and the pointer, so what is chosen and what is only pointed at stay apart by the rim (17.4 and 28.9 in the `color-pairs` check) and by the pointer; the lit face against a well scores 9.1, close, and the rim and the text carry it. The alternative is a brighter or filled highlight. To change: `slots` and `shown` in `src/ui/equipment.rs`, and `FACE` and `GOLD_DIM`.
Decided during the run (M1.8f): the screen frees the cursor while it is open, puts it in the middle of the window when the mouse was grabbed, and grabs the mouse again when it closes. Why: a hidden cursor cannot point, and the middle of the window is over no part of the screen, so a cursor that a platform left where it was hidden (Windows keeps it in the middle already) lights nothing and clicks nothing until it moves; closing still needs no click (M1.8e). The alternative is to leave the mouse free, as the pause does. To change: `Session::grabbed` and `Session::open_screen` in `src/app.rs`.
Decided during the run (M1.8f): the prompt lights, and is reached, where its key and its word stand with 8 pixels round them, so its plate is short for "Wear" and long for "Take off"; an arrow is reached only where the slot holds more than one item and the prompt only where E does something. Why: a plate on the whole box, which "Wear" leaves half empty, lit bare ground, and a part that does nothing is not lit. The alternative is the whole box, so that a second click takes off what the first wore wherever the cursor is in it; here that holds where the cursor is over both words. To change: `prompt_zone` and `EquipmentLayout::target_at` in `src/ui/equipment.rs`.
