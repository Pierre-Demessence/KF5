//! What the frames are drawn from, built once on the CPU: the level, its meshes and the mip chains
//! of the textures and the sprites. Pure: no GPU, so a test or the command line can build it
//! without a device and share it, since the textures take time to paint.
//! [`Renderer::new`](super::Renderer::new) takes it by reference and uploads what it draws.

use std::thread;

use crate::art::humanoid::Humanoid;
use crate::art::items::{ItemShape, item_mesh};
use crate::art::mesh::Mesh;
use crate::art::mips::{glow_chain, mip_chain};
use crate::art::sprites::SpriteId;
use crate::art::textures::{Texture, TextureId};
use crate::world::World;
use crate::world::meshes::LevelMeshes;

/// The level of one seed, ready to draw.
#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    /// The level as data: the air, the lights and the ground the views stand on.
    pub world: World,
    /// The level as chunks of triangles, and the gate's slab apart.
    pub meshes: LevelMeshes,
    /// The mesh of each of the six items, in `ItemShape::ALL` order: the ones that lie in the
    /// level or float in the pickup cue, which come and go and so are not in the chunks.
    pub items: Vec<Mesh>,
    /// The grey mannequin of the equipment screen: its body and every piece of gear it could wear,
    /// which the preview pass draws wearing what is worn.
    pub figure: Humanoid,
    /// The mip chain of every texture, in layer order: level 0 first, then each level half as wide
    /// and as high down to one texel.
    pub textures: Vec<Vec<Texture>>,
    /// The mip chain of every sprite, in `SpriteId::ALL` order: a glow's levels, whose alpha is
    /// averaged and never scaled.
    pub sprites: Vec<Vec<Texture>>,
}

impl Scene {
    /// Builds the level of `seed`, its meshes and the textures. The textures are painted on
    /// threads of their own while the level is built.
    pub fn build(seed: u64) -> Scene {
        thread::scope(|scope| {
            let textures = scope.spawn(mip_chains);
            let world = World::build(seed);
            let meshes = LevelMeshes::build(&world);
            Scene {
                world,
                meshes,
                items: item_meshes(),
                figure: Humanoid::mannequin(),
                textures: textures.join().expect("the textures were painted"),
                sprites: glow_chains(),
            }
        })
    }
}

/// The mesh of each item, in `ItemShape::ALL` order.
fn item_meshes() -> Vec<Mesh> {
    ItemShape::ALL
        .iter()
        .map(|&shape| item_mesh(shape))
        .collect()
}

/// The mip chain of each sprite, in `SpriteId::ALL` order.
fn glow_chains() -> Vec<Vec<Texture>> {
    SpriteId::ALL
        .iter()
        .map(|id| glow_chain(&id.generate()))
        .collect()
}

/// The mip chain of each texture, painted one texture to a thread. The textures do not depend on
/// each other, so the result does not depend on the order the threads finish in.
fn mip_chains() -> Vec<Vec<Texture>> {
    thread::scope(|scope| {
        let threads: Vec<_> = TextureId::ALL
            .iter()
            .map(|id| scope.spawn(move || mip_chain(&id.generate())))
            .collect();
        threads
            .into_iter()
            .map(|thread| thread.join().expect("a texture thread panicked"))
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::art::textures::{SIZE, generate_all};

    #[test]
    fn the_chains_are_every_texture_in_layer_order_with_a_mip_down_to_one_texel() {
        let chains = mip_chains();
        assert_eq!(chains.len(), TextureId::COUNT);
        let painted = generate_all();
        for (layer, chain) in chains.iter().enumerate() {
            assert_eq!(
                chain[0], painted[layer],
                "layer {layer} starts with its texture"
            );
            assert_eq!(chain.len(), SIZE.ilog2() as usize + 1, "layer {layer}");
            for (level, texture) in chain.iter().enumerate() {
                let side = SIZE >> level;
                assert_eq!((texture.width, texture.height), (side, side));
                assert_eq!(texture.rgba.len(), (side * side * 4) as usize);
            }
            assert_eq!(chain.last().map(|t| t.width), Some(1));
        }
    }

    #[test]
    fn the_items_are_one_mesh_each_in_the_order_of_the_list_of_all() {
        let items = item_meshes();
        assert_eq!(items.len(), ItemShape::ALL.len());
        for (shape, mesh) in ItemShape::ALL.iter().zip(&items) {
            assert_eq!(*mesh, item_mesh(*shape), "{shape:?}");
            assert!(mesh.triangle_count() > 0, "{shape:?}");
        }
    }

    #[test]
    fn the_sprites_are_in_the_order_of_the_ids_each_with_a_mip_down_to_one_texel() {
        let sprites = glow_chains();
        assert_eq!(sprites.len(), SpriteId::ALL.len());
        for (id, chain) in SpriteId::ALL.iter().zip(&sprites) {
            assert_eq!(chain[0], id.generate(), "{}", id.name());
            assert_eq!(chain.last().map(|t| t.width), Some(1), "{}", id.name());
        }
    }
}
