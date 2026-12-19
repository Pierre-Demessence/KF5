//! The items' meshes and the curves of the weapons in hand: [`weapon_mesh`] builds the Rusted
//! Hatchet and the Grave Maul as the first-person view-model shows them, [`swing_pose`] says
//! where each is, in the camera's frame, at any moment of a swing, and [`item_mesh`] gives all six
//! items of the level ([`ItemShape`]: the two weapons, the Hide Cap, the Padded Coat, the Wrapped
//! Boots and the Healing Herb) as the things that lie on the ground and float in the pickup cue,
//! with [`ItemShape::model`] saying where each rests.
//!
//! **The weapon's frame.** The grip is the origin, the haft runs along +y with the head toward +y,
//! and the head faces +x: a hatchet's edge, a maul's striking face. Right-handed, as every mesh of
//! the art. The mesh is lit as baked, as a prop is, but it never touches the ground: its tint has no
//! dark foot.
//!
//! **The other items' frame.** The origin is on the ground under the middle of the item, y is up
//! and the front is -z, as a prop's (`shapes.rs`): the item sits on the ground and its lowest point
//! is at y = 0. Each is one mesh of one part, opaque, made of the existing textures with colours
//! painted into the vertices, and lit as the weapons are (no dark foot, since the cue floats it
//! into view; an item is small, and the sky's shade of a face's normal is all its light).
//!
//! **Resting** ([`ItemShape::model`]). A flat item lies with its middle at the ground point it is
//! given and its front toward the yaw; a weapon lies on its side with its head toward the yaw, its
//! haft on the ground (the maul's head end a little raised, so that both its ends touch). A leaning
//! weapon stands on its butt at the point, tipped [`LEAN`] from the vertical (it rests on the gentle
//! foot of a bank, so it lies nearly down) with its head toward the yaw (toward the bank), its flat
//! face turned up and to the walker; a piece of armour or the herb cannot lean and lies as it does
//! flat. All of it is turned by [`super::trig`]'s exact sine and cosine.
//!
//! **The camera's frame** is the world's at a yaw of 0: x to the right, y up, and the view looking
//! toward -z, so a weapon in front of the camera has a negative z. [`ViewModelPose`] gives the
//! grip's place there and the directions the haft and the head's face point in, and
//! [`ViewModelPose::matrix`] turns them into the matrix that moves a weapon's mesh into the view.
//! The numbers assume a vertical angle of view of about 65 degrees: at 0.7 m in front of the camera
//! the view is 0.45 m up and down and 0.8 m to each side at 16:9.
//!
//! **The swing** is four stages ([`SwingStage`]) with a progress from 0 to 1 in each, and the
//! stages meet exactly: the rest pose is the end of the return and the start of the startup, the
//! startup ends where the active part starts and the active part where the return starts. At rest
//! the weapon is held low at the right of the view with a slow sway of its own; the startup draws
//! it back and up, the active part sweeps it across the view from the right to the left through the
//! middle, and the return brings it back. The maul's startup is slower, its raise higher and its
//! sweep wider than the hatchet's (the times are the game's, `docs/design/gameplay.md`; the curve
//! only has to follow progress).
//!
//! Pure: only exactly rounded float operations and the trigonometry of [`super::trig`], so the
//! same arguments always give the same bytes.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use glam::{Mat4, Vec2, Vec3, Vec4};

use super::mesh::Mesh;
use super::noise::lerp;
use super::paint::smoothstep;
use super::shapes::{Dice, Face, Light, Paint, Shaper, frame, ring, ring_in};
use super::textures::TextureId;
use super::trig::sin_cos;

/// A weapon the art can build. The art's own list: the game's `Weapon` maps onto it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WeaponKind {
    Hatchet,
    Maul,
}

impl WeaponKind {
    /// Both, hatchet first.
    pub const ALL: [WeaponKind; 2] = [WeaponKind::Hatchet, WeaponKind::Maul];

    /// The most triangles of the weapon's mesh.
    pub const fn budget(self) -> usize {
        match self {
            WeaponKind::Hatchet => HATCHET_BUDGET,
            WeaponKind::Maul => MAUL_BUDGET,
        }
    }
}

/// The most triangles of each weapon's mesh.
pub const HATCHET_BUDGET: usize = 250;
pub const MAUL_BUDGET: usize = 400;

/// How high the weapon is built above the ground that its light assumes, so the butt of the haft,
/// below the grip, gets no dark foot.
const LIFT: f32 = 0.5;
/// The sides of the round parts.
const SIDES: usize = 8;
/// How many metres one repeat of each texture covers on a weapon.
pub(super) const WOOD_METRES: f32 = 0.35;
const LEATHER_METRES: f32 = 0.2;
const IRON_METRES: f32 = 0.3;
const STONE_METRES: f32 = 0.5;

/// The mesh of a weapon in its own frame (see the module's text), opaque.
pub fn weapon_mesh(kind: WeaponKind) -> Mesh {
    let mut shaper = Shaper::new(Light::new(0x7765_6170 ^ kind as u32, 0.0, 0.1));
    match kind {
        WeaponKind::Hatchet => hatchet(&mut shaper),
        WeaponKind::Maul => maul(&mut shaper),
    }
    let mut mesh = shaper.finish().opaque;
    mesh.translate(Vec3::new(0.0, -LIFT, 0.0));
    mesh
}

/// A point `y` metres above a weapon's grip or an item's ground, in the frame the light is baked in.
fn at(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y + LIFT, z)
}

/// A round bar along `path` of the given radii, closed at the far end if `cap` is set.
fn bar(shaper: &mut Shaper, paint: Paint, path: &[Vec3], radii: &[f32], metres: f32, cap: bool) {
    shaper.tube(paint, path, radii, SIDES, Vec2::splat(metres));
    if cap {
        let last = path.len() - 1;
        let direction = (path[last] - path[last - 1]).normalize();
        let end = ring_in(path[last], frame(direction), SIDES, radii[last]);
        shaper.cap(paint, &end, direction, metres);
    }
}

/// A flat convex polygon face, `corners` in order round it, wound so that it faces `toward` (a
/// direction the face is roughly square to) whichever way round they are given.
fn face(shaper: &mut Shaper, paint: Paint, corners: &[Vec3], toward: Vec3) {
    let normal = (corners[1] - corners[0]).cross(corners[2] - corners[0]);
    let mut order: Vec<usize> = (0..corners.len()).collect();
    if normal.dot(toward) < 0.0 {
        order.reverse();
    }
    let flat = normal.normalize() * normal.dot(toward).signum();
    let ids: Vec<u32> = order
        .iter()
        .map(|&k| {
            let p = corners[k];
            let uv = Vec2::new(p.x + p.z, -p.y) / IRON_METRES;
            shaper.vertex(paint, p, flat, uv)
        })
        .collect();
    for k in 1..ids.len() - 1 {
        shaper.triangle(paint, ids[0], ids[k], ids[k + 1]);
    }
}

/// The Rusted Hatchet: a short haft of wood with a wrapped leather grip and an iron butt cap, and an
/// iron head on top, a wedge that flares into an edge toward +x, held by a collar. The edge is
/// brighter where it was honed. About 190 triangles.
fn hatchet(shaper: &mut Shaper) {
    let wood = Paint::of(TextureId::Wood);
    let leather = Paint::of(TextureId::Leather);
    let iron = Paint::of(TextureId::RustedIron);
    let honed = iron.dimmed(1.45);

    // The haft, flared at the butt, under the head's eye.
    let haft = [(-0.12, 0.026), (-0.08, 0.021), (0.20, 0.019), (0.50, 0.018)];
    let path: Vec<Vec3> = haft.iter().map(|&(y, _)| at(0.0, y, 0.0)).collect();
    let radii: Vec<f32> = haft.iter().map(|&(_, r)| r).collect();
    bar(shaper, wood, &path, &radii, WOOD_METRES, false);
    // The butt, a cap of iron.
    let butt = ring_in(at(0.0, -0.12, 0.0), frame(-Vec3::Y), SIDES, 0.026);
    shaper.cap(iron.dimmed(0.8), &butt, -Vec3::Y, IRON_METRES);

    // The grip: leather wrapped in bands, each a little proud of the one under it.
    let wraps = [-0.09, -0.05, -0.01, 0.03, 0.07, 0.11];
    let path: Vec<Vec3> = wraps.iter().map(|&y| at(0.0, y, 0.0)).collect();
    let radii: Vec<f32> = (0..wraps.len())
        .map(|k| if k % 2 == 0 { 0.025 } else { 0.029 })
        .collect();
    bar(shaper, leather, &path, &radii, LEATHER_METRES, false);

    // The collar under the head.
    bar(
        shaper,
        iron,
        &[
            at(0.0, 0.385, 0.0),
            at(0.0, 0.405, 0.0),
            at(0.0, 0.425, 0.0),
        ],
        &[0.026, 0.034, 0.026],
        IRON_METRES,
        false,
    );

    // The head, in profile in the xy plane and a wedge in z: thick at the eye, a hair at the edge.
    let a = (-0.040, 0.43);
    let b = (-0.040, 0.57);
    let c = (0.040, 0.58);
    let d = (0.175, 0.64);
    let m = (0.195, 0.47);
    let e = (0.185, 0.30);
    let f = (0.040, 0.405);
    let thick = |x: f32| if x <= 0.04 { 0.032 } else { 0.004 };
    let p = |q: (f32, f32), side: f32| at(q.0, q.1, side * thick(q.0));
    for side in [1.0, -1.0] {
        let toward = Vec3::Z * side;
        face(
            shaper,
            iron,
            &[p(a, side), p(f, side), p(c, side), p(b, side)],
            toward,
        );
        for tri in [[f, e, m], [f, m, d], [f, d, c]] {
            face(shaper, iron, &tri.map(|q| p(q, side)), toward);
        }
    }
    // The edges between the two faces: the poll, the top, the bottom and the edge itself.
    let strips = [
        (a, b, iron, -Vec3::X),
        (b, c, iron, Vec3::Y),
        (c, d, iron, Vec3::Y),
        (d, m, honed, Vec3::X),
        (m, e, honed, Vec3::X),
        (e, f, iron, -Vec3::Y),
        (f, a, iron, -Vec3::Y),
    ];
    for (from, to, paint, toward) in strips {
        let corners = [p(from, 1.0), p(from, -1.0), p(to, -1.0), p(to, 1.0)];
        face(shaper, paint, &corners, toward);
    }
}

/// The Grave Maul: a long haft of wood with a wrapped leather grip, and a big head of stone on top
/// across it, an octagonal barrel with an iron band near each end, an iron plate on its striking
/// end (+x) and a collar of iron where the haft enters it. About 360 triangles.
fn maul(shaper: &mut Shaper) {
    let wood = Paint::of(TextureId::Wood);
    let leather = Paint::of(TextureId::Leather);
    let iron = Paint::of(TextureId::RustedIron);
    let stone = Paint::of(TextureId::StatueStone);

    let haft = [
        (-0.22, 0.040),
        (-0.16, 0.032),
        (0.40, 0.030),
        (0.95, 0.032),
        (1.00, 0.033),
    ];
    let path: Vec<Vec3> = haft.iter().map(|&(y, _)| at(0.0, y, 0.0)).collect();
    let radii: Vec<f32> = haft.iter().map(|&(_, r)| r).collect();
    bar(shaper, wood, &path, &radii, WOOD_METRES, false);
    let butt = ring_in(at(0.0, -0.22, 0.0), frame(-Vec3::Y), SIDES, 0.040);
    shaper.cap(iron.dimmed(0.8), &butt, -Vec3::Y, IRON_METRES);

    // The grip, wrapped from just under the hand to a hand's length above it.
    let wraps = [-0.14, -0.08, -0.02, 0.04, 0.10, 0.16, 0.22];
    let path: Vec<Vec3> = wraps.iter().map(|&y| at(0.0, y, 0.0)).collect();
    let radii: Vec<f32> = (0..wraps.len())
        .map(|k| if k % 2 == 0 { 0.034 } else { 0.039 })
        .collect();
    bar(shaper, leather, &path, &radii, LEATHER_METRES, false);

    // The collar where the haft enters the head.
    bar(
        shaper,
        iron,
        &[at(0.0, 0.82, 0.0), at(0.0, 0.85, 0.0), at(0.0, 0.88, 0.0)],
        &[0.038, 0.050, 0.038],
        IRON_METRES,
        false,
    );

    // The head: a barrel along x through the top of the haft, chamfered at both ends.
    let head_y = 0.95;
    let barrel = [
        (-0.21, 0.085),
        (-0.18, 0.118),
        (-0.10, 0.128),
        (0.10, 0.128),
        (0.20, 0.122),
        (0.27, 0.095),
    ];
    let path: Vec<Vec3> = barrel.iter().map(|&(x, _)| at(x, head_y, 0.0)).collect();
    let radii: Vec<f32> = barrel.iter().map(|&(_, r)| r).collect();
    bar(shaper, stone, &path, &radii, STONE_METRES, false);
    let back = ring_in(path[0], frame(-Vec3::X), SIDES, radii[0]);
    shaper.cap(stone.dimmed(0.9), &back, -Vec3::X, STONE_METRES);
    let end = ring_in(path[5], frame(Vec3::X), SIDES, radii[5]);
    shaper.cap(iron, &end, Vec3::X, IRON_METRES);
    // Two iron bands, proud of the stone.
    for centre in [-0.13, 0.15] {
        let xs = [centre - 0.03, centre, centre + 0.03];
        let band: Vec<Vec3> = xs.iter().map(|&x| at(x, head_y, 0.0)).collect();
        bar(
            shaper,
            iron,
            &band,
            &[0.128, 0.142, 0.128],
            IRON_METRES,
            false,
        );
    }
}

/// One of the six items of the level: the art's own list, as [`WeaponKind`] is of the weapons, in the
/// order of the world's `ItemKind`. The two weapons come first, in the order of [`WeaponKind::ALL`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ItemShape {
    Hatchet,
    Maul,
    HideCap,
    PaddedCoat,
    WrappedBoots,
    HealingHerb,
}

/// How far a leaning weapon is tipped from the vertical, in radians: 62 degrees. The Rusted Hatchet
/// leans on the foot of the ravine's bank, a ramp that rises at about 35 degrees there, so its haft
/// can rest its top on it only by lying that low. At this angle its top touches the bank at the
/// hatchet's place and nothing of it sinks in by more than a few centimetres; a test of the level's
/// objects holds it to the real terrain.
pub const LEAN: f32 = 62.0 * PI / 180.0;

/// The most triangles of each of the four items' meshes; the weapons' are [`HATCHET_BUDGET`] and
/// [`MAUL_BUDGET`].
pub const HIDE_CAP_BUDGET: usize = 250;
pub const PADDED_COAT_BUDGET: usize = 300;
pub const WRAPPED_BOOTS_BUDGET: usize = 300;
pub const HEALING_HERB_BUDGET: usize = 300;

impl ItemShape {
    /// All six: the weapons, then the hide cap, the coat, the boots and the herb.
    pub const ALL: [ItemShape; 6] = [
        ItemShape::Hatchet,
        ItemShape::Maul,
        ItemShape::HideCap,
        ItemShape::PaddedCoat,
        ItemShape::WrappedBoots,
        ItemShape::HealingHerb,
    ];

    /// The weapon whose view-model mesh the item's is, for the two weapons.
    pub const fn weapon(self) -> Option<WeaponKind> {
        match self {
            ItemShape::Hatchet => Some(WeaponKind::Hatchet),
            ItemShape::Maul => Some(WeaponKind::Maul),
            _ => None,
        }
    }

    /// The most triangles of the item's mesh.
    pub const fn budget(self) -> usize {
        match self {
            ItemShape::Hatchet => HATCHET_BUDGET,
            ItemShape::Maul => MAUL_BUDGET,
            ItemShape::HideCap => HIDE_CAP_BUDGET,
            ItemShape::PaddedCoat => PADDED_COAT_BUDGET,
            ItemShape::WrappedBoots => WRAPPED_BOOTS_BUDGET,
            ItemShape::HealingHerb => HEALING_HERB_BUDGET,
        }
    }

    /// The longest side of the item's mesh, in metres, to the centimetre: a table for the renderer
    /// to size an item by, so that a maul and a cap can fill the view alike. A test holds it to the
    /// meshes.
    pub const fn longest_side(self) -> f32 {
        match self {
            ItemShape::Hatchet => 0.76,
            ItemShape::Maul => 1.31,
            ItemShape::HideCap => 0.27,
            ItemShape::PaddedCoat => 0.78,
            ItemShape::WrappedBoots => 0.35,
            ItemShape::HealingHerb => 0.32,
        }
    }

    /// How far apart two opposite corners of the item's box are seen from above (its width and its
    /// length, not its height), in metres, to the centimetre: the most the item reaches sideways
    /// as it turns about its own vertical axis, which a narrow picture must have room for. A test
    /// holds it to the meshes.
    pub const fn footprint_diagonal(self) -> f32 {
        match self {
            ItemShape::Hatchet => 0.24,
            ItemShape::Maul => 0.56,
            ItemShape::HideCap => 0.34,
            ItemShape::PaddedCoat => 0.91,
            ItemShape::WrappedBoots => 0.45,
            ItemShape::HealingHerb => 0.44,
        }
    }

    /// The matrix that puts the item's mesh ([`item_mesh`]) where it rests, from the ground point
    /// `position` and the `yaw` (see [`super::trig`]) its top or its front faces. Pure: the same
    /// numbers always give the same matrix, built from exactly rounded operations and `sin_cos`.
    ///
    /// - Flat (`leaning` false): the item lies with the middle of its box over `position` and its
    ///   underside on the ground there. The cap, the coat, the boots and the herb sit as built, their
    ///   front (-z) toward `yaw`; a weapon lies on its side with its head toward `yaw`.
    /// - Leaning: a weapon stands on its butt at `position`, tipped [`LEAN`] toward `yaw` (toward
    ///   the bank it leans on), the flat of its head to the walker, its butt's lowest edge on the
    ///   ground. The other four cannot lean and rest as they do flat.
    pub fn model(self, position: Vec3, yaw: f32, leaning: bool) -> Mat4 {
        let placed = Mat4::from_translation(position) * yaw_matrix(yaw);
        let Some(kind) = self.weapon() else {
            return placed;
        };
        let rest = match kind {
            WeaponKind::Hatchet => &HATCHET_REST,
            WeaponKind::Maul => &MAUL_REST,
        };
        if leaning {
            // The butt's rim on the low side dips by its radius times the sine of the tip.
            let lift = Vec3::Y * (rest.foot_radius * sin_cos(LEAN).0);
            placed
                * Mat4::from_translation(lift)
                * pitch_matrix(LEAN)
                * Mat4::from_translation(-rest.foot)
        } else {
            placed * Mat4::from_translation(rest.lying) * pitch_matrix(FRAC_PI_2 - rest.tilt)
        }
    }
}

/// The numbers of a weapon's two resting poses, measured on its mesh (a test holds them to it).
struct WeaponRest {
    /// How far the head end of the haft is raised when the weapon lies, in radians: the maul's head
    /// is thicker than its butt, so it lies tipped to rest on both.
    tilt: f32,
    /// The move that stands the lying weapon's box with its middle over the origin and its
    /// underside on the ground.
    lying: Vec3,
    /// The middle of the butt, which a leaning weapon stands on, in the weapon's frame, and the
    /// butt's radius.
    foot: Vec3,
    foot_radius: f32,
}

const HATCHET_REST: WeaponRest = WeaponRest {
    tilt: 0.0,
    lying: Vec3::new(-0.0775, 0.034, 0.26),
    foot: Vec3::new(0.0, -0.12, 0.0),
    foot_radius: 0.026,
};

const MAUL_REST: WeaponRest = WeaponRest {
    tilt: 5.0 * PI / 180.0,
    lying: Vec3::new(-0.03, 0.059, 0.4326),
    foot: Vec3::new(0.0, -0.22, 0.0),
    foot_radius: 0.040,
};

/// The turn of a yaw about the vertical, the same as [`Mesh::rotate_yaw`] and the renderer's
/// `Mat4::from_rotation_y(-yaw)`: the front (-z) goes to the direction the yaw faces.
fn yaw_matrix(yaw: f32) -> Mat4 {
    let (sin, cos) = sin_cos(yaw);
    Mat4::from_cols(
        Vec4::new(cos, 0.0, sin, 0.0),
        Vec4::Y,
        Vec4::new(-sin, 0.0, cos, 0.0),
        Vec4::W,
    )
}

/// The turn about the x axis that tips the top (+y) toward the front (-z) by `angle`: a quarter turn
/// lays a thing standing on its butt down with its top to the front and its +z face up.
fn pitch_matrix(angle: f32) -> Mat4 {
    let (sin, cos) = sin_cos(angle);
    Mat4::from_cols(
        Vec4::X,
        Vec4::new(0.0, cos, -sin, 0.0),
        Vec4::new(0.0, sin, cos, 0.0),
        Vec4::W,
    )
}

/// How many metres one repeat of each texture covers on the armour, the herb and its soil.
pub(super) const HIDE_METRES: f32 = 0.16;
pub(super) const CLOTH_METRES: f32 = 0.3;
const LEAF_METRES: f32 = 0.1;
const SOIL_METRES: f32 = 0.2;

/// The mesh of any of the six items in its own frame, opaque. A weapon is the view-model's mesh
/// ([`weapon_mesh`]: the grip at the origin, the haft up, the head toward +x). The other four have
/// their origin on the ground under the middle of their box and their lowest point at y = 0; their
/// front is -z (see the module's text). Each is one mesh of one part.
pub fn item_mesh(shape: ItemShape) -> Mesh {
    let build: fn(&mut Shaper) = match shape {
        ItemShape::Hatchet => return weapon_mesh(WeaponKind::Hatchet),
        ItemShape::Maul => return weapon_mesh(WeaponKind::Maul),
        ItemShape::HideCap => hide_cap,
        ItemShape::PaddedCoat => padded_coat,
        ItemShape::WrappedBoots => wrapped_boots,
        ItemShape::HealingHerb => healing_herb,
    };
    // The same light as a weapon's, with a seed of its own: no dark foot, since the item floats in
    // the cue and an item is too small for one.
    let mut shaper = Shaper::new(Light::new(0x6974_656d ^ shape as u32, 0.0, 0.1));
    build(&mut shaper);
    let parts = shaper.finish();
    assert!(parts.cutout.is_empty(), "an item has no alpha-tested part");
    let mut mesh = parts.opaque;
    let bounds = mesh.bounds().expect("an item is not empty");
    let middle = (bounds.min + bounds.max) * 0.5;
    mesh.translate(Vec3::new(-middle.x, -bounds.min.y, -middle.z));
    mesh
}

/// The uv of a lofted surface of `rows` (see [`Shaper::surface`]): along each row by its length, or,
/// when it wraps, round it in a whole number of repeats of `metres` so that the seam matches, and
/// down each column by its length.
pub(super) fn loft_uv(
    rows: &[Vec<Vec3>],
    wrap: bool,
    metres: f32,
) -> impl Fn(usize, usize) -> Vec2 + use<> {
    let width = rows[0].len();
    let across: Vec<Vec<f32>> = rows
        .iter()
        .map(|row| {
            let mut sum = 0.0;
            (0..width)
                .map(|c| {
                    if c > 0 {
                        sum += (row[c] - row[c - 1]).length();
                    }
                    sum
                })
                .collect()
        })
        .collect();
    let mut down = vec![vec![0.0f32; width]];
    for pair in rows.windows(2) {
        let last = &down[down.len() - 1];
        let next: Vec<f32> = (0..width)
            .map(|c| last[c] + (pair[1][c] - pair[0][c]).length())
            .collect();
        down.push(next);
    }
    let round = rows
        .iter()
        .map(|row| {
            (0..width)
                .map(|c| (row[(c + 1) % width] - row[c]).length())
                .sum::<f32>()
        })
        .fold(0.0, f32::max);
    let repeats = (round / metres).round().max(1.0);
    move |r, c| {
        let v = down[r][c % width] / metres;
        if wrap {
            Vec2::new(c as f32 / width as f32 * repeats, v)
        } else {
            Vec2::new(across[r][c] / metres, v)
        }
    }
}

/// The middle of a ring of points.
pub(super) fn middle(ring: &[Vec3]) -> Vec3 {
    ring.iter().fold(Vec3::ZERO, |sum, &p| sum + p) / ring.len() as f32
}

/// A flat cap over a planar `ring`, facing the side `hint` points to.
pub(super) fn flat_cap(shaper: &mut Shaper, paint: Paint, ring: &[Vec3], hint: Vec3, metres: f32) {
    let normal = (ring[1] - ring[0]).cross(ring[2] - ring[0]);
    shaper.cap(paint, ring, normal * normal.dot(hint).signum(), metres);
}

/// A round bar along `path` (`radii[k]` thick at `path[k]`, `sides` sided) whose row `k` is painted
/// `paint_of(k)`, closed at the start and at the end where `capped` says, a cap painted as its row.
pub(super) fn rod(
    shaper: &mut Shaper,
    paint_of: impl Fn(usize) -> Paint,
    path: &[Vec3],
    radii: &[f32],
    sides: usize,
    metres: f32,
    capped: (bool, bool),
) {
    let last = path.len() - 1;
    let direction = |k: usize| (path[(k + 1).min(last)] - path[k.saturating_sub(1)]).normalize();
    let rows: Vec<Vec<Vec3>> = (0..=last)
        .map(|k| ring_in(path[k], frame(direction(k)), sides, radii[k]))
        .collect();
    shaper.surface_painted(
        |r, _, _| paint_of(r),
        &rows,
        true,
        loft_uv(&rows, true, metres),
    );
    if capped.0 {
        shaper.cap(paint_of(0), &rows[0], -direction(0), metres);
    }
    if capped.1 {
        shaper.cap(paint_of(last), &rows[last], direction(last), metres);
    }
}

/// The Hide Cap: a rounded crown of hide in six panels whose seams sink a little, a rolled band at
/// its brim, a short stiff peak in front (-z), a button on top and a dark lining under it. It lies
/// crown up, on its brim. About 200 triangles.
fn hide_cap(shaper: &mut Shaper) {
    const COLUMNS: usize = 12;
    const HALF_WIDTH: f32 = 0.100;
    const HALF_LENGTH: f32 = 0.105;
    // From the brim up: the height, and the share of the brim's size the crown has there. The
    // first three rows are the band's roll.
    const PROFILE: [(f32, f32); 7] = [
        (0.000, 0.985),
        (0.012, 1.045),
        (0.026, 0.995),
        (0.050, 0.960),
        (0.078, 0.850),
        (0.099, 0.600),
        (0.110, 0.200),
    ];
    const BAND_ROWS: usize = 3;
    let hide = Paint::of(TextureId::Leather).dimmed(1.0);

    let rows: Vec<Vec<Vec3>> = PROFILE
        .iter()
        .enumerate()
        .map(|(r, &(y, share))| {
            (0..COLUMNS)
                .map(|c| {
                    let (sin, cos) = sin_cos(TAU * c as f32 / COLUMNS as f32);
                    // Every other column is a seam, sunk a little into the crown.
                    let sunk = if r >= BAND_ROWS && c % 2 == 0 {
                        0.975
                    } else {
                        1.0
                    };
                    let reach = share * sunk;
                    at(HALF_WIDTH * reach * cos, y, HALF_LENGTH * reach * sin)
                })
                .collect()
        })
        .collect();
    shaper.surface_painted(
        |r, c, _| {
            let shade = if r < BAND_ROWS {
                0.72
            } else if c % 2 == 0 {
                0.66
            } else {
                1.0
            };
            hide.dimmed(shade)
        },
        &rows,
        true,
        loft_uv(&rows, true, HIDE_METRES),
    );
    let top = rows.len() - 1;
    shaper.cap(hide.dimmed(0.85), &rows[top], Vec3::Y, HIDE_METRES);
    shaper.cap(hide.dimmed(0.3), &rows[0], -Vec3::Y, HIDE_METRES);

    // The peak: a stiff tongue of leather from under the band, wider at its root, drooping a hair.
    let xs = [-0.075, -0.0375, 0.0, 0.0375, 0.075];
    let peak = [
        xs.map(|x: f32| {
            let reach = (1.0 - (x / HALF_WIDTH) * (x / HALF_WIDTH)).sqrt();
            at(x, 0.008, 0.008 - HALF_LENGTH * reach)
        })
        .to_vec(),
        xs.map(|x: f32| at(x, 0.002, -0.160 + 0.028 * (x / 0.075) * (x / 0.075)))
            .to_vec(),
    ];
    shaper.surface_double(hide.dimmed(0.7), &peak, loft_uv(&peak, false, HIDE_METRES));

    // The button.
    rod(
        shaper,
        |_| hide.dimmed(0.65),
        &[at(0.0, 0.106, 0.0), at(0.0, 0.124, 0.0)],
        &[0.013, 0.009],
        6,
        HIDE_METRES,
        (false, true),
    );
}

/// The Padded Coat: a quilted body of cloth folded into a heap, five puffs between valleys with the
/// seams of the quilting across them, a rolled leather collar at the neck end (-z), the two
/// sleeves folded across the chest in an X with their cuffs darker, and three wooden toggles down
/// the front. About 280 triangles.
fn padded_coat(shaper: &mut Shaper) {
    const HALF_WIDTH: f32 = 0.215;
    const HEIGHT: f32 = 0.15;
    // The cross-section of a puff as shares of the half width and of the height: from the right
    // edge over the top to the left edge, which is how a loft toward -z faces outward.
    const SECTION: [(f32, f32); 7] = [
        (1.0, 0.0),
        (0.98, 0.42),
        (0.78, 0.86),
        (0.0, 1.0),
        (-0.78, 0.86),
        (-0.98, 0.42),
        (-1.0, 0.0),
    ];
    // The rows from the hem (+z) to the neck: the share of the width and of the height. The odd
    // ones are the puffs, the even ones the valleys between them (and the two ends).
    const ROWS: [(f32, f32); 11] = [
        (0.90, 0.60),
        (1.00, 1.00),
        (0.94, 0.70),
        (1.00, 1.04),
        (0.94, 0.70),
        (1.00, 1.06),
        (0.94, 0.70),
        (1.00, 1.04),
        (0.94, 0.70),
        (1.00, 0.98),
        (0.88, 0.62),
    ];
    const HEM: f32 = 0.40;
    const STEP: f32 = 0.07;
    // The heap is bent a little, and no two puffs are alike.
    const BEND: f32 = 0.03;
    let cloth = Paint::of(TextureId::Cloth).dimmed(0.95);
    let leather = Paint::of(TextureId::Leather).dimmed(0.8);
    let mut dice = Dice::new(0x636f_6174);

    let mut shifts = Vec::new();
    let rows: Vec<Vec<Vec3>> = ROWS
        .iter()
        .enumerate()
        .map(|(r, &(wide, high))| {
            let z = HEM - STEP * r as f32;
            let along = (z - 0.05) / 0.35;
            let shift = BEND * (1.0 - along * along) + 0.004 * dice.signed();
            let high = high * (1.0 + 0.03 * dice.signed());
            shifts.push((shift, HEIGHT * high));
            SECTION
                .iter()
                .map(|&(x, y)| at(HALF_WIDTH * wide * x + shift, HEIGHT * high * y, z))
                .collect()
        })
        .collect();
    shaper.surface_painted(
        |r, c, _| {
            let puff = if r % 2 == 1 { 1.0 } else { 0.62 };
            let edge = if c == 0 || c == SECTION.len() - 1 {
                0.9
            } else {
                1.0
            };
            cloth.dimmed(puff * edge)
        },
        &rows,
        false,
        loft_uv(&rows, false, CLOTH_METRES),
    );
    let last = rows.len() - 1;
    flat_cap(shaper, cloth.dimmed(0.7), &rows[0], Vec3::Z, CLOTH_METRES);
    flat_cap(
        shaper,
        cloth.dimmed(0.7),
        &rows[last],
        -Vec3::Z,
        CLOTH_METRES,
    );
    // The underside, a flat strip along the bottom edges.
    for pair in rows.windows(2) {
        let (near, far) = (&pair[0], &pair[1]);
        shaper.quad_flat(
            cloth.dimmed(0.6),
            [
                near[0],
                near[SECTION.len() - 1],
                far[SECTION.len() - 1],
                far[0],
            ],
            CLOTH_METRES,
        );
    }

    // The collar: a roll of darker leather across the neck end.
    rod(
        shaper,
        |_| leather,
        &[
            at(-0.14, 0.095, -0.335),
            at(0.0, 0.110, -0.350),
            at(0.14, 0.095, -0.335),
        ],
        &[0.026, 0.032, 0.026],
        6,
        HIDE_METRES,
        (true, true),
    );

    // The sleeves, folded across the chest from the shoulders: one lies over the other.
    let sleeves = [
        [
            at(0.175, 0.125, -0.215),
            at(0.085, 0.178, -0.130),
            at(-0.050, 0.182, -0.030),
        ],
        [
            at(-0.175, 0.125, -0.205),
            at(-0.075, 0.205, -0.100),
            at(0.060, 0.195, 0.020),
        ],
    ];
    for path in &sleeves {
        rod(
            shaper,
            |r| cloth.dimmed(if r == 2 { 0.72 } else { 1.05 }),
            path,
            &[0.046, 0.043, 0.038],
            6,
            CLOTH_METRES,
            (false, true),
        );
    }

    // The toggles, short bars of wood across the front on the puffs nearest the hem.
    let wood = Paint::of(TextureId::Wood).dimmed(1.2);
    for puff in [1, 3, 5] {
        let (shift, top) = shifts[puff];
        let z = HEM - STEP * puff as f32;
        shaper.cuboid(
            wood,
            at(shift - 0.032, top - 0.004, z - 0.009),
            at(shift + 0.032, top + 0.012, z + 0.009),
            WOOD_METRES,
            &Face::STANDING,
        );
    }
}

/// The Wrapped Boots: a pair of boots standing side by side, a little apart and turned out a few
/// degrees, toes toward -z. Each is a foot of leather with a dark sole and a shaft of cloth bound
/// round the shin, bands of light and dark cloth turned half a column each, so that they spiral.
/// About 280 triangles.
fn wrapped_boots(shaper: &mut Shaper) {
    for (x, z, yaw) in [(-0.085, 0.020, -0.12), (0.085, -0.020, 0.08)] {
        let (sin, cos) = sin_cos(yaw);
        let place = |p: Vec3| {
            Vec3::new(
                p.x * cos - p.z * sin + x,
                p.y + LIFT,
                p.x * sin + p.z * cos + z,
            )
        };
        boot_foot(shaper, &place);
        boot_shaft(shaper, &place, &BOOT_SHAFT, 6);
    }
}

/// A boot's foot from the heel to the toe: z, half its width and its height, each station a hexagon
/// of [`BOOT_SECTION`] with a flat sole.
const BOOT_FOOT: [(f32, f32, f32); 6] = [
    (0.130, 0.036, 0.080),
    (0.070, 0.048, 0.098),
    (-0.030, 0.050, 0.070),
    (-0.110, 0.045, 0.056),
    (-0.160, 0.032, 0.044),
    (-0.178, 0.016, 0.028),
];
/// The hexagon of a boot's foot as shares of its half width and its height: right side, top right,
/// top left, left side, bottom left, bottom right, toward -z outward.
const BOOT_SECTION: [(f32, f32); 6] = [
    (1.0, 0.55),
    (0.55, 1.0),
    (-0.55, 1.0),
    (-1.0, 0.55),
    (-0.8, 0.0),
    (0.8, 0.0),
];
/// The pair's shaft above the ankle: height and radius, the wrapping's bands.
const BOOT_SHAFT: [(f32, f32); 6] = [
    (0.062, 0.047),
    (0.100, 0.056),
    (0.140, 0.047),
    (0.180, 0.056),
    (0.220, 0.048),
    (0.250, 0.057),
];
/// Where the shaft stands on the foot, as a z in the boot's own frame (the toe toward -z, the heel
/// at +z, the sole at y = 0).
pub(super) const BOOT_ANKLE: f32 = 0.062;

/// The foot of one boot: `place` moves each point of the boot's own frame (see [`BOOT_ANKLE`]) to
/// where the caller has it.
pub(super) fn boot_foot(shaper: &mut Shaper, place: &dyn Fn(Vec3) -> Vec3) {
    let leather = Paint::of(TextureId::Leather).dimmed(0.85);
    let foot: Vec<Vec<Vec3>> = BOOT_FOOT
        .iter()
        .map(|&(z, half, height)| {
            BOOT_SECTION
                .iter()
                .map(|&(x, y)| place(Vec3::new(half * x, height * y, z)))
                .collect()
        })
        .collect();
    shaper.surface_painted(
        |_, c, _| leather.dimmed(if c >= 4 { 0.55 } else { 1.0 }),
        &foot,
        true,
        loft_uv(&foot, true, HIDE_METRES),
    );
    let toe = foot.len() - 1;
    flat_cap(
        shaper,
        leather.dimmed(0.7),
        &foot[0],
        middle(&foot[0]) - middle(&foot[1]),
        HIDE_METRES,
    );
    flat_cap(
        shaper,
        leather.dimmed(0.7),
        &foot[toe],
        middle(&foot[toe]) - middle(&foot[toe - 1]),
        HIDE_METRES,
    );
}

/// The shaft of one boot, a cloth bound round the shin in bands: `rows` are the height and the
/// radius of each band, `columns` the sides of its rings, and `place` as for [`boot_foot`]. The
/// top is closed with a dark lining.
pub(super) fn boot_shaft(
    shaper: &mut Shaper,
    place: &dyn Fn(Vec3) -> Vec3,
    rows: &[(f32, f32)],
    columns: usize,
) {
    let leather = Paint::of(TextureId::Leather).dimmed(0.85);
    let cloth = Paint::of(TextureId::Cloth).dimmed(1.4);
    let shaft: Vec<Vec<Vec3>> = rows
        .iter()
        .enumerate()
        .map(|(r, &(y, radius))| {
            // Each row is turned half a column from the one below it.
            let turn = if r % 2 == 0 { 0.0 } else { PI / columns as f32 };
            (0..columns)
                .map(|c| {
                    let (sin, cos) = sin_cos(TAU * c as f32 / columns as f32 + turn);
                    place(Vec3::new(radius * cos, y, BOOT_ANKLE + radius * sin))
                })
                .collect()
        })
        .collect();
    shaper.surface_painted(
        |r, _, _| cloth.dimmed(if r % 2 == 0 { 0.7 } else { 1.0 }),
        &shaft,
        true,
        loft_uv(&shaft, true, CLOTH_METRES),
    );
    flat_cap(
        shaper,
        leather.dimmed(0.45),
        &shaft[shaft.len() - 1],
        Vec3::Y,
        HIDE_METRES,
    );
}

/// The Healing Herb: a tuft of eight lance-shaped leaves, the tall ones in the middle and the short
/// ones leaning out round them, in the fungus texture tinted green, with two stalks of cream
/// flowers standing over them, on a small mound of forest floor. Every leaf is a closed lens of
/// four columns, so the herb is solid geometry with no alpha-tested card. About 280 triangles.
fn healing_herb(shaper: &mut Shaper) {
    const LEAVES: usize = 8;
    // The turn between two leaves round the crown (the golden angle, in radians), so that no two
    // leaves face the same way and none is lined up behind another.
    const GOLDEN_TURN: f32 = 2.399_963_2;
    let green = Paint {
        colour: Vec3::new(0.82, 1.25, 0.68),
        ..Paint::of(TextureId::Fungus)
    };
    let mut dice = Dice::new(0x6865_7262);

    // The mound of ground the tuft grows from.
    let ground = Paint::of(TextureId::ForestFloor);
    let mound = vec![
        ring(at(0.0, 0.0, 0.0), 6, |_| 0.055),
        ring(at(0.0, 0.028, 0.0), 6, |_| 0.036),
    ];
    shaper.surface(ground, &mound, true, loft_uv(&mound, true, SOIL_METRES));
    flat_cap(shaper, ground.dimmed(0.9), &mound[1], Vec3::Y, SOIL_METRES);

    for k in 0..LEAVES {
        // 0 for the middle's, 1 for the outermost.
        let outer = k as f32 / (LEAVES - 1) as f32;
        let azimuth = GOLDEN_TURN * k as f32 + dice.signed() * 0.25;
        let (sin, cos) = sin_cos(azimuth);
        let spec = Leaf {
            base: at(0.010 * cos, 0.024, 0.010 * sin),
            azimuth,
            pitch: lerp(0.14, 1.00, outer) + dice.signed() * 0.06,
            arch: lerp(0.25, 0.50, outer) + dice.signed() * 0.05,
            length: lerp(0.270, 0.170, outer) * dice.between(0.94, 1.06),
            half_width: dice.between(0.035, 0.044),
        };
        let tone = dice.between(0.85, 1.10);
        let offset = Vec2::new(dice.unit(), dice.unit());
        leaf(shaper, green, &spec, tone, offset);
    }

    // Two stalks of flowers, each a small cream bud on a thin green stem.
    let cream = Paint {
        colour: Vec3::new(1.0, 0.92, 0.55),
        ..Paint::of(TextureId::PaleSkin)
    };
    for (azimuth, lean, height) in [(0.9, 0.035, 0.295), (3.6, 0.045, 0.272)] {
        let (sin, cos) = sin_cos(azimuth);
        let out = Vec3::new(cos, 0.0, sin);
        let stem = [
            at(0.0, 0.024, 0.0),
            at(0.0, 0.0, 0.0) + out * (lean * 0.45) + Vec3::Y * (height * 0.55),
            at(0.0, 0.0, 0.0) + out * lean + Vec3::Y * height,
        ];
        rod(
            shaper,
            |_| green.dimmed(0.9),
            &stem,
            &[0.004, 0.0035, 0.003],
            4,
            LEAF_METRES,
            (false, false),
        );
        rod(
            shaper,
            |_| cream,
            &[stem[2] - Vec3::Y * 0.004, stem[2] + Vec3::Y * 0.012],
            &[0.011, 0.007],
            5,
            LEAF_METRES,
            (true, true),
        );
    }
}

/// One leaf of the herb: where it starts and the way it grows.
struct Leaf {
    /// Where it leaves the crown.
    base: Vec3,
    /// The direction it grows toward on the ground, an angle from +x toward +z, how far its base
    /// leans from the vertical and how much more it bends outward by its tip, in radians.
    azimuth: f32,
    pitch: f32,
    arch: f32,
    /// Its length and half its width at the widest, in metres.
    length: f32,
    half_width: f32,
}

/// A leaf: four stations along it, each a flat four-cornered ring (the midrib above, the two edges,
/// the underside), the leaf widest two thirds of the way along and pointed at both ends, and bent
/// outward as it grows. `tone` brightens or darkens the leaf, `offset` moves its uv so that no two
/// show the same blotch.
fn leaf(shaper: &mut Shaper, paint: Paint, spec: &Leaf, tone: f32, offset: Vec2) {
    // How far along the leaf, and its share of the width there.
    const STATIONS: [(f32, f32); 4] = [(0.0, 0.15), (0.32, 0.85), (0.68, 1.0), (1.0, 0.12)];
    // The midrib stands this far above the leaf's line and its underside this far below it.
    const RIB: f32 = 0.0045;
    const UNDER: f32 = 0.0025;
    let (sin, cos) = sin_cos(spec.azimuth);
    let side = Vec3::new(-sin, 0.0, cos);
    let mut centre = spec.base;
    let mut last = 0.0;
    let rows: Vec<Vec<Vec3>> = STATIONS
        .iter()
        .map(|&(t, share)| {
            // Walk to the station along the direction halfway between the last one and it.
            let (mid_sin, mid_cos) = sin_cos(spec.pitch + spec.arch * (last + t) * 0.5);
            centre += Vec3::new(mid_sin * cos, mid_cos, mid_sin * sin) * (spec.length * (t - last));
            last = t;
            // The leaf's upper face looks toward the plant's axis when it stands and up when it lies.
            let (tip_sin, tip_cos) = sin_cos(spec.pitch + spec.arch * t);
            let up = Vec3::new(-tip_cos * cos, tip_sin, -tip_cos * sin);
            let half = spec.half_width * share;
            // The midrib, the left edge, the underside and the right edge: a lens, so that each
            // point's smooth normal is the way its own face looks.
            vec![
                centre + up * (RIB * share),
                centre - side * half,
                centre - up * (UNDER * share),
                centre + side * half,
            ]
        })
        .collect();
    let uv = loft_uv(&rows, true, LEAF_METRES);
    shaper.surface_painted(
        |_, c, _| {
            let shade = match c {
                0 => 1.10,
                2 => 0.7,
                _ => 0.92,
            };
            paint.dimmed(tone * shade)
        },
        &rows,
        true,
        move |r, c| uv(r, c) + offset,
    );
}

/// Where in a swing the weapon is. The art's own list: the game's phases map onto it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SwingStage {
    /// Held low at the right, idle.
    Rest,
    /// Drawn back and up; nothing hurts yet.
    Startup,
    /// Swept across the view from the right to the left.
    Active,
    /// Brought back to rest.
    Return,
}

impl SwingStage {
    pub const ALL: [SwingStage; 4] = [
        SwingStage::Rest,
        SwingStage::Startup,
        SwingStage::Active,
        SwingStage::Return,
    ];
}

/// Where a weapon is in the camera's frame (see the module's text): the grip's place, the
/// direction the haft points (the weapon's +y) and the direction its head faces (the weapon's +x).
/// The two directions need not be unit or exactly square to one another.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewModelPose {
    pub position: Vec3,
    pub haft: Vec3,
    pub edge: Vec3,
}

impl ViewModelPose {
    /// The matrix that moves a weapon's mesh into the camera's frame: a turn that takes +y to the
    /// haft and +x to the edge as nearly as the two are square to one another, then the move to
    /// the grip's place. Built from square roots only.
    pub fn matrix(&self) -> Mat4 {
        let y = self.haft.normalize();
        let x = (self.edge - y * self.edge.dot(y)).normalize();
        let z = x.cross(y);
        Mat4::from_cols(
            x.extend(0.0),
            y.extend(0.0),
            z.extend(0.0),
            self.position.extend(1.0),
        )
    }

    fn lerp(self, other: ViewModelPose, t: f32) -> ViewModelPose {
        ViewModelPose {
            position: self.position.lerp(other.position, t),
            haft: self.haft.lerp(other.haft, t),
            edge: self.edge.lerp(other.edge, t),
        }
    }

    /// The pose through three poses at 0, a half and 1 of `t`: the quadratic through them.
    fn through(a: ViewModelPose, m: ViewModelPose, b: ViewModelPose, t: f32) -> ViewModelPose {
        let wa = 2.0 * (t - 0.5) * (t - 1.0);
        let wm = -4.0 * t * (t - 1.0);
        let wb = 2.0 * t * (t - 0.5);
        let mix = |pick: fn(&ViewModelPose) -> Vec3| pick(&a) * wa + pick(&m) * wm + pick(&b) * wb;
        ViewModelPose {
            position: mix(|p| p.position),
            haft: mix(|p| p.haft),
            edge: mix(|p| p.edge),
        }
    }
}

/// The poses a weapon's swing passes through: the rest, the end of the startup, the middle of the
/// active part and its end.
struct Keys {
    rest: ViewModelPose,
    raised: ViewModelPose,
    through: ViewModelPose,
    follow: ViewModelPose,
}

const fn key(position: [f32; 3], haft: [f32; 3], edge: [f32; 3]) -> ViewModelPose {
    ViewModelPose {
        position: Vec3::new(position[0], position[1], position[2]),
        haft: Vec3::new(haft[0], haft[1], haft[2]),
        edge: Vec3::new(edge[0], edge[1], edge[2]),
    }
}

/// The hatchet's: a short quick arc, the head from the top right to the lower left.
const HATCHET_KEYS: Keys = Keys {
    rest: key(
        [0.42, -0.55, -0.62],
        [-0.10, 0.60, -0.80],
        [-0.50, 0.00, -0.85],
    ),
    raised: key(
        [0.42, -0.15, -0.60],
        [0.15, 0.90, -0.10],
        [-0.60, 0.20, -0.60],
    ),
    through: key(
        [0.00, -0.18, -0.70],
        [-0.30, 0.55, -0.78],
        [-0.95, 0.10, -0.30],
    ),
    follow: key(
        [-0.48, -0.42, -0.72],
        [-0.80, 0.25, -0.55],
        [-0.95, -0.10, -0.20],
    ),
};

/// The maul's: a higher raise, and a wider, lower sweep that ends past the left of the view.
const MAUL_KEYS: Keys = Keys {
    rest: key(
        [0.45, -0.62, -0.60],
        [-0.08, 0.35, -0.93],
        [-0.40, 0.00, -0.90],
    ),
    raised: key(
        [0.30, -0.20, -0.55],
        [0.35, 0.80, -0.35],
        [-0.70, 0.30, -0.50],
    ),
    through: key(
        [-0.05, -0.30, -0.75],
        [-0.25, 0.50, -0.83],
        [-0.95, 0.10, -0.30],
    ),
    follow: key(
        [-0.65, -0.55, -0.80],
        [-0.85, 0.10, -0.50],
        [-0.95, -0.15, -0.15],
    ),
};

/// How far the resting weapon drifts, in metres, and how fast, in turns a second.
const SWAY_X: f32 = 0.004;
const SWAY_Y: f32 = 0.006;
pub(crate) const SWAY_RATE: f32 = 0.3;

fn ease(t: f32) -> f32 {
    smoothstep(0.0, 1.0, t)
}

/// The weapon in the camera's frame `progress` (0 to 1) of the way through `stage` of a swing, at
/// `time` seconds on the caller's one clock, the player's walk bob (a height, in metres) being
/// `bob`. `progress` does not matter to `Rest`. The idle sway and the bob are fully there at rest
/// and fade out through the startup and in again through the return, so the stages meet exactly
/// given the same `time` and `bob`.
pub fn swing_pose(
    kind: WeaponKind,
    stage: SwingStage,
    progress: f32,
    time: f32,
    bob: f32,
) -> ViewModelPose {
    let keys = match kind {
        WeaponKind::Hatchet => &HATCHET_KEYS,
        WeaponKind::Maul => &MAUL_KEYS,
    };
    let e = ease(progress.clamp(0.0, 1.0));
    let (mut pose, hand) = match stage {
        SwingStage::Rest => (keys.rest, 1.0),
        SwingStage::Startup => (keys.rest.lerp(keys.raised, e), 1.0 - e),
        SwingStage::Active => (
            ViewModelPose::through(keys.raised, keys.through, keys.follow, e),
            0.0,
        ),
        SwingStage::Return => (keys.follow.lerp(keys.rest, e), e),
    };
    // The sway and the bob ride on the rest pose, so the startup fades them out from its start
    // and the return fades them in to its end.
    let phase = (time * SWAY_RATE).rem_euclid(1.0) * TAU;
    let (sin, _) = sin_cos(phase);
    let (_, cos2) = sin_cos(2.0 * phase);
    pose.position += Vec3::new(SWAY_X * sin, SWAY_Y * cos2 + bob, 0.0) * hand;
    pose
}

#[cfg(test)]
mod tests {
    use super::super::mesh::Mesh;
    use super::super::shapes::assert_faces_outward;
    use super::*;

    /// How the view's vertical angle of view of about 65 degrees at 16:9 maps a point of the
    /// camera's frame to the screen: `(x, y)` in -1 to 1 over the picture, and the depth.
    fn screen(p: Vec3) -> (f32, f32, f32) {
        let depth = -p.z;
        (
            p.x / depth / (0.6371 * 16.0 / 9.0),
            p.y / depth / 0.6371,
            depth,
        )
    }

    /// The point of the mesh that lands the blow, in the weapon's frame: the middle of a hatchet's
    /// edge and of a maul's striking face.
    fn tip(kind: WeaponKind) -> Vec3 {
        match kind {
            WeaponKind::Hatchet => Vec3::new(0.19, 0.47, 0.0),
            WeaponKind::Maul => Vec3::new(0.27, 0.95, 0.0),
        }
    }

    /// Where a point of the weapon's frame is in the camera's frame.
    fn point(pose: &ViewModelPose, local: Vec3) -> Vec3 {
        pose.matrix().transform_point3(local)
    }

    fn head_on_screen(kind: WeaponKind, pose: &ViewModelPose) -> (f32, f32, f32) {
        screen(point(pose, tip(kind)))
    }

    fn bytes(mesh: &Mesh) -> Vec<u8> {
        let mut all = mesh.vertex_bytes().to_vec();
        all.extend_from_slice(mesh.index_bytes());
        all
    }

    fn pose(kind: WeaponKind, stage: SwingStage, progress: f32) -> ViewModelPose {
        swing_pose(kind, stage, progress, 0.0, 0.0)
    }

    #[test]
    fn a_weapon_is_the_same_twice() {
        for kind in WeaponKind::ALL {
            assert_eq!(weapon_mesh(kind), weapon_mesh(kind));
            assert_eq!(bytes(&weapon_mesh(kind)), bytes(&weapon_mesh(kind)));
        }
        assert_ne!(
            bytes(&weapon_mesh(WeaponKind::Hatchet)),
            bytes(&weapon_mesh(WeaponKind::Maul))
        );
    }

    #[test]
    fn every_weapon_is_valid_outward_one_set_of_layers_a_triangle_in_budget_and_made_of_its_textures()
     {
        for kind in WeaponKind::ALL {
            let mesh = weapon_mesh(kind);
            assert_eq!(mesh.validate(), Ok(()), "{kind:?}");
            assert_faces_outward(&mesh);
            assert!(
                mesh.triangle_count() <= kind.budget(),
                "{kind:?}: {} of {}",
                mesh.triangle_count(),
                kind.budget()
            );
            assert!(mesh.triangle_count() > kind.budget() / 2, "{kind:?}");
            for t in mesh.indices.as_chunks::<3>().0 {
                let layers = mesh.vertices[t[0] as usize].layers;
                assert!(
                    t.iter()
                        .all(|&i| mesh.vertices[i as usize].layers == layers),
                    "{kind:?}: a triangle mixes layers"
                );
            }
            for v in &mesh.vertices {
                assert!(
                    v.tint.iter().all(|c| (0.0..=1.6).contains(c)),
                    "{kind:?}: a tint of {:?}",
                    v.tint
                );
                assert!(
                    TextureId::ALL[usize::from(v.layers[0])] != TextureId::LeafCard,
                    "no cut-outs"
                );
            }
            let used = |texture: TextureId| {
                mesh.vertices
                    .iter()
                    .any(|v| u32::from(v.layers[0]) == texture.layer())
            };
            for texture in [TextureId::Wood, TextureId::Leather, TextureId::RustedIron] {
                assert!(used(texture), "{kind:?} uses {texture:?}");
            }
        }
        assert!(
            weapon_mesh(WeaponKind::Maul)
                .vertices
                .iter()
                .any(|v| u32::from(v.layers[0]) == TextureId::StatueStone.layer()),
            "the maul's head is stone"
        );
    }

    #[test]
    fn the_haft_runs_up_from_the_grip_the_head_faces_x_and_the_maul_is_the_longer_and_heavier() {
        let bounds = |kind| weapon_mesh(kind).bounds().unwrap();
        let (hatchet, maul) = (bounds(WeaponKind::Hatchet), bounds(WeaponKind::Maul));
        for (kind, b) in [(WeaponKind::Hatchet, hatchet), (WeaponKind::Maul, maul)] {
            assert!(
                b.min.y < -0.05 && b.min.y > -0.3,
                "{kind:?}: the butt is under the grip"
            );
            assert!(b.max.y > 0.4, "{kind:?}: the head is up the haft");
            assert!(b.max.x > -b.min.x, "{kind:?}: the head faces +x: {b:?}");
            let tip = tip(kind);
            assert!(
                b.contains(tip + Vec3::new(-0.01, 0.0, 0.0)),
                "{kind:?}: the tip is on the mesh"
            );
            assert!(tip.x <= b.max.x + 1e-3 && tip.x > 0.15, "{kind:?}");
        }
        assert!(maul.size().y > hatchet.size().y * 1.6, "the maul is long");
        assert!(
            maul.size().z > hatchet.size().z * 2.0,
            "and its head is thick"
        );
        // The hatchet's head is a thin wedge: nowhere deeper than 7 cm across z.
        assert!(hatchet.size().z < 0.07, "{}", hatchet.size().z);
    }

    #[test]
    fn every_pose_is_finite() {
        for kind in WeaponKind::ALL {
            for stage in SwingStage::ALL {
                for step in 0..=20 {
                    for (time, bob) in [(0.0, 0.0), (3.3, 0.02), (-1.0, -0.03)] {
                        let p = swing_pose(kind, stage, step as f32 / 20.0, time, bob);
                        assert!(
                            p.matrix().to_cols_array().iter().all(|c| c.is_finite()),
                            "{kind:?} {stage:?} {step}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn the_pose_matrix_is_a_turn_and_a_move() {
        for kind in WeaponKind::ALL {
            for stage in SwingStage::ALL {
                for step in 0..=10 {
                    let p = pose(kind, stage, step as f32 / 10.0);
                    let m = p.matrix();
                    let (x, y, z) = (
                        m.x_axis.truncate(),
                        m.y_axis.truncate(),
                        m.z_axis.truncate(),
                    );
                    assert!((x.length() - 1.0).abs() < 1e-4 && (y.length() - 1.0).abs() < 1e-4);
                    assert!(x.dot(y).abs() < 1e-4, "{kind:?} {stage:?}");
                    assert!((x.cross(y) - z).length() < 1e-4, "a proper turn");
                    assert_eq!(m.w_axis.truncate(), p.position);
                    assert!(
                        (y - p.haft.normalize()).length() < 1e-4,
                        "the haft is the haft"
                    );
                }
            }
        }
    }

    #[test]
    fn the_stages_meet_exactly() {
        for kind in WeaponKind::ALL {
            for (time, bob) in [(0.0, 0.0), (1.9, 0.015), (77.7, -0.01)] {
                let at = |stage, progress| swing_pose(kind, stage, progress, time, bob);
                let pairs = [
                    (
                        "rest and the startup's start",
                        at(SwingStage::Rest, 0.0),
                        at(SwingStage::Startup, 0.0),
                    ),
                    (
                        "the startup's end and the active part's start",
                        at(SwingStage::Startup, 1.0),
                        at(SwingStage::Active, 0.0),
                    ),
                    (
                        "the active part's end and the return's start",
                        at(SwingStage::Active, 1.0),
                        at(SwingStage::Return, 0.0),
                    ),
                    (
                        "the return's end and rest",
                        at(SwingStage::Return, 1.0),
                        at(SwingStage::Rest, 0.5),
                    ),
                ];
                for (what, a, b) in pairs {
                    for (p, q) in [(a.position, b.position), (a.haft, b.haft), (a.edge, b.edge)] {
                        assert!((p - q).length() < 1e-4, "{kind:?}: {what}: {p} against {q}");
                    }
                }
            }
        }
    }

    #[test]
    fn at_rest_the_weapon_is_low_at_the_right_partly_in_the_view_and_sways() {
        for kind in WeaponKind::ALL {
            let rest = pose(kind, SwingStage::Rest, 0.0);
            let (x, y, depth) = screen(rest.position);
            assert!(
                x > 0.25 && x < 1.0,
                "{kind:?}: the grip is at the right: {x}"
            );
            assert!(y < -0.8, "{kind:?}: the grip is low: {y}");
            assert!(depth > 0.3 && depth < 1.0, "{kind:?}");
            let (hx, hy, _) = head_on_screen(kind, &rest);
            assert!(
                hx > 0.1 && hx < 0.9,
                "{kind:?}: the head is at the right and in the view: {hx}"
            );
            assert!(hy > -0.9 && hy < 0.1, "{kind:?}: and low: {hy}");
            let drift: Vec<Vec3> = (0..30)
                .map(|k| swing_pose(kind, SwingStage::Rest, 0.0, k as f32 * 0.1, 0.0).position)
                .collect();
            let widest = drift
                .iter()
                .fold(0.0f32, |m, p| m.max((*p - drift[0]).length()));
            assert!(widest > 0.004 && widest < 0.03, "{kind:?} sways {widest} m");
            // Walking lifts it by the bob.
            let walking = swing_pose(kind, SwingStage::Rest, 0.0, 0.0, 0.02).position;
            let still = swing_pose(kind, SwingStage::Rest, 0.0, 0.0, 0.0).position;
            assert!((walking - still - Vec3::Y * 0.02).length() < 1e-5);
        }
    }

    #[test]
    fn the_startup_draws_back_and_up_the_maul_further_and_higher() {
        let up = |kind| {
            let rest = pose(kind, SwingStage::Rest, 0.0);
            let raised = pose(kind, SwingStage::Startup, 1.0);
            (
                point(&raised, tip(kind)).y - point(&rest, tip(kind)).y,
                raised.haft.normalize().y,
            )
        };
        let (hatchet, maul) = (up(WeaponKind::Hatchet), up(WeaponKind::Maul));
        assert!(hatchet.0 > 0.3, "the hatchet's head rises {}", hatchet.0);
        assert!(
            maul.0 > hatchet.0,
            "the maul rises further: {maul:?} {hatchet:?}"
        );
        // It stays in the view: the head is on the screen at the end of the startup.
        for kind in WeaponKind::ALL {
            let (x, y, _) = head_on_screen(kind, &pose(kind, SwingStage::Startup, 1.0));
            assert!(
                x > 0.0 && x < 1.0 && y > 0.0 && y < 1.3,
                "{kind:?}: {x} {y}"
            );
        }
    }

    #[test]
    fn the_active_part_sweeps_from_the_right_through_the_middle_to_the_left() {
        for kind in WeaponKind::ALL {
            let sweep: Vec<(f32, f32, f32)> = (0..=40)
                .map(|k| head_on_screen(kind, &pose(kind, SwingStage::Active, k as f32 / 40.0)))
                .collect();
            assert!(
                sweep[0].0 > 0.3,
                "{kind:?} starts at the right: {:?}",
                sweep[0]
            );
            assert!(
                sweep[40].0 < -0.4,
                "{kind:?} ends at the left: {:?}",
                sweep[40]
            );
            // It only goes left, and crosses the middle of the view at a height a person aims.
            assert!(
                sweep.windows(2).all(|w| w[1].0 <= w[0].0 + 1e-3),
                "{kind:?} only goes left"
            );
            let crossing = sweep.iter().find(|s| s.0 <= 0.0).unwrap();
            assert!(
                crossing.1 > -0.7 && crossing.1 < 0.5,
                "{kind:?} crosses at {crossing:?}"
            );
            assert!(
                crossing.2 > 0.5 && crossing.2 < 2.0,
                "{kind:?}: in front: {crossing:?}"
            );
        }
    }

    #[test]
    fn the_mauls_arc_is_wider_than_the_hatchets() {
        let span = |kind| {
            let xs: Vec<f32> = (0..=40)
                .map(|k| head_on_screen(kind, &pose(kind, SwingStage::Active, k as f32 / 40.0)).0)
                .collect();
            let low = xs.iter().fold(f32::MAX, |m, &x| m.min(x));
            let high = xs.iter().fold(f32::MIN, |m, &x| m.max(x));
            high - low
        };
        let (hatchet, maul) = (span(WeaponKind::Hatchet), span(WeaponKind::Maul));
        assert!(maul > hatchet + 0.15, "{maul} against {hatchet}");
        // The grip's own travel is wider too.
        let travel = |kind| {
            (pose(kind, SwingStage::Active, 1.0).position
                - pose(kind, SwingStage::Active, 0.0).position)
                .length()
        };
        assert!(travel(WeaponKind::Maul) > travel(WeaponKind::Hatchet));
    }

    #[test]
    fn the_return_comes_back_to_rest_by_the_way_of_the_swings_end() {
        for kind in WeaponKind::ALL {
            let rest = pose(kind, SwingStage::Rest, 0.0).position;
            let mut last = f32::MAX;
            for k in 0..=10 {
                let at = pose(kind, SwingStage::Return, k as f32 / 10.0).position;
                let away = (at - rest).length();
                assert!(
                    away <= last + 1e-4,
                    "{kind:?}: step {k} is farther from rest"
                );
                last = away;
            }
        }
    }

    /// A mesh with each vertex moved by `matrix`, a turn and a move: its normals are turned.
    fn transformed(mesh: &Mesh, matrix: Mat4) -> Mesh {
        let mut out = mesh.clone();
        for v in &mut out.vertices {
            v.position = matrix.transform_point3(v.position()).to_array();
            v.normal = matrix.transform_vector3(v.normal()).normalize().to_array();
        }
        out
    }

    fn lowest(mesh: &Mesh) -> f32 {
        mesh.vertices
            .iter()
            .map(|v| v.position[1])
            .fold(f32::MAX, f32::min)
    }

    /// The volume a mesh encloses by the divergence theorem, positive when its triangles are wound
    /// outward; a mesh with a few holes in it gives it roughly.
    fn volume(mesh: &Mesh) -> f32 {
        mesh.indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|k| mesh.vertices[k as usize].position());
                a.dot(b.cross(c)) / 6.0
            })
            .sum()
    }

    /// The textures each of the four new items is made of: its vertices' first layer is one of
    /// these, and each is used. The weapons' are held by their own test.
    fn made_of(shape: ItemShape) -> Vec<TextureId> {
        match shape {
            ItemShape::HideCap => vec![TextureId::Leather],
            ItemShape::PaddedCoat => vec![TextureId::Cloth, TextureId::Leather, TextureId::Wood],
            ItemShape::WrappedBoots => vec![TextureId::Leather, TextureId::Cloth],
            ItemShape::HealingHerb => vec![
                TextureId::Fungus,
                TextureId::ForestFloor,
                TextureId::PaleSkin,
            ],
            ItemShape::Hatchet | ItemShape::Maul => unreachable!("{shape:?} is a weapon"),
        }
    }

    const NEW_ITEMS: [ItemShape; 4] = [
        ItemShape::HideCap,
        ItemShape::PaddedCoat,
        ItemShape::WrappedBoots,
        ItemShape::HealingHerb,
    ];

    #[test]
    fn an_item_is_the_same_twice_and_no_two_are_alike() {
        for shape in ItemShape::ALL {
            assert_eq!(item_mesh(shape), item_mesh(shape), "{shape:?}");
            assert_eq!(
                bytes(&item_mesh(shape)),
                bytes(&item_mesh(shape)),
                "{shape:?}"
            );
        }
        for (k, a) in ItemShape::ALL.iter().enumerate() {
            for b in &ItemShape::ALL[k + 1..] {
                assert_ne!(
                    bytes(&item_mesh(*a)),
                    bytes(&item_mesh(*b)),
                    "{a:?} and {b:?}"
                );
            }
        }
    }

    #[test]
    fn a_weapon_is_its_view_model_mesh_and_the_others_are_not_weapons() {
        assert_eq!(ItemShape::ALL.len(), 6);
        for (k, kind) in WeaponKind::ALL.into_iter().enumerate() {
            assert_eq!(ItemShape::ALL[k].weapon(), Some(kind), "the order of ALL");
            assert_eq!(
                bytes(&item_mesh(ItemShape::ALL[k])),
                bytes(&weapon_mesh(kind)),
                "{kind:?}"
            );
        }
        for shape in NEW_ITEMS {
            assert_eq!(shape.weapon(), None);
        }
    }

    #[test]
    fn every_new_item_is_valid_outward_solid_one_set_of_layers_a_triangle_in_budget_and_made_of_its_textures()
     {
        for shape in NEW_ITEMS {
            let mesh = item_mesh(shape);
            assert_eq!(mesh.validate(), Ok(()), "{shape:?}");
            assert_faces_outward(&mesh);
            assert!(
                volume(&mesh) > 0.0,
                "{shape:?} is wound inside out: {}",
                volume(&mesh)
            );
            let count = mesh.triangle_count();
            assert!(
                count <= shape.budget(),
                "{shape:?}: {count} of {}",
                shape.budget()
            );
            assert!(count > shape.budget() / 2, "{shape:?}: {count}");
            for t in mesh.indices.as_chunks::<3>().0 {
                let layers = mesh.vertices[t[0] as usize].layers;
                assert!(
                    t.iter()
                        .all(|&i| mesh.vertices[i as usize].layers == layers),
                    "{shape:?}: a triangle mixes layers"
                );
            }
            let textures = made_of(shape);
            for v in &mesh.vertices {
                assert!(
                    v.tint.iter().all(|c| (0.0..=1.6).contains(c)),
                    "{shape:?}: a tint of {:?}",
                    v.tint
                );
                let texture = TextureId::ALL[usize::from(v.layers[0])];
                assert!(!texture.is_cutout(), "{shape:?} has a cut-out: {texture:?}");
                assert!(
                    textures.contains(&texture),
                    "{shape:?} uses {texture:?}, which is not among {textures:?}"
                );
            }
            for texture in textures {
                assert!(
                    mesh.vertices
                        .iter()
                        .any(|v| u32::from(v.layers[0]) == texture.layer()),
                    "{shape:?} does not use {texture:?}"
                );
            }
        }
    }

    #[test]
    fn the_new_items_stand_on_the_ground_under_their_middle_within_the_sizes_asked_of_them() {
        // No design document holds sizes. Asked: the cap about 0.25 m across, the coat a folded
        // heap about 0.8 m long, each boot about 0.3 m long (the pair is as wide as two side by
        // side, a little staggered), the herb a tuft about 0.3 m tall: the box's width, height and
        // length each between two bounds.
        let sizes = [
            (ItemShape::HideCap, (0.19, 0.23), (0.11, 0.14), (0.25, 0.29)),
            (
                ItemShape::PaddedCoat,
                (0.42, 0.50),
                (0.20, 0.28),
                (0.76, 0.82),
            ),
            (
                ItemShape::WrappedBoots,
                (0.26, 0.31),
                (0.24, 0.26),
                (0.32, 0.38),
            ),
            (
                ItemShape::HealingHerb,
                (0.28, 0.32),
                (0.29, 0.32),
                (0.30, 0.35),
            ),
        ];
        for (shape, across, high, long) in sizes {
            let b = item_mesh(shape).bounds().unwrap();
            let size = b.size();
            let middle = (b.min + b.max) * 0.5;
            assert!(
                b.min.y.abs() < 1e-4,
                "{shape:?} stands on y = 0: {}",
                b.min.y
            );
            assert!(
                middle.x.abs() < 1e-4 && middle.z.abs() < 1e-4,
                "{shape:?} is centred: {middle}"
            );
            for (what, got, (low, up)) in [
                ("wide", size.x, across),
                ("high", size.y, high),
                ("long", size.z, long),
            ] {
                assert!(
                    (low..=up).contains(&got),
                    "{shape:?} is {got} {what}, not {low} to {up}"
                );
            }
        }
    }

    #[test]
    fn the_longest_side_table_is_the_meshes_to_the_centimetre() {
        // To the centimetre is to a rounding: no more than half a centimetre off.
        let wrong: Vec<String> = ItemShape::ALL
            .into_iter()
            .filter_map(|shape| {
                let size = item_mesh(shape).bounds().unwrap().size();
                ((shape.longest_side() - size.max_element()).abs() >= 0.005).then(|| {
                    format!(
                        "{shape:?}: the table says {}, the box is {size}",
                        shape.longest_side()
                    )
                })
            })
            .collect();
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn the_footprint_diagonal_table_is_the_meshes_to_the_centimetre() {
        let wrong: Vec<String> = ItemShape::ALL
            .into_iter()
            .filter_map(|shape| {
                let size = item_mesh(shape).bounds().unwrap().size();
                let diagonal = size.x.hypot(size.z);
                ((shape.footprint_diagonal() - diagonal).abs() >= 0.005).then(|| {
                    format!(
                        "{shape:?}: the table says {}, the box seen from above is {diagonal}",
                        shape.footprint_diagonal()
                    )
                })
            })
            .collect();
        assert!(wrong.is_empty(), "{wrong:#?}");
        // The diagonal reaches at least as far as either side of the box.
        for shape in ItemShape::ALL {
            let size = item_mesh(shape).bounds().unwrap().size();
            assert!(
                shape.footprint_diagonal() + 0.005 >= size.x.max(size.z),
                "{shape:?}"
            );
        }
    }

    /// The columns of the matrix's turn are unit, square to one another and right-handed.
    fn assert_rigid(m: Mat4, what: &str) {
        let (x, y, z) = (
            m.x_axis.truncate(),
            m.y_axis.truncate(),
            m.z_axis.truncate(),
        );
        for (a, b) in [(x, y), (y, z), (z, x)] {
            assert!(a.dot(b).abs() < 1e-4, "{what}: not square");
        }
        for a in [x, y, z] {
            assert!((a.length() - 1.0).abs() < 1e-4, "{what}: not unit");
        }
        assert!(
            (x.cross(y) - z).length() < 1e-4,
            "{what}: not a proper turn"
        );
        assert_eq!(m.w_axis.w, 1.0);
    }

    #[test]
    fn a_resting_matrix_is_a_turn_and_a_move_and_the_same_twice() {
        for shape in ItemShape::ALL {
            for leaning in [false, true] {
                for yaw in [0.0, 0.7, -2.2, 3.1] {
                    let at = Vec3::new(12.0, 3.0, -40.0);
                    let m = shape.model(at, yaw, leaning);
                    assert_rigid(m, &format!("{shape:?} {leaning} {yaw}"));
                    assert_eq!(m, shape.model(at, yaw, leaning));
                    assert!(m.to_cols_array().iter().all(|c| c.is_finite()));
                }
            }
        }
    }

    #[test]
    fn the_cap_the_coat_the_boots_and_the_herb_rest_as_built_turned_to_the_yaw_and_never_lean() {
        let at = Vec3::new(-7.5, 4.25, 31.0);
        for shape in NEW_ITEMS {
            let mesh = item_mesh(shape);
            for yaw in [0.0, 1.3, -0.4, 2.9] {
                let flat = shape.model(at, yaw, false);
                assert_eq!(shape.model(at, yaw, true), flat, "{shape:?} cannot lean");
                // The front (-z) faces where the yaw faces.
                let front = flat.transform_vector3(-Vec3::Z);
                let toward = super::super::trig::forward_of(yaw);
                assert!(
                    (Vec2::new(front.x, front.z) - toward).length() < 1e-5 && front.y.abs() < 1e-6,
                    "{shape:?} yaw {yaw}"
                );
                // It is the mesh turned by `rotate_yaw` and moved to the point.
                let mut expected = mesh.clone();
                expected.rotate_yaw(yaw).translate(at);
                let got = transformed(&mesh, flat);
                for (a, b) in expected.vertices.iter().zip(&got.vertices) {
                    assert!(
                        (a.position() - b.position()).length() < 2e-5,
                        "{shape:?} yaw {yaw}"
                    );
                }
            }
        }
    }

    /// The lying weapon's matrix at a yaw of 0, taken to the origin.
    fn lying(kind: WeaponKind) -> Mesh {
        let shape = ItemShape::ALL[kind as usize];
        transformed(&weapon_mesh(kind), shape.model(Vec3::ZERO, 0.0, false))
    }

    #[test]
    fn a_weapon_lies_on_its_side_with_its_head_to_the_yaw_its_middle_on_the_point_and_its_underside_on_the_ground()
     {
        for kind in WeaponKind::ALL {
            let shape = ItemShape::ALL[kind as usize];
            let b = lying(kind).bounds().unwrap();
            let middle = (b.min + b.max) * 0.5;
            assert!(
                b.min.y.abs() < 0.003,
                "{kind:?} is on the ground: {}",
                b.min.y
            );
            assert!(
                middle.x.abs() < 0.01 && middle.z.abs() < 0.01,
                "{kind:?} is centred: {middle}"
            );
            // Its flat is down: a hatchet is as thin as its head, a maul as thick as its head.
            let thickness = weapon_mesh(kind).bounds().unwrap().size().z;
            assert!(b.size().y < thickness + 0.02, "{kind:?}: {}", b.size().y);
            // The head points where the yaw faces, the maul's end a little up.
            for yaw in [0.0, 1.0, -2.0] {
                let at = Vec3::new(2.0, 0.7, -5.0);
                let m = shape.model(at, yaw, false);
                let haft = m.transform_vector3(Vec3::Y);
                let toward = super::super::trig::forward_of(yaw);
                let flat = Vec2::new(haft.x, haft.z);
                assert!(
                    flat.normalize().dot(toward) > 0.9999 && haft.y >= -1e-6,
                    "{kind:?} yaw {yaw}: {haft}"
                );
                let mesh = transformed(&weapon_mesh(kind), m);
                assert!(
                    (lowest(&mesh) - at.y).abs() < 0.003,
                    "{kind:?} yaw {yaw}: {}",
                    lowest(&mesh)
                );
            }
        }
        // The maul rests on its butt and on the bottom of its head, not on one of them.
        let maul = lying(WeaponKind::Maul);
        let (butt, head) = (
            maul.vertices
                .iter()
                .filter(|v| v.position[2] > 0.1)
                .map(|v| v.position[1])
                .fold(f32::MAX, f32::min),
            maul.vertices
                .iter()
                .filter(|v| v.position[2] < -0.3)
                .map(|v| v.position[1])
                .fold(f32::MAX, f32::min),
        );
        assert!(butt < 0.004 && head < 0.004, "{butt} and {head}");
    }

    #[test]
    fn a_leaning_weapon_stands_on_its_butt_at_the_point_tipped_toward_the_yaw_on_the_ground() {
        let lean_cos = f64::from(LEAN).cos() as f32;
        for kind in WeaponKind::ALL {
            let shape = ItemShape::ALL[kind as usize];
            let rest = match kind {
                WeaponKind::Hatchet => &HATCHET_REST,
                WeaponKind::Maul => &MAUL_REST,
            };
            for yaw in [0.0, 1.0, -2.0, 3.0] {
                let at = Vec3::new(5.0, 1.5, -3.0);
                let m = shape.model(at, yaw, true);
                let mesh = transformed(&weapon_mesh(kind), m);
                assert!(
                    (lowest(&mesh) - at.y).abs() < 0.002,
                    "{kind:?} yaw {yaw}: its lowest point is {} over the ground",
                    lowest(&mesh) - at.y
                );
                // The haft is LEAN from the vertical, its top toward the bank the yaw faces.
                let haft = m.transform_vector3(Vec3::Y);
                assert!(
                    (haft.y - lean_cos).abs() < 1e-4,
                    "{kind:?} yaw {yaw}: {haft}"
                );
                let toward = super::super::trig::forward_of(yaw);
                assert!(
                    (Vec2::new(haft.x, haft.z).normalize() - toward).length() < 1e-4,
                    "{kind:?} yaw {yaw}: {haft}"
                );
                // The butt's middle is over the point, just off the ground by its tipped rim.
                let foot = m.transform_point3(rest.foot);
                assert!(
                    (foot.x - at.x).abs() < 1e-4 && (foot.z - at.z).abs() < 1e-4,
                    "{kind:?} yaw {yaw}: the foot is at {foot}"
                );
                let rim = rest.foot_radius * (f64::from(LEAN).sin() as f32);
                assert!(
                    (foot.y - at.y - rim).abs() < 0.002,
                    "{kind:?}: the butt's middle is {} m up, its tipped rim {rim}",
                    foot.y - at.y
                );
                // The top is up the bank: as high as the weapon's length leaves it at this lean,
                // and a head's thickness more.
                let top = mesh.bounds().unwrap().max.y - at.y;
                let upright = shape.longest_side() * lean_cos;
                assert!(
                    top > upright && top < upright + 0.2,
                    "{kind:?} stands {top} m tall, {upright} m for the haft alone"
                );
            }
        }
        // The flat of the hatchet's head is across the lean, up and toward the walker, away from the
        // bank (which is at -z for a yaw of 0).
        let m = ItemShape::Hatchet.model(Vec3::ZERO, 0.0, true);
        let face = m.transform_vector3(Vec3::Z);
        let haft = m.transform_vector3(Vec3::Y);
        assert!(
            face.dot(haft).abs() < 1e-4 && face.x.abs() < 1e-4 && face.y > 0.0 && face.z > 0.0,
            "the face is across the lean: {face}"
        );
        // Its edge points sideways.
        let edge = m.transform_vector3(Vec3::X);
        assert!(edge.x > 0.99, "{edge}");
    }
}
