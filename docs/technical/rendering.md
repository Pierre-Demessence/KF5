# Rendering

How a frame is drawn. The code is in `src/render/`; the window is `src/app.rs` and the picture written to a file is `src/headless.rs`.

The 3D view is drawn small, into a picture of 540 lines that has the window's shape, and enlarged to fill the window with smooth filtering (D3). The HUD, the screens and the text are a second image that the CPU draws at 720 lines and the GPU lays over the enlarged picture, so the world is soft and the interface stays crisp. Two numbers grade the picture on its way to the screen: a fade to black and a dim.

## The frame

`Renderer::render` (`src/render/mod.rs`) records three steps, in this order, into one command buffer:

1. **The picture**: the passes that draw the view into the picture's colour and depth images (`targets.rs`). The first pass clears both (the colour to the fog's colour, the depth to 1) and the later ones load them. The only pass today is the test scene (`test_scene.rs`): a lit block on a plane in distance fog, with its own small vertex type. It stands in for the world, which replaces it; the sky, the world, the creatures, the sprites and the view-model are the passes that go here, in that order.
2. **Present** (`present.rs`, `shaders/present.wgsl`): one triangle covers the target, and each target pixel reads the picture with a bilinear filter whose edges clamp, so the picture fills the target at any scale with no hard blocks. The shader multiplies the colour by the fade and the dim. This pass replaces what the target holds: it clears it first and does not blend.
3. **Overlay** (`overlay.rs`, the same shader): the stored HUD image, blended over what the present pass wrote.

```mermaid
flowchart LR
    Camera --> Passes[picture passes]
    Passes --> Picture[picture: colour + depth]
    Picture --> Present[present pass: enlarge, fade, dim]
    Present --> Target[target: window or image]
    Canvas[Canvas: CPU image] -->|set_overlay: one upload per change| Texture[overlay texture]
    Texture --> Over[overlay pass: blend over]
    Over --> Target
```

A `Frame` says what one frame shows: the camera, the picture's lines, the fade and the dim.

The target is a view of the format `Renderer::new` was made for: the window's swap chain (`surface.rs` picks `Bgra8Unorm` or `Rgba8Unorm`, else another format without an sRGB step), or the `Rgba8Unorm` image that `--screenshot` and the tests read back (`offscreen.rs`). The window draws a frame as fast as the V-Sync setting allows, into the frame its swap chain hands out, so a resize makes a new picture on the next frame; a zero-size window, an occluded one and a lost or outdated surface skip the frame. While the window lacks the focus the play clock stands still and a key held at that moment is forgotten. The title shows the picture's lines, the V-Sync state and the frame rate: `KF5 | 540 lines | V-Sync on | 60 FPS (16.7 ms)`.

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

`Renderer::set_overlay` stores the image. It multiplies each colour by its alpha on the CPU, so the filter does not bleed the colour of transparent texels into an edge, and uploads the texture once (the texture is made again only when the image's size changes). `Renderer::render` draws the stored image every frame without uploading again, so a HUD that does not change costs no upload; the caller gives a new image only when what the overlay shows changes or the window's shape does. `set_overlay(None)` shows no overlay, and `overlay_uploads` counts the uploads, for the tests.

The overlay pass blends the premultiplied colour over the target (`One`, `OneMinusSrcAlpha`), keeps the target's alpha and loads the target instead of clearing it.

## Fade and dim

`Frame::fade` (1 shows the picture, 0 turns it black) and `Frame::dim` (a brightness multiplier: 0.25 shows a quarter of the light) are each held between 0 and 1 and multiply the picture's colour, in every channel, in the present pass. They grade the picture only: the overlay is drawn after it and is never faded or dimmed.

## Colour is in display values

The picture, the overlay texture and the PNGs are `Rgba8Unorm`, and the window's surface takes a format without an sRGB step. Shaders and code write colours as the values the screen shows, and nothing converts them (D3).

## Uniform layouts

| Struct | Field | WGSL type | Offset | Bytes |
| --- | --- | --- | --- | --- |
| `Grade` (`present.rs`) | `fade` | `f32` | 0 | 4 |
| | `dim` | `f32` | 4 | 4 |
| | padding | `vec2<f32>` | 8 | 8 |
| `Scene` (`test_scene.rs`) | `view_proj` | `mat4x4<f32>` | 0 | 64 |
| | `eye` | `vec3<f32>` | 64 | 12 |
| | `fog_start` | `f32` | 76 | 4 |
| | `fog_colour` | `vec3<f32>` | 80 | 12 |
| | `fog_end` | `f32` | 92 | 4 |

Each is `#[repr(C)]` and mirrored by a struct in its shader. `Grade` is 16 bytes and `Scene` 96. A unit test per struct computes the WGSL struct's size from the shader's source (`layout.rs`) and compares it with `size_of`, and each bind group layout names its struct's size as the minimum, so wgpu checks it too. The test scene's vertex is 36 bytes with no padding: position, normal and colour, three floats each, read at locations 0 to 2.

## Screenshots

`--screenshot F` draws the same frame into an offscreen image (`offscreen.rs`), reads it back and writes it as an 8-bit RGBA PNG without conversion (`headless.rs`). It needs a GPU and no window: the instance reads `WGPU_BACKEND`, and with no adapter the program exits 1 with `no GPU adapter found`. A size and a line count always give the same file, since the test scene's camera is taken at time 0 (the window moves it with the play clock). `render_image` and `Offscreen` give the same pixels in memory, which the tests read; they write the pictures they draw under `target/shots/`.

## The device

`Gpu` (`gpu.rs`) holds the instance, the adapter, the device and the queue. The device's uncaptured-error and device-lost callbacks record the first error, which `take_error` hands out: the window ends with it at its next redraw and an offscreen read-back at its end, with exit code 1. `Gpu`'s `Drop` leaks the device, so it is never destroyed (see the invariants in `AGENTS.md`).
