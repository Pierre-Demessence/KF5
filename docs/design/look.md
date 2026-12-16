# Look

How the game looks, in the game's own numbers: the colours its code paints. The target is the user's ten pictures, measured in `docs/design/references/target-look.md`; this document is what the code aims at and what the tests read.

## Textures

A texture is a 256 x 256 tile that code paints and that repeats with no seam in both directions: noise shaped by a colour ramp, softened by a blur of a texel or two so it is never sharp, then pulled to its palette entry. The palette entry is the texture's mean colour in display values (what the screen shows, with no sRGB step, D3), before light and fog. Light multiplies those values and fog blends them toward the fog colour. Textures are dark because the pictures are: the forest frame averages a luminance of 66 out of 255 and the ravine 31, so a ground that averages `#2a2b20` is right, and what makes a place bright is the light on it.

For example `bark` averages `#2a2215`, which is (42, 34, 21). A light that doubles it gives (84, 68, 42), a warm brown, and fog then blends that toward the fog colour. The same bark under no light is nearly black, as the near trunk of `01-forest-mist.png` is.

Each texture is painted from a seed of its own, so `--seed` never changes one. Bark, wood and the leaf strands run along v (up and down the tile). The two cut-outs, `weeping leaf strands` and `leaf card`, have an alpha of 0 or 255 and are alpha-tested at one half; their palette entry is the mean over the texels that are solid, and the colour under their transparent part is the colour of the solid texels beside it, so filtering never darkens an edge. Their mip levels keep their shape: a plain average of thin strands falls under one half and the alpha test would drop them with distance, so each level's alpha is scaled (by 1 to 4) until about as many texels pass the test as in the tile; the colour is not scaled. Layer is the texture's place in the GPU's texture array and on the `--textures` sheet.

The tests compare each texture's mean with its row here, within 12 per channel, so this table and `TextureId::palette` in `src/art/textures.rs` change together. A palette entry is revised by editing both, and the look is tuned through light, tint and fog before it is tuned here.

| Layer | Texture | Palette entry | Reads as |
| --- | --- | --- | --- |
| 0 | ravine cliff rock | `#1c1e18` | dark blue-grey rock in diagonal layered facets |
| 1 | ravine ground | `#2a2b20` | flat dark grey-olive stone with faint mottling |
| 2 | red dirt | `#40210e` | the red-brown stained patch of ground, with streaks |
| 3 | moss rock | `#50554f` | grey rock under grey-green moss in wide patches |
| 4 | forest floor | `#3a3722` | dark olive and ochre leaf litter, lit and shaded patches |
| 5 | path dirt | `#3b3226` | a browner, smoother, worn path |
| 6 | bark | `#2a2215` | dark brown vertical furrows and blotches |
| 7 | weeping leaf strands | `#4f4c40` | long olive-grey strands that hang straight down (cut-out) |
| 8 | leaf card | `#4a4a3c` | clusters of olive leaves (cut-out) |
| 9 | statue stone | `#5a5f68` | blue-grey weathered stone |
| 10 | carved stone | `#403f3a` | dull warm-grey blocks with soft joint lines |
| 11 | wood | `#3a2a1a` | dark weathered grain |
| 12 | rusted iron | `#3a2e26` | dark brown-grey metal with rust-red stains |
| 13 | leather | `#3b2a1e` | dark brown with soft creases |
| 14 | cloth | `#3a382f` | dull grey-brown weave, very soft |
| 15 | fungus | `#3c3a2c` | mottled dark red-brown and olive, plant-like skin |
| 16 | pale skin | `#6e665c` | pale grey-beige with faint veins (the Mawworm) |
| 17 | storm clouds | `#444442` | dark grey-brown streaked storm cloud, for the sky dome |
| 18 | pale clouds | `#5d6a74` | pale cool grey-blue soft cloud, for the sky dome |

The three sprites are not tiles. Each is 64 x 64 texels or fewer, white or warm light that is brightest at the centre and fully transparent at the edge, with straight alpha: `mote` (round and white with a faint halo, as the motes of `01-forest-mist.png`), `flame` (a glowing teardrop with a `#d3a260` core, for torches) and `spark` (small and bright).
