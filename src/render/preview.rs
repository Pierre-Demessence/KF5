//! The preview pass: the equipment screen's two 3D views, drawn in place of the world. A frame that
//! carries a [`Preview`] clears the picture to a dark [`BACKDROP`] and draws two models, each into a
//! window of the picture: the chosen item, held as the pickup cue holds it and turning, and the grey
//! mannequin wearing what is worn. The sky, the world, the creatures, the sprites and the view-model
//! are not drawn; the present pass and the overlay are as they always are, so a screen whose panels
//! leave a hole where a window is shows the model through it.
//!
//! **Windows.** A window is a box of the picture given as shares of it ([`PreviewWindow`]: from the
//! top left corner, each from 0 to 1). The overlay is stretched over the same target, so a box of
//! the overlay's canvas over the canvas's size is exactly the window. A window is cut to the picture
//! and rounded to whole picture pixels, and one that is empty, not a number or under
//! [`LEAST_SIDE`] pixels on a side draws nothing. Each window has its own viewport, scissor and
//! projection (a uniform of its own, since every write of a frame lands before the frame's commands
//! run); the windows are meant not to overlap.
//!
//! **The item** is held as the pickup cue holds it (`cue.rs`: tipped toward the viewer, leaning,
//! turning by the preview's `turn` about its own vertical axis), so the screen shows it as taking it
//! did, but larger: its longest side covers [`ITEM_SHARE`] of its window's height, where the cue's
//! covers 45 % of the picture's, since the window is the screen's subject and is smaller than the
//! picture. A window too narrow for the width the item reaches as it turns holds it farther off.
//! It is moved once, by [`held_shift`], so that what is drawn lies about the window's middle.
//!
//! **The figure** faces the viewer (its front is -z and the camera looks along -z, so it is turned
//! half a circle about y: its right hand, and the weapon in it, are at the viewer's left). It is
//! seen from the origin through the game's vertical angle of view, and it stands in the same place
//! and at the same size whatever it wears or holds, so that wearing something never moves it. The
//! middle of the window is the middle of the figure's own extent: the body and the soft gear it
//! could wear (a cap, a coat, boots), worn or not. The distance is the one at which the farthest
//! that the figure, or anything it could hold, reaches from that middle covers
//! [`FIGURE_HEIGHT_SHARE`] of the window's half height, or [`FIGURE_WIDTH_SHARE`] of its half width in a window too narrow for
//! that, whichever asks for the greater distance, so that every weapon is whole in the window: held
//! forward, a maul's head is near the viewer and the game's wide angle of view makes it large, so
//! the largest weapon sets the distance for all. The projection is then shifted so that the middle
//! of what is drawn of the figure itself is the middle of the window.
//!
//! **Light.** Both windows are lit by the same ambient light, [`AMBIENT`], which is the pickup cue's,
//! and have no fog and no lamp: `shaders/world.wgsl` shades a part by that ambient light and the
//! baked tint of each of its vertices, and by the lamps, which are off here, so the models are lit
//! evenly from every side, as an item in the cue is away from any lamp, and by nothing of the level.
//!
//! Pure but for the pass itself: the poses, the windows and the light are plain functions of the
//! `Preview`, so a test reads them without a GPU.

use std::f32::consts::TAU;

use glam::{Mat4, Vec2, Vec3, Vec4};

use super::Gpu;
use super::bindings::Bindings;
use super::camera::{Camera, FOV_Y_DEGREES};
use super::creatures::{Models, PartsPipeline, item_index, upload};
use super::cue::{CUE_AMBIENT, held_rotation};
use super::globals::{Globals, LightSlot, MAX_LIGHTS};
use super::targets::PictureSize;
use super::texture_array::TextureArray;
use super::viewmodel::{FAR, NEAR};
use super::world::Span;
use crate::art::humanoid::{Gear, Humanoid, Joint};
use crate::art::items::ItemShape;
use crate::art::mesh::Mesh;

/// The colour the picture is cleared to under a preview, as display values from 0 to 255: a very
/// dark, faintly cool grey, so that a grey figure and the warm items read against it and the
/// overlay's panels can sit over and round it.
pub const BACKDROP: [u8; 3] = [0x12, 0x14, 0x15];

/// The ambient light of both windows, in each channel: the pickup cue's own, since the item is the
/// screen's subject as it is the cue's. A dimmer light would take the cloth of the figure's gear,
/// much darker than its grey body, toward the backdrop's own brightness, where it must read against
/// it (`docs/design/look.md`, Items, has the numbers).
const AMBIENT: f32 = CUE_AMBIENT;

/// The least a window may be on a side, in picture pixels; a smaller one draws nothing.
pub const LEAST_SIDE: u32 = 8;

/// How much of its window's height the longest side of the item covers. The pickup cue holds an
/// item at 45 % of the picture's height (`cue::HELD_SHARE`), which in a window of the equipment
/// screen's size leaves the item small; the window is there to show it. Chosen by looking at the
/// six items in the screen's window: at 0.7 the boots, tipped toward the viewer, reach the window's
/// top edge as they turn.
pub const ITEM_SHARE: f32 = 0.62;
/// How much of its window's width the widest the item reaches across as it turns may cover: a
/// window too narrow for that at the distance [`ITEM_SHARE`] gives holds the item farther off. It
/// leaves room for the few hundredths that what is drawn swings about the middle as it turns.
const ITEM_WIDTH_SHARE: f32 = 0.82;
/// The farthest the item is held, in metres: inside the far plane (8 m) with the coat's farthest
/// corner (0.47 m from its middle) and room to spare.
const ITEM_FARTHEST: f32 = 6.0;
/// How many turns of the item [`wide_share`] looks at for the widest it reaches across.
const WIDE_TURNS: usize = 36;

/// How far from the window's middle, as a share of its half height, the farthest that the figure or
/// anything it could hold reaches up or down may be, and the same across in a window too narrow for
/// the height to decide: 0.93 leaves 3.5 % of the height between the maul's head, which reaches the
/// farthest, and the window's edge, and the figure itself then fills two thirds of the height.
const FIGURE_HEIGHT_SHARE: f32 = 0.93;
const FIGURE_WIDTH_SHARE: f32 = 0.9;
/// The least the nearest point of anything the figure could hold is from the eye, and the farthest
/// the figure is put: a window too narrow to hold the figure whole at that distance cuts it at its
/// sides instead.
const FIGURE_NEAREST: f32 = 0.5;
const FIGURE_FARTHEST: f32 = 12.0;
/// How many times the figure's distance is corrected toward the one that gives it its share: each
/// correction cuts the error to about two fifths where the maul's head, the nearest point, decides
/// (a point's nearness changes how large it is seen), so this leaves a hundredth of a pixel.
const FIGURE_FIT_STEPS: usize = 10;
/// How far the figure's depth planes lie beyond its nearest and its farthest point, in metres.
const FIGURE_PLANE_MARGIN: f32 = 0.25;
/// The distance at which the fog starts, in metres: beyond every model, so there is no haze.
const FOG_BEYOND: f32 = 1000.0;
/// The shape of the window that [`held_shift`] takes the item's place in: a 16 to 9 picture's. A
/// window too narrow for the item's width holds it farther off ([`item_distance`]), where the same
/// shift in the window's heights is a little too large, and the shift is a few hundredths.
const REFERENCE_ASPECT: f32 = 16.0 / 9.0;
/// How many turns of the item [`held_shift`] averages over, and how many times it takes the shift.
const SHIFT_TURNS: usize = 12;
const SHIFT_ROUNDS: usize = 3;

/// A box of the picture, as shares of it: where its top left corner is and how wide and high it is,
/// each from 0 to 1. A window outside the picture is cut to it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PreviewWindow {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// The item the preview shows in its window: which, and how far it has turned about its own vertical
/// axis, in radians (it is held to one circle, so a turn that grows without end loses no precision).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PreviewItem {
    pub shape: ItemShape,
    pub turn: f32,
}

/// What a frame shows in place of the world: the chosen item in one window and the mannequin wearing
/// `gear` in the other.
#[derive(Clone, Debug, PartialEq)]
pub struct Preview {
    /// The item in its window, `None` for an empty slot: the window then shows the backdrop alone.
    pub item: Option<PreviewItem>,
    /// What the figure wears and holds.
    pub gear: Gear,
    pub item_window: PreviewWindow,
    pub figure_window: PreviewWindow,
}

/// A window in whole pixels of the picture, inside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PixelRect {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

impl PreviewWindow {
    /// The window as whole pixels of a picture of `size`, cut to the picture and rounded to the
    /// nearest pixel edge, or `None` when it shows nothing: it is not a number, or what is left of
    /// it is empty or under [`LEAST_SIDE`] pixels on a side.
    pub(super) fn pixels(&self, size: PictureSize) -> Option<PixelRect> {
        if ![self.x, self.y, self.width, self.height]
            .iter()
            .all(|side| side.is_finite())
        {
            return None;
        }
        let (left, right) = (self.x.max(0.0), (self.x + self.width).min(1.0));
        let (top, bottom) = (self.y.max(0.0), (self.y + self.height).min(1.0));
        if right <= left || bottom <= top {
            return None;
        }
        let edge = |share: f32, whole: u32| (share * whole as f32).round() as u32;
        let (x0, x1) = (edge(left, size.width), edge(right, size.width));
        let (y0, y1) = (edge(top, size.height), edge(bottom, size.height));
        let rect = PixelRect {
            x: x0,
            y: y0,
            width: x1 - x0,
            height: y1 - y0,
        };
        (rect.width >= LEAST_SIDE && rect.height >= LEAST_SIDE).then_some(rect)
    }
}

impl PixelRect {
    /// The window's shape as the screen shows it: its width over its height in picture pixels, times
    /// how much wider the target is than the picture. The picture's width is rounded to a whole
    /// column, so the picture is not quite the target's shape, and a model drawn for the pixels'
    /// shape alone would be stretched a little by the rounding when the picture is enlarged.
    pub(super) fn shown_aspect(self, picture: PictureSize, target_aspect: f32) -> f32 {
        let stretch = target_aspect / (picture.width as f32 / picture.height as f32);
        self.width as f32 / self.height as f32 * stretch
    }

    /// Draws from here on go into this window and no farther: the viewport maps the projection's
    /// view onto it and the scissor cuts what a model leaves over.
    pub(super) fn apply(self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_viewport(
            self.x as f32,
            self.y as f32,
            self.width as f32,
            self.height as f32,
            0.0,
            1.0,
        );
        pass.set_scissor_rect(self.x, self.y, self.width, self.height);
    }
}

/// The colour the picture is cleared to under a preview.
pub(super) fn backdrop() -> wgpu::Color {
    let [r, g, b] = BACKDROP.map(|level| f64::from(level) / 255.0);
    wgpu::Color { r, g, b, a: 1.0 }
}

/// The camera of both windows: at the origin, looking along -z, as the pickup cue's item is held.
const EYE: Camera = Camera {
    eye: Vec3::ZERO,
    yaw: 0.0,
    pitch: 0.0,
};

/// The turn the item has, held to one circle (`NaN` counts as none).
fn held_turn(turn: f32) -> f32 {
    if turn.is_finite() {
        turn.rem_euclid(TAU)
    } else {
        0.0
    }
}

/// The tangent of half the vertical angle of view: half the window's height at one metre.
fn half_height_per_metre() -> f32 {
    (FOV_Y_DEGREES / 2.0).to_radians().tan()
}

/// How far in front of the eye `shape` is held in a window of this `aspect` (its width over its
/// height), in metres: where its longest side covers [`ITEM_SHARE`] of the window's height, or
/// farther when the widest it reaches across as it turns, `wide` window heights at that distance
/// ([`wide_share`]), would cover more than [`ITEM_WIDTH_SHARE`] of the window's width; never
/// farther than [`ITEM_FARTHEST`].
fn item_distance(shape: ItemShape, aspect: f32, wide: f32) -> f32 {
    let by_height = shape.longest_side() / (ITEM_SHARE * 2.0 * half_height_per_metre());
    let narrow = (wide / (aspect * ITEM_WIDTH_SHARE)).max(1.0);
    (by_height * narrow).min(ITEM_FARTHEST)
}

/// How the item of a window is placed and seen: the matrix of its mesh (whose box has the middle
/// `middle`) and the window's projection, for a window of this `aspect` (its width over its height
/// as the screen shows it), the middle of the box `distance` metres straight ahead of the eye. The
/// item is turned as the pickup cue holds it, `turn` radians into its turn, and moved by `shift`
/// (in the window's heights across and up, at the distance the item is held).
fn item_view(
    shape: ItemShape,
    turn: f32,
    middle: Vec3,
    aspect: f32,
    distance: f32,
    shift: Vec2,
) -> (Mat4, Mat4) {
    let height = 2.0 * distance * half_height_per_metre();
    let at = (shift * height).extend(-distance);
    (
        Mat4::from_translation(at)
            * Mat4::from_quat(held_rotation(shape, held_turn(turn)))
            * Mat4::from_translation(-middle),
        EYE.view_proj_between(aspect, NEAR, FAR),
    )
}

/// Where the points of `mesh` fall in a window of this `aspect`, from -1 to 1 each way, held as
/// [`item_view`] holds it at `distance` and moved by `shift`.
fn seen_box(
    shape: ItemShape,
    mesh: &Mesh,
    middle: Vec3,
    turn: f32,
    (aspect, distance, shift): (f32, f32, Vec2),
) -> (Vec2, Vec2) {
    let (model, view_proj) = item_view(shape, turn, middle, aspect, distance, shift);
    let clip = view_proj * model;
    bounds_of(positions(mesh).map(|point| {
        let at = clip * point.extend(1.0);
        Vec2::new(at.x, at.y) / at.w
    }))
}

/// The widest what is drawn of `shape` reaches across as it turns, in the window's heights, at the
/// distance its longest side alone gives ([`item_distance`] in a window wide enough for the height
/// to decide): what a narrow window's width is held against.
fn wide_share(shape: ItemShape, mesh: &Mesh, middle: Vec3) -> f32 {
    let distance = item_distance(shape, REFERENCE_ASPECT, 0.0);
    (0..WIDE_TURNS)
        .map(|step| {
            let turn = step as f32 / WIDE_TURNS as f32 * TAU;
            let held = (REFERENCE_ASPECT, distance, Vec2::ZERO);
            let (low, high) = seen_box(shape, mesh, middle, turn, held);
            // The clip space is 2 high and `REFERENCE_ASPECT` times as wide as high.
            (high.x - low.x) * 0.5 * REFERENCE_ASPECT
        })
        .fold(0.0, f32::max)
}

/// How far the held item is moved, in the window's heights across and up, so that what is drawn of
/// it lies about the window's middle. A head that hangs on one side of a leaning haft, or a flat
/// thing tipped toward the viewer, carries what is drawn off the middle of the item's box by a few
/// hundredths. So the shift is the middle of the drawn item's box, averaged over a turn and taken
/// away, and taken again from where that leaves it ([`SHIFT_ROUNDS`] times): a near item is seen
/// larger where it is nearer, so one shift does not move what is drawn by just as much. The item
/// turns about the middle of its box, which stays where it is: it does not slide as it turns, and
/// what is drawn swings by a few hundredths about the window's middle.
fn held_shift(shape: ItemShape, mesh: &Mesh, middle: Vec3) -> Vec2 {
    let distance = item_distance(shape, REFERENCE_ASPECT, 0.0);
    let mut shift = Vec2::ZERO;
    for _ in 0..SHIFT_ROUNDS {
        let mut total = Vec2::ZERO;
        for step in 0..SHIFT_TURNS {
            let turn = step as f32 / SHIFT_TURNS as f32 * TAU;
            let held = (REFERENCE_ASPECT, distance, shift);
            let (low, high) = seen_box(shape, mesh, middle, turn, held);
            total += (low + high) * 0.5;
        }
        // The clip space is 2 high and `REFERENCE_ASPECT` times as wide as high.
        shift -= total / SHIFT_TURNS as f32 * Vec2::new(REFERENCE_ASPECT, 1.0) * 0.5;
    }
    shift
}

/// The corners of the smallest box that holds all of `points`.
fn bounds_of(points: impl Iterator<Item = Vec2>) -> (Vec2, Vec2) {
    points.fold(
        (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN)),
        |(low, high), p| (low.min(p), high.max(p)),
    )
}

/// Half a circle about y, exactly: it takes a figure that faces -z to face the camera at the origin.
fn half_turn() -> Mat4 {
    Mat4::from_cols(
        Vec4::new(-1.0, 0.0, 0.0, 0.0),
        Vec4::Y,
        Vec4::new(0.0, 0.0, -1.0, 0.0),
        Vec4::W,
    )
}

/// How the figure is placed and seen in a window: the matrix that takes its rest pose (every part's
/// mesh is in the figure's frame) to where it stands in front of the camera, and the projection.
#[derive(Clone, Copy, Debug, PartialEq)]
struct FigureView {
    placement: Mat4,
    view_proj: Mat4,
}

/// Where each vertex of the parts the figure's framing is made of lies, in the figure's frame.
struct FigurePoints {
    /// The body and the soft gear it could wear (a cap, a coat, boots), worn or not: the figure's
    /// own extent, which stands where it does whatever the figure wears.
    fixed: Vec<Vec3>,
    /// The points of each weapon it could hold: each sets how far off the figure is seen, so that
    /// every one is whole, and none sets where the figure stands.
    weapons: Vec<(ItemShape, Vec<Vec3>)>,
}

fn positions(mesh: &Mesh) -> impl Iterator<Item = Vec3> + '_ {
    mesh.vertices.iter().map(|vertex| vertex.position())
}

impl FigurePoints {
    fn new(figure: &Humanoid) -> FigurePoints {
        let mut fixed: Vec<Vec3> = figure
            .parts
            .iter()
            .flat_map(|part| positions(&part.mesh))
            .collect();
        let mut weapons: Vec<(ItemShape, Vec<Vec3>)> = Vec::new();
        for piece in &figure.pieces {
            if piece.item.weapon().is_none() {
                fixed.extend(positions(&piece.mesh));
            } else {
                weapons.push((piece.item, positions(&piece.mesh).collect()));
            }
        }
        FigurePoints { fixed, weapons }
    }
}

/// What the camera sees of a point of the figure, once it is turned to face it: x is the figure's
/// x mirrored (so its right is at the viewer's left), and z is the figure's own, which grows away
/// from the viewer: a point is `distance + z` metres from the eye.
fn across(point: Vec3) -> Vec2 {
    Vec2::new(-point.x, point.y)
}

/// The figure in a window of this `aspect` (its width over its height as the screen shows it),
/// placed and fitted to the window as the module's doc says: the same whatever it wears.
fn figure_view(points: &FigurePoints, aspect: f32) -> FigureView {
    let half_view = half_height_per_metre();
    let scale = half_view * Vec2::new(aspect, 1.0);
    let fixed = points.fixed.as_slice();
    // The middle of the figure's own extent across the view lies on the axis.
    let (low, high) = bounds_of(fixed.iter().map(|&p| across(p)));
    let middle = (low + high) * 0.5;
    let depths = points
        .weapons
        .iter()
        .flat_map(|(_, weapon)| weapon)
        .chain(fixed);
    let nearest = depths.clone().map(|p| p.z).fold(f32::MAX, f32::min);
    let farthest = depths.map(|p| p.z).fold(f32::MIN, f32::max);
    // The box that holds where `sets` of points fall in the window, from -1 to 1 each way,
    // `distance` metres from the eye.
    let seen = |sets: &[&[Vec3]], distance: f32| {
        bounds_of(
            sets.iter()
                .copied()
                .flatten()
                .map(|&p| (across(p) - middle) / ((distance + p.z) * scale)),
        )
    };
    // Seen from the origin the figure's extent is not quite centred (what is nearer is larger), so
    // the view is shifted by the middle of where it falls.
    let shift_at = |distance: f32| {
        let (seen_low, seen_high) = seen(&[fixed], distance);
        (seen_low + seen_high) * 0.5
    };
    // How far from the window's middle, across and up or down, `sets` reach at their farthest once
    // the view is shifted.
    let reach = |sets: &[&[Vec3]], distance: f32| {
        let (seen_low, seen_high) = seen(sets, distance);
        let shift = shift_at(distance);
        (seen_high - shift).max(shift - seen_low)
    };
    // The distance at which `sets` reach their share of the window: first the one at which they
    // do seen square on, then corrected by how far what is seen is from its share: nearer points
    // are seen larger, so a share of the window takes a little more distance than that.
    let closest = FIGURE_NEAREST - nearest;
    let distance_for = |sets: &[&[Vec3]]| {
        let (low, high) = bounds_of(sets.iter().copied().flatten().map(|&p| across(p)));
        let wide = (high - middle).max(middle - low);
        let mut distance = (wide.x / (FIGURE_WIDTH_SHARE * aspect * half_view))
            .max(wide.y / (FIGURE_HEIGHT_SHARE * half_view))
            .clamp(closest, FIGURE_FARTHEST);
        for _ in 0..FIGURE_FIT_STEPS {
            let share = reach(sets, distance);
            let ratio = (share.x / FIGURE_WIDTH_SHARE).max(share.y / FIGURE_HEIGHT_SHARE);
            distance = (distance * ratio).clamp(closest, FIGURE_FARTHEST);
        }
        distance
    };
    // The figure alone, and with each weapon in its hand: the farthest of these holds them all, as
    // a point's reach only falls as the figure goes farther off.
    let distance = points
        .weapons
        .iter()
        .map(|(_, weapon)| distance_for(&[fixed, weapon]))
        .fold(distance_for(&[fixed]), f32::max);
    let placement =
        Mat4::from_translation(Vec3::new(-middle.x, -middle.y, -distance)) * half_turn();
    let shift = shift_at(distance);
    let near = (distance + nearest - FIGURE_PLANE_MARGIN).max(NEAR);
    let far = distance + farthest + FIGURE_PLANE_MARGIN;
    let centred = Mat4::from_cols(
        Vec4::X,
        Vec4::Y,
        Vec4::Z,
        Vec4::new(-shift.x, -shift.y, 0.0, 1.0),
    );
    FigureView {
        placement,
        view_proj: centred * EYE.view_proj_between(aspect, near, far),
    }
}

/// What every shader of the picture reads, for one window: its projection, the preview's ambient
/// light and no fog and no lamp. The fields only the sky, the ground and the sprites read are
/// neutral.
pub(super) fn window_globals(view_proj: Mat4) -> Globals {
    let backdrop = BACKDROP.map(|level| f32::from(level) / 255.0);
    Globals {
        view_proj: view_proj.to_cols_array_2d(),
        sky_basis: [[0.0; 4]; 3],
        eye: EYE.eye.to_array(),
        time: 0.0,
        fog_colour: backdrop,
        fog_start: FOG_BEYOND,
        sky_zenith: backdrop,
        fog_end: 2.0 * FOG_BEYOND,
        ambient: [AMBIENT; 3],
        cloud_mix: 0.0,
        // The fog's haze reads it, and it must not be 0.
        sky_ease: 1.0,
        cloud_contrast: 0.0,
        shadow_at_eye: 0.0,
        clouds_through_fog: 0.0,
        ground_scales: [[1.0; 4]; 2],
        lights: [LightSlot::OFF; MAX_LIGHTS],
    }
}

/// An item's mesh in the buffers, the middle of its box, which it turns about, how far it is moved
/// to lie in the middle of its window ([`held_shift`]) and the widest it reaches across as it turns
/// ([`wide_share`]).
struct Held {
    span: Span,
    middle: Vec3,
    shift: Vec2,
    wide: f32,
}

/// A piece of gear in the buffers: the item it shows and the slot of the part that carries it.
struct PieceSpan {
    item: ItemShape,
    slot: usize,
    span: Span,
}

/// The slot of the item's matrix; the figure's parts take the slots before it, in the order of
/// [`Joint::ALL`], and a piece is drawn with the slot of the part that carries it.
const ITEM_SLOT: usize = Joint::ALL.len();

/// What a frame draws in one window: where, and which meshes with which model slot.
struct Drawn {
    rect: PixelRect,
    meshes: Vec<(Span, usize)>,
}

pub struct PreviewPass {
    /// Group 0 of the item's window and of the figure's: the numbers of their own projections.
    item_bindings: Bindings,
    figure_bindings: Bindings,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    /// Each item's mesh, in the order of `ItemShape::ALL`.
    items: Vec<Held>,
    /// The figure's parts, in the order of [`Joint::ALL`], and each piece of gear it could wear.
    body: Vec<Span>,
    pieces: Vec<PieceSpan>,
    /// The rest pose: a matrix for each part.
    pose: Vec<Mat4>,
    points: FigurePoints,
    /// The figure's view for the shape of window it was last worked out for (the bits of the
    /// aspect): it depends on nothing else, so a frame works it out again only when the shape
    /// changed.
    figure_view: Option<(u32, FigureView)>,
    models: Models,
    /// What this frame draws, once [`PreviewPass::prepare`] has posed it.
    item: Option<Drawn>,
    figure: Option<Drawn>,
}

impl PreviewPass {
    /// Uploads the figure's body and every piece of its gear, and the six items (`items`, in the
    /// order of `ItemShape::ALL`).
    pub fn new(
        gpu: &Gpu,
        parts: &PartsPipeline,
        bindings: &Bindings,
        textures: &TextureArray,
        items: &[Mesh],
        figure: &Humanoid,
    ) -> PreviewPass {
        assert_eq!(items.len(), ItemShape::ALL.len(), "a mesh for each item");
        assert_eq!(
            figure.parts.len(),
            Joint::ALL.len(),
            "a mesh for each joint"
        );
        let meshes: Vec<&Mesh> = figure
            .parts
            .iter()
            .map(|part| &part.mesh)
            .chain(figure.pieces.iter().map(|piece| &piece.mesh))
            .chain(items)
            .collect();
        let (vertices, indices, spans) = upload(gpu, "preview", &meshes);
        let (body, rest) = spans.split_at(figure.parts.len());
        let (piece_spans, item_spans) = rest.split_at(figure.pieces.len());
        PreviewPass {
            item_bindings: bindings.another(gpu, textures),
            figure_bindings: bindings.another(gpu, textures),
            vertices,
            indices,
            items: ItemShape::ALL
                .iter()
                .zip(items)
                .zip(item_spans)
                .map(|((&shape, mesh), span)| {
                    let bounds = mesh.bounds().expect("an item is not empty");
                    let middle = (bounds.min + bounds.max) * 0.5;
                    Held {
                        span: *span,
                        middle,
                        shift: held_shift(shape, mesh, middle),
                        wide: wide_share(shape, mesh, middle),
                    }
                })
                .collect(),
            body: body.to_vec(),
            pieces: figure
                .pieces
                .iter()
                .zip(piece_spans)
                .map(|(piece, span)| PieceSpan {
                    item: piece.item,
                    slot: piece.carrier.index(),
                    span: *span,
                })
                .collect(),
            pose: figure.pose(),
            points: FigurePoints::new(figure),
            figure_view: None,
            models: parts.models(gpu, "preview models", ITEM_SLOT + 1),
            item: None,
            figure: None,
        }
    }

    /// Poses what `preview` shows for a picture of `size`, shown on a target of this `aspect`: the
    /// target's shape, which the picture's width, rounded to a whole column, only approximates, so
    /// the models are not stretched by the rounding.
    pub fn prepare(&mut self, gpu: &Gpu, preview: &Preview, size: PictureSize, aspect: f32) {
        self.item = None;
        self.figure = None;
        let mut matrices = vec![Mat4::IDENTITY; ITEM_SLOT + 1];
        if let (Some(item), Some(rect)) = (preview.item, preview.item_window.pixels(size)) {
            let held = &self.items[item_index(item.shape)];
            let shown = rect.shown_aspect(size, aspect);
            let (model, view_proj) = item_view(
                item.shape,
                item.turn,
                held.middle,
                shown,
                item_distance(item.shape, shown, held.wide),
                held.shift,
            );
            matrices[ITEM_SLOT] = model;
            self.item_bindings.write(gpu, &window_globals(view_proj));
            self.item = Some(Drawn {
                rect,
                meshes: vec![(held.span, ITEM_SLOT)],
            });
        }
        if let Some(rect) = preview.figure_window.pixels(size) {
            let shown = rect.shown_aspect(size, aspect);
            let view = match self.figure_view {
                Some((key, view)) if key == shown.to_bits() => view,
                _ => {
                    let view = figure_view(&self.points, shown);
                    self.figure_view = Some((shown.to_bits(), view));
                    view
                }
            };
            for (matrix, pose) in matrices.iter_mut().zip(&self.pose) {
                *matrix = view.placement * *pose;
            }
            self.figure_bindings
                .write(gpu, &window_globals(view.view_proj));
            let worn = self
                .pieces
                .iter()
                .filter(|piece| preview.gear.shows(piece.item))
                .map(|piece| (piece.span, piece.slot));
            self.figure = Some(Drawn {
                rect,
                meshes: self
                    .body
                    .iter()
                    .enumerate()
                    .map(|(slot, span)| (*span, slot))
                    .chain(worn)
                    .collect(),
            });
        }
        self.models.write(gpu, &matrices);
    }

    /// Draws what [`PreviewPass::prepare`] posed, each model into its window.
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, parts: &PartsPipeline) {
        if self.item.is_none() && self.figure.is_none() {
            return;
        }
        pass.set_pipeline(&parts.pipeline);
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
        for (window, bindings) in [
            (&self.item, &self.item_bindings),
            (&self.figure, &self.figure_bindings),
        ] {
            let Some(window) = window else { continue };
            window.rect.apply(pass);
            pass.set_bind_group(0, &bindings.group, &[]);
            for (span, slot) in &window.meshes {
                pass.set_bind_group(1, &self.models.group, &[Models::offset(*slot)]);
                span.draw(pass);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::art::items::item_mesh;

    /// The shapes of window the item is drawn in, width over height: from 21 to 9 down to 0.3 (a
    /// window of 300 by 1000), the narrowest that the pickup cue keeps every item whole in, which
    /// is the item's window in a picture 0.45 wide.
    const ITEM_ASPECTS: [f32; 8] = [2.4, 16.0 / 9.0, 4.0 / 3.0, 1.0, 0.93, 0.7, 0.45, 0.3];
    /// The shapes the figure is drawn in: the same, and the figure's window in a picture 0.45
    /// wide (0.236) and narrower.
    const FIGURE_ASPECTS: [f32; 10] = [
        2.4,
        16.0 / 9.0,
        4.0 / 3.0,
        1.2,
        0.93,
        0.7,
        0.45,
        0.3,
        0.236,
        0.2,
    ];
    /// How far what is drawn may lie from a window's middle, in the window's heights: the item's
    /// size is tied to the window's height, so a window of any shape has the same swing, and the
    /// swing is a share of the item's size: the cue's is 0.06 of its 0.45, and the preview holds
    /// its larger item nearer, where the near end of the turn grows a little more.
    const CENTRED_WITHIN: f32 = ITEM_SHARE * 0.17;

    fn size(width: u32, height: u32) -> PictureSize {
        PictureSize::new((width, height), height)
    }

    fn window(x: f32, y: f32, width: f32, height: f32) -> PreviewWindow {
        PreviewWindow {
            x,
            y,
            width,
            height,
        }
    }

    fn rect(x: u32, y: u32, width: u32, height: u32) -> PixelRect {
        PixelRect {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn a_window_is_rounded_to_the_nearest_pixel_edges() {
        let picture = size(1280, 720);
        // The screen's rough boxes: 0.05 * 1280 = 64, 0.47 * 1280 = 601.6, 0.16 * 720 = 115.2 and
        // 0.78 * 720 = 561.6.
        assert_eq!(
            window(0.05, 0.16, 0.42, 0.62).pixels(picture),
            Some(rect(64, 115, 538, 447))
        );
        assert_eq!(
            window(0.0, 0.0, 1.0, 1.0).pixels(picture),
            Some(rect(0, 0, 1280, 720))
        );
        // A picture of another size: the same shares, the nearest edges.
        assert_eq!(
            window(0.53, 0.10, 0.42, 0.80).pixels(size(1024, 768)),
            Some(rect(543, 77, 430, 614))
        );
    }

    #[test]
    fn a_window_beyond_the_picture_is_cut_to_it() {
        let picture = size(1280, 720);
        assert_eq!(
            window(0.9, 0.9, 0.5, 0.5).pixels(picture),
            Some(rect(1152, 648, 128, 72))
        );
        assert_eq!(
            window(-0.2, -0.5, 0.4, 0.6).pixels(picture),
            Some(rect(0, 0, 256, 72))
        );
        assert_eq!(
            window(-1.0, -1.0, 5.0, 5.0).pixels(picture),
            Some(rect(0, 0, 1280, 720))
        );
        // Whatever is cut stays inside the picture, so that the scissor rectangle may be set.
        for (x, y, width, height) in [
            (0.9, 0.1, 0.3, 0.3),
            (-0.1, 0.8, 0.4, 0.4),
            (0.95, 0.95, 0.2, 0.2),
            (0.0, 0.0, 1.0001, 1.0001),
        ] {
            let at = window(x, y, width, height)
                .pixels(picture)
                .expect("some is left");
            assert!(at.x + at.width <= 1280 && at.y + at.height <= 720, "{at:?}");
        }
    }

    #[test]
    fn a_window_with_nothing_in_the_picture_shows_nothing() {
        let picture = size(1280, 720);
        for (what, empty) in [
            ("empty", window(0.1, 0.1, 0.0, 0.5)),
            ("flat", window(0.1, 0.1, 0.5, 0.0)),
            ("negative width", window(0.5, 0.1, -0.2, 0.5)),
            ("negative height", window(0.1, 0.5, 0.2, -0.5)),
            ("past the right", window(1.0, 0.1, 0.5, 0.5)),
            ("past the bottom", window(0.1, 1.2, 0.5, 0.5)),
            ("before the left", window(-0.5, 0.1, 0.5, 0.5)),
            ("before the top", window(0.1, -0.5, 0.5, 0.5)),
            ("x not a number", window(f32::NAN, 0.1, 0.5, 0.5)),
            ("y not a number", window(0.1, f32::NAN, 0.5, 0.5)),
            ("width not a number", window(0.1, 0.1, f32::NAN, 0.5)),
            ("height not a number", window(0.1, 0.1, 0.5, f32::NAN)),
            ("width infinite", window(0.1, 0.1, f32::INFINITY, 0.5)),
            ("x infinite", window(f32::NEG_INFINITY, 0.1, 0.5, 0.5)),
            (
                "all infinite",
                window(0.0, 0.0, f32::INFINITY, f32::INFINITY),
            ),
        ] {
            assert_eq!(empty.pixels(picture), None, "{what}");
        }
    }

    #[test]
    fn a_window_under_8_pixels_on_a_side_shows_nothing() {
        let picture = size(1280, 720);
        let wide = |pixels: f32| window(0.2, 0.2, pixels / 1280.0, 0.5).pixels(picture);
        let high = |pixels: f32| window(0.2, 0.2, 0.5, pixels / 720.0).pixels(picture);
        assert_eq!(wide(7.0), None);
        assert_eq!(wide(0.4), None);
        assert_eq!(wide(8.0).map(|at| at.width), Some(8));
        assert_eq!(high(7.0), None);
        assert_eq!(high(8.0).map(|at| at.height), Some(8));
        // What is left of a window after the cut counts, not what it was before.
        assert_eq!(window(0.995, 0.2, 0.5, 0.5).pixels(picture), None);
        assert_eq!(window(0.2, 0.995, 0.5, 0.5).pixels(picture), None);
        assert_eq!(
            window(-0.4, 0.2, 0.4 + 7.0 / 1280.0, 0.5).pixels(picture),
            None
        );
        // A picture so small that no window of it is big enough.
        assert_eq!(window(0.0, 0.0, 1.0, 1.0).pixels(size(7, 100)), None);
        assert_eq!(window(0.0, 0.0, 1.0, 1.0).pixels(size(100, 7)), None);
        assert!(window(0.0, 0.0, 1.0, 1.0).pixels(size(8, 8)).is_some());
        assert_eq!(LEAST_SIDE, 8);
    }

    /// A window of the picture is drawn for the shape it has on the target, which differs from its
    /// pixels' by how much the rounding of the picture's width made the picture wider or narrower
    /// than the target. The boxes have whole pixels for edges, so that the rounding of a window's
    /// rectangle does not hide a difference that is a thousandth for a window of 1000 by 999.
    #[test]
    fn a_window_is_drawn_for_the_shape_it_has_on_the_target_and_not_the_rounded_pictures() {
        for (target, lines, at, stretched) in [
            // 540 * 1000 / 999 = 540.54 columns, rounded to 541.
            ((1000, 999), 540, rect(100, 90, 270, 270), true),
            // 12 * 37 / 24 = 18.5 columns, rounded to 19: a coarse picture, a window 3 % off.
            ((37, 24), 12, rect(2, 1, 14, 9), true),
            // A picture of the target's shape needs no correction.
            ((1280, 720), 540, rect(60, 40, 400, 300), false),
        ] {
            let picture = PictureSize::new(target, lines);
            let shares = PreviewWindow {
                x: at.x as f32 / picture.width as f32,
                y: at.y as f32 / picture.height as f32,
                width: at.width as f32 / picture.width as f32,
                height: at.height as f32 / picture.height as f32,
            };
            assert_eq!(shares.pixels(picture), Some(at), "the box is whole pixels");
            // The same shares of the target, which the enlarged picture fills.
            let on_the_target = shares.width * target.0 as f32 / (shares.height * target.1 as f32);
            let shown = at.shown_aspect(picture, target.0 as f32 / target.1 as f32);
            assert!(
                (shown / on_the_target - 1.0).abs() < 1e-5,
                "{target:?}: {shown} against {on_the_target}"
            );
            let in_pixels = at.width as f32 / at.height as f32;
            let off = (in_pixels / on_the_target - 1.0).abs();
            assert_eq!(
                off > 5e-4,
                stretched,
                "{target:?}: the pixels' shape is {off} off"
            );
        }
    }

    #[test]
    fn the_backdrop_is_a_very_dark_faintly_cool_grey() {
        let [r, g, b] = BACKDROP;
        assert!(r.max(g).max(b) <= 0x30, "very dark");
        assert!(b > r && b - r < 0x10, "faintly cool");
        let colour = backdrop();
        assert_eq!(colour.a, 1.0);
        for (level, channel) in BACKDROP.into_iter().zip([colour.r, colour.g, colour.b]) {
            assert_eq!(channel, f64::from(level) / 255.0);
        }
    }

    #[test]
    fn the_turn_is_held_to_one_circle_and_never_not_a_number() {
        assert_eq!(held_turn(0.0), 0.0);
        assert_eq!(held_turn(TAU), 0.0);
        assert_eq!(held_turn(1.25), 1.25);
        assert!((held_turn(-0.5) - (TAU - 0.5)).abs() < 1e-6);
        for turn in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(held_turn(turn), 0.0);
        }
        // A whole number of circles turns the item as no turn does: the same rotation.
        for circles in [-3.0, -1.0, 1.0, 2.0, 7.0, 100.0] {
            for turn in [0.0, 0.7, 2.0, 5.5] {
                let held = held_turn(turn + circles * TAU);
                assert!((0.0..TAU).contains(&held), "{held}");
                let (a, b) = (Mat4::from_rotation_y(held), Mat4::from_rotation_y(turn));
                assert!(
                    a.abs_diff_eq(b, 2e-3),
                    "{circles} circles and {turn}: {held}"
                );
            }
        }
    }

    /// What the camera sees of `points` through `clip`: where each falls in the window, from -1 to
    /// 1 across and up, and how deep, from 0 at the near plane to 1 at the far.
    fn seen(clip: Mat4, points: impl Iterator<Item = Vec3>) -> Vec<Vec3> {
        points
            .map(|point| {
                let at = clip * point.extend(1.0);
                assert!(at.w > 0.0, "{point} is behind the eye");
                at.truncate() / at.w
            })
            .collect()
    }

    fn extent(seen: &[Vec3]) -> (Vec2, Vec2) {
        bounds_of(seen.iter().map(|at| at.truncate()))
    }

    fn middle_of(mesh: &Mesh) -> Vec3 {
        let bounds = mesh.bounds().expect("not empty");
        (bounds.min + bounds.max) * 0.5
    }

    /// How far the middle of a box `extent` lies from the window's middle, in the window's heights
    /// across and up (the window is 2 high in the clip space, and `aspect` times as wide as high).
    fn from_the_middle(extent: (Vec2, Vec2), aspect: f32) -> Vec2 {
        (extent.0 + extent.1) * 0.5 * Vec2::new(aspect, 1.0) * 0.5
    }

    /// The item's pose and projection as the pass draws it in a window of this `aspect`: at the
    /// distance its share of the window gives, moved by `shift`.
    fn view_of(shape: ItemShape, mesh: &Mesh, turn: f32, aspect: f32, shift: Vec2) -> (Mat4, Mat4) {
        let middle = middle_of(mesh);
        let distance = item_distance(shape, aspect, wide_share(shape, mesh, middle));
        item_view(shape, turn, middle, aspect, distance, shift)
    }

    #[test]
    fn a_held_item_is_whole_and_about_centred_in_a_window_of_any_shape_at_every_turn() {
        for shape in ItemShape::ALL {
            let mesh = item_mesh(shape);
            let middle = middle_of(&mesh);
            let shift = held_shift(shape, &mesh, middle);
            assert!(shift.length() < 0.1, "{shape:?} is moved by {shift}");
            for aspect in ITEM_ASPECTS {
                for step in 0..72 {
                    let turn = step as f32 * 5.0_f32.to_radians();
                    let (model, view_proj) = view_of(shape, &mesh, turn, aspect, shift);
                    let at = seen(view_proj * model, positions(&mesh));
                    let (low, high) = extent(&at);
                    // Whole: the window's edge is not touched, and the item is between the planes.
                    assert!(
                        low.min_element() > -1.0 && high.max_element() < 1.0,
                        "{shape:?} at {aspect} and a turn of {step} x 5 degrees: {low} to {high}"
                    );
                    assert!(
                        at.iter().all(|at| (0.0..1.0).contains(&at.z)),
                        "{shape:?} is cut by a plane"
                    );
                    let off = from_the_middle((low, high), aspect);
                    assert!(
                        off.abs().max_element() <= CENTRED_WITHIN,
                        "{shape:?} at {aspect} and a turn of {step} x 5 degrees: {off} window \
                         heights from the middle"
                    );
                }
            }
        }
    }

    #[test]
    fn a_held_item_turns_about_a_point_that_stays_in_the_middle_of_its_window() {
        for shape in ItemShape::ALL {
            let mesh = item_mesh(shape);
            let middle = middle_of(&mesh);
            let shift = held_shift(shape, &mesh, middle);
            for aspect in [WIDE_ASPECT, 0.45] {
                let pivot = |turn: f32| {
                    let (model, view_proj) = view_of(shape, &mesh, turn, aspect, shift);
                    (view_proj * model * middle.extend(1.0)).truncate()
                };
                let first = pivot(0.0);
                for step in 1..24 {
                    let now = pivot(step as f32 * 15.0_f32.to_radians());
                    assert!((now - first).length() < 1e-4, "{shape:?} slides at {step}");
                }
            }
        }
    }

    /// How far the middle of the item's drawn box is from the window's middle, averaged over a turn,
    /// in the window's heights, when it is moved by `shift`.
    fn average_off_the_middle(shape: ItemShape, shift: Vec2) -> Vec2 {
        let mesh = item_mesh(shape);
        let turns = 72;
        let mut total = Vec2::ZERO;
        for step in 0..turns {
            let turn = step as f32 / turns as f32 * TAU;
            let (model, view_proj) = view_of(shape, &mesh, turn, WIDE_ASPECT, shift);
            let at = seen(view_proj * model, positions(&mesh));
            total += from_the_middle(extent(&at), WIDE_ASPECT);
        }
        total / turns as f32
    }

    /// The window's middle is on average where the item's drawn box is, to a hundredth: that is what
    /// the shift is taken for.
    #[test]
    fn the_shift_puts_the_average_of_the_drawn_box_in_the_middle_of_the_window() {
        for shape in ItemShape::ALL {
            let mesh = item_mesh(shape);
            let shift = held_shift(shape, &mesh, middle_of(&mesh));
            let average = average_off_the_middle(shape, shift);
            assert!(
                average.abs().max_element() < 0.01,
                "{shape:?}: {average} window heights from the middle on average"
            );
        }
        // A weapon's head hangs to one side of its leaning haft: moving it is needed.
        for shape in [ItemShape::Hatchet, ItemShape::Maul] {
            let average = average_off_the_middle(shape, Vec2::ZERO);
            assert!(
                average.abs().max_element() > 0.02,
                "{shape:?} is held at {average}"
            );
        }
    }

    /// The longest side of the box of `shape`'s mesh as it falls in a 16 to 9 window, in the
    /// window's heights, at the start of the turn (where it lies across the window but for the tip
    /// and the lean).
    fn longest_side_in_the_window(shape: ItemShape) -> f32 {
        let mesh = item_mesh(shape);
        let bounds = mesh.bounds().expect("not empty");
        let size = bounds.size();
        let axis = if size.x >= size.y && size.x >= size.z {
            Vec3::X
        } else if size.y >= size.z {
            Vec3::Y
        } else {
            Vec3::Z
        };
        let half = axis * (size.dot(axis) / 2.0);
        let middle = middle_of(&mesh);
        let (model, view_proj) = view_of(shape, &mesh, 0.0, WIDE_ASPECT, Vec2::ZERO);
        let ends = seen(
            view_proj * model,
            [middle - half, middle + half].into_iter(),
        );
        let across = (ends[0] - ends[1]).truncate() * Vec2::new(WIDE_ASPECT, 1.0) * 0.5;
        across.length()
    }

    #[test]
    fn the_items_longest_side_covers_its_share_of_the_windows_height() {
        // The tip and the lean take a little of it, as they do in the cue.
        for shape in ItemShape::ALL {
            let side = longest_side_in_the_window(shape);
            assert!(
                (ITEM_SHARE - 0.06..=ITEM_SHARE + 0.03).contains(&side),
                "{shape:?}: the longest side covers {side} of the window's height"
            );
        }
        // Larger than the cue's 45 % of the picture: the window is the screen's subject.
        const { assert!(ITEM_SHARE > crate::render::cue::HELD_SHARE + 0.1) };
        // A window wide enough holds every item at the distance of its height alone; a narrow one
        // holds the widest farther off, and never past the farthest.
        let half = half_height_per_metre();
        for shape in ItemShape::ALL {
            let mesh = item_mesh(shape);
            let wide = wide_share(shape, &mesh, middle_of(&mesh));
            let by_height = shape.longest_side() / (ITEM_SHARE * 2.0 * half);
            assert_eq!(
                item_distance(shape, WIDE_ASPECT, wide),
                by_height,
                "{shape:?}"
            );
            assert!(item_distance(shape, 0.3, wide) >= by_height, "{shape:?}");
            assert!(
                item_distance(shape, 0.001, wide) <= ITEM_FARTHEST,
                "{shape:?}"
            );
        }
    }

    const WIDE_ASPECT: f32 = 16.0 / 9.0;

    fn figure() -> &'static Humanoid {
        static FIGURE: std::sync::OnceLock<Humanoid> = std::sync::OnceLock::new();
        FIGURE.get_or_init(Humanoid::mannequin)
    }

    fn figure_points() -> &'static FigurePoints {
        static POINTS: std::sync::OnceLock<FigurePoints> = std::sync::OnceLock::new();
        POINTS.get_or_init(|| FigurePoints::new(figure()))
    }

    /// What the figure wears, `None` for a slot with nothing in it.
    fn worn(
        weapon: Option<ItemShape>,
        head: Option<ItemShape>,
        body: Option<ItemShape>,
        legs: Option<ItemShape>,
    ) -> Gear {
        Gear {
            weapon,
            head,
            body,
            legs,
        }
    }

    /// Everything worn, with `weapon` in the hand.
    fn dressed(weapon: ItemShape) -> Gear {
        worn(
            Some(weapon),
            Some(ItemShape::HideCap),
            Some(ItemShape::PaddedCoat),
            Some(ItemShape::WrappedBoots),
        )
    }

    /// The gear the figure is drawn in by the tests, each piece alone, bare, and all of it with
    /// each weapon.
    fn gears() -> Vec<(&'static str, Gear)> {
        vec![
            ("bare", Gear::NONE),
            ("hatchet", worn(Some(ItemShape::Hatchet), None, None, None)),
            ("maul", worn(Some(ItemShape::Maul), None, None, None)),
            ("cap", worn(None, Some(ItemShape::HideCap), None, None)),
            ("coat", worn(None, None, Some(ItemShape::PaddedCoat), None)),
            (
                "boots",
                worn(None, None, None, Some(ItemShape::WrappedBoots)),
            ),
            ("dressed with the hatchet", dressed(ItemShape::Hatchet)),
            ("dressed with the maul", dressed(ItemShape::Maul)),
        ]
    }

    /// The points of the figure that are drawn when it wears `gear`, in its rest pose.
    fn drawn(gear: &Gear) -> Vec<Vec3> {
        let figure = figure();
        figure
            .parts
            .iter()
            .flat_map(|part| positions(&part.mesh))
            .chain(figure.worn(gear).flat_map(|piece| positions(&piece.mesh)))
            .collect()
    }

    /// The points of the figure and of each weapon it could hold, one set for each: the figure
    /// alone, and the figure with the weapon in its hand.
    fn candidates() -> Vec<(&'static str, Vec<Vec3>)> {
        let points = figure_points();
        let mut sets = vec![("the figure alone", points.fixed.clone())];
        for (item, weapon) in &points.weapons {
            let mut set = points.fixed.clone();
            set.extend(weapon);
            let name = if *item == ItemShape::Maul {
                "the maul"
            } else {
                "the hatchet"
            };
            sets.push((name, set));
        }
        sets
    }

    /// The farthest, across and up or down, that each set of `candidates` reaches from the window's
    /// middle in `view`, in the window's half sides.
    fn reaches(view: &FigureView) -> Vec<(&'static str, Vec2)> {
        candidates()
            .into_iter()
            .map(|(name, set)| {
                let (low, high) = extent(&seen(view.view_proj * view.placement, set.into_iter()));
                (name, high.max(-low))
            })
            .collect()
    }

    #[test]
    fn the_figure_is_whole_and_centred_on_itself_and_each_weapon_is_whole_in_a_window_of_any_shape()
    {
        for aspect in FIGURE_ASPECTS {
            let view = figure_view(figure_points(), aspect);
            let clip = view.view_proj * view.placement;
            // The body and the soft gear it could wear stand about the middle of the window.
            let own = seen(clip, figure_points().fixed.iter().copied());
            let (own_low, own_high) = extent(&own);
            let off = (own_low + own_high) * 0.5;
            assert!(off.abs().max_element() < 1e-3, "at {aspect}: {off}");
            // The figure and each weapon in its hand reach no farther than the shares from the
            // middle, and the farthest of them reaches exactly its share on the side that decides
            // (the distance is not at a limit down to these shapes).
            let mut most: f32 = 0.0;
            for (name, reach) in reaches(&view) {
                let ratio = (reach.x / FIGURE_WIDTH_SHARE).max(reach.y / FIGURE_HEIGHT_SHARE);
                assert!(
                    ratio < 1.0 + 1e-4,
                    "{name} at {aspect}: {reach} of the window"
                );
                most = most.max(ratio);
            }
            assert!(
                (most - 1.0).abs() < 1e-4,
                "at {aspect}: the farthest reaches {most}"
            );
            // And what is drawn of each gear is whole in the window and between the planes.
            for (name, gear) in gears() {
                let at = seen(clip, drawn(&gear).into_iter());
                let (low, high) = extent(&at);
                assert!(
                    low.min_element() > -1.0 && high.max_element() < 1.0,
                    "{name} at {aspect}: {low} to {high}"
                );
                assert!(
                    at.iter().all(|at| (0.0..1.0).contains(&at.z)),
                    "{name} at {aspect} is cut by a plane"
                );
            }
        }
    }

    #[test]
    fn the_figure_faces_the_viewer_with_its_right_hand_and_its_weapon_at_the_viewers_left() {
        let gear = dressed(ItemShape::Hatchet);
        let view = figure_view(figure_points(), WIDE_ASPECT);
        let clip = view.view_proj * view.placement;
        let figure = figure();
        let across = |joint: Joint| {
            let at = seen(clip, positions(&figure.parts[joint.index()].mesh));
            at.iter().map(|at| at.x).sum::<f32>() / at.len() as f32
        };
        assert!(
            across(Joint::RightHand) < -0.05,
            "{}",
            across(Joint::RightHand)
        );
        assert!(
            across(Joint::LeftHand) > 0.05,
            "{}",
            across(Joint::LeftHand)
        );
        assert!(across(Joint::RightFoot) < 0.0 && across(Joint::LeftFoot) > 0.0);
        let weapon: Vec<Vec3> = figure
            .worn(&gear)
            .filter(|piece| piece.item.weapon().is_some())
            .flat_map(|piece| positions(&piece.mesh))
            .collect();
        let at = seen(clip, weapon.into_iter());
        assert!(!at.is_empty());
        assert!(
            at.iter().all(|at| at.x < 0.0),
            "the weapon is left of the middle"
        );
        // The front (-z) is turned to the camera at the origin: a point of the front is nearer.
        let toward = |z: f32| view.placement.transform_point3(Vec3::new(0.0, 1.0, z)).z;
        assert!(toward(-0.2) > toward(0.1), "the figure shows its back");
        // The figure is in front of the eye and upright.
        assert!(toward(0.0) < -FIGURE_NEAREST);
        let up = view.placement.transform_vector3(Vec3::Y);
        assert!((up - Vec3::Y).length() < 1e-6, "{up}");
    }

    /// What the figure wears never moves it or changes its size: the view is made of the figure and
    /// the weapons it could hold and of no gear at all. The largest weapon sets the distance, so
    /// that every weapon is whole: the maul, whose head is held forward and so is near the viewer,
    /// makes the figure smaller than the figure alone or with the hatchet would need. The numbers
    /// are the ones `docs/technical/rendering.md` gives, at 16 to 9 and in every window as wide for
    /// its height as 0.93 or wider, where the height decides.
    #[test]
    fn the_figure_is_seen_from_where_the_largest_weapon_needs_whatever_it_wears() {
        let points = figure_points();
        let distance_of =
            |points: &FigurePoints, aspect: f32| -figure_view(points, aspect).placement.w_axis.z;
        let alone = FigurePoints {
            fixed: points.fixed.clone(),
            weapons: Vec::new(),
        };
        let with = |item: ItemShape| FigurePoints {
            fixed: points.fixed.clone(),
            weapons: points
                .weapons
                .iter()
                .filter(|(shape, _)| *shape == item)
                .cloned()
                .collect(),
        };
        let bare = distance_of(&alone, WIDE_ASPECT);
        let hatchet = distance_of(&with(ItemShape::Hatchet), WIDE_ASPECT);
        let maul = distance_of(&with(ItemShape::Maul), WIDE_ASPECT);
        let all = distance_of(points, WIDE_ASPECT);
        // The farthest of them is the one for all, and it is the maul's: the hatchet is framed by
        // the cap and the boots, and leaves the distance as it is.
        assert_eq!(all, bare.max(hatchet).max(maul));
        assert_eq!(all, maul, "the maul reaches the farthest");
        assert!((hatchet - bare).abs() < 1e-3, "{hatchet} against {bare}");
        // The figure alone, 1.75 m with its cap and its boots, would fill 93 % of the window's
        // height from 1.63 m; the maul asks for 2.21 m.
        assert!((bare - 1.63).abs() < 0.01, "{bare}");
        assert!((maul - 2.21).abs() < 0.01, "{maul}");
        // So the figure, which the maul does not move, fills two thirds of the window's height.
        let view = figure_view(points, WIDE_ASPECT);
        let (low, high) = extent(&seen(
            view.view_proj * view.placement,
            points.fixed.iter().copied(),
        ));
        let height = (high.y - low.y) * 0.5;
        assert!((height - 0.668).abs() < 0.005, "{height}");
        // The window's shape does not change where the figure stands where the height decides.
        for aspect in [2.4, 1.0, 0.93] {
            assert!(
                (distance_of(points, aspect) - all).abs() < 1e-3,
                "at {aspect}"
            );
        }
        // The maul's head reaches 0.44 m nearer the viewer than the body and its soft gear do.
        let nearest = |points: &[Vec3]| points.iter().map(|p| p.z).fold(f32::MAX, f32::min);
        let (_, maul_points) = points
            .weapons
            .iter()
            .find(|(item, _)| *item == ItemShape::Maul)
            .expect("the maul is a piece of gear");
        let ahead = nearest(&points.fixed) - nearest(maul_points);
        assert!((ahead - 0.44).abs() < 0.01, "{ahead}");
    }

    /// A window too narrow for the figure's height to decide is decided by its width, which the
    /// farthest reach across fills to 90 %, and far narrower than that the figure is put no farther
    /// than `FIGURE_FARTHEST` and the window cuts it at its sides: the matrices stay finite, the
    /// planes hold the figure, and its height stays whole.
    #[test]
    fn a_narrow_window_is_decided_by_the_width_and_the_farthest_distance_is_held() {
        for aspect in [0.236, 0.2] {
            let view = figure_view(figure_points(), aspect);
            let mut widest: f32 = 0.0;
            for (name, reach) in reaches(&view) {
                assert!(
                    reach.x < FIGURE_WIDTH_SHARE + 2e-3 && reach.y < FIGURE_HEIGHT_SHARE - 0.1,
                    "{name} at {aspect}: {reach} of the window"
                );
                widest = widest.max(reach.x);
            }
            assert!(
                (widest - FIGURE_WIDTH_SHARE).abs() < 2e-3,
                "at {aspect}: {widest}"
            );
        }
        for aspect in [0.05, 0.01] {
            let view = figure_view(figure_points(), aspect);
            for matrix in [view.placement, view.view_proj] {
                assert!(
                    matrix.to_cols_array().iter().all(|value| value.is_finite()),
                    "at {aspect}: {matrix}"
                );
            }
            assert_eq!(-view.placement.w_axis.z, FIGURE_FARTHEST, "at {aspect}");
            // The depth planes, read back from the projection, hold the figure.
            let (m22, m32) = (view.view_proj.z_axis.z, view.view_proj.w_axis.z);
            let (near, far) = (m32 / m22, m32 / (m22 + 1.0));
            assert!(
                near >= NEAR && near < far,
                "at {aspect}: planes at {near} and {far}"
            );
            for (name, gear) in gears() {
                let at = seen(view.view_proj * view.placement, drawn(&gear).into_iter());
                assert!(
                    at.iter().all(|at| (0.0..1.0).contains(&at.z)),
                    "{name} at {aspect} is cut by a plane"
                );
                // Whole in height, and at 0.01 far wider than the window.
                let (low, high) = extent(&at);
                assert!(
                    low.y > -1.0 && high.y < 1.0,
                    "{name} at {aspect}: {low} to {high}"
                );
                if aspect == 0.01 {
                    assert!(low.x < -1.0 && high.x > 1.0, "{name}: {low} to {high}");
                }
            }
        }
    }

    #[test]
    fn what_a_window_reads_has_no_fog_no_lamp_and_the_lift_of_the_cue() {
        let globals = window_globals(Mat4::IDENTITY);
        let farthest = FIGURE_FARTHEST + 2.0;
        assert!(globals.fog_start > farthest * 10.0, "{}", globals.fog_start);
        assert!(globals.fog_end > globals.fog_start);
        assert!(globals.ambient.iter().all(|&level| level >= CUE_AMBIENT));
        assert!(globals.lights.iter().all(|light| *light == LightSlot::OFF));
        // The haze of the fog reads this, and it must not be 0.
        assert!(globals.sky_ease > 0.0);
        assert_eq!(globals.eye, [0.0; 3]);
        let view_proj = Mat4::from_rotation_y(0.3);
        assert_eq!(
            window_globals(view_proj).view_proj,
            view_proj.to_cols_array_2d()
        );
    }
}
