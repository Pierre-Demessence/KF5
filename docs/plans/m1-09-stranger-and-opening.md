# M1.9 The stranger and the opening

A step of [M1 Playable prototype](prototype.md): its goal, acceptance criteria (`AC<n>`) and design apply to this step, and the checks below name the criteria it answers to.

Status: running, one item at a time, one commit each; M1.9a and M1.9b are done, M1.9c is next.

Depends on: M1.8

- [x] **M1.9a The stranger**: `src/art/stranger.rs` (the people's rig with a hood, a cloak, a robe, a face and a pose that sits, breathes and turns its head), his rock made low enough to sit on, his place in the picture (`Actors::stranger`, the creatures' pass), his shadow in his fire's map, the `ravine-stranger` view (`src/script.rs`: the player come up the path, the fire beside him, the hatchet behind him), his sheet `meshes-stranger.png` and his entry in the model viewer.
- [x] **M1.9b The conversation**: `src/game/dialogue.rs` (the lines, the typing, the press that shows the rest and then goes on), the action key at the stranger, the world standing still and the view easing onto his face while it lasts, his head turning to the player, the scene dimmed to half its light, `src/ui/conversation.rs` (its layout designed here and not copied from `04-dialogue-line.png`, its boxes in `docs/design/look.md` under Screens), his lines in `texts.rs`, the `stranger` view (the longest line, whole).
- [ ] **M1.9c The opening, the hints and the prompts**: `src/game/story.rs` (the flags: woke, talked, took the weapon, readied it; the hints and prompts), the wake-up (the fade in and the rising view, after the title's Enter and with `--start ravine`), the hints and the prompt on the overlay.
- [ ] Tests for AC19 and the conversation part of AC22; the `stranger` picture looked at beside `04-dialogue-line.png`, and the `ravine-stranger` picture beside `03-dialogue-start.png` and `05-item-by-cliff.png`, for the feel (a comparison, not a match).
- [ ] Check: AC1, AC19, AC22 (conversation).

Visible after: the game opens with the wake-up; the stranger talks and points to the weapon; you take it, ready it and go.
Needs you: look at the conversation's pictures beside `03`, `04` and `05` (at the end).

Decided during the run (M1.9a): the stranger is an old bearded man in a green hooded cloak over a brown robe, who sits bent forward on the edge of his rock and looks into his fire. The plan said only "a hood, a seat"; a face lost in the hood's dark was the alternative. His colours are `skin`, `robe`, `cloak` and `hair` in `src/art/stranger.rs`.
Decided during the run (M1.9a): his rock is 0.5 m high and no longer 1.4 m, so that he sits with his boots on the ground and his face near the player's height; on the high rock he would have been a figure on a pedestal. `SEAT_HEIGHT` and, with it, the places of his joints under The pose (`SIT`, `KNEE_AT` and the rest) in `src/art/stranger.rs` set it.
Decided during the run (M1.9a): he throws a shadow by his fire, which the maps drawn once at load allow since he never leaves his seat; what walks still throws none (B34).
Measured (M1.9a): 3 124 triangles in sixteen meshes.
Decided during the run (M1.9b): the scene is dimmed to half its light and not to a quarter, as `docs/design/gameplay.md` had it: the ravine is dark already, at a quarter his face was lost, and at half the picture is about as bright as `04-dialogue-line.png`. `TALK_LIGHT` in `src/game/tuning.rs` sets it.
Decided during the run (M1.9b): what he says stands in a panel with the menus' plate and rim across the foot of the view, set from the left, with the E key at its corner once the line is whole. The alternative was text straight over the scene, as in the original's picture; the panel reads over any ground and belongs with the game's other screens. The boxes are in `src/ui/conversation.rs`.
Decided during the run (M1.9b): the world stands still while he talks, as in the item cue, so nothing can strike the player there; a conversation cannot be left before its last line, which presses reach in a few seconds. The dim and his head come back over half a second after it, with the player free to walk.
Decided during the run (M1.9b): the action key finds him by his head and not by the middle of his rock, since he leans 0.85 m out from it: he is reached from 2.8 m of the rock's middle in front and not from behind it.
