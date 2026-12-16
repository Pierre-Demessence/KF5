//! Everything the game draws that code makes: the noise, the painting tools, the textures with
//! their sprites and their mip levels. Pure: no GPU, no window, no clock, no global state, so the
//! same arguments always give the same bytes and the tests call it directly
//! (`docs/decisions.md` D2).

pub mod mips;
pub mod noise;
pub mod paint;
pub mod sprites;
pub mod textures;
