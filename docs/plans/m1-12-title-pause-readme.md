# M1.12 Title, pause menu and README

A step of [M1 Playable prototype](prototype.md): its goal, acceptance criteria (`AC<n>`) and design apply to this step, and the checks below name the criteria it answers to.

Status: open.

Depends on: M1.10

- [ ] `src/ui/title.rs` (the forest in the background, the name and one prompt), the pause menu (`src/menu/`, adapted from `Dungeon`'s: Resume, Volume when M1.11 is done, V-Sync, Quit; Esc), both worked with the mouse as the equipment screen is (M1.8f: `Session::pointer`, the part under the cursor held in the screen's state, a click through `Play::button_pressed`, a free cursor), `README.md` (what it is, how to run it; written with the `user-docs` skill), `docs/roadmap.md` (M1 removed when you accept it), the plan's decisions moved to `docs/decisions.md` when they pass its test.
- [ ] Tests for AC25 and the pause menu's part of AC8; pictures of the title and the pause menu (`--screenshot --menu title` and `--menu pause`), looked at by the main session for the feel.
- [ ] Check: AC1 to AC25 (AC24 only if M1.11 is done), once more in full.

Visible after: the finished prototype.
Needs you: play it through, about 10 minutes, and say whether M1 is accepted (at the end).
