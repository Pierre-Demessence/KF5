//! The screens drawn on the CPU overlay (`src/pixels.rs`): the HUD, the item cue's name and the
//! equipment screen today, and the conversation, the title and the prompts in later items. [`text`]
//! is the text tool they share and [`overlay`] puts what is shown at one moment into one image.
//! Pure: no GPU, no window and no clock, so the tests call the drawing directly and look at the
//! pixels it makes.

pub mod cue;
pub mod equipment;
pub mod hud;
pub mod overlay;
mod shape;
pub mod text;
pub mod viewer;
