# Target look

The look to aim for: ten screenshots of the PlayStation 2 game King's Field IV: The Ancient City, supplied by the user. Nine (02 to 10) come from a walkthrough video, part 1, up to about 5:40, which is the start of the game; picture 01 is not from that video and shows another part of the game. They are kept to compare the game's own screenshots side by side, and stay the property of their owner. The game takes the feel, the atmosphere and the art direction, not the content or the objects as they are drawn (`docs/decisions.md` D4): no name, creature, item or picture of the original is reused (`docs/design/gameplay.md`).

All ten pictures are in the open air. The original also has caves and dungeons, but none is pictured, so this document says nothing about how an interior looks, and the whole game is dark and grim, with a few places that are less dark.

The numbers below were measured on the pictures (mean colour of 13 x 13 pixel patches, mean luminance of the frame on a 0 to 255 scale), not guessed. Some of pictures 02 to 10 show the video player's bar and the video's title: ignore them.

## The pictures

| File | Shows | Take from it |
| --- | --- | --- |
| `01-forest-mist.png` | A misty forest from another part of the game, one of the less dark places, pillar-boxed. | The whole outdoor look: fog, ground, trees, motes, a stone statue and the HUD. |
| `02-ravine-torches.png` | The dark open ravine where the game starts: a stone doorway at the foot of the cliff with two torches and steps up to it, a red-brown patch of ground, a storm-cloud sky. | The dark outdoor mood and the torch light. |
| `03-dialogue-start.png`, `04-dialogue-line.png` | A man sits on a rock in the ravine; the scene is dimmed; white text types in at the lower left. | The feel of a conversation (a dimmed scene, typed text), not its layout. |
| `05-item-by-cliff.png` | The item the man gives you (a club) rests against the cliff wall near him; the dark rock fills the frame. | Where an item lies: in the world, against a wall or a rock. |
| `06-item-get.png` | After the action key is pressed on the item, it floats to the centre of the screen and turns slowly. | The feel of the "you got an item" cue (the item floats into view and turns), not its layout. |
| `07-equipment-weapon.png`, `08-equipment-legs.png` | The equipment screen: a slot, the item turning large in a black panel, a mannequin with the worn items, the load. | What the equipment screen holds (a slot, the item turning, the worn items, the load), not its layout. |
| `09-ravine-monster.png` | A plant-like monster in the dark ravine (stone ground, cliff walls), almost black. | How dark an open area and a creature are. |
| `10-first-person-fight.png` | A swing in first person: the monster's big leaves in front, the weapon at the right, nearly dark. | The view while fighting. |

## What makes the look

- **Dark and muted.** The forest frame has a mean luminance of 66 and a mean saturation of 0.20; the ravine at the start 31 and 0.27; the ravine with the monster 26 and 0.29; a dimmed conversation 15. Only light sources are bright: a torch flame (`#d3a260`), the orb (`#be5525`), a mote (`#8f928f`).
- **Forest palette.** Fog and far hills `#4f5658` and `#474a4e`, a pale blue-grey sky patch `#647484`, distant trunks `#5f6366`, the weeping tree's leaves `#555347` to `#49463a` (olive grey, not gold), moss slopes `#4b4f4c` to `#525850` (grey green), lit ground `#3d3a36`, shadowed ground `#221e0f`, a near trunk `#19150c`, the stone statue `#565b64` (blue grey). The frame is lighter at the top (`#53544f`) and darker at the bottom (`#2d2819`).
- **Ravine palette.** Storm clouds `#444442`, cliffs `#161712`, a red-brown ground patch `#351b0c`, cliff walls `#11130d` to `#101511`, stone ground `#24251b`, steps `#2c2e2e`. A frame is nearly black outside the torches' reach.
- **Fog.** In the forest the fog colour equals the sky at the horizon: hills 60 to 100 m away are the fog colour with faint tone changes, and trunks fade out above and behind. In the ravine distance fades to near black, not to grey: far cliffs and the path sink into the dark.
- **Shapes.** Low polygon counts and large forms: broad rolling hills, steep cliff faces, straight tapered trunks, boxy ruins and statues; silhouettes show their facets, surfaces are smooth.
- **Textures.** Filtered, never sharp, with wide patches of moss and stains, and on the ground and the cliffs a fine grain over them: streaks and facets of rock, matted dirt, flecks of lichen, small leaves (details 4 to 16 pixels wide at 1080 lines vary by 4 to 7 % of the brightness); they repeat, and fog, shade and large patches hide it. No bump or normal detail.
- **Light.** Shading is painted into the surfaces: wide soft dark bands across the ground, darker crevices and tree feet. Torches add warm light near them. No real-time shadows, no bloom.
- **Particles.** Soft round white motes (3 to 6 pixels at 1080p, with a faint halo) drift slowly in the forest at many distances; flames are glowing sprites.
- **Sky.** A plain cloud dome that turns the fog colour at the horizon: pale and cool in the forest, dark grey-brown storm clouds in the ravine.
- **HUD.** At the top left, about 34 % of the width and 19 % of the height at 1080p: a round metal frame (`#2d2724`) with a blue-violet arc around it, open on its right side, holding a fire orb (`#be5525` at its centre, dark with only an ember at its foot in `02`), and to its right in a metal bracket two long bars, a red one above a blue one, then a small bar under them with a black bead at its left end. The orb is health and fills from the bottom, the arc is magic points, the red bar is the swing (stamina) bar, the blue bar the spell (action) bar and the small bar the breath under water; the bars fill from the left (`king-s-field-iv.md`). The bars are dark and muted: filled red `#501f09`, filled blue `#27384c`, a drained part `#3d2020` to `#352122` (the same dull maroon grey for both); the `color-pairs` script scores filled red against drained 11.0 and filled blue against drained 18.0, both fine. The HUD stays in a conversation; the equipment screen replaces the view and shows none. The boxes are in Layout boxes below.
- **Conversation.** The 3D scene is dimmed to about a quarter of its brightness. White text with a soft shadow types in letter by letter at the lower left, one sentence per line, in a wide serif face: the line in `04` starts 9.6 % from the left and its top is 55 % down, and about 38 characters span 68 % of the width.
- **Picking up.** An item lies in the world against a wall or a rock (`05`). The action key next to it makes it float to the centre of the view, where it turns slowly (`06`): the cue for "you got an item".
- **Equipment screen.** A dark brown-grey background (about `#1f1d17`) over the dimmed scene. A title in cool white with a blue streak under it; at the left a black panel holding the item turning large, triangles up and down for the slot and left and right for the item, a round "E" badge on the worn one and the item's name under it; at the right a black panel in a scratchy blue-white frame with a grey mannequin that shows what is worn and, at its lower right, the load as `4.4 / 20.9`; button prompts along the bottom.

## Layout boxes

Boxes as fractions of the picture's width (x) and height (y), measured on `09` for the HUD, on `07` and `08` for the equipment screen and on `04` for the conversation (by eye on the picture, then checked by finding the bright or dark pixels of each element). Ignore the video player's title and bar. `01` is 4:3 inside black bars; its HUD fits the same boxes when they are taken of its content. The HUD's boxes are the HUD's layout, which its tests read. The equipment screen's and the conversation's are measured on the original for reference only: the game's own layouts for those screens are designed for it (`docs/decisions.md` D4), and are not these.

| HUD element | x | y |
| --- | --- | --- |
| Whole HUD | 0.032 to 0.372 | 0.042 to 0.229 |
| Ring: metal frame and arc | 0.032 to 0.177 | 0.042 to 0.229 |
| Orb | 0.068 to 0.142 | 0.072 to 0.181 |
| Bars, the red one above the blue one | 0.162 to 0.363 | 0.074 to 0.127 |
| Small bar | 0.198 to 0.291 | 0.141 to 0.154 |
| Bead | 0.172 to 0.189 | 0.144 to 0.172 |

| Equipment screen element | x | y |
| --- | --- | --- |
| Title "Equipment" | 0.137 to 0.326 | 0.051 to 0.116 |
| Slot name strip, its text centred | 0.060 to 0.365 | 0.162 to 0.223 |
| Item panel, black | 0.062 to 0.448 | 0.217 to 0.777 |
| Item name strip, its text centred | 0.060 to 0.448 | 0.768 to 0.853 |
| Slot triangles: up, down | 0.021 to 0.047 | 0.261 to 0.294, 0.697 to 0.729 |
| Item triangles: left, right | 0.020 to 0.042, 0.457 to 0.480 | 0.793 to 0.831 |
| "E" badge | 0.094 to 0.141 | 0.665 to 0.733 |
| Mannequin panel with its frame | 0.494 to 0.976 | 0.065 to 0.829 |
| Mannequin figure | 0.655 to 0.835 | 0.190 to 0.735 |
| Load text | 0.739 to 0.923 | 0.758 to 0.788 |
| Button prompts row | 0.182 to 0.910 | 0.899 to 0.949 |

| Conversation element | x | y |
| --- | --- | --- |
| Text row, about 38 characters | 0.096 to 0.779 | 0.547 to 0.583 |
