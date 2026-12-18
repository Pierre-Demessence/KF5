# Rendering

How a frame is drawn. The code is in `src/render/`; the window is `src/app.rs`, the HUD and the text it draws are in `src/ui/` and the picture written to a file is `src/headless.rs`.

The 3D view is drawn small, into a picture of 540 lines that has the window's shape, and enlarged to fill the window with smooth filtering (D3). The HUD, the screens and the text are a second image that the CPU draws at 720 lines and the GPU lays over the enlarged picture, so the world is soft and the interface stays crisp. Two numbers grade the picture on its way to the screen: a tint (the flashes), a fade to black and a dim.

## The frame

`Renderer::render` (`src/render/mod.rs`) records four steps, in this order, into one command buffer:

1. **The picture**: one render pass that draws the view into the picture's colour and depth images (`targets.rs`), clearing both (the colour to black, which the sky covers, and the depth to 1). It draws the sky (`sky.rs`), then the world (`world.rs`: the ground, the solid objects, the gate's slab and the cut-outs) and then the creatures (`creatures.rs`: each monster of the frame as its parts, and each item lying in the world as one mesh, lit by an ambient light lifted to a floor) and then the sprites (`sprites.rs`: motes, flames and sparks). The creatures go between the world and the sprites, since a sprite writes no depth and must come after everything solid that it can stand behind.
2. **The view-model** (`viewmodel.rs`): a second render pass into the same picture, which keeps the colour and clears the depth, so what is held before the eye is never cut by a wall however near one is: the weapon in the player's hand, or the item of a pickup cue (one at a time). It has a projection of its own with near and far planes that cover an arm's length and the held item's distance (0.05 and 8 m) and a copy of the globals uniform to carry it (`Bindings::another`), since every write of a frame lands before the frame's commands run. The weapon's meshes are in the camera's frame; the pass places each with the camera's own matrix, so the lights near the player light it and the fog is the air's, which shows nothing at an arm's length. A frame with neither a weapon nor a cue draws nothing in this pass, and its depth image is not stored.
3. **Present** (`present.rs`, `shaders/present.wgsl`): one triangle covers the target, and each target pixel reads the picture with a bilinear filter whose edges clamp, so the picture fills the target at any scale with no hard blocks. The shader mixes the colour toward the tint (the hurt and touch flashes), then multiplies it by the fade and the dim. This pass replaces what the target holds: it clears it first and does not blend.
4. **Overlay** (`overlay.rs`, the same shader): the stored overlay image (the HUD and the text), blended over what the present pass wrote.

```mermaid
flowchart LR
    Scene[Scene: level, meshes, mip chains] -->|Renderer::new: one upload| GPU[buffers + texture array]
    Camera --> Globals[globals uniform: matrix, air, lights]
    Globals --> Sky[sky draw]
    Globals --> World[world draws: ground, objects, cut-outs]
    Globals --> Creatures[creature draws: each monster's parts, each lying item]
    Globals --> Sprites[sprite draws: motes, flames, sparks]
    GPU --> World
    GPU --> Creatures
    GPU --> Sprites
    Sky --> Picture[picture: colour + depth]
    World --> Picture
    Creatures --> Picture
    World -->|depth, read only| Sprites
    Sprites --> Picture
    Picture --> ViewModel[view-model pass: depth cleared, the weapon or the cue's item]
    ViewModel --> Picture
    Picture --> Present[present pass: enlarge, tint, fade, dim]
    Present --> Target[target: window or image]
    Canvas[Canvas: CPU image] -->|set_overlay: one upload per change| Texture[overlay texture]
    Texture --> Over[overlay pass: blend over]
    Over --> Target
```

A `Frame` says what one frame shows: the camera, the picture's lines, the seconds of the play clock (which the lights flicker, the clouds drift and the motes and sparks move by), the fade and the dim, the two flashes (`hurt` and `touch`, each from 0 to 1) and the `actors` (`Actors`: the creatures to draw, each a `CreatureDraw` with its species, place, yaw, act and the progress of the act; the items lying in the world, each an `ItemDraw` with its shape, the ground point it lies at, its yaw and whether it leans; the weapon in hand, a `WeaponDraw` with its kind and its pose in the camera's frame; and the item of the pickup cue, a `CueDraw` with the item as it lay, how far it has floated and how far it has turned). A frame with no actors and no flash is the frame of the world alone, to the bit. `src/actors.rs` makes a frame from the game (`frame_of`): it maps each monster's phase to an act of its rig, takes the progress from `MonsterView::progress`, lists the items that `Game::items_in_world` says still lie, places the weapon by the swing's pose, takes the cue's item and its progress from `Game::item_cue` (and leaves the weapon out while a cue lasts) and the flashes and the fade from the game.

A creature stands as a rig of parts (`art::creatures`), each part's mesh uploaded once in its rest pose. A frame draws each part with the model matrix `placement * pose[part]`, where the placement is the creature's place and yaw (its frame faces -z, so the matrix is the one of `Mesh::rotate_yaw`) and the pose is the rig's for the act and its progress. The matrices lie in one buffer, a slot of 256 bytes for each part drawn (a dynamic offset: the least wgpu's default limits allow), up to 256 parts a frame; the world's shader draws them (`vs_object` and `fs_object`), so a creature is lit and fogged as a trunk is, and the view-model shares the pipeline (`PartsPipeline`).

An item that lies in the world is one mesh of `art::items`. `Scene::items` holds the six in the order of `ItemShape::ALL`, made without a GPU; the creature pass uploads them with the rig's parts and the view-model pass uploads them with the weapons. A frame draws each lying item with the matrix `ItemShape::model(position, yaw, leaning)` in the same buffer of matrices as the creatures' parts, after them, so the parts and the items share the 256 slots of a frame and an item is lit and fogged as a creature is. `Game::items_in_world` lists the items that still lie: one that is taken, or in the cue, is not drawn where it lay. The level's items are drawn in the window and in the views that are moments of the game (below); the views that are a camera and nothing moving draw none.

The monsters are lit by the air's own ambient light; the items are drawn with a copy of the frame's globals of their own (a second `Bindings`, since every write of a frame lands before the frame's commands run) whose `ambient` is the air's lifted to at least 1.3 in each channel (`LYING_AMBIENT`, `lying_ambient` in `creatures.rs`; no shader changed). The ravine's 0.80, 0.83, 0.80 becomes 1.3 in each channel and the forest's 1.30, 1.34, 1.30 is as it is. A small dark thing on the dark ravine's floor needs it to be seen to be there: the Rusted Hatchet seen from 1.7 m is 1.03 times the brightness of the ground round it in the air's own light and 1.5 to 1.6 times in the lifted one, which is how the forest's items stand to the ground there (1.4 to 1.7); `tests/views.rs` holds the ratio of the hatchet, a ravine herb and the forest's maul between 1.3 and 2, with no pixel at full white.

**The pickup cue** (`cue.rs`, drawn by `viewmodel.rs`). While the game holds a cue, `src/actors.rs` puts its item in `Actors::cue` and takes the weapon out of `Actors::weapon`, so one thing is held at a time. The view-model pass draws the item over a cleared depth with `cue_model`, a pure function whose numbers the tests of `cue.rs` read:

- *Held.* The item is the picture's one subject, so it is held large and centred: the middle of its box is straight ahead of the eye and 4 % of the picture's height above the picture's middle (`HELD_RISE`; the room under it is for the item's name, which the overlay draws: *Name*, below). The distance (`held_distance`, which takes the window's aspect) is the greater of two: where the item's longest side (`ItemShape::longest_side`) covers 45 % of the picture's height (`HELD_SHARE`), and where the widest the item reaches sideways as it turns, the diagonal of its box seen from above (`ItemShape::footprint_diagonal`), covers 90 % of the picture's width (`HELD_WIDTH_SHARE`), within 0.45 and 3.5 m. At 16 to 9 and wider the height decides alone, so the size is the same at every such window (the vertical angle of view is 65 degrees at every shape): the hatchet is held at 1.33 m, the coat at 1.36 m, the maul at 2.28 m, the cap at 0.47 m, the boots at 0.61 m and the herb at 0.56 m. The width decides only for the four things that lie flat, in a window narrower than 0.58 (the coat) to 0.69 (the herb): at 450 by 1000 the coat is held at 1.76 m and the boots at 0.87 m. Down to an aspect of 0.3 (300 by 1000) every item stays inside the picture's width through its whole turn (a test of `cue.rs` and one of `tests/views.rs`). The far limit is as far as the fog's start (4 m) and the view-model's planes (0.05 and 8 m) allow, since the coat's farthest corner is 0.47 m from its middle; narrower than 0.3 the weapons, which only the height sizes, and the coat, which the limit holds from an aspect of 0.227 down, leave the picture's sides for part of the turn, and nothing else breaks. The item is tipped 15 degrees toward the viewer and leans 14 degrees to the left (`HELD_TIP`, `HELD_LEAN`): the tip and the lean show a second face, so that a flat blade reads as a solid, and the lean gives it a held look. It turns about its own vertical axis through the middle of its box, at the rate of `CueView::progress`. The cap, the coat, the boots and the herb, whose longest side is their depth, start with their front to the right, so that it lies across the picture and the turn brings it round. The numbers were set with the picture beside `06-item-get.png` for the feel, a comparison and not a match: the layout is this game's own (`docs/decisions.md` D4).
- *Floating.* The middle of the box goes in a straight line from where the item lay to where it is held, and its orientation turns from the lying one to the held one by the shortest arc, both along a smoothstep of the cue's `float`, so at 0 the matrix is the lying item's own. The light follows the same curve (next), so the hand-over from the world's picture to the view-model's shows no jump of place or of light.
- *Light.* The world's: the fog and the nearest eight lights, and an ambient light that eases with the float (`cue_ambient`, in the view-model's copy of the globals' `ambient` field, so no shader changed): from the lying item's own (`lying_ambient`) at float 0 to at least 1.7 in each channel (`CUE_AMBIENT`) at float 1, along the smoothstep of the pose, never under the air's own. At the hand-over the item is lit as it lay (a test of `tests/views.rs` compares its brightness drawn lying and as the cue at float 0, and the rise after it, in the ravine and in the forest) and rises to a light made for the picture's subject: the ravine's air (0.80, 0.83, 0.80) is too dark for it, so it ends at 1.7 where it began at 1.3, and the forest's (1.30, 1.34, 1.30) rises by a third.
- *Name.* The item's name is not drawn by this pass but by the overlay (`ui::cue`, The overlay below): it stands under the held item, centred, from the end of the float to the end of the cue. The room for it is what the item leaves of the picture under it: in every window shape from 2.4 to 0.3 wide for each high and at every turn of 5 degrees, the lowest point of every item stays above the line 0.77 of the picture's height down from its top (the boots, at their lowest turn, reach 0.763) and the name starts at 0.80 (`ui::cue::NAME_TOP`); a test of `cue.rs` keeps the two 0.03 apart at least.
- *End.* The item is not dimmed and has no exit animation; when the cue ends it is gone from the view, and the weapon in hand comes back.

The target is a view of the format `Renderer::new` was made for: the window's swap chain (`surface.rs` picks `Bgra8Unorm` or `Rgba8Unorm`, else another format without an sRGB step), or the `Rgba8Unorm` image that `--screenshot` and the tests read back (`offscreen.rs`). The window draws a frame as fast as the V-Sync setting allows, into the frame its swap chain hands out, so a resize makes a new picture on the next frame; a zero-size window, an occluded one and a lost or outdated surface skip the frame. The title shows the picture's lines, the V-Sync state and the frame rate, then what the game is doing: `KF5 | 540 lines | V-Sync on | 60 FPS (16.7 ms)`, followed by `| paused` or `| click to look` when the game is not playing or plays with the mouse free (see the next section).

## The window's loop

The window (`src/app.rs`) plays the game and draws it. The game moves in fixed steps of 1/60 s (`game::tuning::STEP`) however fast the frames come, so a fast display and a slow one play the same game, and the picture is drawn between the last two steps. Each frame does this, in order:

1. **The mouse turns the view.** The window gathers the raw movement of the mouse (`DeviceEvent::MouseMotion`: counts, not the cursor's place, which stops at the window's edge); the frame turns it into a yaw and a pitch with `game::mouse_look` and gives them to `Game::look`. A frame that makes no step still turns the view.
2. **The steps.** `Stepper` turns the frame's time into steps. The time is held between 0 and 0.25 s, so a stall does not make the game jump, and at most 5 steps run in a frame. The time left carries to the next frame, held to 0.25 s as well: a machine that cannot keep up plays slowly and never runs a burst of steps later. Each step is given `game::Input`: the actions whose keys are down and the ones pressed since the previous step, so a press reaches one step only.
3. **The camera** is `Game::pose(alpha)`: the view `alpha` of the way from the step before the last to the last, `alpha` being the share of a step the frame has gone past.
4. **The overlay's image** is made again only when what it shows changed (`OverlayState`: the HUD's state, which is the health and the swing bar with the other three parts drained, and the item cue's name when it shows one) or the overlay's size did, and is then given to `Renderer::set_overlay`, which uploads it. `HudState` holds each value to a multiple of 1/512, so two states that draw the same pixels are equal and a bar that moves half a pixel a step costs no upload; a name is made again and uploaded once when it appears and once when it goes, and not at all between. A new size makes a new `Hud`, which paints its metal and its fire again (about 0.15 s in a dev build).
5. **The draw**, with the play clock's seconds and a dim of 1, or of 0.45 (`PAUSE_DIM`) when the game is not playing.

`Session` holds what the player and the window decide: the keys down, the presses waiting for a step, the focus, the pause, whether the mouse is grabbed, the movement gathered and the play clock. The game is *playing* when the window has the focus and is not paused; Esc toggles the pause. Only a playing game takes steps, counts the mouse and advances the play clock, so a game that is not playing stands still (`docs/design/gameplay.md`, Controls). A window that opens without the focus, an off-screen one included, does not play until it has it. The title ends with `| paused` while the game is not playing and with `| click to look` while it plays with the mouse free.

A left click on a window with the focus grabs the mouse (`Confined`, or `Locked` where the platform has no `Confined`) and hides the cursor; the click is not an attack, and it resumes a game that Esc paused. A pause or a loss of the focus frees it. A grab that fails is a warning in the log and never an error: the mouse is read raw, so the view still turns.

`Stepper`, `Session`, `Play` (one frame of the game), `OverlayCache` and `Bench` hold no window or GPU type, so the tests run them directly; `Running` joins them to the window and the renderer.

`--bench SECONDS` runs the same window on a clock of its own. It ignores the keyboard, the mouse and the focus, never grabs the mouse, opens without taking the focus and turns the player once round in SECONDS with `Game::look`. It plays the real game: the weapon in hand (the start's own or the one `--weapon` gives) is drawn at rest and the worms are drawn asleep (none is within 7 m of any `--start`, and the player stands still), so a run with a weapon draws every pass and no monster wakes or hurts the player. At `ravine` and `stranger` without `--weapon` nothing is in hand and the view-model pass draws nothing. After a second of warm-up from the first presented frame it counts the passes of the loop for SECONDS, prints one line and exits 0: `bench: <start>, <W>x<H>, V-Sync <on or off>, <lines> lines: ready in <s> s; <n> frames in <s> s = <fps> FPS (slowest frame <ms> ms)`. What stands before the colon is the options given. A window that presents no frame ends the run with an error and exit code 1. `ready` is the time from the start of the program to the first presented frame, which every window run logs at `info` as `ready in 1.62 s`.

## The scene

`Scene::build(seed)` (`scene.rs`) makes everything a frame draws from, without a GPU: the `World` (`docs/technical/world.md`), its `LevelMeshes` (`docs/technical/meshes.md`) the mip chain of each of the 19 textures (`art::mips`, painted one texture to a thread while the level is built) and the chain of each of the 3 sprites (`glow_chain`, which never scales the alpha). It takes about a second in a dev build. `Renderer::new(gpu, target_format, &scene)` uploads the meshes and the textures and keeps what the frames need of the rest (the path for the air, the lights), so the scene need not outlive it. The window builds the scene on a thread of its own while the window and the device open; `--screenshot` builds it after the device opens, so a machine with no GPU fails at once; the tests build one and share it.

## The textures on the GPU

`TextureArray` (`texture_array.rs`) is one 2D array texture, `Rgba8Unorm` with no sRGB step (D3), 256 x 256 with one layer per `TextureId` in layer order (the order of `docs/design/look.md`) and the nine mip levels from 256 down to 1 x 1, uploaded layer by layer. The one sampler repeats the texture and filters linearly between texels, between levels and, at 16 times, along a surface seen at a slant, which the ground is from 1.6 m up. The tests read every layer and level back and compare it with what was painted.

## What every draw reads once a frame

Group 0 of every draw of the picture (`bindings.rs`, declared by `shaders/common.wgsl`) holds the uniform `Globals`, the texture array and its sampler. `Environment` (`globals.rs`) works the uniform out on the CPU each frame, so the tests read it without a GPU:

- `view_proj`: world to clip space, from the camera and the window's aspect ratio.
- `sky_basis`: the columns that turn a point of the picture into the direction of its ray (the camera's right and up scaled by the half-width and half-height of the view, and its forward), since WGSL has no matrix inverse.
- `eye` and `time`.
- The air of the place the eye is in (`world::atmosphere`, by the path's nearest point to the eye, blended over the pass): the fog's colour, start and end distance, the sky's zenith colour, the ambient light, how much of the pale clouds against the storm clouds the sky shows, how high up the sky reaches its zenith colour (`sky_ease`) and how much of the clouds' texture shows (`cloud_contrast`).
- `ground_scales`: for each of the six ground layers, how many times its texture repeats in one unit of the ground's uv, `8 m / tile_metres` from `art::terrain`.
- `lights`: the 8 lights nearest the eye (`Lights::nearest`), each with its place, reach, colour and `strength`, the colour's multiplier at this moment. A slot with no light is black. A light's strength is `max(0, 1 + flicker * (0.6 sin(17 t + p) + 0.4 sin(4.3 t + 2 p + 1.3)))`, `p` being the light's number in the level's list times the golden angle (2.4 radians), so two lights never flicker together and a light flickers the same whichever others are near.

## The sky

One triangle that covers the picture, drawn first with no depth (`sky.rs`, `shaders/sky.wgsl`). Each pixel's ray comes from `sky_basis`. At and below the horizon the colour is exactly the fog's, so a far hill that the fog swallowed has no edge against it; above, it eases to the zenith's colour over the first `sky_ease` of the ray's height (0.35 in the forest, about 20 degrees, so the sky is pale low down as in the references; 0.6 in the ravine, so the sky stays near the fog's dark colour up the cliffs), with clouds on top. The clouds are the storm and the pale cloud texture on a plane overhead, the ray's horizontal run over its height, minus the texture's average colour (its smallest mip level) so that the sky's average stays the zenith's, mixed by `cloud_mix`, scaled by `cloud_contrast` and faded in from the horizon; they drift slowly with `time`.

## The world

The level's meshes are two buffers, a vertex buffer and an index buffer, written once while mapped (26 MB at seed 1): each chunk's ground, solid objects and cut-outs in turn, then the gate's slab. A mesh's indices count from its first vertex, so each draw adds the mesh's place in the buffer as its base vertex. A frame keeps the chunks whose box meets the camera's view volume (`frustum.rs`: the six planes of the matrix against the chunk's `Aabb`), and draws, with back faces culled and depth tested and written:

1. the ground of each chunk, `vs_ground` and `fs_ground`;
2. the solid objects of each chunk and the gate's slab, `vs_object` and `fs_object`;
3. the cut-outs of each chunk, `fs_cutout`: the same shader, which throws a texel away when its alpha is under one half. It needs no blending and no sorting. It comes last to spare the solid objects the alpha test.

Group 1 holds the model matrix: the identity for the chunks, whose meshes are in the world's frame, and the slab's own, which will sink when the gate opens.

On the ground the three vertices of a triangle name different layers, which cannot be interpolated, so each vertex turns its layers and weights into weights over the six ground layers and the rasteriser interpolates those; the fragment samples all six at the ground's planar uv scaled per layer and adds them by weight. On an object the layers are the same at all three vertices and pass through flat, and only the weights vary (a rock mixes two). The baked tint carries the shading. Two ground layers, the cliff rock and the moss rock, also cover walls, where the ground's flat uv would stretch the texture into streaks; their texels are sampled on the three planes a wall can lie in (the ground's own, and the two vertical ones by the world's x and z) and blended by the vertex's normal to the fourth power, so a wall shows the plane it faces. The other layers are sampled on the flat uv alone.

## Sprites

Motes, flames and sparks are small quads drawn after the world (`sprites.rs`, `shaders/sprites.wgsl`) with the world's depth tested and never written, so a trunk hides what stands behind it and no sprite hides another. `Emitters::batch` works out every sprite of a frame on the CPU from the eye and the play clock (a centre, a half-size, a tint and an opacity: 32 bytes), so a test reads them without a GPU. One instance buffer holds them, motes first, then flames, then sparks; each kind has a pipeline and a texture of its own (the three of `art::sprites`, whose mip chains `art::mips::glow_chain` makes without scaling the alpha), and one draw of four vertices with an instance for each sprite draws it.

- **Motes** are alpha-blended quads that face the camera. There are 56, in a box 32 m by 9 m by 32 m round the eye: each has a place of its own that the air carries along and that wraps round the box, so the player is always among them. They fade at the box's edge, come in one by one as the air's `mote_density` rises (the ravine has none) and thin out to none as the eye rises from 30 m to 50 m, where a player on foot never is.
- **Flames** are added to the picture. There is one for each light that has a `flame_height`, as an upright quad that turns about the vertical only, so its tip points up whatever the pitch; its size follows the light's flicker, by 0.6 of it. Round each stands a halo: one more quad of the spark's texture, in the light's colour, whose edge is 3.4 flame heights from its centre.
- **Sparks** are added too: three above each flame, each rising three flame heights over a life of 1.1 to 2.4 s while it fades and shrinks, then starting again at the tip.

The fog swallows a sprite as it does the world behind it: the vertex shader multiplies its opacity by one minus the fog at its distance. A flame and its sparks are drawn within 80 m of the eye. `tests/views.rs` checks that a torch is drawn as a bright warm flame that moves, that the forest's motes move and the ravine has none.

## Light and fog

All colour is in display values; nothing converts to or from sRGB (D3). A surface's colour is

```text
fog( texture * (ambient * tint + sum over the lights of colour * (1 - d / reach)^2 * strength) )
```

where `tint` is the vertex's baked light, `d` the distance to the light, the sum is over the 8 nearest lights (a light behind a wall still lights what is in reach: there are no shadows), and the fog is `lit * (1 - f) + haze * f`, with `f` the smoothstep of the straight-line distance from the eye between the fog's start and end, and `haze` the colour of the sky in the surface's own direction without its clouds: the fog's colour at and below the horizon, easing to the zenith's above it (`haze` in `common.wgsl`: the sky without its clouds). A far trunk that reaches above the horizon thus melts into the sky behind it and not into a band of fog colour. The fog is exactly 1 at its end, so a surface that far or farther is the haze to the last bit (the fog's colour at and below the horizon), and the terrain reaches beyond that from every walkable point, so no edge shows (AC6). `tests/views.rs` draws the level from 200 m up, looking level and 20 degrees down, and finds everything below the horizon the fog's colour to within a level, with no line where it meets the sky.

## The views

Six named views of the level (`src/world/views.rs`, `docs/technical/world.md`) are what `--screenshot --view NAME` draws: `ravine-start`, `item-get`, `ravine-monster`, `ravine-fight`, `forest-clearing` and `forest-gate`. The window does not use them: it starts the player at a place of `--start` (`docs/design/gameplay.md`, Moving) and draws from the player's eye. A view is a camera, and three of them also show the game: `ravine-monster`, `ravine-fight` and `item-get` are moments of the real game, run without a window by `src/script.rs` (the player is placed by `Game::placed` at the view's spot, the game steps at 1/60 s with a fixed script of keys, and the frame is `actors::frame_of` of the state it reaches). In `ravine-monster` the first worm wakes as the player comes within 7 m and is left to rise: 110 steps later it stands alert and faces the player, with no weapon in hand unless `--weapon` is given. In `ravine-fight` the player stands 3.3 m from it with the weapon of `--weapon` (the hatchet by default), presses the attack after 30 steps and the picture is cut halfway through the swing's active part: the weapon is across the view and the worm, outside its strike, turns its mouth to the player. In `item-get` the player stands 1.7 m before the Rusted Hatchet, which leans on the foot of the cliff, with nothing in hand and looking 10 degrees down at it, presses the action key and the picture is cut 72 steps (1.2 s) into the cue: the hatchet has floated into view and turned for half a second, the six other items lie where the level puts them (out of sight) and `--weapon` is ignored, since the hatchet is what the player takes there and a hatchet in hand would leave nothing to take. The other three views are a camera and nothing moving; they draw no item lying in the world, and the weapon (at rest, low at the right) only when `--weapon` is given. `--time` sets the play clock and `--yaw DEG` points the camera along a compass direction (0 north, clockwise) in place of the view's own; `item-get` takes no `--yaw`, since the player must face the hatchet to take it, so the option with that view is a usage error (exit 2, with a message that says so). `tests/views.rs` draws `ravine-start`, `forest-clearing` and `ravine-monster` (with its worm) at 1920 x 1080 and compares their brightness, their colour and nine patches with the reference pictures they are framed on (`docs/design/look.md`, Pictures).

## The picture rule

The picture has L lines (`--lines`, 540 by default) and the window's shape (`targets.rs`, `PictureSize::new`): for a window of W by H pixels it is L high and round(L x W / H) wide, so its shape is the window's to within half a column. A side of 0 counts as 1, and each side is between 1 and 8192 pixels (`MAX_SIZE`, wgpu's limit for a texture).

| Window | Picture (540 lines) | Overlay (720 lines) |
| --- | --- | --- |
| 1280 x 720 | 960 x 540 | 1280 x 720 |
| 1920 x 1080 | 960 x 540 | 1280 x 720 |
| 1024 x 768 | 720 x 540 | 960 x 720 |
| 2560 x 1080 | 1280 x 540 | 1707 x 720 |
| 360 x 800 | 243 x 540 | 324 x 720 |

The picture is made again when its size changes. A wider window shows more to the sides, never more up and down.

The camera (`camera.rs`) has an eye in metres (x east, y up, z south), a yaw (0 looks north and grows clockwise) and a pitch (0 is level, positive looks up). The vertical angle of view is 65 degrees at every window shape, the near plane 0.05 m and the far plane 300 m; the projection is right-handed with depth 0 to 1 (`glam::camera::rh::proj::directx`). It takes the window's aspect ratio, not the picture's, so the rounding of the picture's width does not stretch the enlarged picture.

## The overlay

The HUD, the screens and the text are drawn on the CPU with `Canvas`, `Rect` and `Colour` (`src/pixels.rs`) into an `OverlayImage`: non-premultiplied RGBA bytes, row by row, top row first, sized by the picture rule at `OVERLAY_LINES` (720) lines. At 1280 x 720 one canvas pixel is one window pixel; at other sizes the image is stretched over the whole target with the same linear filter as the picture, so it scales with the window's height and keeps its corners.

`Renderer::set_overlay` stores the image. It multiplies each colour by its alpha on the CPU, so the filter does not bleed the colour of transparent texels into an edge, and uploads the texture once (the texture is made again only when the image's size changes). `Renderer::render` draws the stored image every frame without uploading again, so an overlay that does not change costs no upload; the caller gives a new image only when what the overlay shows changes or the window's shape does. `set_overlay(None)` shows no overlay, and `overlay_uploads` counts the uploads, for the tests.

The overlay pass blends the premultiplied colour over the target (`One`, `OneMinusSrcAlpha`), keeps the target's alpha and loads the target instead of clearing it.

The HUD (`ui::hud`, `docs/design/look.md`, HUD) is the first thing drawn on it. `Hud::new(size)` paints once, for one overlay size, everything that never changes (the metal, the ring, the bracket and the fire's pattern) into an RGBA image of the HUD's box. `Hud::draw` lays that image on the canvas with `Canvas::draw_rgba`, one copy that goes over the canvas by each pixel's alpha, and mixes the cells of each live part (the orb, the two bars, the arc and the small bar) toward their full colour as far as the `HudState` reaches. `Canvas::pixel` reads a pixel back, for the tests. At 1280 x 720 the canvas outside the HUD's box stays transparent, so the picture there is the picture without the HUD, bit for bit; `--screenshot --hud` draws it over a view so that a picture of it can be compared with the references.

**Text** (`src/font.rs`, `ui::text`, `docs/design/look.md`, Text). The font is a grid of pixels, 5 across and 9 down (seven rows above the baseline and two below, for the tails): the capitals, the digits, the lower case and `. , : ; / ' ! ? ( ) -`, each by its table of rows, with a proportional advance (a glyph's ink and one pixel of gap). `ui::text::draw` puts a string on a `Canvas` at a position, a colour and a scale in canvas pixels for each font pixel (about 4 at 720 lines), each canvas pixel going over what is there by its alpha. It reads the grid at the pixel's middle with a bilinear filter, so the value is 0.5 along each edge of a lit pixel, and passes it through a smoothstep one canvas pixel wide about 0.5: an edge that follows the grid stays where it is and, at a whole scale at a whole position, is crisp, a corner is rounded, and a diagonal is a slant. Two lit pixels that touch only at a corner would meet at a point where the value is 0.5 and the diagonal would be a chain of beads, so between them the value is raised to a band half a pixel either side of their line; it meets the bilinear value on the border of the four pixels, which keeps the value continuous. The shadow is the same read 0.3 of a font pixel up and to the left, which lays it down and to the right of the glyphs, through a smoothstep three canvas pixels wide, in black at 0.7 of the text's alpha, drawn under the text. `size` gives the room a string takes (the height is the whole cell, the tails included), `line_height` the pitch of a wrapped text and `wrap` breaks a text at its spaces to a width, never inside a word (a word wider than the width stays whole on its line). The same arguments always draw the same bytes, pixels outside the canvas are dropped, and a scale under 0.01 (a glyph under a tenth of a canvas pixel high) draws nothing. The font's table is what a smooth outline font replaces (B9); the drawing stays.

**The item cue's name** (`ui::cue`). From the step in which the item has floated into view (`CueView::name`: 0.7 s after the press, the 42nd step) to the end of the cue, the overlay shows the item's name (`game::texts`, one string for each item) under it: pale (`#e6dcc3`, scored against every ground the picture shows there), at 4 canvas pixels for each font pixel at 720 lines, centred across the picture, the first line starting at 80 % of the height, broken at its spaces to 80 % of the width so that a narrow window shows two lines. A word is never broken, so every name is inside the picture's width down to a window as wide as the longest word of any name (`Wrapped`: 160 of the overlay's 720 lines, a window 0.22 times as wide as it is high, far narrower than the 16 to 9 window the game opens in), and a narrower one cuts that word at its sides. It has no fade: a fade would change the image, and upload it, at every frame, and the name is on for two seconds. A test of `cue.rs` keeps the held item above the name's first line in every window shape.

`OverlayState` (`ui::overlay`) says what the overlay shows: the HUD's state and the name, if any. `OverlayState::image` draws the HUD and the name over it, and with no name the image is the HUD's own, byte for byte. The window makes the image again only when the `OverlayState` or the overlay's size changed (see The window's loop; `OverlayCache` in `src/app.rs`), so the name costs two uploads, one when it appears and one when it goes. A game that is not playing draws the same overlay over the dimmed picture.

## Flashes, fade and dim

`Frame::hurt` and `Frame::touch` (each from 0 to 1, held to that range) are the red flash of a hit the player takes (0.2 s) and the soft pale blue flash of a waystone's touch (0.4 s). They tint the 3D picture in the present pass, not the overlay: `Grade` holds a tint colour and an amount, the shader mixes the picture toward the tint by that amount, then fades and dims it, so the HUD stays as it is while the world flushes. The red is `(0.60, 0.04, 0.03)` at most 0.45 of the mix and the blue `(0.55, 0.75, 0.95)` at most 0.28; both at once mix by their weights, with the larger amount. `src/actors.rs` takes the flashes' strength from the game's, and the fade from `Game::fade()` (0 clear to 1 black) as `1 - fade`.

`Frame::fade` (1 shows the picture, 0 turns it black) and `Frame::dim` (a brightness multiplier: 0.25 shows a quarter of the light) are each held between 0 and 1 and multiply the picture's colour, in every channel, in the present pass. They grade the picture only: the overlay is drawn after it and is never faded or dimmed. The window dims the picture of a game that is not playing (paused, or without the focus) to 0.45, which says that the game stands still without hiding it; a quarter is for the conversations.

## Colour is in display values

The picture, the textures, the overlay texture and the PNGs are `Rgba8Unorm`, and the window's surface takes a format without an sRGB step. Shaders and code write colours as the values the screen shows, and nothing converts them (D3).

## Uniform layouts

| Struct | Field | WGSL type | Offset | Bytes |
| --- | --- | --- | --- | --- |
| `Grade` (`present.rs`) | `fade` | `f32` | 0 | 4 |
| | `dim` | `f32` | 4 | 4 |
| | `tint_amount` | `f32` | 8 | 4 |
| | padding | `f32` | 12 | 4 |
| | `tint` | `vec3<f32>` | 16 | 12 |
| | padding | `f32` | 28 | 4 |
| `Globals` (`globals.rs`) | `view_proj` | `mat4x4<f32>` | 0 | 64 |
| | `sky_basis` | `mat3x3<f32>` | 64 | 48 |
| | `eye` | `vec3<f32>` | 112 | 12 |
| | `time` | `f32` | 124 | 4 |
| | `fog_colour` | `vec3<f32>` | 128 | 12 |
| | `fog_start` | `f32` | 140 | 4 |
| | `sky_zenith` | `vec3<f32>` | 144 | 12 |
| | `fog_end` | `f32` | 156 | 4 |
| | `ambient` | `vec3<f32>` | 160 | 12 |
| | `cloud_mix` | `f32` | 172 | 4 |
| | `sky_ease` | `f32` | 176 | 4 |
| | `cloud_contrast` | `f32` | 180 | 4 |
| | padding | `vec2<f32>` | 184 | 8 |
| | `ground_scales` | `array<vec4<f32>, 2>` | 192 | 32 |
| | `lights` | `array<Light, 8>` | 224 | 256 |
| `Light` (in `Globals`) | `position` | `vec3<f32>` | 0 | 12 |
| | `reach` | `f32` | 12 | 4 |
| | `colour` | `vec3<f32>` | 16 | 12 |
| | `strength` | `f32` | 28 | 4 |
| `Model` (`world.rs`) | `matrix` | `mat4x4<f32>` | 0 | 64 |

Each is `#[repr(C)]` (or a matrix) and mirrored by a struct in its shader. `Grade` is 32 bytes, `Light` 32, `Globals` 480 and `Model` 64. A sprite's instance (`Instance` in `sprites.rs`) is 32 bytes: a centre and a half-size, a tint and an opacity, as two `vec4`s. A unit test per struct computes the WGSL struct's size, and for `Globals` and `Light` each field's offset, from the shader's source (`layout.rs`) and compares them with the Rust struct, and each bind group layout names its struct's size as the minimum, so wgpu checks it too.

The world's vertex is `art::mesh::Vertex`, 52 bytes (`docs/technical/meshes.md`). The pipelines read the position, uv, tint, layers (as four unsigned integers) and weights (as four unit fractions) at locations 0 to 4 and the normal at 5, which only the ground reads. A test checks that the pipelines' formats and offsets are the ones the shader's `VertexInput` declares.

## Screenshots

`--screenshot F` draws one frame of a view into an offscreen image (`offscreen.rs`), reads it back and writes it as an 8-bit RGBA PNG without conversion (`headless.rs`). It needs a GPU and no window: the instance reads `WGPU_BACKEND`, and with no adapter the program exits 1 with `no GPU adapter found`. `--view`, `--time`, `--yaw`, `--weapon` and `--seed` choose the view, the play clock, the camera's direction, the weapon in hand and the level's scatter (`Shot`), and the same arguments always give the same file. `--hud` lays the overlay over the picture, made for the picture's own shape: the HUD at full health with a full red bar and, where the moment shows one, the item's name, which is `item-get` (`Shot::overlay`, `script::item_name`). `render_image` and `Offscreen` give the same pixels in memory, which the tests read; they write the pictures they draw under `target/shots/`.

## The device

`Gpu` (`gpu.rs`) holds the instance, the adapter, the device and the queue. The device's uncaptured-error and device-lost callbacks record the first error, which `take_error` hands out: the window ends with it at its next redraw and an offscreen read-back at its end, with exit code 1. `Gpu`'s `Drop` leaks the device, so it is never destroyed (see the invariants in `AGENTS.md`).
