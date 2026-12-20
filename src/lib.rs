//! KF5: a first-person game in the style of King's Field IV, with every texture, model and sound
//! made by code. The library holds everything and `src/main.rs` only calls [`cli::run`], so the
//! tests call the drawing and the argument parsing directly. `docs/technical/rendering.md` says
//! how a frame is drawn.

pub mod actors;
pub mod app;
pub mod art;
pub mod cli;
pub mod font;
pub mod game;
pub mod headless;
pub mod input;
pub mod menu;
pub mod pixels;
pub mod render;
pub mod script;
pub mod ui;
pub mod viewer;
pub mod world;
