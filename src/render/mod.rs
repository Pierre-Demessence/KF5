//! Drawing: the GPU device, the swap chain and the frame. Nothing outside this folder and
//! `src/app.rs` names a wgpu type.
//!
//! A frame has three steps, in this order, shared by [`Renderer::render`] and [`Renderer::render_viewer`]:
//!
//! 1. The 3D picture: one pass that draws the view into the picture's colour and depth images
//!    (`targets.rs`), which has `lines` lines at the window's aspect. It clears both, draws the
//!    sky (`sky.rs`), then the world (`world.rs`: the ground, the solid objects, the gate's slab
//!    and the cut-outs), then the creatures and the items lying in the world (`creatures.rs`, the
//!    items lit by an ambient light lifted to a floor, a monster that flashes by one lifted
//!    toward red) and then the sprites (`sprites.rs`: motes, halos, tongues of fire and sparks). The
//!    creatures go between the world and the sprites, since a sprite writes no depth and must
//!    come after everything solid that it can stand behind. A second pass over the same picture
//!    then clears the depth and draws the view-model (`viewmodel.rs`): the weapon in hand, or the
//!    item of the pickup cue (`cue.rs`), so neither ever clips into a wall. A frame that carries
//!    a [`Preview`] draws none of that: its one pass clears the picture to a dark backdrop and
//!    draws the two models of the equipment screen, each into a window of the picture
//!    (`preview.rs`). The model viewer (`viewer.rs`) takes the same route with one model and an
//!    orbiting camera.
//! 2. The present pass (`present.rs`) enlarges the picture into the target with linear filtering,
//!    mixing in the flash's tint and multiplying by the fade and the dim.
//! 3. The overlay (`overlay.rs`) blends the stored overlay image (the HUD and the text) over the
//!    target, not faded or dimmed.

mod bindings;
mod camera;
mod creatures;
mod cue;
mod frustum;
mod globals;
mod gpu;
mod ground_map;
#[cfg(test)]
mod layout;
mod offscreen;
mod overlay;
mod present;
mod preview;
mod scene;
mod shadows;
mod sky;
mod sprites;
mod surface;
mod targets;
mod texture_array;
mod viewer;
mod viewmodel;
mod world;

pub use camera::{Camera, FOV_Y_DEGREES};
pub use creatures::{CreatureDraw, FLASH_POOL, ItemDraw, Species, StrangerDraw};
pub use cue::CueDraw;
pub use gpu::{Gpu, require_adapter};
pub use offscreen::{Offscreen, render_image};
pub use overlay::OverlayImage;
pub use preview::{BACKDROP, ITEM_SHARE, LEAST_SIDE, Preview, PreviewItem, PreviewWindow};
pub use scene::Scene;
pub use shadows::{SHADOW_SIZE, ShadowMaps, ShadowView};
pub use surface::WindowSurface;
pub use targets::{MAX_SIZE, PictureSize};
pub use texture_array::TextureArray;
pub use viewmodel::WeaponDraw;

use crate::art::mesh::Mesh;
use crate::art::stranger::Stranger;
use crate::viewer::View;
use crate::world::World;
use bindings::Bindings;
use creatures::{CreaturePass, PartsPipeline};
use frustum::Frustum;
use glam::Mat4;
use globals::Environment;
use overlay::Overlay;
use present::{Grade, Mode, PresentPass, Presentable};
use preview::PreviewPass;
use sky::SkyPass;
use sprites::SpritePass;
use targets::Picture;
use viewer::ViewerPass;
use viewmodel::ViewModelPass;
use world::WorldPass;

/// What a frame is drawn into: a texture view and its size in pixels.
#[derive(Clone, Copy)]
pub struct Target<'a> {
    pub view: &'a wgpu::TextureView,
    pub size: (u32, u32),
}

impl Target<'_> {
    /// The projection takes the target's aspect before rounding to whole picture columns.
    fn aspect(self) -> f32 {
        self.size.0.max(1) as f32 / self.size.1.max(1) as f32
    }
}

/// What a frame shows beyond the camera and the level: the creatures, the items lying in the world,
/// the weapon in hand and the item of the pickup cue, which the game gives as they stand
/// (`src/actors.rs`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Actors {
    pub creatures: Vec<CreatureDraw>,
    /// The stranger on his rock, `None` for a picture without him.
    pub stranger: Option<StrangerDraw>,
    /// The items lying in the world, which the creature pass draws where they lie. One that the
    /// cue has taken is not in the list: it is the cue's.
    pub items: Vec<ItemDraw>,
    /// The weapon in hand, `None` for none: the view-model then draws nothing.
    pub weapon: Option<WeaponDraw>,
    /// The item floating into view in the pickup cue, `None` for none: the view-model draws it.
    pub cue: Option<CueDraw>,
    /// How far down the gate's slab is, from 0 (shut) to 1 (in the ground): the world pass draws it.
    pub gate_sunk: f32,
}

/// What one frame shows: where the camera is, how many lines the 3D picture has, how long the play
/// clock has run, who moves in it and how the present pass grades the picture. The flashes, the
/// fade and the dim change the picture only, not the overlay.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub camera: Camera,
    /// The picture's height in lines; its width follows the window's shape.
    pub lines: u32,
    /// Seconds of the play clock: the lights flicker, the clouds drift and the motes and sparks
    /// move by it.
    pub time: f32,
    /// 1 shows the picture, 0 turns it black.
    pub fade: f32,
    /// A brightness multiplier for the picture: 1 changes nothing.
    pub dim: f32,
    /// How red the picture is, from 0 to 1: the flash of a hurt (`Game::hurt_flash`).
    pub hurt: f32,
    /// How pale blue the picture is, from 0 to 1: a waystone's touch (`Game::touch_flash`).
    pub touch: f32,
    /// The monsters, the items, the weapon and the cue; none in a frame made by [`Frame::new`].
    pub actors: Actors,
    /// What the picture shows in place of the world: the equipment screen's item and mannequin in
    /// two windows over a dark backdrop. `None` (as [`Frame::new`] makes it) draws the world; with a
    /// preview the camera, the clock and the actors are not read.
    pub preview: Option<Preview>,
}

impl Frame {
    /// A frame seen from `camera` with a picture of `lines` lines, at time 0, not faded, dimmed or
    /// flashed, with no creature, no item, no weapon and no preview.
    pub fn new(camera: Camera, lines: u32) -> Self {
        Self {
            camera,
            lines,
            time: 0.0,
            fade: 1.0,
            dim: 1.0,
            hurt: 0.0,
            touch: 0.0,
            actors: Actors::default(),
            preview: None,
        }
    }

    /// What the present pass does to this frame's picture.
    fn grade(&self) -> Grade {
        flash_grade(self.fade, self.dim, self.hurt, self.touch)
    }
}

/// The colour a hurt tints the picture toward, and the most it takes of it (at a hurt of 1): a dark
/// red, so that it reddens the dark ravine without lighting it.
const HURT_TINT: ([f32; 3], f32) = ([0.60, 0.04, 0.03], 0.45);
/// A waystone's touch: a soft pale blue, the colour of the stone's own light, and gentler.
const TOUCH_TINT: ([f32; 3], f32) = ([0.55, 0.75, 0.95], 0.28);

/// The present pass's grade for a fade, a dim and the two flashes (each from 0 to 1): the tint is
/// the two colours weighted by how much each takes, and its amount is the larger of the two.
fn flash_grade(fade: f32, dim: f32, hurt: f32, touch: f32) -> Grade {
    let hurt = hurt.clamp(0.0, 1.0) * HURT_TINT.1;
    let touch = touch.clamp(0.0, 1.0) * TOUCH_TINT.1;
    let grade = Grade::new(fade, dim);
    let total = hurt + touch;
    if total <= 0.0 {
        return grade;
    }
    let colour = [0, 1, 2].map(|c| (HURT_TINT.0[c] * hurt + TOUCH_TINT.0[c] * touch) / total);
    grade.tinted(colour, hurt.max(touch))
}

/// What of `stranger` throws a shadow, where he sits in `world`.
fn shadow_of(stranger: &Stranger, world: &World) -> Mesh {
    let seat = world.markers.stranger;
    let mut mesh = stranger.shadow();
    mesh.rotate_yaw(seat.yaw).translate(seat.position);
    mesh
}

/// Which passes to record after the meshes and uniforms are ready.
enum Prepared {
    World(Frustum),
    Equipment,
    Viewer,
}

/// Draws the 3D view into a picture, enlarges it into a target of any size and lays the overlay
/// over it.
pub struct Renderer {
    environment: Environment,
    bindings: Bindings,
    sky: SkyPass,
    world: WorldPass,
    sprites: SpritePass,
    parts: PartsPipeline,
    creatures: CreaturePass,
    viewmodel: ViewModelPass,
    preview: PreviewPass,
    viewer: ViewerPass,
    present: PresentPass,
    overlay: Overlay,
    /// The lamps' shadow maps, drawn once.
    shadows: ShadowMaps,
    /// The picture of the last frame, kept while its size stays the same.
    picture: Option<Presentable>,
}

impl Renderer {
    /// A renderer of `scene` for targets of `target_format`: it uploads the level's meshes and
    /// textures and keeps what it needs of the rest, so `scene` need not outlive it.
    pub fn new(gpu: &Gpu, target_format: wgpu::TextureFormat, scene: &Scene) -> Self {
        let textures = TextureArray::new(gpu, &scene.textures);
        let shadows = ShadowMaps::new(gpu, scene.world.lights.all());
        let bindings = Bindings::new(gpu, &textures, &shadows);
        let parts = PartsPipeline::new(gpu, &bindings);
        let world = WorldPass::new(gpu, &bindings, &scene.meshes);
        let stranger = Stranger::new();
        shadows.draw(gpu, &world, &shadow_of(&stranger, &scene.world));
        Self {
            environment: Environment::new(&scene.world),
            sky: SkyPass::new(gpu, &bindings),
            world,
            sprites: SpritePass::new(gpu, &bindings, &scene.world, &scene.sprites),
            creatures: CreaturePass::new(gpu, &parts, &bindings, &textures, &scene.items, stranger),
            viewmodel: ViewModelPass::new(gpu, &parts, &bindings, &textures, &scene.items),
            preview: PreviewPass::new(
                gpu,
                &parts,
                &bindings,
                &textures,
                &scene.items,
                &scene.figure,
            ),
            viewer: ViewerPass::default(),
            parts,
            bindings,
            present: PresentPass::new(gpu, target_format, Mode::Replace),
            overlay: Overlay::new(gpu, target_format),
            shadows,
            picture: None,
        }
    }

    /// The lamps' shadow maps, as they were drawn.
    pub fn shadows(&self) -> &ShadowMaps {
        &self.shadows
    }

    /// Stores the image drawn over every following frame, uploading it once: an overlay that does
    /// not change costs no upload, and the caller gives a new image only when what it shows changes
    /// or the window's shape does (the image is stretched over the target). `None` shows no overlay.
    pub fn set_overlay(&mut self, gpu: &Gpu, image: Option<&OverlayImage>) {
        self.overlay.set(gpu, image);
    }

    /// How many overlay images [`Renderer::set_overlay`] has uploaded.
    pub fn overlay_uploads(&self) -> usize {
        self.overlay.uploads()
    }

    /// Draws `frame` into `target`: a picture of `frame.lines` lines at the target's aspect,
    /// enlarged to fill it, and the stored overlay over that. The picture is made again when its
    /// size changes.
    pub fn render(&mut self, gpu: &Gpu, frame: &Frame, target: Target) {
        let size = PictureSize::new(target.size, frame.lines);
        let aspect = target.aspect();
        let prepared = match &frame.preview {
            Some(preview) => {
                self.preview.prepare(gpu, preview, size, aspect);
                Prepared::Equipment
            }
            None => {
                let globals = self.environment.globals(&frame.camera, aspect, frame.time);
                self.bindings.write(gpu, &globals);
                self.world.set_gate(gpu, frame.actors.gate_sunk);
                self.creatures
                    .prepare(gpu, &globals, &frame.actors, frame.time);
                self.viewmodel
                    .prepare(gpu, &globals, &frame.camera, aspect, &frame.actors);
                let air = self.environment.air(frame.camera.eye);
                self.sprites
                    .prepare(gpu, frame.camera.eye, frame.time, air.mote_density);
                Prepared::World(Frustum::new(&Mat4::from_cols_array_2d(&globals.view_proj)))
            }
        };
        self.render_prepared(gpu, target, size, frame.grade(), prepared);
    }

    /// Draws a single model in the viewer's window. Only the selected model is uploaded, the
    /// first time it is shown. The rest of the picture is the equipment screen's backdrop.
    pub fn render_viewer(
        &mut self,
        gpu: &Gpu,
        world: &World,
        state: &View,
        lines: u32,
        target: Target,
    ) {
        let size = PictureSize::new(target.size, lines);
        self.viewer.select(gpu, &self.parts, world, state);
        self.viewer
            .prepare(gpu, &self.bindings, state, size, target.aspect());
        self.render_prepared(gpu, target, size, Grade::NONE, Prepared::Viewer);
    }

    fn render_prepared(
        &mut self,
        gpu: &Gpu,
        target: Target,
        size: PictureSize,
        grade: Grade,
        prepared: Prepared,
    ) {
        if self
            .picture
            .as_ref()
            .is_none_or(|presentable| presentable.picture.size != size)
        {
            let picture = Picture::new(&gpu.device, size);
            self.picture = Some(self.present.bind(gpu, picture));
        }
        let presentable = self.picture.as_ref().expect("the picture was just made");
        self.present.set_grade(gpu, grade);

        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("frame"),
            });
        // 1. The 3D picture: the sky, the world, the creatures and the sprites over a cleared
        // colour and depth, then the view-model over a cleared depth. Either screen draws only
        // its models over the backdrop.
        {
            let picture = &presentable.picture;
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("picture"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &picture.colour,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(match prepared {
                            Prepared::Equipment | Prepared::Viewer => preview::backdrop(),
                            Prepared::World(_) => wgpu::Color::BLACK,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &picture.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            match &prepared {
                Prepared::World(frustum) => {
                    self.sky.draw(&mut pass, &self.bindings);
                    self.world.draw(&mut pass, &self.bindings, frustum);
                    self.creatures.draw(&mut pass, &self.bindings, &self.parts);
                    self.sprites.draw(&mut pass, &self.bindings);
                }
                Prepared::Equipment => self.preview.draw(&mut pass, &self.parts),
                Prepared::Viewer => {
                    self.viewer
                        .draw(&mut pass, &self.bindings, &self.parts, &self.world)
                }
            }
        }
        // The view-model is the world's too: a preview has the frame's one pass.
        if matches!(prepared, Prepared::World(_)) {
            let picture = &presentable.picture;
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("view-model"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &picture.colour,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &picture.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            self.viewmodel.draw(&mut pass, &self.parts);
        }
        // 2. The picture enlarged into the target, faded and dimmed.
        self.present.record(&mut encoder, presentable, target.view);
        // 3. The overlay over it.
        self.overlay.record(&mut encoder, target.view);
        gpu.queue.submit([encoder.finish()]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_flash_leaves_the_grade_as_the_fade_and_the_dim_make_it() {
        assert_eq!(flash_grade(1.0, 1.0, 0.0, 0.0), Grade::NONE);
        assert_eq!(flash_grade(0.5, 0.25, 0.0, 0.0), Grade::new(0.5, 0.25));
    }

    #[test]
    fn a_hurt_tints_red_and_a_touch_pale_blue_each_by_how_much_is_left_of_it() {
        let hurt = flash_grade(1.0, 1.0, 1.0, 0.0);
        assert_eq!(hurt.tint, HURT_TINT.0);
        assert_eq!(hurt.tint_amount, HURT_TINT.1);
        assert!(hurt.tint[0] > 4.0 * hurt.tint[1], "red");
        let touch = flash_grade(1.0, 1.0, 0.0, 1.0);
        assert_eq!(touch.tint, TOUCH_TINT.0);
        assert!(touch.tint[2] > touch.tint[0], "blue");
        assert!(touch.tint_amount < hurt.tint_amount, "gentler");
        assert!((flash_grade(1.0, 1.0, 0.5, 0.0).tint_amount - HURT_TINT.1 * 0.5).abs() < 1e-6);
    }

    #[test]
    fn two_flashes_mix_by_their_weight_and_a_flash_out_of_range_is_held() {
        let both = flash_grade(1.0, 1.0, 1.0, 1.0);
        assert_eq!(both.tint_amount, HURT_TINT.1.max(TOUCH_TINT.1));
        for c in 0..3 {
            let low = HURT_TINT.0[c].min(TOUCH_TINT.0[c]);
            let high = HURT_TINT.0[c].max(TOUCH_TINT.0[c]);
            assert!((low..=high).contains(&both.tint[c]), "channel {c}");
        }
        assert_eq!(
            flash_grade(1.0, 1.0, 5.0, 0.0),
            flash_grade(1.0, 1.0, 1.0, 0.0)
        );
        assert_eq!(flash_grade(1.0, 1.0, -1.0, -1.0), Grade::NONE);
    }

    #[test]
    fn a_new_frame_has_no_creature_no_item_no_weapon_no_cue_no_flash_and_no_preview() {
        let frame = Frame::new(
            Camera {
                eye: glam::Vec3::ZERO,
                yaw: 0.0,
                pitch: 0.0,
            },
            540,
        );
        assert_eq!(frame.actors, Actors::default());
        assert_eq!((frame.hurt, frame.touch), (0.0, 0.0));
        assert_eq!(frame.grade(), Grade::NONE);
        assert_eq!(frame.preview, None);
    }
}
