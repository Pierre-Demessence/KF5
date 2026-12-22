//! Everything the game draws that code makes: the noise, the painting tools, the textures with
//! their sprites and their mip levels, the exact trigonometry, and the meshes. Pure: no GPU, no
//! window, no clock, no global state, so the same arguments always give the same bytes and the
//! tests call it directly (`docs/decisions.md` D2).
//!
//! This layer never imports `world`: `world` already uses its noise and its painting tools, so the
//! other way would be a cycle. A builder here takes plain data (slices, small structs, closures),
//! and `world/meshes.rs` (the ground) and `world/objects.rs` (the trees, rocks and props) are the
//! two places that see both and pass the level's data in.

pub mod creatures;
pub mod hand;
pub mod humanoid;
pub mod items;
pub mod mesh;
pub mod mips;
pub mod noise;
pub mod paint;
pub mod props;
pub mod shapes;
pub mod sprites;
pub mod stranger;
pub mod terrain;
pub mod textures;
pub mod trees;
pub mod trig;
pub mod walkers;
