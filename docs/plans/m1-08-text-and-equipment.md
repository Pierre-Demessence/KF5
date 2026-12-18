# M1.8 Text and the equipment screen

A step of [M1 Playable prototype](prototype.md): its goal, acceptance criteria (`AC<n>`) and design apply to this step, and the checks below name the criteria it answers to.

Status: open, the next step to build, in parts of one commit each: a (text), b1 (the mannequin), b2 (the preview pass) and b3 (the equipment screen and its keys).

Depends on: M1.7

- [ ] `src/font.rs` and the text drawing of Design's Text bullet (the item cue's name is its first use), `src/game/texts.rs`, the humanoid rig as a grey mannequin (`src/art/creatures.rs`) wearing the worn pieces, `src/ui/equipment.rs` and `src/render/preview.rs` (the equipment screen, its layout designed here and not copied from `07-equipment-weapon.png`: the item turning, the choice of slot and of item, a mark on the worn item, the load; its boxes go into `docs/design/look.md`, in a new Screens section; the keys of `docs/design/gameplay.md`), `--screenshot --menu equipment [--slot ...]`.
- [ ] Tests for AC23 (every character of the strings has a glyph; wrapping), the equipment part of AC22 (the layout function against its boxes; the screen's colour pairs) and the equipment screen's pause of AC8; pictures of the weapon and legs slots, looked at beside `07-equipment-weapon.png` and `08-equipment-legs.png` for the feel.
- [ ] Check: AC1, AC8 (equipment), AC22 (equipment), AC23.

Visible after: Tab opens the equipment screen; E wears and takes off; a heavy load stops your running.
Needs you: look at the screen's pictures beside `07` and `08` (at the end).
