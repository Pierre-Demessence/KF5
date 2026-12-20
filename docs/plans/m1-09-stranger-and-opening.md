# M1.9 The stranger and the opening

A step of [M1 Playable prototype](prototype.md): its goal, acceptance criteria (`AC<n>`) and design apply to this step, and the checks below name the criteria it answers to.

Status: open.

Depends on: M1.8

- [ ] The stranger (the humanoid rig with a hood, a seat, a campfire with its light), `src/game/dialogue.rs` and `src/ui/conversation.rs` (the dimmed scene, the typed text, press to go on; its layout designed here and not copied from `04-dialogue-line.png`, its boxes in `docs/design/look.md` under Screens), `src/game/story.rs` (the flags: woke, talked, took the weapon, readied it; the hints and prompts), the wake-up (the fade in and the rising view; when M1.12a is done, the title's Enter starts there), his lines in `texts.rs`, `--start stranger`.
- [ ] Tests for AC19 and the conversation part of AC22; the `stranger` picture (the longest line) looked at beside `04-dialogue-line.png`, and the `ravine-stranger` picture beside `03-dialogue-start.png` and `05-item-by-cliff.png`, for the feel (a comparison, not a match).
- [ ] Check: AC1, AC19, AC22 (conversation).

Visible after: the game opens with the wake-up; the stranger talks and points to the weapon; you take it, ready it and go.
Needs you: look at the conversation's pictures beside `03`, `04` and `05` (at the end).
