# KF5

A desktop game: a first-person prototype in the style of King's Field IV, with every texture, model and sound made by code. Rust 1.99 (pinned in `mise.toml`; run commands through mise, e.g. `mise exec -- cargo test`), edition 2024, one package (a library with everything and a thin binary, so tests call the drawing directly), wgpu + winit + glam, no game engine (D1). Windows is the target and the code stays portable. `S:/Dev/Rust/Games/Dungeon` and `S:/Dev/Rust/Games/Voxels` are the models for the stack and the layout (read-only from here).

## Commands and layout

`docs/plans/prototype.md` item M1.1 creates the project (`Cargo.toml`, `mise.toml`) and fills this section: the commands, the options of the binary and the source layout. Pictures that checks draw go under `target/shots/`, which git ignores.

## Invariants

- Every texture, model, font and sound comes from code: no image, model, font or sound file under `src/` or `assets/` (`tests/assets.rs`, D2). Nothing is downloaded. The pictures in `docs/design/references/` are the owner's, for comparison only, and the game never loads them; they are tracked so every checkout has them, and they must leave the history, not only the files, before the repository is ever published.
- The look is smooth: filtered textures, correct perspective, no vertex wobble, no colour steps; colour is written as display values with no sRGB step (D3).
- Nothing of the original game's content is reused: every creature, item, name and line is invented (`docs/design/gameplay.md`).
- `src/game/` and `src/world/` know nothing of wgpu or winit: they take input and fixed steps of 1/60 s and give events. The numbers a player feels sit in `src/game/tuning.rs`, one constant each.
- Move keys are physical positions (WASD is ZQSD on AZERTY); the mouse is not inverted.
- Units are metres, y up; yaw 0 looks north and grows clockwise.

## Docs map

- `docs/roadmap.md`: milestones. `docs/backlog.md`: everything not done. `docs/decisions.md`: why no game engine, why all art comes from code, why a smooth look. `docs/plans/`: the plan being run.
- `docs/design/gameplay.md`: the rules, the numbers and the world as designed. `docs/design/references/target-look.md`: the user's ten pictures and what was measured on them. `docs/design/references/king-s-field-iv.md`: what is known of the original game, marked confirmed, reported or unknown.
