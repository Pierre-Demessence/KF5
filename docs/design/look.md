# Look

How the game looks, in the game's own numbers: the colours its code paints. The target is the user's ten pictures, measured in `docs/design/references/target-look.md`: the mood, the atmosphere and the art direction to reach, never the objects in them (`docs/decisions.md` D4). A difference from a picture is a fault only when it weakens that mood. The HUD follows them closely, and the three views of Pictures follow their framing, light and range of colours; nothing built after them is made to match a picture. This document is what the code aims at and what the tests read.

## Textures

A texture is a 256 x 256 tile that code paints and that repeats with no seam in both directions: noise shaped by a colour ramp, softened by a blur of a texel or two so it is never sharp, then pulled to its palette entry. The palette entry is the texture's mean colour in display values (what the screen shows, with no sRGB step, D3), before light and fog. Light multiplies those values and fog blends them toward the fog colour. Textures are dark because the pictures are: the forest frame averages a luminance of 66 out of 255 and the ravine 31, so a ground that averages `#2a2b20` is right, and what makes a place bright is the light on it.

For example `bark` averages `#2a2215`, which is (42, 34, 21). A light that doubles it gives (84, 68, 42), a warm brown, and fog then blends that toward the fog colour. The same bark under no light is nearly black, as the near trunk of `01-forest-mist.png` is.

The six ground textures (layers 0 to 5) hold detail a few texels wide, since the ground fills the picture from the player's feet: one with only wide soft shapes shows as blobs up close and smears at a grazing angle, whatever the filter. Their wide patches stay faint, because those are what shows a tile's repeat from far away. Rock, dirt and moss are painted as a height lit from the top left of the tile, so an edge has a pale side and a dark one.

Each texture is painted from a seed of its own, so `--seed` never changes one. Bark, wood and the leaf strands run along v (up and down the tile). The two cut-outs, `weeping leaf strands` and `leaf card`, have an alpha of 0 or 255 and are alpha-tested at one half; their palette entry is the mean over the texels that are solid, and the colour under their transparent part is the colour of the solid texels beside it, so filtering never darkens an edge. Their mip levels keep their shape: a plain average of thin strands falls under one half and the alpha test would drop them with distance, so each level's alpha is scaled (by 1 to 4) until about as many texels pass the test as in the tile; the colour is not scaled. Layer is the texture's place in the GPU's texture array and on the `--textures` sheet.

The tests compare each texture's mean with its row here, within 12 per channel, so this table and `TextureId::palette` in `src/art/textures.rs` change together. A palette entry is revised by editing both, and the look is tuned through light, tint and fog before it is tuned here.

| Layer | Texture | Palette entry | Reads as |
| --- | --- | --- | --- |
| 0 | ravine cliff rock | `#1c1e18` | dark blue-grey rock in leaning slabs and chips, streaked and cracked, with pale crests and dark sides |
| 1 | ravine ground | `#2a2b20` | dark grey-olive stone broken into small flakes, the raised ones pale |
| 2 | red dirt | `#40210e` | the red-brown stained patch of ground, matted with curling fibres |
| 3 | moss rock | `#50554f` | grey rock under grey-green moss in wide patches, speckled with tufts and pale lichen |
| 4 | forest floor | `#312f25` | dark olive and ochre litter of small leaves with dark rims, lying two ways, lit and shaded patches |
| 5 | path dirt | `#3b3226` | a browner, smoother, worn path with fine grit and small pebbles |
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

Distance turns a surface into the fog's colour: nothing changes up to the fog's start, a smooth step takes it the rest of the way, and from the fog's end on it is the sky's colour in its own direction. At and below the horizon the sky is the fog's colour, so a far hill or trunk dissolves into the air with no edge. Above the horizon the sky eases from the fog's colour to its zenith colour over `sky ease` (the height of a ray: 0 level, 1 straight up) and clouds are painted on it by `cloud contrast` (1 shows them as painted, less washes them out); a far surface above the horizon fades into that sky colour, so a far trunk in the forest melts into the pale sky and not into a grey band. `Clouds through fog` says how much of the clouds shows in place of what the fog has swallowed. In the ravine it is all of them (1): the forest beyond the cliffs is gone into the storm sky until the player comes near, as in `02-ravine-torches.png`, where the sky over the cliffs is bare. In the forest it is none (0): the giants past the fog's end stay as flat pale shapes over the clouds, the mist the forest is made of. The clouds come in only over the last tenth of the fog, so none is drawn across a cliff that can still be seen. Ambient is the light the sky gives the ground before any lamp: it multiplies the texture and its baked light. Motes are the specks that drift through the air: 1 shows them all, 0 none.

The ravine is dark and close, the forest pale and open, and the two sets of numbers blend over the 30 m of the pass between them. `src/world/atmosphere.rs` holds these numbers, and a test keeps it equal to this table.

| Place | Fog colour | Fog starts | Fog ends | Zenith | Sky ease | Cloud contrast | Ambient | Motes | Clouds through fog |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| ravine | `#101511` | 4 | 60 | `#444442` | 0.6 | 0.8 | 0.80 0.83 0.80 | 0 | 1 |
| forest | `#4f5658` | 4 | 75 | `#647484` | 0.35 | 0.35 | 1.30 1.34 1.30 | 1 | 0 |

Fog distances are in metres from the eye. The forest's fog starts as near as the ravine's: in the reference the mist is already in the air a few metres away.

## Light

A lamp lights what is within its reach by its colour times its strength times (1 - distance / reach) squared, and the eight nearest to the eye count. How much the way a surface faces counts is the lamp's facing. At 1 the lamp lights what is turned toward it and leaves what is turned away dark, with a soft edge between; at 0 it glows on every side of what is near it; between, it is a mix of the two. The torches and the campfire cast shadows: where a wall or a rock stands between such a lamp and a surface, the surface gets none of its light, the campfire's glow on every side included, and the edge of the shadow is soft, wider the farther it lies from the lamp. The ground, the walls, the rocks, the trunks and the props cast them. The gate's slab, the leaves, the monsters and the items cast none, though monsters, items and the weapon in hand are darkened by them like everything else. A torch's poles and clamp throw a small shadow at its foot, on the ground and up a wall right beside it. A waystone casts none. A lamp's strength swings by the flicker, each lamp out of step with the others. A lamp that burns in a flame is also drawn as one, of the height in the table. `src/world/lights.rs` holds these numbers, and a test keeps it equal to this table.

| Light | Colour | Strength | Reach | Facing | Flicker | Flame | Stand |
| --- | --- | --- | --- | --- | --- | --- | --- |
| torch | `#d3a260` | 4 | 4.5 | 1 | 0.07 | 0.22 | 0.35 |
| campfire | `#e38d3a` | 1.7 | 9 | 0.6 | 0.18 | 0.45 | 0.5 |
| waystone | `#6f9ec9` | 1 | 5 | 0 | 0.04 | 0 | 0 |

Reach, flame height and stand are in metres; a waystone has no flame. The stand is how far from the flame a thing starts to cast a shadow, so that the lamp's own cup, stones and logs throw none; a lamp with a stand of 0 has no shadows. A light that burns in a flame sits at the flame's foot: on the torch's cup, and low among the campfire's logs, so the fire burns through them. The ravine is dark because the sky gives little and the lamps are few. A torch is strong and short: it makes a warm patch on the stone beside it and leaves the stone a few metres off dark, as in `02-ravine-torches.png`. Its flicker is small, since nearly all the light on that stone is the torch's: the whole wall swings with it, and more than about a fifth of its brightness reads as a lamp that pulses. The flame's own tongues do the moving. A campfire burns low, so the ground round it is nearly edge-on to it and would stay dark if facing alone counted: its facing is 0.6, and the ground keeps a warm glow while the rock and the cliff beside it are brighter on the side toward the fire. A waystone's light sits inside the statue, so its facing is 0 and the whole statue glows. The ravine doorway stands in a notch deep in the cliff, so its stone, wood and iron get half the sky's light (`DOORWAY_SKY` in `src/art/props.rs`); at `ravine-start` its stone is about 95 (of 255) at a flame's edge, 70 clear of its halo and 19 over the door, where the reference has about 90 and 19. A torch's poles are the doors' dark wood, by the owner's choice.

## Sprites

The four sprites are not tiles. Each is 64 x 64 texels or fewer, white or warm light that is solid at its centre (a tongue of fire in its foot) and fully transparent at the edge, with straight alpha: `mote` (round and white with a faint halo, as the motes of `01-forest-mist.png`), `glow` (a white oval, wider than tall and shorter below its middle than above, that fades fast from its middle, a flame's halo), `flame` (one tongue of fire) and `spark` (small and bright).

A fire is many tongues that keep rising from its foot: each is a soft teardrop, white-hot (`#fff0d0`) in its round foot and paler orange toward its tip, born small, swelling, then rising about a flame height while it shrinks, cools from yellow-white to deep orange and fades out, to be born again elsewhere in the fire, in about a second: slow enough that the fire sways rather than boils. They are added to the picture, so where they cross the fire's heart is whiter. A fire has 125 tongues for each metre of its flame's height (about 28 on a torch, 56 on the campfire), so a bigger fire is fuller, not only larger. A fire is tongues and not one painted shape, so that it moves as fire does; the flat bowl of fire of `02-ravine-torches.png` is not copied, since drawn as one shape it does not read as fire.

Round each fire a faint halo, upright, its middle low in the flames, reaches about two flame heights to each side (0.4 m round a torch) and falls off fast, in the light's colour made a deeper orange; the point light, not the halo, warms the walls and the ground further out. A wider or stronger halo reads as a ball round the fire. Three sparks rise from the fire's top and fade. A mote is a soft blob, about 15 to 25 px across at 1080 lines when it is near, like those of `01-forest-mist.png`. Motes drift only where the air's number says so, in the forest.

## Items

The six items lie on the ground and float in the pickup cue. They are made of the existing textures, each vertex carrying a colour multiplier (`Paint::colour`, `src/art/shapes.rs`), so no item has a texture of its own; the weapons keep the textures of their parts (wood, wrapped leather, rusted iron, and the maul's head of statue stone). The cap is leather, the coat cloth with a leather collar and wooden toggles, the boots leather with cloth shafts, and each only darkens or lightens its textures, to set a seam, a sole, a cuff or a band off from the rest.

The herb is the one item whose texture changes hue: the fungus's olive and red-brown becomes a green (multiplier 0.82, 1.25, 0.68), so that a herb reads at a glance on the forest floor, and its buds are the pale skin turned cream (1.0, 0.92, 0.55). The items are lit as the weapons are, with no dark foot, and no tint of a vertex goes over 1.6 (a test holds it).

The mannequin of the equipment screen (`src/art/humanoid.rs`) is the pale skin drawn grey: the multiplier (1.08, 1.16, 1.30) takes the texture's warm `#6e665c` to a neutral `#777678`, a mid grey with the texture's cool veins faint on it (a test holds its cast under 6 per channel). A plain grey form stands in for any wearer and is the lightest thing on the dark ground, so what is worn reads on it. What it wears is painted as the items are, with the same textures and colour multipliers (a test holds each piece to its item's textures): the cap's leather; the coat's cloth in puffs, its valleys 0.62 of a puff's brightness and the seam down its front a little darker, a leather collar (0.8), wooden toggles (1.2) and darker cuffs (0.72); the boots' leather feet and cloth bands; and a weapon in the right hand with its own wood, leather, iron and stone. The user's pictures `07` and `08` show the original's grey mannequin (`docs/design/references/target-look.md`), and the game's own is not matched to it (`docs/decisions.md` D4): its grey is chosen by eye, from `target/shots/meshes-mannequin.png`.

The hand that holds the weapon in the view (`src/art/hand.rs`) is bare, weathered skin: the pale skin under the multiplier (0.90, 0.76, 0.64), which takes `#6e665c` to a warm `#634e3b`, paler and less red than the grip's leather (`#3b2a1e`), so the fingers read against the wrap they close round. Each finger darkens by up to half where it faces along the haft, toward the next finger, and the thumb by up to a quarter, so each reads apart; the knuckle rows are 1.08 times the rest. The back of the hand and the heel of the palm have no neighbour to press on, so they keep 0.88 of the skin's brightness (at full they would be the palest patch of the view, about a fifth above the fingers), and the back goes from 0.78 of that at its edges to 1.0 at its middle, where it faces straight out, so it reads round and not flat. The wrist is in a cuff of leather at 0.75 (`#2c2016`), its ends at 0.8 of that, and the arm is two sleeves of cloth at 0.8 (`#2e2d26`), from 0.7 on its far side to 1.0 on the side toward the eye: the arm is darker than the hand, so the eye goes to the hand and the weapon. They are lit as the weapons are, with no dark foot. The colours were chosen by eye from the swing sheets (`target/shots/swing-sheet-*.png`) and the `ravine-fight` view.

An item lying in the world is lit with an ambient of at least 1.3 in each channel (`LYING_AMBIENT`): the ravine's 0.80, 0.83, 0.80 is lifted to it, so that the Rusted Hatchet reads against the ground by its brightness (1.5 to 1.6 times the ground's from 1.7 m, where the air's own light gives 1.03) and not by its hue alone, and the forest's 1.30, 1.34, 1.30 is as it is: there an item in a tree's shadow stands 1.4 to 1.7 times over the ground, and one on lit ground reads by its hue (the Grave Maul is 45 against 48 round it), which the user judged enough; the monsters keep the air's own, but for the flash of a blow (Monsters, below). An item in the pickup cue is lit with an ambient that rises from the one of a lying item, as it floats in, to at least 1.7 in each channel (`CUE_AMBIENT`), a little over twice the ravine's and a third above the forest's, so that the picture's subject reads against the ravine's dark; the light it has when the cue takes it over is the light it lay in, so nothing jumps. The world's lamps light it as they light the weapon in hand.

The preview of the equipment screen (`src/render/preview.rs`, `docs/technical/rendering.md`, The preview) shows the held item and the mannequin over a plain backdrop of `#121415` (18, 20, 21): a very dark, faintly cool grey, a little darker than the ravine's ground (`#171915`), so that the grey figure and the warm items read against it and the overlay's panels can sit over and round it (a test holds it under `#303030` in each channel and the blue above the red by less than 16). Both models are lit as an item in the pickup cue is at the end of its float and by nothing of the level: an ambient of 1.7 in each channel (`CUE_AMBIENT`), no lamp and no fog. At 1.7 the mannequin's `#777678` (0.47) shows as about 0.50, and the coat's cloth, much darker than the figure, shows above the backdrop's 0.08; a lower ambient takes the cloth toward the backdrop and a fog takes both toward it. A test holds the figure between 0.46 and 0.54 and the cloth at least 0.06 above the backdrop and under the figure; an ambient of 0.9 or a fog from 1 m fails it.

The preview holds the item as the pickup cue does (tipped toward the viewer, leaning, turning) but larger: its longest side covers 62 % of its window's height (`ITEM_SHARE`), where the cue's covers 45 % of the picture's, since the window is the screen's subject and smaller than the picture. The number was chosen by looking at the six items in the screen's window: at 70 % the boots, tipped toward the viewer, reach the window's top edge as they turn. A window too narrow for the width an item reaches as it turns holds it farther off, so the maul is whole in a window of any shape.

## Monsters

A monster that takes a blow flashes (`docs/design/gameplay.md`, Monsters). The ambient light that lights it is the air's own plus the flash times a gain of a colour (`flash_ambient`, `src/render/creatures.rs`), so the pale skin turns a hot red that keeps its texture and the shading of its segments. The flash runs from 0 to 1: it is the strength of the blow, about 0.8 for the blow of the pictures below, and it falls in a line to 0 over 0.30 s. The colour is nearly all red, with a trace of green and blue: with more green the skin goes salmon, and with none it goes a flat red. Nothing else is lit by it: the shader is the world's own and the monster is drawn with a copy of the frame's light of its own, so the lamps, the fog and what is round the monster are as they are, and a monster that does not flash is lit as the air lights it.

| Flash colour | Gain |
| --- | --- |
| 1.00 0.10 0.04 | 3.6 |

The ambient light a monster has in each air, with no flash, with half of one and with the most:

| Air | No flash | Flash 0.5 | Flash 1 |
| --- | --- | --- | --- |
| ravine | 0.80 0.83 0.80 | 2.60 1.01 0.87 | 4.40 1.19 0.94 |
| forest | 1.30 1.34 1.30 | 3.10 1.52 1.37 | 4.90 1.70 1.44 |

A test in `src/render/creatures.rs` keeps both tables equal to the code. The numbers are tuned by eye on `target/shots/blow-at.png`, in which the mean colour of the worm is (30, 29, 24) with no flash, (70, 32, 26) at a flash of 0.3, a dull brick red, (131, 38, 28) at 0.76, the blow's own, and (163, 41, 29) at 1, a hot red with 0.4 % of its pixels at full red: the skin's texture and its segments still show at every flash and nothing whites out.

`tests/views.rs` draws the first worm as the maul lands on it from the side (`script::blow`, `docs/technical/rendering.md`, The views) at the step of the blow, 0.1 s after the hit-stop and 0.30 s after the blow, into `target/shots/blow-at.png`, `blow-after-stop.png` and `blow-later.png`. The worm's pixels, those that differ from the frame drawn without it, have a mean luminance of 57, 45 and 33 and a red share of 0.67, 0.60 and 0.36 in the three: the test holds the first over 1.5 times the last in luminance, and the red over 0.55 at the blow and under 0.45 at the end.

## The stranger

An old man on a low rock, facing a small fire: a hood and a cloak of worn green cloth over a brown robe, a grey beard, his hands together over his lap. He is made of the existing textures, each with a colour multiplier (`src/art/stranger.rs`): the skin 1.10, 0.86, 0.66 on the pale skin; the robe 1.42, 1.17, 0.88, the cloak 0.94, 1.12, 1.08 and the hair 1.75, 1.72, 1.66 on the cloth. The fire lights the front of him and he throws a shadow on what is behind him.

## HUD

The HUD (`src/ui/hud.rs`) is drawn on the overlay at the top left, in the boxes of the table "HUD element" of `docs/design/references/target-look.md`, as shares of an overlay of 720 lines: it scales with the window's height and keeps its corner at any shape, and the HUD's tests check the layout against the table. It has no text: a round metal ring holding the fire orb, an arc round the ring's left side, a bracket to its right holding the red bar above the blue bar, and under them the small bar with a black bead at its left end. The orb fills from the bottom, the bars from the left and the arc from its lower end round the left; each part shows its filled colour as far as its value reaches and its empty colour beyond. Every gauge but the orb has the same empty colour, so the red bar and the blue bar are two filled colours over one empty one. The metal is mottled, never flat: lit flecks rise toward a cool grey green and worn recesses fall toward black, and the rims and the wells are a height map lit from the upper left. In M1 the arc, the blue bar and the small bar are drawn empty (`docs/design/gameplay.md`, The bars).

| Part | Filled | Empty | Where it comes from |
| --- | --- | --- | --- |
| Metal | `#2d2724` (base tone) | | the ring in `target-look.md`, HUD; the flecks go toward `#434f46`, as in `09-ravine-monster.png` |
| Rims and frame | `#544b36` | | the divider between the bars in `01-forest-mist.png` |
| Red bar | `#88350f` | `#3a2020` | the empty colour is the reference's drained red `#3d2020`, a little darker; the reference's filled red is `#501f09`, which scores only 5.2 against it (see below), so this red is brighter |
| Blue bar, small bar | `#27384c` | `#3a2020` | the filled colour is `target-look.md`'s, HUD; the empty colour is the shared one |
| Arc | `#36406a` | `#3a2020` | between `#2e3a4e` at the ring's left and `#46476a` at its lower end in `09-ravine-monster.png` |
| Orb | `#be5525` (fire, centre) | `#3b2521` (glass) | `target-look.md`, HUD; the mean of the top tenth of the empty orb of `02-ravine-torches.png` |
| Bead | `#0c0d0d` | | the sphere at the small bar's left end |

A filled colour and its empty one must be told apart with the user's colour vision, so each pair was scored with the `color-pairs` script: the colours above (the brightest row of a bar) score 22.0 for the red bar, 17.4 for the blue and the small bar, 24.0 for the arc and 32.9 for the orb; the red bar and the blue bar score 35.5 against each other. The two long bars are shaded across their height, so what the eye compares is the average of each part as drawn: the red bar's `#471c08` against `#2e1a1a` scores 11.5 and the blue bar's `#141d28` against `#2e1a1a` 12.1, both fine. The reference's own red, `#501f09`, against the empty colour scores 5.2 once averaged (its drawn mean `#2a1005` against `#2e1a1a`: fine only as large touching areas, short of the 10 from which the script calls a pair fine), which is why the red here is brighter. The HUD's tests pin the colours and the two averages that were scored, so a change of either asks for a new score.

## Text

The game's text is a smooth serif face made by code, the Book face of `src/font/strokes.rs`, drawn by `ui::text` (`docs/technical/rendering.md`, The overlay). Every string the game shows is in `src/game/texts.rs`. It is close to the serif text of `07-equipment-weapon.png` and is the game's own, not a trace of any existing face (D4).

The face is a book face: a flat pen with vertical stress gives stems about 0.95 font units thick, hairlines and thin serifs about 0.3. The capitals and the digits stand 6.8 units above the baseline (the round ones a little over, as in print), the lower case without ascenders 4.65, the ascenders (b d f h k l) at the capitals' height, and the tails (g j p q y, and the comma, the semicolon and the parentheses) go down to 1.9 under the baseline, so a line's cell is 9 units high and a line 11. The capital I has serifs on both sides, so that it is not the lower-case l, which ends in a tail turning right, and the digit 1 has a flag and a foot, so that it is neither; the zero is a narrower oval than the capital O, not slashed. The characters are the space, A to Z, a to z, 0 to 9 and `. , : ; / ' ! ? ( ) -`, and a test holds every string of the game to them. A glyph has side bearings and a string's width runs from its first ink to its last, so a line reads evenly (an i is not as wide as an m) and a centred or right-aligned text keeps its place. A space is 2.4 units and there is no kerning, so a pair like "Te" may sit a little loose.

It is drawn at 4 canvas pixels for each font unit at the overlay's 720 lines (a line of text is 36 high and a capital 27) and scales with the overlay's height as the HUD does. The edges are smoothed (D3): a stroke's edge falls from full ink to none over one canvas pixel, on a stem and on a hairline alike, and a curve is round, so the text is never blocks. A soft shadow, black at 0.7 of the text's alpha and 0.3 of a font unit down and to the right, lies under it, so that the same text reads over the dark ravine and the pale forest sky.

| Text | Colour | Size | Where |
| --- | --- | --- | --- |
| The item's name in the pickup cue | `#e6dcc3` | 4 | centred across the picture, starting at 80 % of its height |
| The equipment screen | `#e6dcc3`, `#8a8170`, `#c9a24a`, `#d86a45` | 4 | in the boxes of Screens, below |

The name's colour is a pale warm grey. It was scored with the `color-pairs` script against each ground the picture shows where the name stands (the colours measured in Pictures, below): 79.5 against the ravine's ground `#171915`, 80.8 against its fog `#101511`, 58.3 against its sky `#3c3d3a`, 77.4 against its cliff `#1e1e17`, 76.1 against the forest's ground `#241f10`, 57.7 against its bank `#3a4040` and 36.5 against its sky `#697178`, the palest; every pair is fine. `tests/views.rs` draws the name over the ravine and over the forest's sky, looking up, and holds the text at least 90 levels brighter than the ground under it (it measures 219 over 24 and 218 over 114). The tests of `ui::cue` pin the colour and the grounds that were scored, so a change of either asks for a new score.

## Screens

**The equipment screen** (`src/ui/equipment.rs`) is the game's own layout, not the original's (`docs/decisions.md` D4). Two framed windows hold the 3D, the grey mannequin on the left and the chosen item, large and turning, on the right; between them the four slots stand in a column, the chosen one lit with a gold rim and a pointer toward the item. Under the item are its name on a dark plate (between arrows when the slot holds more than one), a gold diamond and "Worn" when it is the one worn, a pip for each item of the slot, and the E key with what it does ("Wear" or "Take off"); under the figure are the load, `x.x / 18.0`, and a gauge with a notch at the running limit, 60 % of it.

What the cursor is over is lit, and nothing else of the screen changes. A slot that is not chosen takes the chosen slot's face, a dim gold rim and pale text, without the pointer; the chosen slot is lit already and is not reached. An arrow takes a small plate of that face with the same rim, and the prompt a plate of the well's colour with it, round the key and its word, so the plate is as long as "E Wear" or "E Take off" is. The cursor reaches a slot by its plate, an arrow by the 40 pixels at the end of the name's plate (at 720 lines) and the prompt by its plate: the key and the word with 8 pixels more on every side. An arrow is reached only where the slot holds more than one item, and the prompt only where E does something.

The screen is opaque everywhere but the windows: a dark warm ground mottled in broad patches and darker toward the corners, and round each window a frame of the HUD's mottled metal, raised and lit from the upper left, with a gold line along its outer edge. The layout is drawn for an overlay of 1280 x 720 and scaled whole to fit: by the height from 16:9 to 21:9, where it stands in the middle with more ground at its sides, and by the width at 4:3, with more ground above and below. The tests of `ui::equipment` hold the layout to the table below at 16:9 (each box's centre within 0.03 of the width or the height, its size within 15 %) and check that no box overlaps another or leaves the canvas from 21:9 to 4:3.

| Equipment screen element | Across | Down |
| --- | --- | --- |
| Figure window | 0.041 to 0.397 | 0.078 to 0.717 |
| Item window | 0.578 to 0.959 | 0.078 to 0.717 |
| Weapon slot | 0.419 to 0.556 | 0.197 to 0.281 |
| Head slot | 0.419 to 0.556 | 0.303 to 0.386 |
| Body slot | 0.419 to 0.556 | 0.408 to 0.492 |
| Legs slot | 0.419 to 0.556 | 0.514 to 0.597 |
| Name | 0.578 to 0.959 | 0.756 to 0.828 |
| Worn mark | 0.578 to 0.684 | 0.850 to 0.900 |
| Pips | 0.694 to 0.778 | 0.850 to 0.900 |
| Prompt | 0.788 to 0.959 | 0.850 to 0.900 |
| Load | 0.041 to 0.397 | 0.756 to 0.828 |
| Gauge | 0.041 to 0.397 | 0.861 to 0.889 |
| Too heavy | 0.041 to 0.397 | 0.906 to 0.956 |

Each window's frame lies outside its box, 14 pixels wide at 720 lines.

| Part | Colour | Score with the `color-pairs` script |
| --- | --- | --- |
| Ground (its middle tone) | `#1c1916`, mottled from `#100e0c` to `#2a2520` | |
| Pale text: the chosen slot, the name, the load's number, the key | `#e6dcc3` (the cue's name) | 79.1 on the ground, 72.7 on its lightest, 81.8 on a well `#0e0d0c`, 70.5 on the chosen slot's face `#2e2822` |
| Muted text: the other slots, "Load", "Nothing" | `#8a8170` | 39.8 on a well, 32.7 on the lightest ground; 25.7 against the pale text |
| Chosen slot's rim and pointer, the worn mark | `#c9a24a` | 49.4 against the other slots' rim `#3a332a`, 57.0 on the ground |
| Rim of the slot, the arrow or the prompt under the cursor | `#6e5f40` | 26.4 on the ground, 30.0 on a well, 17.4 against the other slots' rim, 28.9 against the chosen slot's rim |
| Face of the slot or the arrow under the cursor | `#2e2822` (the chosen slot's face) | 9.1 against a well: close, fine as a large touching area, and its rim and its text change with it |
| Load under the running limit | `#b3a684` | 49.3 against the gauge's empty `#2b2622` |
| Load over the running limit | `#b4482a` | 31.4 against the empty part, 22.0 against the load under the limit |
| "Too heavy to run" | `#d86a45` | 46.0 on the ground |

Every pair is fine, but the face of what the cursor is over against a well, which is close and carried by the rim and the text. Over the running limit the screen says so in words as well as in colour: the gauge turns rust and the line "Too heavy to run" appears under it. The worn item is marked by a shape and a word, the diamond and "Worn", and the chosen slot by its rim, its pointer and its pale text; the slot under the cursor has a dimmer rim and no pointer. The tests of `ui::equipment` pin the colours that were scored, so a change of either side of a pair asks for a new score.

**The pause menu** (`src/ui/menu.rs`) is the equipment screen's plate and rim on a panel in the middle of the dimmed view: the heading "Paused" and three rows, Resume, V-Sync (with "On" or "Off" at the right of its plate) and Quit, each a plate as the screen's slots are. The chosen row is lit (the chosen slot's face, the gold rim, pale text and a pointer at its left), the row under the cursor is half lit (the same face, the dim gold rim, no pointer) and the others are dim wells with muted text. The panel's face is the ground's tone with the dim gold rim. No colour is new: every pair is one of the equipment screen's, scored above. The layout is drawn for an overlay of 1280 x 720 and scaled whole as the equipment screen's is; the rows stand so that the middle of the overlay, where the window puts a cursor it has freed, lies in the gap between Resume and V-Sync and lights none.

| Pause menu element | Across | Down |
| --- | --- | --- |
| Panel | 0.328 to 0.672 | 0.283 to 0.739 |
| Heading | 0.328 to 0.672 | 0.322 to 0.372 |
| Resume row | 0.353 to 0.647 | 0.406 to 0.489 |
| V-Sync row | 0.353 to 0.647 | 0.511 to 0.594 |
| Quit row | 0.353 to 0.647 | 0.617 to 0.700 |

**The conversation** (`src/ui/conversation.rs`) is a panel across the foot of the view, under the face of the one who talks: the ground's tone with the dim gold rim, as the pause menu's panel. The line stands in it in the pale text, set from the left, in two rows at most, and each letter types in where it stays. Once the line is whole the action key's cap shows at the panel's lower right corner, as the equipment screen's prompt draws it. The scene behind is at half its light (`tuning::TALK_LIGHT`), the view has turned to the stranger so that his face is over the middle of the picture, and the HUD stays, undimmed. No colour is new: every pair is one of the equipment screen's, scored above (the pale text on the ground's tone, 79.1). The layout is drawn for an overlay of 1280 x 720 and scaled whole to fit, as the others, but it stands against the overlay's foot in a window too narrow for it (`src/ui/fit.rs`). The tests of `ui::conversation` read this table and hold the layout to it, and hold every line to its two rows; `tests/menus.rs` checks the picture at 16:9, 21:9 and 4:3.

| Conversation element | Across | Down |
| --- | --- | --- |
| Panel | 0.180 to 0.820 | 0.744 to 0.933 |
| Line | 0.208 to 0.752 | 0.783 to 0.894 |
| Key | 0.770 to 0.798 | 0.844 to 0.894 |

**The prompt and the hints** (`src/ui/notices.rs`) lie low over the picture, in the middle and with no panel, since the player walks and fights under them: the prompt is the action key's cap, as the equipment screen draws it, with its word, and the hint stands under it in one row or two. Both are in the pale text with its soft shadow, 4 canvas pixels for each pixel of the font at 720 lines, the colour that was scored for the item cue's name against every ground of the world. `tests/menus.rs` measures the text at a luminance of about 220 over grounds of 31 to 44, in the ravine and in the forest. Their boxes, at 1280 x 720 and scaled as the conversation's are:

| Notice element | Across | Down |
| --- | --- | --- |
| Prompt | 0.344 to 0.656 | 0.750 to 0.800 |
| Hint | 0.148 to 0.852 | 0.833 to 0.944 |

**The title** (`src/ui/title.rs`) draws on the forest clearing at 60 % of its light (`actors::TITLE_DIM`) only the name "HOLLOW GATE" (a placeholder), 12 canvas pixels for each pixel of the font at 720 lines, and "PRESS ENTER" under it, 4 for each, both in the pale text with its soft shadow (`tests/menus.rs` holds the picture under each of them to a luminance of 110 at most and counts the pixels of the text over 200, so the text stands at least 90 levels over its ground). The prompt is the one part to point at: under the cursor it stands on the plate of what the cursor is over on the equipment screen (the chosen slot's face with the dim gold rim). Its boxes, at 1280 x 720 and scaled whole:

| Title element | Across | Down |
| --- | --- | --- |
| Name | 0.209 to 0.791 | 0.264 to 0.414 |
| Prompt (its plate) | 0.378 to 0.622 | 0.633 to 0.722 |

**The closing screen** (`src/ui/ending.rs`) takes the title's shape, so that the game ends as it began, on the picture faded to black: the two sentences in the pale text, one row each, and "Press Enter" at the title prompt's height, on the same plate under the cursor. No colour is new and the HUD is not drawn. Its boxes, at 1280 x 720 and scaled whole:

| Closing screen element | Across | Down |
| --- | --- | --- |
| First line | 0.109 to 0.891 | 0.364 to 0.431 |
| Second line | 0.109 to 0.891 | 0.442 to 0.508 |
| Ending prompt (its plate) | 0.378 to 0.622 | 0.633 to 0.722 |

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
| forest-clearing | bank | 0.76 0.36 0.88 0.48 | `#404545` |
| forest-clearing | far mist | 0.39 0.01 0.45 0.10 | `#60696f` |
| ravine-monster | wall | 0.55 0.12 0.75 0.30 | `#151916` |
| ravine-monster | floor left | 0.02 0.55 0.35 0.75 | `#222319` |
| ravine-monster | floor bottom | 0.30 0.80 0.70 0.88 | `#191a10` |

`item-get` is looked at beside `06-item-get.png` for the feel, a comparison and not a match, and measured by no number against it: the place, the size, the tip and the light of the item are the game's own, with the reasons that `docs/design/gameplay.md` gives (Taking an item).
