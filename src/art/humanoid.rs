//! The humanoid: a rig of sixteen parts for the people of the game, and the grey mannequin that is
//! its first body. A person is a [`Humanoid`] that a [`Look`] shapes (a scale and a skin) and whose
//! [`Gear`] says which pieces it wears; the stranger ([`super::stranger`]) has the same rig in
//! clothes of his own, and the dead will take it with looks of theirs.
//!
//! **The frame.** As every builder of the art: the origin on the ground between the feet, y up and
//! the front toward -z, so a figure faces north at a yaw of 0 and its right hand is at +x. Every
//! part's mesh is made in the rest pose and never moves; a part's [`Part::pivot`] is the joint a
//! later pose turns it about, inside what its parent carries, and its parent comes before it in
//! [`Humanoid::parts`] (the creatures' rule: `parent * T(pivot) * R * T(-pivot)`). The rest pose
//! is [`Humanoid::pose`], the identity of every part: the mannequin stands at ease, so the arms
//! hang a little away from the body with the elbows bent and the hands half open.
//!
//! **The parts** ([`Joint`]): the pelvis (the root), the chest, the neck and the head, and on each
//! side an upper arm, a forearm and a hand, a thigh, a shin and a foot. The right side is built and
//! the left is its mirror (the same bytes with x negated and the winding turned), so a figure is
//! the same on both sides to the bit. Every limb is a spindle of rings that is a little narrower
//! at the joints, and each part reaches a little into the next, so that a turned joint leaves no gap.
//!
//! **The gear** ([`Gear`], [`Piece`]). A piece is a mesh in the rest pose, in the figure's frame,
//! that one part carries: the Hide Cap on the head, the Padded Coat on the chest, the pelvis, the
//! upper arms and the forearms, the Wrapped Boots on the feet and the shins, a weapon in the right
//! hand. Every part and every piece is made once and never changes; the pieces [`Humanoid::worn`]
//! names are drawn each with the matrix of its carrier. Wearing something never changes the body's
//! meshes.
//!
//! **The weapon** is the item's own mesh ([`weapon_mesh`]) moved into the right fist by a rigid
//! turn: the haft leans forward and a little outward, and the head, toward the figure's right, shows
//! its flat to the viewer in a front view.
//!
//! Pure: only exactly rounded float operations and the trigonometry of [`super::trig`], so the
//! same arguments always give the same bytes.

use std::f32::consts::{PI, TAU};

use glam::{Mat4, Vec3};

use super::creatures::{Part, SKIN_METRES};
use super::items::{
    BOOT_ANKLE, CLOTH_METRES, HIDE_METRES, ItemShape, WOOD_METRES, boot_foot, boot_shaft, flat_cap,
    item_mesh, loft_uv, middle, rod, weapon_mesh,
};
use super::mesh::Mesh;
use super::shapes::{Face, Light, Paint, Shaper};
use super::textures::TextureId;
use super::trig::sin_cos;

/// The most triangles of the bare mannequin, all its parts together.
pub const MANNEQUIN_BUDGET: usize = 1000;
/// The most triangles of each item as worn, all its pieces together. A weapon in the hand and the
/// cap on the head are the item's own mesh, so their budgets are the item's
/// ([`super::items::HATCHET_BUDGET`], [`super::items::MAUL_BUDGET`] and
/// [`super::items::HIDE_CAP_BUDGET`]).
pub const WORN_COAT_BUDGET: usize = 450;
pub const WORN_BOOTS_BUDGET: usize = 400;
/// The most triangles of the mannequin with a piece in every slot, whichever weapon it holds.
pub const DRESSED_BUDGET: usize = 2500;
/// How tall the mannequin stands, from the ground to the top of its head, in metres.
pub const MANNEQUIN_HEIGHT: f32 = 1.75;

/// The seed of the mannequin's light, and how high above the ground the dark of the ground contact
/// reaches on it, in metres.
const SEED: u32 = 0x6d61_6e6e;
const CONTACT: f32 = 0.2;

/// A part of a humanoid. The order is the parts' order in [`Humanoid::parts`], parents first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Joint {
    Pelvis,
    Chest,
    Neck,
    Head,
    RightUpperArm,
    RightForearm,
    RightHand,
    LeftUpperArm,
    LeftForearm,
    LeftHand,
    RightThigh,
    RightShin,
    RightFoot,
    LeftThigh,
    LeftShin,
    LeftFoot,
}

impl Joint {
    /// All sixteen, in the order of [`Humanoid::parts`].
    pub const ALL: [Joint; 16] = [
        Joint::Pelvis,
        Joint::Chest,
        Joint::Neck,
        Joint::Head,
        Joint::RightUpperArm,
        Joint::RightForearm,
        Joint::RightHand,
        Joint::LeftUpperArm,
        Joint::LeftForearm,
        Joint::LeftHand,
        Joint::RightThigh,
        Joint::RightShin,
        Joint::RightFoot,
        Joint::LeftThigh,
        Joint::LeftShin,
        Joint::LeftFoot,
    ];

    /// The place of the part in [`Humanoid::parts`].
    pub const fn index(self) -> usize {
        self as usize
    }

    /// The part that carries this one, or `None` for the pelvis.
    pub const fn parent(self) -> Option<Joint> {
        match self {
            Joint::Pelvis => None,
            Joint::Chest | Joint::RightThigh | Joint::LeftThigh => Some(Joint::Pelvis),
            Joint::Neck | Joint::RightUpperArm | Joint::LeftUpperArm => Some(Joint::Chest),
            Joint::Head => Some(Joint::Neck),
            Joint::RightForearm => Some(Joint::RightUpperArm),
            Joint::RightHand => Some(Joint::RightForearm),
            Joint::LeftForearm => Some(Joint::LeftUpperArm),
            Joint::LeftHand => Some(Joint::LeftForearm),
            Joint::RightShin => Some(Joint::RightThigh),
            Joint::RightFoot => Some(Joint::RightShin),
            Joint::LeftShin => Some(Joint::LeftThigh),
            Joint::LeftFoot => Some(Joint::LeftShin),
        }
    }

    /// The part on the other side of the body, or the part itself for one on the middle line.
    pub const fn mirror(self) -> Joint {
        match self {
            Joint::RightUpperArm => Joint::LeftUpperArm,
            Joint::RightForearm => Joint::LeftForearm,
            Joint::RightHand => Joint::LeftHand,
            Joint::RightThigh => Joint::LeftThigh,
            Joint::RightShin => Joint::LeftShin,
            Joint::RightFoot => Joint::LeftFoot,
            Joint::LeftUpperArm => Joint::RightUpperArm,
            Joint::LeftForearm => Joint::RightForearm,
            Joint::LeftHand => Joint::RightHand,
            Joint::LeftThigh => Joint::RightThigh,
            Joint::LeftShin => Joint::RightShin,
            Joint::LeftFoot => Joint::RightFoot,
            middle => middle,
        }
    }

    /// Whether the part is on the figure's left, which is built as the mirror of its right.
    const fn is_left(self) -> bool {
        matches!(
            self,
            Joint::LeftUpperArm
                | Joint::LeftForearm
                | Joint::LeftHand
                | Joint::LeftThigh
                | Joint::LeftShin
                | Joint::LeftFoot
        )
    }
}

/// What shapes a figure beyond its rig: how big it is and what its skin is made of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// The figure's size as a share of the mannequin's: 1 is [`MANNEQUIN_HEIGHT`] tall, and the
    /// gear it wears grows with it.
    pub scale: f32,
    /// The skin of the body: a texture and a colour multiplier on it.
    pub skin: Paint,
}

impl Look {
    /// The mannequin: [`MANNEQUIN_HEIGHT`] tall, in the pale-skin texture drawn to a neutral grey
    /// (the texture's warm cast taken out, a touch of its cool veins left).
    pub fn mannequin() -> Look {
        Look {
            scale: 1.0,
            skin: Paint {
                colour: Vec3::new(1.08, 1.16, 1.30),
                ..Paint::of(TextureId::PaleSkin)
            },
        }
    }
}

/// What a figure wears and holds, a slot each. An item in a slot it does not go in shows nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gear {
    /// The weapon in the right hand.
    pub weapon: Option<ItemShape>,
    pub head: Option<ItemShape>,
    pub body: Option<ItemShape>,
    pub legs: Option<ItemShape>,
}

impl Gear {
    /// Nothing worn: the bare figure.
    pub const NONE: Gear = Gear {
        weapon: None,
        head: None,
        body: None,
        legs: None,
    };

    /// Whether the figure shows `item`: the slot the item goes in holds it. The herb is eaten, so
    /// no slot shows it.
    pub fn shows(&self, item: ItemShape) -> bool {
        match item {
            ItemShape::Hatchet | ItemShape::Maul => self.weapon == Some(item),
            ItemShape::HideCap => self.head == Some(item),
            ItemShape::PaddedCoat => self.body == Some(item),
            ItemShape::WrappedBoots => self.legs == Some(item),
            ItemShape::HealingHerb => false,
        }
    }
}

/// A part of what an item looks like worn: its mesh in the rest pose, in the figure's frame, and
/// the part that carries it. An item that spans several parts (a coat, a pair of boots) is several
/// pieces, so each turns with its own part.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub item: ItemShape,
    pub mesh: Mesh,
    pub carrier: Joint,
}

/// A figure: the parts of its body and every piece of gear it could wear. Which pieces show is
/// [`Humanoid::worn`]'s answer; the body is the same whatever is worn.
#[derive(Clone, Debug, PartialEq)]
pub struct Humanoid {
    /// The body's parts, in the order of [`Joint::ALL`].
    pub parts: Vec<Part>,
    pub pieces: Vec<Piece>,
}

// The figure's joints, in the rest pose, right side (the left is the mirror), in metres.
pub(super) const SHOULDER: Vec3 = Vec3::new(0.172, 1.395, 0.0);
pub(super) const ELBOW: Vec3 = Vec3::new(0.222, 1.110, -0.020);
pub(super) const WRIST: Vec3 = Vec3::new(0.236, 0.883, -0.107);
pub(super) const HIP: Vec3 = Vec3::new(0.095, 0.915, 0.0);
pub(super) const KNEE: Vec3 = Vec3::new(0.120, 0.490, -0.012);
pub(super) const ANKLE: Vec3 = Vec3::new(0.150, 0.083, 0.010);
/// The joints on the middle line: the waist, the base of the neck and the base of the skull.
pub(super) const WAIST: Vec3 = Vec3::new(0.0, 1.070, 0.0);
const NECK_BASE: Vec3 = Vec3::new(0.0, 1.455, 0.0);
const SKULL: Vec3 = Vec3::new(0.0, 1.560, 0.010);
/// The direction the hand points in from the wrist (unit length: a station's `t` is in metres).
pub(super) const HAND_AXIS: Vec3 = Vec3::new(0.020, -0.880, -0.474);
/// How far the toes of the foot are turned out from straight ahead, in radians (7 degrees).
const TOE_OUT: f32 = 7.0 * PI / 180.0;

/// One ring of a loft: where it is along the part's axis, how wide it is across and front to
/// back (half widths), and how far its middle is moved toward the front.
#[derive(Clone, Copy, Debug)]
pub(super) struct Station {
    t: f32,
    across: f32,
    deep: f32,
    ahead: f32,
}

pub(super) const fn st(t: f32, across: f32, deep: f32) -> Station {
    Station {
        t,
        across,
        deep,
        ahead: 0.0,
    }
}

pub(super) const fn st_ahead(t: f32, across: f32, deep: f32, ahead: f32) -> Station {
    Station {
        t,
        across,
        deep,
        ahead,
    }
}

// The rings of each part, from one end to the other. A torso part's axis is the vertical line
// through the origin, so its `t` is a height in metres; a limb's `t` is a share of the way from
// its joint to the next (so the first and last rings of a limb sit just past its joints, inside
// its neighbours); the hand's is metres along its axis and the foot's metres toward the toe.
const PELVIS: [Station; 4] = [
    st(0.845, 0.100, 0.085),
    st(0.910, 0.152, 0.106),
    st(1.000, 0.138, 0.097),
    st(1.100, 0.124, 0.090),
];
const CHEST: [Station; 5] = [
    st(1.040, 0.136, 0.096),
    st(1.200, 0.152, 0.106),
    st(1.330, 0.158, 0.106),
    st(1.418, 0.136, 0.088),
    st(1.462, 0.060, 0.060),
];
const NECK: [Station; 3] = [
    st(1.452, 0.050, 0.050),
    st(1.510, 0.044, 0.046),
    st(1.585, 0.044, 0.046),
];
const HEAD: [Station; 7] = [
    st_ahead(1.525, 0.014, 0.020, 0.030),
    st_ahead(1.552, 0.038, 0.050, 0.025),
    st_ahead(1.590, 0.060, 0.078, 0.014),
    st_ahead(1.640, 0.074, 0.095, 0.000),
    st_ahead(1.690, 0.074, 0.093, -0.008),
    st_ahead(1.730, 0.052, 0.064, -0.010),
    st_ahead(1.750, 0.020, 0.026, -0.008),
];
const UPPER_ARM: [Station; 5] = [
    st(-0.17, 0.028, 0.030),
    st(-0.09, 0.046, 0.048),
    st(0.03, 0.055, 0.057),
    st(1.00, 0.031, 0.032),
    st(1.10, 0.012, 0.012),
];
const FOREARM: [Station; 5] = [
    st(-0.10, 0.012, 0.012),
    st(0.00, 0.039, 0.041),
    st(0.18, 0.042, 0.046),
    st(0.70, 0.031, 0.032),
    st(1.06, 0.026, 0.027),
];
const HAND: [Station; 4] = [
    st(-0.025, 0.024, 0.016),
    st(0.035, 0.038, 0.022),
    st_ahead(0.095, 0.042, 0.024, 0.006),
    st_ahead(0.165, 0.028, 0.020, 0.020),
];
const THIGH: [Station; 4] = [
    st(-0.12, 0.052, 0.056),
    st(0.10, 0.084, 0.088),
    st(0.60, 0.064, 0.068),
    st(1.04, 0.048, 0.050),
];
const SHIN: [Station; 4] = [
    st(-0.04, 0.047, 0.050),
    st_ahead(0.16, 0.050, 0.056, -0.006),
    st(0.70, 0.038, 0.040),
    st(1.11, 0.030, 0.031),
];
/// The bare foot, in the boot's own frame (`items.rs`): at each station its z, half its width and
/// its height, from the heel to the toe. It lies inside the boot's foot everywhere, so that the
/// boot closes over it.
const FOOT: [(f32, f32, f32); 4] = [
    (0.112, 0.030, 0.064),
    (0.064, 0.041, 0.080),
    (-0.100, 0.039, 0.045),
    (-0.158, 0.014, 0.022),
];
/// How high the bare foot's sole is above the ground, so that it never lies in the boot's.
const SOLE: f32 = 0.002;

/// The rings of a loft along `from` to `to`: `stations.len()` rings of `sides` points, ring `k`
/// centred a share `t` of the way along (moved `ahead` toward `front`), `across` wide and `deep`
/// front to back, with the point 0 turned `phase` of a side from `front`. The rings face a surface
/// laid over them outward when the rows run from `from` to `to` (see [`Shaper::surface`]).
pub(super) fn rings(
    (from, to): (Vec3, Vec3),
    front: Vec3,
    stations: &[Station],
    sides: usize,
    phase: f32,
) -> Vec<Vec<Vec3>> {
    let along = (to - from).normalize();
    let first = (front - along * front.dot(along)).normalize();
    let second = along.cross(first);
    stations
        .iter()
        .map(|s| {
            let centre = from + (to - from) * s.t + first * s.ahead;
            (0..sides)
                .map(|i| {
                    let (sin, cos) = sin_cos(TAU * (i as f32 + phase) / sides as f32);
                    centre + first * (cos * s.deep) - second * (sin * s.across)
                })
                .collect()
        })
        .collect()
}

/// Lays `paint_of(row)` over `rings` as a closed tube, and closes the first and the last ring
/// where `caps` says.
fn skin(
    shaper: &mut Shaper,
    paint_of: impl Fn(usize) -> Paint,
    rings: &[Vec<Vec3>],
    caps: (bool, bool),
) {
    shaper.surface_painted(
        |r, _, _| paint_of(r),
        rings,
        true,
        loft_uv(rings, true, SKIN_METRES),
    );
    let last = rings.len() - 1;
    if caps.0 {
        let hint = middle(&rings[0]) - middle(&rings[1]);
        flat_cap(shaper, paint_of(0), &rings[0], hint, SKIN_METRES);
    }
    if caps.1 {
        let hint = middle(&rings[last]) - middle(&rings[last - 1]);
        flat_cap(shaper, paint_of(last), &rings[last], hint, SKIN_METRES);
    }
}

/// `mesh` seen in a mirror across the plane x = 0: the winding is turned so that the faces still
/// look outward.
pub(super) fn mirrored(mesh: &Mesh) -> Mesh {
    let mut out = mesh.clone();
    for vertex in &mut out.vertices {
        vertex.position[0] = -vertex.position[0];
        vertex.normal[0] = -vertex.normal[0];
    }
    for triangle in out.indices.as_chunks_mut::<3>().0 {
        triangle.swap(1, 2);
    }
    out
}

/// The mirror of a point of the right side.
fn reflected(point: Vec3) -> Vec3 {
    Vec3::new(-point.x, point.y, point.z)
}

/// `mesh` made `size` times as big about the origin, the ground between the feet. Its normals stay
/// as they are, since every axis grows alike.
fn scaled(mut mesh: Mesh, size: f32) -> Mesh {
    for vertex in &mut mesh.vertices {
        vertex.position = (vertex.position() * size).to_array();
    }
    mesh
}

/// The body's own mesh of a part of the right side or the middle, in a shaper's light.
fn body_mesh(joint: Joint, skin_paint: Paint) -> Mesh {
    let mut shaper = Shaper::new(Light::new(SEED, 0.0, CONTACT));
    let upright = (Vec3::ZERO, Vec3::Y);
    let down = |from: Vec3, to: Vec3| (from, to);
    match joint {
        Joint::Pelvis => skin(
            &mut shaper,
            |_| skin_paint,
            &rings(upright, -Vec3::Z, &PELVIS, 10, 0.0),
            (false, true),
        ),
        Joint::Chest => skin(
            &mut shaper,
            |_| skin_paint,
            &rings(upright, -Vec3::Z, &CHEST, 10, 0.0),
            (false, true),
        ),
        Joint::Neck => skin(
            &mut shaper,
            |_| skin_paint,
            &rings(upright, -Vec3::Z, &NECK, 6, 0.0),
            (false, false),
        ),
        Joint::Head => skin(
            &mut shaper,
            |_| skin_paint,
            &rings(upright, -Vec3::Z, &HEAD, 10, 0.0),
            (true, true),
        ),
        Joint::RightUpperArm => skin(
            &mut shaper,
            |_| skin_paint,
            &rings(down(SHOULDER, ELBOW), -Vec3::Z, &UPPER_ARM, 8, 0.0),
            (true, false),
        ),
        Joint::RightForearm => skin(
            &mut shaper,
            |_| skin_paint,
            &rings(down(ELBOW, WRIST), -Vec3::Z, &FOREARM, 6, 0.0),
            (false, false),
        ),
        Joint::RightHand => hand(&mut shaper, skin_paint),
        Joint::RightThigh => skin(
            &mut shaper,
            |_| skin_paint,
            &rings(down(HIP, KNEE), -Vec3::Z, &THIGH, 8, 0.0),
            (true, false),
        ),
        Joint::RightShin => skin(
            &mut shaper,
            |_| skin_paint,
            &rings(down(KNEE, ANKLE), -Vec3::Z, &SHIN, 6, 0.0),
            (false, false),
        ),
        Joint::RightFoot => foot(&mut shaper, skin_paint),
        left => unreachable!("{left:?} is the mirror of a part of the right"),
    }
    let parts = shaper.finish();
    assert!(parts.cutout.is_empty(), "a body has no alpha-tested part");
    parts.opaque
}

/// The right hand: a mitten and a thumb.
fn hand(shaper: &mut Shaper, paint: Paint) {
    mitten(shaper, paint);
    thumb(shaper, paint);
}

/// The hand without its thumb: a mitten that hangs from the wrist along [`HAND_AXIS`], its palm
/// toward the body and its fingertips curled a little toward the palm.
fn mitten(shaper: &mut Shaper, paint: Paint) {
    let axis = (WRIST, WRIST + HAND_AXIS);
    skin(
        shaper,
        |_| paint,
        &rings(axis, -Vec3::X, &HAND, 6, 0.0),
        (false, true),
    );
}

/// The thumb: a short rod on the mitten's front edge, tipped toward the palm.
fn thumb(shaper: &mut Shaper, paint: Paint) {
    let (palm, thumb_side) = hand_frame();
    let root = WRIST + HAND_AXIS * 0.030 + thumb_side * 0.032 + palm * 0.006;
    let tip = root + HAND_AXIS * 0.050 + thumb_side * 0.004 + palm * 0.018;
    rod(
        shaper,
        |_| paint,
        &[root, tip],
        &[0.012, 0.009],
        5,
        SKIN_METRES,
        (false, true),
    );
}

/// The two unit directions that, with [`HAND_AXIS`], make the hand's frame: the palm's normal
/// (toward the body) and the edge the thumb is on (toward the front).
pub(super) fn hand_frame() -> (Vec3, Vec3) {
    let along = HAND_AXIS.normalize();
    let palm = (-Vec3::X - along * (-Vec3::X).dot(along)).normalize();
    (palm, along.cross(palm))
}

/// The right foot: the boot's own foot station by station, smaller, in rounded rings with a flat
/// sole, turned out by [`TOE_OUT`] about the ankle's axis.
fn foot(shaper: &mut Shaper, paint: Paint) {
    let toe = Vec3::new(sin_cos(TOE_OUT).0, 0.0, -sin_cos(TOE_OUT).1);
    let origin = foot_origin();
    let stations: Vec<Station> = FOOT
        .iter()
        .map(|&(z, half, height)| {
            // An eight-sided ring with its flat side down has its lowest points 0.924 of its
            // half height below its middle.
            st_ahead(-z, half, 0.5 * height, SOLE + 0.924 * 0.5 * height)
        })
        .collect();
    skin(
        shaper,
        |_| paint,
        &rings((origin, origin + toe), Vec3::Y, &stations, 8, 0.5),
        (true, true),
    );
}

/// Where the boot's own frame has its origin for the right foot: on the ground, [`BOOT_ANKLE`]
/// toward the toes from the ankle's axis, since the boot's shaft stands at z = `BOOT_ANKLE` in that
/// frame (the ankle is behind the origin, toward the heel).
fn foot_origin() -> Vec3 {
    let (sin, cos) = sin_cos(TOE_OUT);
    Vec3::new(ANKLE.x + BOOT_ANKLE * sin, 0.0, ANKLE.z - BOOT_ANKLE * cos)
}

/// The sixteen parts of a body of the mannequin's size, in the order of [`Joint::ALL`], each painted
/// as `paint_of` says for it (a left part as its right one).
pub(super) fn body_parts(paint_of: impl Fn(Joint) -> Paint) -> Vec<Part> {
    Joint::ALL
        .map(|joint| {
            let source = if joint.is_left() {
                joint.mirror()
            } else {
                joint
            };
            let mesh = body_mesh(source, paint_of(source));
            let pivot = pivot_of(source);
            let (mesh, pivot) = if joint.is_left() {
                (mirrored(&mesh), reflected(pivot))
            } else {
                (mesh, pivot)
            };
            Part {
                mesh,
                pivot,
                parent: joint.parent().map(Joint::index),
            }
        })
        .to_vec()
}

/// The pose of a figure's `parts` whose joints are turned: one model matrix for each part. `root`
/// moves the whole figure, and `turn_of` gives each joint's own turn, about its pivot and inside
/// what its parent carries.
pub fn posed(parts: &[Part], root: Mat4, turn_of: impl Fn(Joint) -> Mat4) -> Vec<Mat4> {
    let mut matrices: Vec<Mat4> = Vec::with_capacity(parts.len());
    for (part, joint) in parts.iter().zip(Joint::ALL) {
        let carried = part.parent.map_or(root, |parent| matrices[parent]);
        let about = Mat4::from_translation(part.pivot)
            * turn_of(joint)
            * Mat4::from_translation(-part.pivot);
        matrices.push(carried * about);
    }
    matrices
}

impl Humanoid {
    /// The mannequin, bare: a figure of [`Look::mannequin`] with every piece of gear it can wear.
    pub fn mannequin() -> Humanoid {
        Humanoid::new(Look::mannequin())
    }

    /// A figure of `look`.
    pub fn new(look: Look) -> Humanoid {
        let size = look.scale;
        let mut parts = body_parts(|_| look.skin);
        for part in &mut parts {
            part.mesh = scaled(std::mem::take(&mut part.mesh), size);
            part.pivot *= size;
        }
        let pieces = gear_pieces()
            .into_iter()
            .map(|piece| Piece {
                mesh: scaled(piece.mesh, size),
                ..piece
            })
            .collect();
        Humanoid { parts, pieces }
    }

    /// The pieces that `gear` shows, in the order of [`Humanoid::pieces`].
    pub fn worn<'a>(&'a self, gear: &'a Gear) -> impl Iterator<Item = &'a Piece> + 'a {
        self.pieces
            .iter()
            .filter(move |piece| gear.shows(piece.item))
    }

    /// The rest pose: one model matrix per part, all of them the identity, since every mesh is
    /// made in it.
    pub fn pose(&self) -> Vec<Mat4> {
        vec![Mat4::IDENTITY; self.parts.len()]
    }
}

/// The joint a part turns about, in the rest pose, for a part of the right or of the middle.
fn pivot_of(joint: Joint) -> Vec3 {
    match joint {
        Joint::Pelvis => Vec3::new(0.0, 0.950, 0.0),
        Joint::Chest => WAIST,
        Joint::Neck => NECK_BASE,
        Joint::Head => SKULL,
        Joint::RightUpperArm => SHOULDER,
        Joint::RightForearm => ELBOW,
        Joint::RightHand => WRIST,
        Joint::RightThigh => HIP,
        Joint::RightShin => KNEE,
        Joint::RightFoot => ANKLE,
        left => unreachable!("{left:?} is the mirror of a part of the right"),
    }
}

// ---- The gear ----

/// Where the Hide Cap's brim sits on the head, in metres, how narrow the cap is made against the
/// one that lies on the ground, and where the middle of its crown is in the item's own frame (the
/// mesh of `item_mesh`, measured on it; a test holds it to the mesh).
const CAP_BRIM: f32 = 1.652;
const CAP_WIDTH: f32 = 0.88;
const CAP_CROWN_Z: f32 = 0.0251;
/// How far along the hand's axis the middle of the fist is, and how the weapon's haft leans from
/// the vertical there: forward, and outward at its top (radians: 24 and 4 degrees).
pub(super) const GRIP_ALONG: f32 = 0.085;
const HOLD_PITCH: f32 = 24.0 * PI / 180.0;
const HOLD_ROLL: f32 = 4.0 * PI / 180.0;

/// Where an item's mesh goes on the figure: each of its axes is stretched by `scale`, turned to the
/// matching one of `axes` (unit vectors, a right-handed turn) and moved by `origin`.
struct Fit {
    scale: Vec3,
    axes: [Vec3; 3],
    origin: Vec3,
}

impl Fit {
    /// The mesh moved: its normals follow the stretch and the turn.
    fn apply(&self, mesh: &Mesh) -> Mesh {
        let mut out = mesh.clone();
        for vertex in &mut out.vertices {
            let p = vertex.position();
            let n = vertex.normal();
            vertex.position = (self.axes[0] * (p.x * self.scale.x)
                + self.axes[1] * (p.y * self.scale.y)
                + self.axes[2] * (p.z * self.scale.z)
                + self.origin)
                .to_array();
            vertex.normal = (self.axes[0] * (n.x / self.scale.x)
                + self.axes[1] * (n.y / self.scale.y)
                + self.axes[2] * (n.z / self.scale.z))
                .normalize()
                .to_array();
        }
        out
    }
}

/// The middle of the right fist.
fn grip() -> Vec3 {
    WRIST + HAND_AXIS * GRIP_ALONG
}

/// The weapon's frame (the grip at the origin, the haft along +y, the head toward +x) set into the
/// right fist: the pitch tips the haft's top toward the front, then the roll tips it outward.
fn hold() -> Fit {
    let (sin_pitch, cos_pitch) = sin_cos(HOLD_PITCH);
    let (sin_roll, cos_roll) = sin_cos(HOLD_ROLL);
    Fit {
        scale: Vec3::ONE,
        axes: [
            Vec3::new(cos_roll, -sin_roll, 0.0),
            Vec3::new(cos_pitch * sin_roll, cos_pitch * cos_roll, -sin_pitch),
            Vec3::new(sin_pitch * sin_roll, sin_pitch * cos_roll, cos_pitch),
        ],
        origin: grip(),
    }
}

/// The head's ring at height `y`, between its stations: half width, half depth and how far its
/// middle is toward the front.
fn head_at(y: f32) -> Station {
    let k = HEAD
        .windows(2)
        .position(|w| y <= w[1].t)
        .unwrap_or(HEAD.len() - 2);
    let (a, b) = (HEAD[k], HEAD[k + 1]);
    let f = ((y - a.t) / (b.t - a.t)).clamp(0.0, 1.0);
    Station {
        t: y,
        across: a.across + (b.across - a.across) * f,
        deep: a.deep + (b.deep - a.deep) * f,
        ahead: a.ahead + (b.ahead - a.ahead) * f,
    }
}

/// The Hide Cap on the head: the item's own mesh, narrowed to the head and set with its brim at
/// [`CAP_BRIM`] and the middle of its crown over the middle of the head there, its peak to the front.
fn cap() -> Piece {
    let fit = Fit {
        scale: Vec3::new(CAP_WIDTH, 1.0, 1.0),
        axes: [Vec3::X, Vec3::Y, Vec3::Z],
        origin: Vec3::new(0.0, CAP_BRIM, -head_at(CAP_BRIM).ahead - CAP_CROWN_Z),
    };
    Piece {
        item: ItemShape::HideCap,
        mesh: fit.apply(&item_mesh(ItemShape::HideCap)),
        carrier: Joint::Head,
    }
}

/// A weapon in the right hand.
fn weapon(item: ItemShape) -> Piece {
    let kind = item.weapon().expect("the item is a weapon");
    Piece {
        item,
        mesh: hold().apply(&weapon_mesh(kind)),
        carrier: Joint::RightHand,
    }
}

/// A piece of the right side and its mirror on the left, carried by the part of the same name.
fn pair(item: ItemShape, carrier: Joint, mesh: Mesh) -> [Piece; 2] {
    [
        Piece {
            item,
            mesh: mirrored(&mesh),
            carrier: carrier.mirror(),
        },
        Piece {
            item,
            mesh,
            carrier,
        },
    ]
}

/// The pieces of every item a figure can wear, in a fixed order.
fn gear_pieces() -> Vec<Piece> {
    let mut pieces = vec![weapon(ItemShape::Hatchet), weapon(ItemShape::Maul), cap()];
    pieces.extend(coat());
    pieces.extend(boots());
    pieces
}

// The Padded Coat as worn, painted as the item is (its cloth quilted in puffs and valleys, its
// leather collar and wooden toggles, its sleeves with darker cuffs). The rows of its body follow
// the body's own rings, a finger thicker.
/// How much thicker than the body a puff of the quilting is and a valley between two.
const PUFF: f32 = 0.022;
const VALLEY: f32 = 0.010;
/// The coat over the chest, from the waist to the base of the neck: the height of each row and
/// whether it is a puff. The row at 1.428 is the yoke that keeps the coat over the shoulder's slope.
const COAT_ROWS: [(f32, bool); 8] = [
    (1.040, false),
    (1.110, true),
    (1.180, false),
    (1.250, true),
    (1.320, false),
    (1.390, true),
    (1.428, true),
    (1.455, false),
];
/// The heights of the three toggles, short bars of wood across the front, each on a puff.
const TOGGLES: [f32; 3] = [1.110, 1.250, 1.390];
/// The skirt below it, to the middle of the thigh, from the hem up: it does not follow the pelvis
/// but flares to close over both thighs. Height, half width, half depth, whether a puff.
const SKIRT: [(f32, f32, f32, bool); 5] = [
    (0.740, 0.208, 0.119, false),
    (0.820, 0.213, 0.127, true),
    (0.900, 0.198, 0.131, false),
    (0.970, 0.179, 0.129, true),
    (1.040, 0.150, 0.109, false),
];
/// The collar round the neck: height, half width and half depth. Its foot is a little wider than
/// the top of the body's rows and starts under it, so that no seam lets the chest show.
const COLLAR: [Station; 2] = [st(1.446, 0.092, 0.084), st(1.518, 0.066, 0.064)];
/// The sleeves: the arm's own stations a finger thicker, the upper one starting above the arm's
/// dome so that it closes over it, and the last two rows of the forearm's the cuff.
const UPPER_SLEEVE: [Station; 3] = [
    st(-0.19, 0.040, 0.042),
    st(0.00, 0.066, 0.068),
    st(1.03, 0.046, 0.047),
];
const FORE_SLEEVE: [Station; 4] = [
    st(-0.05, 0.048, 0.050),
    st(0.20, 0.058, 0.062),
    st(0.82, 0.048, 0.049),
    st(1.02, 0.047, 0.048),
];

/// The chest's half width and half depth at height `y`, between its rings.
pub(super) fn chest_at(y: f32) -> (f32, f32) {
    let k = CHEST
        .windows(2)
        .position(|w| y <= w[1].t)
        .unwrap_or(CHEST.len() - 2);
    let (a, b) = (CHEST[k], CHEST[k + 1]);
    let f = ((y - a.t) / (b.t - a.t)).clamp(0.0, 1.0);
    (
        a.across + (b.across - a.across) * f,
        a.deep + (b.deep - a.deep) * f,
    )
}

/// The pieces of the Padded Coat: the chest (with the collar and the toggles), the skirt, and the
/// two sleeves each in two pieces, each carried by the part it covers.
fn coat() -> Vec<Piece> {
    let light = Light::new(SEED, 0.0, CONTACT);
    let cloth = Paint::of(TextureId::Cloth).dimmed(0.95);
    let leather = Paint::of(TextureId::Leather).dimmed(0.8);
    let wood = Paint::of(TextureId::Wood).dimmed(1.2);
    let upright = (Vec3::ZERO, Vec3::Y);
    // The front of every ring is a seam, a little darker: where the coat closes.
    let quilt = |puff: bool, column: usize| {
        cloth.dimmed(if puff { 1.0 } else { 0.62 } * if column == 0 { 0.82 } else { 1.0 })
    };

    let mut shaper = Shaper::new(light);
    let stations: Vec<Station> = COAT_ROWS
        .iter()
        .map(|&(y, puff)| {
            let (half, deep) = chest_at(y);
            let extra = if puff { PUFF } else { VALLEY };
            st(y, half + extra, deep + extra)
        })
        .collect();
    let rows = rings(upright, -Vec3::Z, &stations, 10, 0.0);
    shaper.surface_painted(
        |r, c, _| quilt(COAT_ROWS[r].1, c),
        &rows,
        true,
        loft_uv(&rows, true, CLOTH_METRES),
    );
    let collar = rings(upright, -Vec3::Z, &COLLAR, 8, 0.0);
    shaper.surface_painted(
        |_, _, _| leather,
        &collar,
        true,
        loft_uv(&collar, true, HIDE_METRES),
    );
    for y in TOGGLES {
        let (_, deep) = chest_at(y);
        let front = -(deep + PUFF);
        shaper.cuboid(
            wood,
            Vec3::new(-0.032, y - 0.009, front - 0.012),
            Vec3::new(0.032, y + 0.009, front + 0.004),
            WOOD_METRES,
            &[Face::Front, Face::Top, Face::Left, Face::Right],
        );
    }
    let chest = shaper.finish().opaque;

    let mut shaper = Shaper::new(light);
    let stations: Vec<Station> = SKIRT
        .iter()
        .map(|&(y, half, deep, _)| st(y, half, deep))
        .collect();
    let rows = rings(upright, -Vec3::Z, &stations, 10, 0.0);
    shaper.surface_painted(
        |r, c, _| quilt(SKIRT[r].3, c),
        &rows,
        true,
        loft_uv(&rows, true, CLOTH_METRES),
    );
    let skirt = shaper.finish().opaque;

    let mut shaper = Shaper::new(light);
    let rows = rings((SHOULDER, ELBOW), -Vec3::Z, &UPPER_SLEEVE, 8, 0.0);
    shaper.surface_painted(
        |r, _, _| cloth.dimmed(if r % 2 == 0 { 1.0 } else { 0.8 }),
        &rows,
        true,
        loft_uv(&rows, true, CLOTH_METRES),
    );
    flat_cap(
        &mut shaper,
        cloth.dimmed(0.7),
        &rows[0],
        middle(&rows[0]) - middle(&rows[1]),
        CLOTH_METRES,
    );
    let upper = shaper.finish().opaque;

    let mut shaper = Shaper::new(light);
    let rows = rings((ELBOW, WRIST), -Vec3::Z, &FORE_SLEEVE, 8, 0.0);
    shaper.surface_painted(
        |r, _, _| cloth.dimmed(if r >= 2 { 0.72 } else { 1.05 }),
        &rows,
        true,
        loft_uv(&rows, true, CLOTH_METRES),
    );
    let fore = shaper.finish().opaque;

    let item = ItemShape::PaddedCoat;
    let mut pieces = vec![
        Piece {
            item,
            mesh: chest,
            carrier: Joint::Chest,
        },
        Piece {
            item,
            mesh: skirt,
            carrier: Joint::Pelvis,
        },
    ];
    pieces.extend(pair(item, Joint::RightUpperArm, upper));
    pieces.extend(pair(item, Joint::RightForearm, fore));
    pieces
}

// The Wrapped Boots as worn: the item's own foot over the bare foot, and a taller shaft up the
// shin to under the knee, in the item's own bands of cloth.
/// The bands of the worn shaft, from the ankle up: the height above the sole and the radius.
const WORN_SHAFT: [(f32, f32); 6] = [
    (0.075, 0.050),
    (0.130, 0.058),
    (0.190, 0.054),
    (0.250, 0.062),
    (0.310, 0.058),
    (0.370, 0.070),
];

/// The pieces of the Wrapped Boots: a foot and a shaft for each side.
pub(super) fn boots() -> Vec<Piece> {
    let light = Light::new(SEED, 0.0, CONTACT);
    let (sin, cos) = sin_cos(TOE_OUT);
    let origin = foot_origin();
    // The boot's own frame turned out by `TOE_OUT` and moved onto the ankle.
    let place = |p: Vec3| {
        Vec3::new(
            p.x * cos - p.z * sin + origin.x,
            p.y,
            p.x * sin + p.z * cos + origin.z,
        )
    };
    // The shaft follows the shin: each ring is moved along the line from the ankle to the knee.
    let lean = (KNEE - ANKLE) / (KNEE.y - ANKLE.y);
    let along_shin = |p: Vec3| place(p) + Vec3::new(lean.x, 0.0, lean.z) * (p.y - ANKLE.y);
    let mut shaper = Shaper::new(light);
    boot_foot(&mut shaper, &place);
    let foot = shaper.finish().opaque;
    let mut shaper = Shaper::new(light);
    boot_shaft(&mut shaper, &along_shin, &WORN_SHAFT, 8);
    let shaft = shaper.finish().opaque;
    let item = ItemShape::WrappedBoots;
    let mut pieces = Vec::new();
    pieces.extend(pair(item, Joint::RightFoot, foot));
    pieces.extend(pair(item, Joint::RightShin, shaft));
    pieces
}

#[cfg(test)]
mod tests {
    use super::super::items::{HATCHET_BUDGET, HIDE_CAP_BUDGET, MAUL_BUDGET};
    use super::super::mesh::Aabb;
    use super::super::shapes::assert_faces_outward;
    use super::*;

    /// A piece in every slot, with each of the two weapons.
    const WITH_HATCHET: Gear = Gear {
        weapon: Some(ItemShape::Hatchet),
        head: Some(ItemShape::HideCap),
        body: Some(ItemShape::PaddedCoat),
        legs: Some(ItemShape::WrappedBoots),
    };
    const WITH_MAUL: Gear = Gear {
        weapon: Some(ItemShape::Maul),
        ..WITH_HATCHET
    };

    fn bytes(humanoid: &Humanoid) -> Vec<u8> {
        let mut all = Vec::new();
        for part in &humanoid.parts {
            all.extend_from_slice(part.mesh.vertex_bytes());
            all.extend_from_slice(part.mesh.index_bytes());
            for c in part.pivot.to_array() {
                all.extend_from_slice(&c.to_le_bytes());
            }
            all.extend_from_slice(&part.parent.map_or(u32::MAX, |p| p as u32).to_le_bytes());
        }
        for piece in &humanoid.pieces {
            all.extend_from_slice(&(piece.item as u32).to_le_bytes());
            all.extend_from_slice(&(piece.carrier.index() as u32).to_le_bytes());
            all.extend_from_slice(piece.mesh.vertex_bytes());
            all.extend_from_slice(piece.mesh.index_bytes());
        }
        all
    }

    fn part(humanoid: &Humanoid, joint: Joint) -> &Mesh {
        &humanoid.parts[joint.index()].mesh
    }

    fn pieces_of(humanoid: &Humanoid, item: ItemShape) -> Vec<&Piece> {
        humanoid.pieces.iter().filter(|p| p.item == item).collect()
    }

    fn piece_at(humanoid: &Humanoid, item: ItemShape, carrier: Joint) -> &Mesh {
        let found = pieces_of(humanoid, item);
        let found = found.iter().find(|p| p.carrier == carrier);
        &found
            .unwrap_or_else(|| panic!("{item:?} has no piece on {carrier:?}"))
            .mesh
    }

    fn worn_triangles(humanoid: &Humanoid, item: ItemShape) -> usize {
        let pieces = pieces_of(humanoid, item);
        pieces.iter().map(|p| p.mesh.triangle_count()).sum()
    }

    /// How many triangles the body's parts hold.
    fn body_triangles(humanoid: &Humanoid) -> usize {
        humanoid.parts.iter().map(|p| p.mesh.triangle_count()).sum()
    }

    fn positions(mesh: &Mesh) -> impl Iterator<Item = Vec3> + '_ {
        mesh.vertices.iter().map(|v| v.position())
    }

    fn triangles(mesh: &Mesh) -> impl Iterator<Item = [Vec3; 3]> + '_ {
        let corners = mesh.indices.as_chunks::<3>().0.iter();
        corners.map(|t| t.map(|k| mesh.vertices[k as usize].position()))
    }

    /// Whether `p` is inside the surface: a ray from it crosses the surface an odd number of times.
    /// The ray runs along +x, tipped a hair so that it never lies along an edge. A surface that is
    /// open at its ends is inside-out only past them, which the tests keep clear of.
    fn inside(mesh: &Mesh, p: Vec3) -> bool {
        let ray = Vec3::new(1.0, 0.0137, 0.0291).normalize();
        let crossings = triangles(mesh).filter(|&[a, b, c]| {
            let (ab, ac) = (b - a, c - a);
            let h = ray.cross(ac);
            let det = ab.dot(h);
            if det.abs() < 1e-12 {
                return false;
            }
            let (s, f) = (p - a, 1.0 / det);
            let u = f * s.dot(h);
            let q = s.cross(ab);
            let v = f * ray.dot(q);
            (0.0..=1.0).contains(&u) && v >= 0.0 && u + v <= 1.0 && f * ac.dot(q) > 0.0
        });
        crossings.count() % 2 == 1
    }

    /// The point of the triangle nearest to `p`.
    fn nearest_on(p: Vec3, [a, b, c]: [Vec3; 3]) -> Vec3 {
        let (ab, ac, ap) = (b - a, c - a, p - a);
        let (d1, d2) = (ab.dot(ap), ac.dot(ap));
        if d1 <= 0.0 && d2 <= 0.0 {
            return a;
        }
        let bp = p - b;
        let (d3, d4) = (ab.dot(bp), ac.dot(bp));
        if d3 >= 0.0 && d4 <= d3 {
            return b;
        }
        let vc = d1 * d4 - d3 * d2;
        if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
            return a + ab * (d1 / (d1 - d3));
        }
        let cp = p - c;
        let (d5, d6) = (ab.dot(cp), ac.dot(cp));
        if d6 >= 0.0 && d5 <= d6 {
            return c;
        }
        let vb = d5 * d2 - d1 * d6;
        if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
            return a + ac * (d2 / (d2 - d6));
        }
        let va = d3 * d6 - d5 * d4;
        if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
            return b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)));
        }
        let scale = 1.0 / (va + vb + vc);
        a + ab * (vb * scale) + ac * (vc * scale)
    }

    /// How far `p` is from the surface of the mesh.
    fn distance(mesh: &Mesh, p: Vec3) -> f32 {
        triangles(mesh)
            .map(|t| (p - nearest_on(p, t)).length())
            .fold(f32::MAX, f32::min)
    }

    /// How far `p` is from the body's surface, whichever part is nearest.
    fn body_distance(humanoid: &Humanoid, p: Vec3) -> f32 {
        let parts = humanoid.parts.iter();
        parts
            .map(|part| distance(&part.mesh, p))
            .fold(f32::MAX, f32::min)
    }

    /// The share of the triangles that face into the volume the mesh encloses. The normals follow
    /// the winding, so a surface laid over its rings the wrong way round passes
    /// `assert_faces_outward` and faces inward all over; a share of the triangles lie in an overlap
    /// of the mesh's own shapes (the root of a thumb in its hand, a haft through the maul's head),
    /// which is why it is a share and is held under a half.
    fn inward_share(mesh: &Mesh) -> f32 {
        let inward = triangles(mesh).filter(|&[a, b, c]| {
            let normal = (b - a).cross(c - a).normalize();
            inside(mesh, (a + b + c) / 3.0 + normal * 0.003)
        });
        inward.count() as f32 / mesh.triangle_count() as f32
    }

    fn grown(mesh: &Mesh, by: f32) -> Aabb {
        let bounds = mesh.bounds().expect("the mesh has vertices");
        Aabb {
            min: bounds.min - Vec3::splat(by),
            max: bounds.max + Vec3::splat(by),
        }
    }

    fn lowest(mesh: &Mesh) -> f32 {
        positions(mesh).map(|p| p.y).fold(f32::MAX, f32::min)
    }

    #[test]
    fn the_helpers_tell_inside_from_outside_and_measure_to_the_surface() {
        let mut shaper = Shaper::new(Light::new(1, 0.0, CONTACT));
        let wood = Paint::of(TextureId::Wood);
        shaper.cuboid(wood, Vec3::splat(-1.0), Vec3::splat(1.0), 1.0, &Face::ALL);
        let cube = shaper.finish().opaque;
        assert!(inside(&cube, Vec3::ZERO) && inside(&cube, Vec3::new(0.9, -0.9, 0.8)));
        assert!(
            !inside(&cube, Vec3::new(1.1, 0.0, 0.0)) && !inside(&cube, Vec3::new(-3.0, 0.5, 0.5))
        );
        let away = |p: Vec3| distance(&cube, p);
        assert!(
            (away(Vec3::new(3.0, 0.0, 0.0)) - 2.0).abs() < 1e-5,
            "to a face"
        );
        assert!(
            (away(Vec3::new(2.0, 2.0, 0.0)) - 2.0f32.sqrt()).abs() < 1e-5,
            "to an edge"
        );
        assert!(
            (away(Vec3::new(2.0, 2.0, 2.0)) - 3.0f32.sqrt()).abs() < 1e-5,
            "to a corner"
        );
        assert!((away(Vec3::ZERO) - 1.0).abs() < 1e-5, "from the middle");
        // A cube turned inside out passes `assert_faces_outward` and is caught by the share.
        let mut flipped = cube.clone();
        for triangle in flipped.indices.as_chunks_mut::<3>().0 {
            triangle.swap(1, 2);
        }
        for vertex in &mut flipped.vertices {
            vertex.normal = vertex.normal.map(|c| -c);
        }
        assert_faces_outward(&flipped);
        assert!(inward_share(&cube) < 0.01 && inward_share(&flipped) > 0.99);
    }

    #[test]
    fn the_mannequin_is_the_same_twice() {
        let (a, b) = (Humanoid::mannequin(), Humanoid::mannequin());
        assert_eq!(a, b);
        assert_eq!(bytes(&a), bytes(&b));
        assert_eq!(Humanoid::new(Look::mannequin()), a);
    }

    #[test]
    fn every_part_and_piece_is_valid_faces_outward_and_shows_one_texture_to_a_triangle() {
        let humanoid = Humanoid::mannequin();
        let parts = humanoid.parts.iter().map(|p| ("part", &p.mesh));
        let pieces = humanoid.pieces.iter().map(|p| ("piece", &p.mesh));
        for (number, (what, mesh)) in parts.chain(pieces).enumerate() {
            assert!(!mesh.is_empty(), "{what} {number} has a surface");
            assert_eq!(mesh.validate(), Ok(()), "{what} {number}");
            assert_faces_outward(mesh);
            let inward = inward_share(mesh);
            assert!(
                inward < 0.5,
                "{what} {number}: {inward} of its triangles face inward"
            );
            for v in &mesh.vertices {
                assert!(
                    v.tint.iter().all(|c| (0.0..=1.6).contains(c)),
                    "{what} {number}: a tint of {:?}",
                    v.tint
                );
            }
            for t in mesh.indices.as_chunks::<3>().0 {
                let layers = mesh.vertices[t[0] as usize].layers;
                assert!(
                    t.iter()
                        .all(|&i| mesh.vertices[i as usize].layers == layers),
                    "{what} {number}: a triangle mixes layers"
                );
            }
        }
    }

    #[test]
    fn the_parts_stand_in_the_order_of_the_joints_and_each_follows_its_parent() {
        let humanoid = Humanoid::mannequin();
        assert_eq!(humanoid.parts.len(), Joint::ALL.len());
        let roots = Joint::ALL.iter().filter(|j| j.parent().is_none());
        assert_eq!(roots.count(), 1, "the pelvis is the one root");
        for (k, joint) in Joint::ALL.into_iter().enumerate() {
            assert_eq!(joint.index(), k);
            let parent = humanoid.parts[k].parent;
            assert_eq!(parent, joint.parent().map(Joint::index), "{joint:?}");
            assert!(
                parent.is_none_or(|p| p < k),
                "{joint:?} comes before its parent"
            );
            assert_eq!(joint.mirror().mirror(), joint);
            assert_eq!(joint.parent().map(Joint::mirror), joint.mirror().parent());
            if joint.is_left() {
                assert!(!joint.mirror().is_left() && joint.mirror().index() < k);
            }
        }
        let pose = humanoid.pose();
        assert_eq!(pose.len(), humanoid.parts.len());
        assert!(pose.iter().all(|m| *m == Mat4::IDENTITY));
    }

    #[test]
    fn every_budget_holds() {
        let humanoid = Humanoid::mannequin();
        let body = body_triangles(&humanoid);
        assert!(
            body <= MANNEQUIN_BUDGET,
            "the body: {body} of {MANNEQUIN_BUDGET}"
        );
        let budgets = [
            (ItemShape::HideCap, HIDE_CAP_BUDGET),
            (ItemShape::PaddedCoat, WORN_COAT_BUDGET),
            (ItemShape::WrappedBoots, WORN_BOOTS_BUDGET),
            (ItemShape::Hatchet, HATCHET_BUDGET),
            (ItemShape::Maul, MAUL_BUDGET),
        ];
        for (item, budget) in budgets {
            let count = worn_triangles(&humanoid, item);
            assert!(
                count > 0 && count <= budget,
                "{item:?}: {count} of {budget}"
            );
        }
        for gear in [WITH_HATCHET, WITH_MAUL] {
            let worn: usize = humanoid.worn(&gear).map(|p| p.mesh.triangle_count()).sum();
            let dressed = body + worn;
            assert!(
                dressed <= DRESSED_BUDGET,
                "dressed: {dressed} of {DRESSED_BUDGET}"
            );
        }
    }

    #[test]
    fn the_body_is_a_neutral_mid_grey_skin_and_each_piece_keeps_its_items_textures() {
        let look = Look::mannequin();
        let [r, g, b] = TextureId::PaleSkin.palette().map(f32::from);
        let grey = Vec3::new(r, g, b) * look.skin.colour;
        assert!(
            grey.max_element() - grey.min_element() < 6.0,
            "the grey has a cast: {grey:?}"
        );
        assert!((100.0..=140.0).contains(&grey.x), "the grey is {grey:?}");

        let layers = |mesh: &Mesh| -> Vec<u32> {
            let mut used: Vec<u32> = mesh
                .vertices
                .iter()
                .flat_map(|v| {
                    (0..4)
                        .filter(|&k| v.weights[k] > 0)
                        .map(|k| u32::from(v.layers[k]))
                })
                .collect();
            used.sort_unstable();
            used.dedup();
            used
        };
        let humanoid = Humanoid::new(look);
        for (joint, part) in Joint::ALL.into_iter().zip(&humanoid.parts) {
            assert_eq!(
                layers(&part.mesh),
                [TextureId::PaleSkin.layer()],
                "{joint:?}"
            );
        }
        let of = |item: ItemShape| -> Vec<TextureId> {
            match item {
                ItemShape::Hatchet => {
                    vec![TextureId::Wood, TextureId::Leather, TextureId::RustedIron]
                }
                ItemShape::Maul => vec![
                    TextureId::Wood,
                    TextureId::Leather,
                    TextureId::RustedIron,
                    TextureId::StatueStone,
                ],
                ItemShape::HideCap => vec![TextureId::Leather],
                ItemShape::PaddedCoat => {
                    vec![TextureId::Cloth, TextureId::Leather, TextureId::Wood]
                }
                ItemShape::WrappedBoots => vec![TextureId::Leather, TextureId::Cloth],
                ItemShape::HealingHerb => vec![],
            }
        };
        for piece in &humanoid.pieces {
            let allowed: Vec<u32> = of(piece.item).iter().map(|t| t.layer()).collect();
            for layer in layers(&piece.mesh) {
                assert!(
                    allowed.contains(&layer),
                    "{:?} on {:?} uses layer {layer}",
                    piece.item,
                    piece.carrier
                );
            }
        }
    }

    #[test]
    fn the_figure_stands_on_the_ground_as_tall_as_it_says_and_is_a_person_wide() {
        let humanoid = Humanoid::mannequin();
        let everything: Vec<Vec3> = humanoid
            .parts
            .iter()
            .flat_map(|p| positions(&p.mesh))
            .collect();
        let bounds = Aabb::from_points(everything).expect("the body has vertices");
        assert!(
            bounds.min.y.abs() < 0.01,
            "the lowest point is {}",
            bounds.min.y
        );
        assert!(
            (1.70..=1.80).contains(&bounds.max.y),
            "the top is {}",
            bounds.max.y
        );
        assert!((bounds.max.y - MANNEQUIN_HEIGHT).abs() < 1e-3);
        let size = bounds.size();
        assert!((0.45..=0.70).contains(&size.x), "{} m across", size.x);
        assert!(
            (0.20..=0.45).contains(&size.z),
            "{} m front to back",
            size.z
        );
        // The two feet are on the same ground, and the body is not tilted off the middle line.
        let (right, left) = (
            part(&humanoid, Joint::RightFoot),
            part(&humanoid, Joint::LeftFoot),
        );
        assert_eq!(lowest(right), lowest(left));
        assert!((bounds.min.x + bounds.max.x).abs() < 0.01);
    }

    #[test]
    fn the_left_side_is_the_right_mirrored_and_the_middle_is_even() {
        let humanoid = Humanoid::mannequin();
        for joint in Joint::ALL.into_iter().filter(|j| j.is_left()) {
            let (left, right) = (
                &humanoid.parts[joint.index()],
                &humanoid.parts[joint.mirror().index()],
            );
            assert_eq!(left.mesh, mirrored(&right.mesh), "{joint:?}");
            assert_eq!(left.pivot, reflected(right.pivot), "{joint:?}");
            assert_ne!(left.mesh, right.mesh, "{joint:?} is on the other side");
        }
        for joint in [Joint::Pelvis, Joint::Chest, Joint::Neck, Joint::Head] {
            let points: Vec<Vec3> = positions(part(&humanoid, joint)).collect();
            for p in &points {
                let twin = reflected(*p);
                let nearest = points
                    .iter()
                    .map(|q| (*q - twin).length())
                    .fold(f32::MAX, f32::min);
                assert!(
                    nearest < 0.01,
                    "{joint:?}: {p:?} has no twin on the other side"
                );
            }
        }
        for item in [ItemShape::PaddedCoat, ItemShape::WrappedBoots] {
            for piece in pieces_of(&humanoid, item)
                .into_iter()
                .filter(|p| p.carrier.is_left())
            {
                let twin = piece_at(&humanoid, item, piece.carrier.mirror());
                assert_eq!(
                    piece.mesh,
                    mirrored(twin),
                    "{item:?} on {:?}",
                    piece.carrier
                );
            }
        }
        // The middle of the coat and the cap are as even as the head under them.
        for (item, carrier) in [
            (ItemShape::PaddedCoat, Joint::Chest),
            (ItemShape::PaddedCoat, Joint::Pelvis),
            (ItemShape::HideCap, Joint::Head),
        ] {
            let bounds = piece_at(&humanoid, item, carrier).bounds().unwrap();
            assert!(
                (bounds.min.x + bounds.max.x).abs() < 0.01,
                "{item:?} on {carrier:?}"
            );
        }
    }

    #[test]
    fn each_pivot_is_at_its_joint() {
        /// Where the constants put each joint, the left side reflected from the right. The pelvis,
        /// the root, turns about the middle of the hips.
        fn joint_at(joint: Joint) -> Vec3 {
            match joint {
                Joint::Pelvis => Vec3::new(0.0, 0.950, 0.0),
                Joint::Chest => WAIST,
                Joint::Neck => NECK_BASE,
                Joint::Head => SKULL,
                Joint::RightUpperArm => SHOULDER,
                Joint::RightForearm => ELBOW,
                Joint::RightHand => WRIST,
                Joint::RightThigh => HIP,
                Joint::RightShin => KNEE,
                Joint::RightFoot => ANKLE,
                left => reflected(joint_at(left.mirror())),
            }
        }
        for size in [1.0, 1.2] {
            let look = Look {
                scale: size,
                ..Look::mannequin()
            };
            for (joint, built) in Joint::ALL.into_iter().zip(&Humanoid::new(look).parts) {
                assert_eq!(built.pivot, joint_at(joint) * size, "{joint:?} at {size}");
            }
        }
        // A joint is where two parts meet: its pivot is in the part that turns about it and in the
        // part that carries it, or within 5 cm of the surface of each. (Within 5 cm of the surface
        // alone would fail the waist, which is 9.5 cm inside the chest, and the hip, 5.1 cm inside
        // the thigh.)
        let humanoid = Humanoid::mannequin();
        let meets = |mesh: &Mesh, p: Vec3| inside(mesh, p) || distance(mesh, p) < 0.05;
        for (joint, built) in Joint::ALL.into_iter().zip(&humanoid.parts) {
            assert!(
                meets(&built.mesh, built.pivot),
                "{joint:?}'s pivot {:?} is off its part",
                built.pivot
            );
            if let Some(parent) = joint.parent() {
                assert!(
                    meets(part(&humanoid, parent), built.pivot),
                    "{joint:?}'s pivot {:?} is off its parent {parent:?}",
                    built.pivot
                );
            }
        }
    }

    /// The vertices of the built `hand` that a bare mitten does not have: the thumb's.
    fn thumb_of(hand: &Mesh) -> Vec<Vec3> {
        let mut shaper = Shaper::new(Light::new(SEED, 0.0, CONTACT));
        mitten(&mut shaper, Look::mannequin().skin);
        let bare: Vec<Vec3> = positions(&shaper.finish().opaque).collect();
        positions(hand).filter(|p| !bare.contains(p)).collect()
    }

    #[test]
    fn the_hand_has_its_palm_to_the_body_and_its_thumb_on_the_front_edge() {
        // The frame that places the thumb is a unit frame.
        let (palm, edge) = hand_frame();
        let along = HAND_AXIS.normalize();
        assert!(
            (HAND_AXIS.length() - 1.0).abs() < 1e-3,
            "the axis is a unit vector"
        );
        assert!(
            (palm.length() - 1.0).abs() < 1e-4 && (edge.length() - 1.0).abs() < 1e-4,
            "{palm:?} {edge:?}"
        );
        assert!(palm.dot(along).abs() < 1e-4 && edge.dot(along).abs() < 1e-4);
        assert!(palm.dot(edge).abs() < 1e-4);

        // What is measured is the built right hand, in the world's own directions: the body is at
        // -x of the right hand and the front is at -z. `to_body` and `to_front` are those turned
        // square to the hand's axis, so that they say how the hand lies across.
        let humanoid = Humanoid::mannequin();
        let hand = part(&humanoid, Joint::RightHand);
        let square = |direction: Vec3| (direction - along * direction.dot(along)).normalize();
        let (to_body, to_front) = (square(-Vec3::X), square(-Vec3::Z));
        let from_wrist = |p: Vec3| p - WRIST;
        let off_axis = |p: Vec3| from_wrist(p) - along * from_wrist(p).dot(along);
        let mean = |points: &[Vec3]| points.iter().sum::<Vec3>() / points.len() as f32;

        // The fingertips curl toward the palm, which is toward the body.
        let tips: Vec<Vec3> = positions(hand)
            .filter(|&p| from_wrist(p).dot(along) > 0.15)
            .collect();
        assert!(!tips.is_empty(), "the hand has fingertips");
        let curl = off_axis(mean(&tips)).dot(to_body);
        assert!(curl > 0.01, "the fingertips curl {curl} m toward the body");

        // The thumb is on the front edge and toward the palm, and sticks out of the mitten there:
        // the hand reaches farther toward its front edge than toward its back edge.
        let thumb_points = thumb_of(hand);
        assert!(!thumb_points.is_empty(), "the hand has a thumb");
        let thumb_at = off_axis(mean(&thumb_points));
        let (toward_front, toward_palm) = (thumb_at.dot(to_front), thumb_at.dot(to_body));
        assert!(
            toward_front > 0.02,
            "the thumb is {toward_front} m toward the front edge"
        );
        assert!(
            toward_palm > 0.005,
            "the thumb is {toward_palm} m toward the palm"
        );
        let reach = |direction: Vec3| {
            positions(hand)
                .map(|p| from_wrist(p).dot(direction))
                .fold(f32::MIN, f32::max)
        };
        let (front, back) = (reach(to_front), reach(-to_front));
        assert!(
            front - back > 0.005,
            "the hand reaches {front} m to its front edge and {back} m to its back edge"
        );
    }

    #[test]
    fn a_slot_shows_only_what_goes_in_it() {
        let humanoid = Humanoid::mannequin();
        let shown = |gear: Gear| humanoid.worn(&gear).count();
        assert_eq!(shown(Gear::NONE), 0, "the bare figure shows no piece");
        let alone = |slot: fn(&mut Gear) -> &mut Option<ItemShape>, item: ItemShape| {
            let mut gear = Gear::NONE;
            *slot(&mut gear) = Some(item);
            shown(gear)
        };
        assert_eq!(alone(|g| &mut g.weapon, ItemShape::Hatchet), 1);
        assert_eq!(alone(|g| &mut g.weapon, ItemShape::Maul), 1);
        assert_eq!(alone(|g| &mut g.head, ItemShape::HideCap), 1);
        assert_eq!(
            alone(|g| &mut g.body, ItemShape::PaddedCoat),
            6,
            "chest, skirt, two sleeves of two"
        );
        assert_eq!(
            alone(|g| &mut g.legs, ItemShape::WrappedBoots),
            4,
            "a foot and a shaft each"
        );
        let mixed = Gear {
            weapon: Some(ItemShape::HideCap),
            head: Some(ItemShape::Hatchet),
            body: Some(ItemShape::WrappedBoots),
            legs: Some(ItemShape::PaddedCoat),
        };
        assert_eq!(
            shown(mixed),
            0,
            "an item in a slot it does not go in shows nothing"
        );
        assert_eq!(
            shown(Gear {
                weapon: Some(ItemShape::HealingHerb),
                ..Gear::NONE
            }),
            0
        );
        let both: Vec<&Piece> = humanoid.worn(&WITH_MAUL).collect();
        assert!(
            both.iter().all(|p| p.item != ItemShape::Hatchet),
            "one weapon at a time"
        );
        assert!(
            both.iter()
                .any(|p| p.item == ItemShape::Maul && p.carrier == Joint::RightHand)
        );
    }

    #[test]
    fn a_bigger_figure_is_the_mannequin_made_bigger_about_the_ground() {
        let base = Humanoid::mannequin();
        let size = 1.2;
        let big = Humanoid::new(Look {
            scale: size,
            ..Look::mannequin()
        });
        assert_eq!(big.parts.len(), base.parts.len());
        assert_eq!(big.pieces.len(), base.pieces.len());
        let pairs = base
            .parts
            .iter()
            .zip(&big.parts)
            .map(|(a, b)| (&a.mesh, &b.mesh, a.pivot, b.pivot));
        let pieces = base.pieces.iter().zip(&big.pieces);
        let meshes = pairs.chain(pieces.map(|(a, b)| (&a.mesh, &b.mesh, Vec3::ZERO, Vec3::ZERO)));
        for (number, (a, b, pivot_a, pivot_b)) in meshes.enumerate() {
            assert!(
                (pivot_a * size - pivot_b).length() < 1e-5,
                "mesh {number}'s pivot"
            );
            assert_eq!(a.indices, b.indices);
            for (u, v) in a.vertices.iter().zip(&b.vertices) {
                assert!(
                    (u.position() * size - v.position()).length() < 1e-5,
                    "mesh {number}"
                );
                assert_eq!(u.normal, v.normal);
                assert_eq!(u.uv, v.uv);
            }
        }
        let top = big
            .parts
            .iter()
            .filter_map(|p| p.mesh.bounds())
            .fold(0.0f32, |t, b| t.max(b.max.y));
        assert!(
            (top - MANNEQUIN_HEIGHT * size).abs() < 1e-3,
            "the head top is at {top}"
        );
    }

    #[test]
    fn the_cap_sits_on_the_head_with_its_brim_on_it_and_its_crown_over_it() {
        let humanoid = Humanoid::mannequin();
        let head = part(&humanoid, Joint::Head);
        let cap = piece_at(&humanoid, ItemShape::HideCap, Joint::Head);
        let brim = lowest(cap);
        assert!((1.60..=1.70).contains(&brim), "the brim is at {brim}");
        // Only the middle of the lining that closes the cap's underside is in the head.
        let buried: Vec<Vec3> = positions(cap).filter(|&p| inside(head, p)).collect();
        assert!(
            buried.len() <= 1 && buried.iter().all(|p| p.y < brim + 0.001),
            "the cap is in the head at {buried:?}"
        );
        for p in positions(cap).filter(|p| p.y < brim + 0.001 && !inside(head, *p)) {
            let gap = distance(head, p);
            assert!(gap < 0.03, "the brim at {p:?} is {gap} m from the head");
        }
        // The head's top is under the crown, and nothing of the head above the brim is outside it.
        let crown = cap.bounds().unwrap().max.y;
        let top = head.bounds().unwrap().max.y;
        assert!(
            (top + 0.005..=top + 0.06).contains(&crown),
            "the crown is at {crown}, the head's top at {top}"
        );
        for p in positions(head).filter(|p| p.y > brim + 0.01) {
            assert!(inside(cap, p), "the head comes through the cap at {p:?}");
        }
    }

    #[test]
    fn the_cap_crown_constant_is_where_the_items_own_mesh_has_its_crown() {
        let mesh = item_mesh(ItemShape::HideCap);
        let ring: Vec<Vec3> = positions(&mesh).filter(|p| p.y < 0.0005).collect();
        let bounds = Aabb::from_points(ring).expect("the cap has a lowest ring");
        let middle = 0.5 * (bounds.min.z + bounds.max.z);
        assert!(
            (middle - CAP_CROWN_Z).abs() < 1e-3,
            "the crown is at {middle}"
        );
    }

    #[test]
    fn the_coat_closes_round_the_body_and_the_body_stays_under_it() {
        let humanoid = Humanoid::mannequin();
        let item = ItemShape::PaddedCoat;
        let coat = pieces_of(&humanoid, item);
        // Where each piece must not be inside the body: its own part and the torso it closes on. A
        // sleeve is part-way inside the chest, as the arm is, so it is held to its arm.
        for piece in &coat {
            let against: &[Joint] = match piece.carrier {
                Joint::Chest | Joint::Pelvis => &[
                    Joint::Pelvis,
                    Joint::Chest,
                    Joint::Neck,
                    Joint::RightThigh,
                    Joint::LeftThigh,
                ],
                Joint::RightUpperArm => &[Joint::RightUpperArm],
                Joint::LeftUpperArm => &[Joint::LeftUpperArm],
                Joint::RightForearm => &[Joint::RightForearm],
                Joint::LeftForearm => &[Joint::LeftForearm],
                other => panic!("the coat has a piece on {other:?}"),
            };
            for p in positions(&piece.mesh) {
                for &joint in against {
                    assert!(
                        !inside(part(&humanoid, joint), p),
                        "{:?}: {p:?} is in {joint:?}",
                        piece.carrier
                    );
                }
                let gap = body_distance(&humanoid, p);
                assert!(
                    gap < 0.10,
                    "{:?}: {p:?} is {gap} m off the body",
                    piece.carrier
                );
            }
        }
        // The collar is round the neck, close to it.
        let chest = piece_at(&humanoid, item, Joint::Chest);
        let neck = part(&humanoid, Joint::Neck);
        for p in positions(chest).filter(|p| p.y > COLLAR[0].t + 0.01) {
            let gap = distance(neck, p);
            assert!(gap < 0.04, "the collar at {p:?} is {gap} m from the neck");
        }
        // The body does not come through: the torso and the thighs are under the coat (the shoulder
        // slope under its sleeves), the arms under the sleeves.
        let every_piece: Vec<&Mesh> = coat.iter().map(|p| &p.mesh).collect();
        let covered = |meshes: &[&Mesh], p: Vec3| meshes.iter().any(|m| inside(m, p));
        let mut checks = Vec::new();
        checks.extend(
            positions(part(&humanoid, Joint::Chest)).filter(|p| (1.05..=1.43).contains(&p.y)),
        );
        checks.extend(positions(part(&humanoid, Joint::Pelvis)).filter(|p| p.y >= 0.76));
        for thigh in [Joint::RightThigh, Joint::LeftThigh] {
            checks.extend(positions(part(&humanoid, thigh)).filter(|p| p.y >= 0.76));
        }
        for p in checks {
            assert!(
                covered(&every_piece, p),
                "the body comes through the coat at {p:?}"
            );
        }
        for (arm, forearm, hand) in [
            (Joint::RightUpperArm, Joint::RightForearm, Joint::RightHand),
            (Joint::LeftUpperArm, Joint::LeftForearm, Joint::LeftHand),
        ] {
            let sleeves = [
                piece_at(&humanoid, item, arm),
                piece_at(&humanoid, item, forearm),
            ];
            for p in positions(part(&humanoid, arm)) {
                assert!(
                    covered(&sleeves, p),
                    "the upper arm comes through its sleeve at {p:?}"
                );
            }
            // The forearm is bare from its last ring on, which is the wrist.
            let elbow = humanoid.parts[forearm.index()].pivot;
            let wrist = humanoid.parts[hand.index()].pivot;
            let length = (wrist - elbow).length();
            let axis = (wrist - elbow) / length;
            for p in positions(part(&humanoid, forearm)) {
                if (p - elbow).dot(axis) <= length {
                    assert!(
                        covered(&sleeves, p),
                        "the forearm comes through its sleeve at {p:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_boots_close_over_the_feet_and_the_shins_and_stand_on_the_ground() {
        let humanoid = Humanoid::mannequin();
        let item = ItemShape::WrappedBoots;
        let low = lowest(piece_at(&humanoid, item, Joint::RightFoot));
        assert!(low.abs() < 0.005, "the right sole is at {low}");
        assert_eq!(low, lowest(piece_at(&humanoid, item, Joint::LeftFoot)));
        for (foot, shin) in [
            (Joint::RightFoot, Joint::RightShin),
            (Joint::LeftFoot, Joint::LeftShin),
        ] {
            let boot = piece_at(&humanoid, item, foot);
            for p in positions(part(&humanoid, foot)) {
                assert!(
                    inside(boot, p),
                    "the bare {foot:?} comes through its boot at {p:?}"
                );
            }
            let shaft = piece_at(&humanoid, item, shin);
            let leg = part(&humanoid, shin);
            // Only the middle of the disc that closes the shaft's top is in the shin.
            let buried: Vec<Vec3> = positions(shaft).filter(|&p| inside(leg, p)).collect();
            assert!(
                buried.len() <= 1,
                "the {shin:?}'s boot shaft is in the shin at {buried:?}"
            );
            for p in positions(shaft) {
                assert!(
                    distance(leg, p) < 0.04,
                    "the {shin:?}'s boot shaft is off the shin at {p:?}"
                );
            }
            let top = shaft.bounds().unwrap().max.y;
            for p in positions(leg).filter(|p| (0.09..=top - 0.01).contains(&p.y)) {
                assert!(
                    inside(shaft, p),
                    "the {shin:?} comes through its boot at {p:?}"
                );
            }
        }
    }

    #[test]
    fn a_weapon_is_in_the_fist_and_its_head_is_clear_of_the_body() {
        let humanoid = Humanoid::mannequin();
        let hand = part(&humanoid, Joint::RightHand);
        assert!(inside(hand, grip()), "the grip is in the fist");
        let fit = hold();
        for item in [ItemShape::Hatchet, ItemShape::Maul] {
            let weapon = piece_at(&humanoid, item, Joint::RightHand);
            for p in positions(weapon) {
                if inside(hand, p) {
                    continue;
                }
                for part in Joint::ALL.into_iter().filter(|&j| j != Joint::RightHand) {
                    assert!(
                        !inside(&humanoid.parts[part.index()].mesh, p),
                        "{item:?}: {p:?} is in {part:?}"
                    );
                }
                if (p - fit.origin).dot(fit.axes[0]) > 0.05 {
                    let gap = body_distance(&humanoid, p);
                    assert!(
                        gap > 0.02,
                        "{item:?}'s head at {p:?} is {gap} m from the body"
                    );
                }
            }
            // The haft runs through the fist: some of the weapon is on each side of it.
            let along = fit.axes[1];
            let reach = |sign: f32| {
                positions(weapon)
                    .map(|p| sign * (p - fit.origin).dot(along))
                    .fold(f32::MIN, f32::max)
            };
            assert!(
                reach(1.0) > 0.1 && reach(-1.0) > 0.05,
                "{item:?} is held at its grip"
            );
        }
    }

    #[test]
    fn each_piece_is_near_the_part_that_carries_it() {
        let humanoid = Humanoid::mannequin();
        for piece in &humanoid.pieces {
            let carrier = grown(&humanoid.parts[piece.carrier.index()].mesh, 0.05);
            let own = piece.mesh.bounds().unwrap();
            assert!(
                carrier.min.cmple(own.max).all() && own.min.cmple(carrier.max).all(),
                "{:?} on {:?} is away from it",
                piece.item,
                piece.carrier
            );
        }
    }
}
