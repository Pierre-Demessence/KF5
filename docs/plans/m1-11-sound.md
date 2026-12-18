# M1.11 Sound

A step of [M1 Playable prototype](prototype.md): its goal, acceptance criteria (`AC<n>`) and design apply to this step, and the checks below name the criteria it answers to.

Status: open.

Depends on: M1.10

- [ ] `src/audio/` (`synth.rs` pure sounds from sines, filtered noise and envelopes; `mixer.rs`; `device.rs` the one file naming a `cpal` type, on its own thread, silent with one warning when there is no output; `KF5_AUDIO=off` opens nothing, and the window tests set it), `docs/design/sound.md` (the table of sounds and when each plays: wind, footsteps by ground, swings and the clink of a glancing blow, hits, monster cries, the fire, the item cue, the gate), `--sounds out.wav`, the Volume setting, an entry in `docs/decisions.md` for the audio crate.
- [ ] Tests for AC24; `AGENTS.md` (the audio invariants).
- [ ] Check: AC1, AC24.

Visible after: the game has sound everywhere; `--sounds out.wav` writes every sound.
Needs you: nothing (you judge the sound in the playthrough).
