# M1.12 Title, pause menu and README

A step of [M1 Playable prototype](prototype.md): its goal, acceptance criteria (`AC<n>`) and design apply to this step, and the checks below name the criteria it answers to.

Status: open. M1.12a can run before M1.9 and M1.10; M1.12b is M1's last item.

## M1.12a Title and pause menu

Depends on: M1.8

- [ ] `src/ui/title.rs` (the forest in the background, the name and one prompt), the pause menu (`src/menu/`, adapted from `Dungeon`'s: Resume, Volume when M1.11 is done, V-Sync, Quit; Esc), both worked with the mouse as the equipment screen is (M1.8f: `Session::pointer`, the part under the cursor held in the screen's state, a click through `Play::button_pressed`, a free cursor). Enter on the title starts a new game where a game starts without `--start`; when M1.9 is not done yet, that is today's start, and M1.9 points it at the wake-up.
- [ ] Tests for AC25 and the pause menu's part of AC8; pictures of the title and the pause menu (`--screenshot --menu title` and `--menu pause`), looked at by the main session for the feel.
- [ ] Check: AC1, AC8 (pause menu), AC23 (the title's and the menu's strings), AC25.

Visible after: the game opens on the title; Enter starts it, and Esc in play opens the pause menu.
Needs you: nothing (the play-through of M1.12b covers it).

## M1.12b README and M1's closing check

Depends on: M1.10, M1.12a

- [ ] `README.md` (what it is, how to run it; written with the `user-docs` skill), `docs/roadmap.md` (M1 removed when you accept it), the plan's decisions moved to `docs/decisions.md` when they pass its test.
- [ ] Check: AC1 to AC25 (AC24 only if M1.11 is done), once more in full.

Visible after: the finished prototype.
Needs you: play it through, about 10 minutes, and say whether M1 is accepted (at the end).
