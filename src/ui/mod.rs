//! The screens drawn on the CPU overlay (`src/pixels.rs`): the HUD, the item cue's name, the
//! equipment screen, the title and the pause menu today, and the conversation and the prompts in
//! later items. [`text`] is the text tool they share and [`overlay`] puts what is shown at one
//! moment into one image. Pure: no GPU, no window and no clock, so the tests call the drawing
//! directly and look at the pixels it makes.

pub mod cue;
pub mod equipment;
pub mod hud;
pub mod menu;
pub mod overlay;
mod shape;
pub mod text;
pub mod title;
pub mod viewer;
