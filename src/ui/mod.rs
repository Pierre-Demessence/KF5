//! The screens drawn on the CPU overlay (`src/pixels.rs`): the HUD today, and the equipment
//! screen, the conversation, the title and the prompts in later items. Pure: no GPU, no window and
//! no clock, so the tests call the drawing directly and look at the pixels it makes.

pub mod hud;
mod shape;
