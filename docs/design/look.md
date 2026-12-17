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
| 4 | forest floor | `#312f25` | dark olive and ochre leaf litter, lit and shaded patches |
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

## Air

Distance turns a surface into the fog's colour: nothing changes up to the fog's start, a smooth step takes it the rest of the way, and from the fog's end on it is the sky's colour in its own direction, exactly. At and below the horizon the sky is the fog's colour, so a far hill or trunk dissolves into the air with no edge. Above the horizon the sky eases from the fog's colour to its zenith colour over `sky ease` (the height of a ray: 0 level, 1 straight up) and clouds are painted on it by `cloud contrast` (1 shows them as painted, less washes them out); a far surface above the horizon fades into that sky colour, so a far trunk in the forest melts into the pale sky and not into a grey band. Ambient is the light the sky gives the ground before any lamp: it multiplies the texture and its baked light. Motes are the specks that drift through the air: 1 shows them all, 0 none.

The ravine is dark and close, the forest pale and open, and the two sets of numbers blend over the 30 m of the pass between them. `src/world/atmosphere.rs` holds these numbers, and a test keeps it equal to this table.

| Place | Fog colour | Fog starts | Fog ends | Zenith | Sky ease | Cloud contrast | Ambient | Motes |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| ravine | `#101511` | 4 | 60 | `#444442` | 0.6 | 0.8 | 0.80 0.83 0.80 | 0 |
| forest | `#4f5658` | 4 | 75 | `#647484` | 0.35 | 0.35 | 1.30 1.34 1.30 | 1 |

Fog distances are in metres from the eye. The forest's fog starts as near as the ravine's: in the reference the mist is already in the air a few metres away.

## Light

A lamp lights what is within its reach by its colour times (1 - distance / reach) squared times its strength, and the eight nearest to the eye count. There are no shadows: a lamp behind a wall still lights what is in reach. Its strength swings around 1 by the flicker, each lamp out of step with the others. A lamp that burns in a flame is also drawn as one, of the height in the table. `src/world/lights.rs` holds these numbers, and a test keeps it equal to this table.

| Light | Colour | Reach | Flicker | Flame |
| --- | --- | --- | --- | --- |
| torch | `#d3a260` | 10 | 0.22 | 0.45 |
| campfire | `#e38d3a` | 9 | 0.30 | 0.55 |
| waystone | `#6f9ec9` | 5 | 0.04 | 0 |

Reach and flame height are in metres; a waystone has no flame. The ravine is dark because the sky gives little and the lamps are few; a torch lights the stone beside it warm.

## Sprites

The three sprites are not tiles. Each is 64 x 64 texels or fewer, white or warm light that is brightest at the centre and fully transparent at the edge, with straight alpha: `mote` (round and white with a faint halo, as the motes of `01-forest-mist.png`), `flame` (a glowing teardrop with a `#d3a260` core, for torches) and `spark` (small and bright).

A flame is drawn upright as its teardrop with a wide faint halo of its light's colour round it, as the glow round the torches of `02-ravine-torches.png`, and three sparks rise from its tip and fade. A mote is a soft blob, about 15 to 25 px across at 1080 lines when it is near, like those of `01-forest-mist.png`. Motes drift only where the air's number says so, in the forest.

## Pictures

Three views have a reference picture: `ravine-start` (`02-ravine-torches.png`), `forest-clearing` (`01-forest-mist.png`) and `ravine-monster` (`09-ravine-monster.png`). `tests/views.rs` draws each at 1920 x 1080 without the HUD and measures it two ways.

The whole picture, over its rows from 10 % to 90 % (the references have the HUD above and the player's bars below): the mean luminance (0.2126 R + 0.7152 G + 0.0722 B on display values from 0 to 255) and the mean saturation (per pixel (max - min) / max) lie between these numbers. The references measure 66 and 0.20 in the forest, 31 and 0.27 at `ravine-start` and 26 and 0.29 at `ravine-monster`.

| Place | Luminance from | to | Saturation from | to |
| --- | --- | --- | --- | --- |
| forest | 45 | 85 | 0.10 | 0.30 |
| ravine | 18 | 42 | 0.15 | 0.40 |

And three patches of each view: the mean colour of a box of the picture lies within 30 per channel of the colour measured at the same place on the reference. A box is given as the shares of the picture's width and height where its left, top, right and bottom edges are, over the reference's picture without its black bars. The boxes are where the reference and the view both show the same kind of thing (the sky, a cliff, the ground), never where they differ (a monster, a trunk, the HUD). `ravine-monster` is measured again with its monster in the picture.

| View | Patch | Box | Colour |
| --- | --- | --- | --- |
| ravine-start | sky | 0.52 0.02 0.72 0.14 | `#3c3d3a` |
| ravine-start | cliff | 0.84 0.15 0.97 0.40 | `#1e1e17` |
| ravine-start | ground | 0.62 0.75 0.92 0.88 | `#171915` |
| forest-clearing | ground | 0.25 0.82 0.75 0.95 | `#241f10` |
| forest-clearing | bank | 0.80 0.45 0.95 0.60 | `#3a4040` |
| forest-clearing | sky | 0.85 0.12 0.98 0.22 | `#697178` |
| ravine-monster | wall | 0.55 0.12 0.75 0.30 | `#151916` |
| ravine-monster | floor left | 0.02 0.55 0.35 0.75 | `#222319` |
| ravine-monster | floor bottom | 0.30 0.80 0.70 0.88 | `#191a10` |
