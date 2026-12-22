//! The screens drawn on the CPU overlay (`src/pixels.rs`): the HUD, the item cue's name, the
//! equipment screen, the title, the closing screen, the pause menu, the conversation, and the
//! prompts and the hints.
//! [`text`] is the text tool they share and [`overlay`] puts what is shown at one
//! moment into one image. Pure: no GPU, no window and no clock, so the tests call the drawing
//! directly and look at the pixels it makes.

pub mod conversation;
pub mod cue;
pub mod ending;
pub mod equipment;
mod fit;
pub mod hud;
pub mod menu;
pub mod notices;
pub mod overlay;
mod shape;
pub mod text;
pub mod title;
pub mod viewer;
