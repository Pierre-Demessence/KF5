# M1.11 Sound

A step of [M1 Playable prototype](prototype.md): its goal, acceptance criteria (`AC<n>`) and design apply to this step, and the checks below name the criteria it answers to.

Status: open; next is M1.11a.

The sounds are files made by people, never synthesised (`docs/decisions.md` D2). They are looked for in this order: the user's collection (<https://itch.io/c/8719576/nice-free-assets>, whose `FREE Pixel Combat SFX` is CC BY 4.0), then Freesound, OpenGameArt and Kenney. A file is taken only when its own page shows a licence that allows redistribution, since the repository is public and holds the files, and does not say it was made with generative AI. A sound with no match stays silent and is marked so.

## M1.11a Candidates

Depends on: M1.10

- [ ] `docs/design/sound.md`: the table of sounds and when each plays (wind, footsteps by ground, swings and the clink of a glancing blow, hits, monster cries, the fire, the item cue, the gate), whether it loops and whether it has a place in the world, and its candidate: page, author, licence, format, size, and why it fits a slow, heavy, dark game. What has no candidate is marked silent.
- [ ] Check: every candidate's licence and its page's word on AI read on that page.

Visible after: nothing: the table is there to choose from.
Needs you: listen to the candidates from their pages, choose, and allow their download, or download them yourself where a site asks for an account (stops the run).

## M1.11b The files

Depends on: M1.11a

- [ ] The chosen files in `assets/sounds/` as 16-bit PCM WAV (mono for a sound that has a place in the world), at most 20 MB in all, each with its row in `docs/assets.md`. A file offered as WAV is preferred; one that needs converting needs `ffmpeg`, whose install is asked for with the downloads.
- [ ] Each row of `docs/design/sound.md` names its file in place of its candidate's details, or stays marked silent.
- [ ] `tests/assets.rs` allows sound files under `assets/sounds/` alone and checks their rows in `docs/assets.md`; `AGENTS.md` (the invariant on found files, the layout).
- [ ] Check: AC1, AC2.

Visible after: nothing: the files are there and the game does not play them yet.
Needs you: nothing.

## M1.11c Playing the sounds

Depends on: M1.11b

- [ ] `src/audio/` (`wav.rs`, a reader of 16-bit PCM WAV, pure; `sounds.rs`, the files built into the binary; `mixer.rs`, which brings each to the output's rate, loops the ones that loop, and makes a sound with a place quieter with distance and leans it to its side; `device.rs`, the one file naming a `cpal` type, on its own thread, silent with one warning when there is no output; `KF5_AUDIO=off` opens nothing, and the window tests set it), the Volume setting, an entry in `docs/decisions.md` for the audio crate.
- [ ] The game's events play the sounds, from `src/app.rs`. `game::Event` gains the two moments it does not tell: a footstep, with its ground, and the start of the player's strike (`SwingStarted` is the press of the button, too early for the swing's sound). A pause and an open screen hold the world's sounds.
- [ ] Tests for AC24, and for each new event at its moment; `AGENTS.md` (the audio invariants).
- [ ] Check: AC1, AC24.

Visible after: the game has sound, except where `docs/design/sound.md` marks a sound silent.
Needs you: nothing (you judge the sound in the playthrough).
