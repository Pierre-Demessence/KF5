# M1.12 Title, pause menu and README

A step of [M1 Playable prototype](prototype.md): its goal, acceptance criteria (`AC<n>`) and design apply to this step, and the checks below name the criteria it answers to.

Status: M1.12a done; next is M1.12b, M1's last item.

## M1.12a Title and pause menu

Depends on: M1.8

- [x] `src/ui/title.rs` (the forest in the background, the name and one prompt), the pause menu (`src/menu/`, adapted from `Dungeon`'s: Resume, Volume when M1.11 is done, V-Sync, Quit; Esc), both worked with the mouse as the equipment screen is (M1.8f: `Session::pointer`, the part under the cursor held in the screen's state, a click through `Play::button_pressed`, a free cursor). Enter on the title starts a new game where a game starts without `--start`; when M1.9 is not done yet, that is today's start, and M1.9 points it at the wake-up.
- [x] Tests for AC25 and the pause menu's part of AC8; pictures of the title and the pause menu (`--screenshot --menu title` and `--menu pause`), looked at by the main session for the feel.
- [x] Check: AC1, AC8 (pause menu), AC23 (the title's and the menu's strings), AC25.

Visible after: the game opens on the title; Enter starts it, and Esc in play opens the pause menu.
Needs you: nothing (the play-through of M1.12b covers it).
Decided during the run (M1.12a): a window opened with `--start`, a bench run and the viewer open on the game; only a window opened with no `--start` shows the title. Why: `--start` is how the checks put the player at a place, and a title in front would need a key press from every one of them; the alternative is a title for every window. To change: `WindowOptions::title` in `src/cli.rs` and `Running::new` in `src/app.rs`.
Decided during the run (M1.12a): the pause menu has three rows, Resume, V-Sync and Quit, and Volume joins them with M1.11; A and D or Left and Right set V-Sync off and on, and Enter or E turns it over. Why: the design lists the keys for "change" without saying how a two-state row changes, and setting it with the side keys cannot be pressed twice by mistake; the alternative is that the side keys toggle. To change: `Menu::key` in `src/menu/mod.rs`.
Decided during the run (M1.12a): the pointer works the menu and the title as it works the equipment screen: it lights the row or the prompt under it and chooses nothing, a click acts, and a click on Resume or on the title's prompt grabs the mouse while Enter, E or Esc leave it free until a click. Why: the click is the player's own, so the game can take the mouse at once, as a click on a paused window did; the alternative is a free mouse after every start and resume. To change: `Play::click_on_menu` and `Play::click_on_title` in `src/app.rs`.
Decided during the run (M1.12a): the title is the clearing of the view `forest-clearing` at 60 % of its light with its motes drifting, the name "HOLLOW GATE" at 12 pixels to each pixel of the font in the pale text, and "PRESS ENTER" under it, lit by the equipment screen's plate under the cursor; the pause menu is a panel in the equipment screen's colours with "Paused" over the rows, at the middle of the window with the middle of the overlay in the gap between Resume and V-Sync (`target/shots/menu-title.png`, `menu-pause.png`). Why: no layout was chosen, so both are the game's own (D4) and use only colours already scored; the cursor that Windows leaves in the middle after a grab then lights no row. To change: `TITLE_DIM` in `src/actors.rs`, the box constants of `src/ui/title.rs` and `src/ui/menu.rs`.

## M1.12b README and M1's closing check

Depends on: M1.10, M1.12a

- [ ] `README.md` (what it is, how to run it, the credits that the licences in `docs/assets.md` ask for; written with the `user-docs` skill), `docs/roadmap.md` (M1 removed when you accept it), the plan's decisions moved to `docs/decisions.md` when they pass its test.
- [ ] Check: AC1 to AC25 (AC24, and what AC2 says of sound files, only if M1.11 is done), once more in full.

Visible after: the finished prototype.
Needs you: play it through to the ending, about 10 minutes, and say whether M1 is accepted (at the end). On the way, look at or try what the earlier steps left for you; a picture in `docs/design/references/` is there to compare the feel, not to match:
- the item cue when you take the hatchet, beside `06-item-get.png` (M1.7);
- the equipment screen (Tab), beside `07-equipment-weapon.png` and `08-equipment-legs.png`: its keys, then its mouse, and whether moving the cursor from one part to the next stutters, since each new part repaints the whole screen in about 25 ms; if it does, painting the ground and the frames once for each window size fixes it (`equipment::draw` in `src/ui/equipment.rs`) (M1.8);
- the talk with the stranger, beside `03-dialogue-start.png`, `04-dialogue-line.png` and `05-item-by-cliff.png` (M1.9);
- the guardian's fight, the gate's opening and the closing screen (M1.10).
