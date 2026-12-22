//! The creatures: a [`Rig`] is a list of parts (a mesh, a pivot and a parent), and its pose is a
//! function of what the creature is doing ([`Act`]), how far through that it is and the time, so
//! there are no keyframe files: sways, windups, strikes and staggers are curves.
//!
//! **The frame.** As every builder of the art: the origin on the ground, y up, the front toward -z,
//! so a yaw of 0 faces north. A part's mesh is made in the creature's rest pose and never moves;
//! [`Rig::pose`] gives one model matrix per part, in the same frame, and the renderer draws part
//! `i` with `placement * pose[i]`, `placement` being the turn to the creature's yaw and the move
//! to its place (`Mesh::rotate_yaw` and `translate` do the same to a mesh). A matrix is
//! `parent * T(pivot) * R * T(-pivot)`: the part turns about its pivot, which is a point of the
//! rest pose, inside what its parent carries.
//!
//! **The Mawworm** ([`Rig::mawworm`]): a pale worm rooted in a burrow, standing upright in its
//! rest pose, a column of six ringed segments with a head on top whose lip is a funnel of teeth.
//! Part 0 is the mound of earth round the burrow; parts 1 to 7 are the chain, each carried by the
//! one before and turning about the foot of its own. Asleep, the chain is lowered out of sight and
//! only the mound shows, a low heap of earth; rising lifts the chain up through it, and the
//! pitches of the joints curl it toward -z, so the idle worm leans its head forward at the player.
//! Its curves (all exactly rounded: `+ - * /`, `floor` and [`sin_cos`], so a pose is the same on
//! every machine):
//!
//! | Act | What it does | Ends at |
//! | --- | --- | --- |
//! | `Sleep` | the chain is lowered out of sight under the mound | the start of `Rise` |
//! | `Rise` | the chain comes up straight and curls to its idle curve, the mound settles | `Idle` |
//! | `Idle` | the curve sways side to side and breathes with the time | |
//! | `Windup` | it rears up and back, head cocked, and trembles | the start of `Strike` |
//! | `Strike` | it drops forward, the head to the ground 3 m out | the start of `Recover` |
//! | `Recover` | the head stays in the ground, then the worm lifts back | `Idle` |
//! | `Flinch` | a quick recoil from the idle curve that eases back | `Idle` |
//! | `Sink` | `Rise` backwards | `Sleep` |
//! | `Die` | it falls to its side and sinks, the mound with it | fully under the ground, the mound too |
//!
//! At each boundary the two curves meet exactly (a test checks it for every pair), given the same
//! `time`: the sway and the tremble depend on it, so the caller passes one clock to every call.
//!
//! **The jolt.** A creature that took a blow is pushed back by it ([`Jolt`]): the `Flinch` act's
//! recoil (its joint angles and its duck) scaled by the blow's strength and played on the flinch's
//! own fast-out slow-back curve, so a jolt of strength 1 at its peak is the flinch's peak. It is
//! added to the pose of every act but `Flinch` and `Die`, which move on their own, and `Sleep`,
//! whose mound has nothing to push; the mound never moves with it. [`Rig::pose`] is the pose with
//! no jolt and [`Rig::pose_with_jolt`] the pose with one, which is the act's own at both ends of
//! the jolt.
//!
//! Pure: only exactly rounded float operations and the trigonometry of [`super::trig`], so the
//! same arguments always give the same bytes.

use std::f32::consts::TAU;

use glam::{Mat4, Vec2, Vec3, Vec4};

use super::mesh::{Materials, Mesh};
use super::paint::smoothstep;
use super::shapes::{Dice, Dome, Light, Paint, Shaper, ring};
use super::textures::TextureId;
use super::trig::sin_cos;

/// What a creature is doing. The art's own list: the game's phases map onto it in the renderer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Act {
    Sleep,
    Rise,
    Idle,
    Windup,
    Strike,
    Recover,
    Flinch,
    Sink,
    Die,
}

impl Act {
    /// Every act, in the order of the table of the module.
    pub const ALL: [Act; 9] = [
        Act::Sleep,
        Act::Rise,
        Act::Idle,
        Act::Windup,
        Act::Strike,
        Act::Recover,
        Act::Flinch,
        Act::Sink,
        Act::Die,
    ];

    /// Whether a blow jolts a creature doing this act: not in a flinch or a death, which move on
    /// their own, and not asleep, when only the mound shows.
    fn takes_a_jolt(self) -> bool {
        !matches!(self, Act::Sleep | Act::Flinch | Act::Die)
    }
}

/// A blow that pushes a creature back, for [`Rig::pose_with_jolt`]: the `Flinch` act's recoil
/// scaled by the strength, on the flinch's fast-out slow-back curve.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Jolt {
    /// How far through the jolt the creature is, from 0 at the blow to 1 when it has settled. The
    /// push is 0 at both ends and greatest a fifth of the way in.
    pub progress: f32,
    /// How hard the blow was, from 0 (no push) to 1 (the whole of the flinch's recoil).
    pub strength: f32,
}

impl Jolt {
    /// No blow: nothing is added to the pose.
    pub const NONE: Jolt = Jolt {
        progress: 0.0,
        strength: 0.0,
    };
}

/// One part of a rig: its mesh in the rest pose, the point of the rest pose it turns about, and
/// the part that carries it (an index lower than its own), or `None` for a root.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub mesh: Mesh,
    pub pivot: Vec3,
    pub parent: Option<usize>,
}

/// A creature: its parts.
#[derive(Clone, Debug, PartialEq)]
pub struct Rig {
    pub parts: Vec<Part>,
}

/// The most triangles of the Mawworm, all its parts together.
pub const MAWWORM_BUDGET: usize = 600;
/// How tall the idle Mawworm stands, from the ground to the top of its head, in metres.
pub const MAWWORM_HEIGHT: f32 = 2.5;
/// How far from its burrow's middle the Mawworm's strike reaches, in metres: the gameplay's reach.
pub const MAWWORM_REACH: f32 = 3.0;
/// How wide the Mawworm's body is where its strike lands, in metres: the gameplay's strike width.
pub const MAWWORM_WIDTH: f32 = 0.8;

/// The ringed segments of the worm's body, and the joints of its chain (they and the head).
const SEGMENTS: usize = 6;
const JOINTS: usize = SEGMENTS + 1;
/// How long a segment is, in metres: the distance between two joints.
const SEGMENT: f32 = 0.46;
/// How far a segment reaches back into the one before it, so that a bend leaves no gap.
const OVERLAP: f32 = 0.14;
/// How wide each segment is at its widest, in metres (radius).
const BULGE: [f32; SEGMENTS] = [0.40, 0.39, 0.375, 0.355, 0.335, 0.315];
/// How much narrower the worm is at a joint than the segment's widest ring.
const NECK: f32 = 0.88;
/// Sides of a segment's rings and of the head's.
const BODY_SIDES: usize = 8;
const HEAD_SIDES: usize = 10;
/// The head's profile: height above its joint and radius, from the neck up the outside to the lip.
const HEAD_OUTSIDE: [(f32, f32); 5] = [
    (0.0, 0.277),
    (0.14, 0.33),
    (0.30, 0.37),
    (0.43, 0.36),
    (0.51, 0.335),
];
/// The lip's top and the throat inside it, dark, from the lip down.
const HEAD_THROAT: [(f32, f32); 3] = [(0.535, 0.28), (0.46, 0.2), (0.30, 0.1)];
/// How far the sleeping worm is lowered, which hides its head (3.3 m up) under the mound.
const SLEEP_DROP: f32 = 3.7;
/// How far the mound settles when the worm is up.
const MOUND_SETTLE: f32 = 0.2;
/// How far the dying worm sinks: a worm lying on its side is under the ground by then.
const DIE_DROP: f32 = 1.6;
/// How far the mound is lowered when the dying worm has sunk: the mound's top (`MOUND_HEIGHT`) and a
/// margin for the lumps and the dirt on it are then under the ground, so the mound does not
/// vanish in one frame when the monster is gone.
const MOUND_BURIED: f32 = 0.55;
/// How far a flinching worm ducks at the most.
const FLINCH_DROP: f32 = 0.12;

/// The mound's radius and height at its middle, and how far its skirt reaches below the ground.
const MOUND_RADIUS: f32 = 0.8;
const MOUND_HEIGHT: f32 = 0.42;
const MOUND_SINK: f32 = 0.5;

/// The worm's joint angles for each stance, in degrees of forward pitch (toward -z), joint by
/// joint from the burrow up to the head.
const IDLE: [f32; JOINTS] = [6.0, 4.0, 6.0, 12.0, 20.0, 26.0, 22.0];
const WINDUP: [f32; JOINTS] = [-16.0, -8.0, -6.0, 0.0, 14.0, 30.0, 38.0];
const STRUCK: [f32; JOINTS] = [72.0, 2.0, 2.0, 4.0, 8.0, 10.0, 16.0];
const RECOIL: [f32; JOINTS] = [-8.0, -8.0, -10.0, -12.0, -14.0, -16.0, -12.0];
const DEAD: [f32; JOINTS] = [20.0, 4.0, 4.0, 4.0, 4.0, 4.0, 4.0];
/// The base joint's roll, to the right, in degrees, with which a dying worm lies on its side.
const DEAD_ROLL: f32 = 84.0;
/// How far each joint rolls from side to side as the worm sways, in radians, how far its pitch
/// breathes, and how fast the sway goes, in turns a second.
const SWAY_ROLL: [f32; JOINTS] = [0.01, 0.02, 0.03, 0.045, 0.06, 0.07, 0.05];
const SWAY_PITCH: f32 = 0.012;
pub(crate) const SWAY_RATE: f32 = 0.35;
/// How far each joint rolls as the windup trembles, in radians, and how fast, in turns a second.
const TREMBLE_ROLL: f32 = 0.03;
const TREMBLE_RATE: f32 = 7.0;
/// How much of the recovery the head stays in the ground.
const RECOVER_HOLD: f32 = 0.7;
/// How many metres one repeat of the skin covers.
pub(super) const SKIN_METRES: f32 = 0.5;

fn to_radians(degrees: [f32; JOINTS]) -> [f32; JOINTS] {
    degrees.map(f32::to_radians)
}

/// The angle, in radians, of a clock of `rate` turns a second at `time`.
pub(super) fn clock(time: f32, rate: f32) -> f32 {
    (time * rate).rem_euclid(1.0) * TAU
}

/// A smooth ramp from 0 to 1 over `0..=1`, flat at both ends.
pub(super) fn ease(t: f32) -> f32 {
    smoothstep(0.0, 1.0, t)
}

/// Fast out, slow back: 0 at both ends of `0..=1` and 1 a fifth of the way in. The flinch's recoil
/// and a blow's jolt both follow it.
pub(super) fn bump(p: f32) -> f32 {
    if p < 0.2 {
        ease(p / 0.2)
    } else {
        1.0 - ease((p - 0.2) / 0.8)
    }
}

fn lerp_all(a: [f32; JOINTS], b: [f32; JOINTS], t: f32) -> [f32; JOINTS] {
    std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t)
}

fn add(a: [f32; JOINTS], b: [f32; JOINTS]) -> [f32; JOINTS] {
    std::array::from_fn(|k| a[k] + b[k])
}

/// Where each joint of the worm is turned, and how far its chain and its mound are lowered: what
/// every act is in the end.
struct Stance {
    /// Forward pitch of each joint, in radians.
    pitch: [f32; JOINTS],
    /// Roll of each joint to the right, in radians.
    roll: [f32; JOINTS],
    /// How far the whole chain is lowered, in metres.
    drop: f32,
    /// How far the mound is lowered, in metres.
    mound: f32,
}

impl Stance {
    /// The curve `base` (degrees of pitch) at `time`, swaying for `sway` of its size (0 to 1) and
    /// trembling for `tremble` of its.
    fn of(base: [f32; JOINTS], time: f32, sway: f32, tremble: f32) -> Stance {
        let mut pitch = to_radians(base);
        let mut roll = [0.0; JOINTS];
        for k in 0..JOINTS {
            let lag = k as f32 * 0.55;
            let (side, _) = sin_cos(clock(time, SWAY_RATE) - lag);
            let (_, breath) = sin_cos(2.0 * clock(time, SWAY_RATE) - lag);
            let (shake, _) = sin_cos(clock(time, TREMBLE_RATE) + k as f32 * 2.1);
            roll[k] = sway * SWAY_ROLL[k] * side + tremble * TREMBLE_ROLL * shake;
            pitch[k] += sway * SWAY_PITCH * breath;
        }
        Stance {
            pitch,
            roll,
            drop: 0.0,
            mound: MOUND_SETTLE,
        }
    }

    /// The worm `progress` of the way up out of its burrow (0: asleep, 1: idle).
    fn risen(progress: f32, time: f32) -> Stance {
        let e = ease(progress);
        let mut stance = Stance::of(lerp_all([0.0; JOINTS], IDLE, e), time, e, 0.0);
        stance.drop = SLEEP_DROP * (1.0 - e);
        stance.mound = MOUND_SETTLE * e;
        stance
    }

    /// The stance pushed back by a blow: the flinch's recoil and duck ([`RECOIL`] and
    /// [`FLINCH_DROP`]) times the jolt's strength and the curve of its progress, added on.
    fn jolted(mut self, jolt: Jolt) -> Stance {
        let push = jolt.strength.clamp(0.0, 1.0) * bump(jolt.progress);
        for (pitch, recoil) in self.pitch.iter_mut().zip(RECOIL) {
            *pitch += recoil.to_radians() * push;
        }
        self.drop += FLINCH_DROP * push;
        self
    }
}

/// The stance of an act at `progress` (0 to 1) and `time`.
fn stance(act: Act, progress: f32, time: f32) -> Stance {
    let p = progress.clamp(0.0, 1.0);
    match act {
        Act::Sleep => Stance::risen(0.0, time),
        Act::Rise => Stance::risen(p, time),
        Act::Sink => Stance::risen(1.0 - p, time),
        Act::Idle => Stance::of(IDLE, time, 1.0, 0.0),
        Act::Windup => {
            let e = ease(p);
            Stance::of(lerp_all(IDLE, WINDUP, e), time, 1.0 - e, e)
        }
        // Gravity: it speeds up all the way down, and the tremble dies out as it goes.
        Act::Strike => Stance::of(lerp_all(WINDUP, STRUCK, p * p), time, 0.0, 1.0 - p),
        Act::Recover => {
            let lift = ease(((p - RECOVER_HOLD) / (1.0 - RECOVER_HOLD)).clamp(0.0, 1.0));
            Stance::of(lerp_all(STRUCK, IDLE, lift), time, lift, 0.0)
        }
        Act::Flinch => {
            let bump = bump(p);
            let mut stance = Stance::of(lerp_all(IDLE, add(IDLE, RECOIL), bump), time, 1.0, 0.0);
            stance.drop = FLINCH_DROP * bump;
            stance
        }
        Act::Die => {
            let fall = ease((p / 0.5).min(1.0));
            let sink = ease(((p - 0.4) / 0.6).clamp(0.0, 1.0));
            let mut stance = Stance::of(lerp_all(IDLE, DEAD, fall), time, 1.0 - fall, 0.0);
            stance.roll[0] += DEAD_ROLL.to_radians() * fall;
            stance.drop = DIE_DROP * sink;
            stance.mound = MOUND_SETTLE + (MOUND_BURIED - MOUND_SETTLE) * sink;
            stance
        }
    }
}

/// A turn about the x axis that tips +y toward -z (forward) by `angle` radians.
pub(super) fn pitch_matrix(angle: f32) -> Mat4 {
    let (s, c) = sin_cos(angle);
    Mat4::from_cols(
        Vec4::X,
        Vec4::new(0.0, c, -s, 0.0),
        Vec4::new(0.0, s, c, 0.0),
        Vec4::W,
    )
}

/// A turn about the y axis that takes -z (the front) toward +x (the right) by `angle` radians.
pub(super) fn yaw_matrix(angle: f32) -> Mat4 {
    let (s, c) = sin_cos(angle);
    Mat4::from_cols(
        Vec4::new(c, 0.0, s, 0.0),
        Vec4::Y,
        Vec4::new(-s, 0.0, c, 0.0),
        Vec4::W,
    )
}

/// A turn about the z axis that tips +y toward +x (to the right of a creature facing -z).
pub(super) fn roll_matrix(angle: f32) -> Mat4 {
    let (s, c) = sin_cos(angle);
    Mat4::from_cols(
        Vec4::new(c, -s, 0.0, 0.0),
        Vec4::new(s, c, 0.0, 0.0),
        Vec4::Z,
        Vec4::W,
    )
}

impl Rig {
    /// The Mawworm, in its rest pose: standing, its mouth up. At most [`MAWWORM_BUDGET`]
    /// triangles in all.
    pub fn mawworm() -> Rig {
        let mut dice = Dice::new(0x6d61_7777);
        let mut parts = Vec::with_capacity(1 + JOINTS);
        parts.push(Part {
            mesh: mound(&mut dice),
            pivot: Vec3::ZERO,
            parent: None,
        });

        // The worm's own light: dark where it leaves the ground, so it comes out of a burrow.
        let light = Light::new(0x776f_726d, 0.0, 0.9);
        let skin = Paint::of(TextureId::PaleSkin).dimmed(0.55);
        for k in 0..SEGMENTS {
            let mut shaper = Shaper::new(light);
            let joint = NECK * BULGE[k];
            let next = if k + 1 < SEGMENTS {
                NECK * BULGE[k + 1]
            } else {
                HEAD_OUTSIDE[0].1
            };
            // Every other ring is a shade darker, so the segments read as rings.
            let paint = skin.dimmed(if k % 2 == 0 { 1.0 } else { 0.9 });
            let rows = [
                (-OVERLAP, 0.93 * joint),
                (0.0, joint),
                (0.5 * SEGMENT, BULGE[k]),
                (SEGMENT, next),
            ];
            loft(&mut shaper, paint, k as f32 * SEGMENT, &rows, BODY_SIDES);
            parts.push(chain_part(k, shaper.finish().opaque));
        }

        let mut shaper = Shaper::new(light);
        head(&mut shaper);
        parts.push(chain_part(SEGMENTS, shaper.finish().opaque));
        Rig { parts }
    }

    /// How many triangles all the parts hold.
    pub fn triangle_count(&self) -> usize {
        self.parts.iter().map(|p| p.mesh.triangle_count()).sum()
    }

    /// One model matrix per part for the worm doing `act`, `progress` (0 to 1) of the way through
    /// it, at `time` seconds on the caller's one clock: the part's rest mesh moved to where it is
    /// in the pose. `progress` does not matter to `Sleep` and `Idle`; `time` matters to the acts
    /// that sway or tremble and to none of the others at their ends. The worm has taken no blow:
    /// [`Rig::pose_with_jolt`] pushes it back by one.
    pub fn pose(&self, act: Act, progress: f32, time: f32) -> Vec<Mat4> {
        self.pose_with_jolt(act, progress, time, Jolt::NONE)
    }

    /// The pose of [`Rig::pose`] with the push of a blow on top of it (see [`Jolt`]), for every act
    /// but `Sleep`, `Flinch` and `Die`: the mound stays where the act puts it, and only the chain
    /// is pushed back and ducks.
    pub fn pose_with_jolt(&self, act: Act, progress: f32, time: f32, jolt: Jolt) -> Vec<Mat4> {
        let mut stance = stance(act, progress, time);
        if act.takes_a_jolt() {
            stance = stance.jolted(jolt);
        }
        let mut matrices: Vec<Mat4> = Vec::with_capacity(self.parts.len());
        matrices.push(Mat4::from_translation(Vec3::new(0.0, -stance.mound, 0.0)));
        for (index, part) in self.parts.iter().enumerate().skip(1) {
            let carried = match part.parent {
                Some(parent) => matrices[parent],
                None => Mat4::from_translation(Vec3::new(0.0, -stance.drop, 0.0)),
            };
            let turn = pitch_matrix(stance.pitch[index - 1]) * roll_matrix(stance.roll[index - 1]);
            let about =
                Mat4::from_translation(part.pivot) * turn * Mat4::from_translation(-part.pivot);
            matrices.push(carried * about);
        }
        matrices
    }
}

/// The part of joint `joint` of the chain, turning about the foot of its own segment and carried
/// by the part before it (the first by none: it is the chain's root, which the pose lowers).
fn chain_part(joint: usize, mesh: Mesh) -> Part {
    Part {
        mesh,
        pivot: Vec3::new(0.0, joint as f32 * SEGMENT, 0.0),
        // Part 0 is the mound, so the chain's part `joint` is part `joint + 1` and its carrier is
        // part `joint`.
        parent: if joint == 0 { None } else { Some(joint) },
    }
}

/// A surface of revolution round the vertical axis, closed round, from `rows` of height above
/// `foot` and radius, bottom up; one skin repeat is [`SKIN_METRES`].
fn loft(shaper: &mut Shaper, paint: Paint, foot: f32, rows: &[(f32, f32)], sides: usize) {
    let rings: Vec<Vec<Vec3>> = rows
        .iter()
        .map(|&(y, radius)| ring(Vec3::new(0.0, foot + y, 0.0), sides, |_| radius))
        .collect();
    let mut along = vec![0.0f32; rows.len()];
    for k in 1..rows.len() {
        let step = Vec2::new(rows[k].0 - rows[k - 1].0, rows[k].1 - rows[k - 1].1);
        along[k] = along[k - 1] + step.length();
    }
    let widest = rows.iter().fold(0.0f32, |most, &(_, r)| most.max(r));
    let repeats = (TAU * widest / SKIN_METRES).round().max(1.0);
    shaper.surface(paint, &rings, true, |r, c| {
        Vec2::new(c as f32 / sides as f32 * repeats, along[r] / SKIN_METRES)
    });
}

/// The head, on the last joint: a bulb whose lip folds into a dark throat, and two rings of teeth
/// pointing in and up.
fn head(shaper: &mut Shaper) {
    let foot = SEGMENTS as f32 * SEGMENT;
    let (skin, flesh, tooth) = (
        Paint::of(TextureId::PaleSkin).dimmed(0.55),
        Paint::of(TextureId::Fungus).dimmed(0.7),
        Paint::of(TextureId::PaleSkin).dimmed(1.5),
    );
    let mut outside = vec![(-OVERLAP, 0.93 * HEAD_OUTSIDE[0].1)];
    outside.extend(HEAD_OUTSIDE);
    outside.push(HEAD_THROAT[0]);
    loft(shaper, skin, foot, &outside, HEAD_SIDES);
    loft(shaper, flesh, foot, &HEAD_THROAT, HEAD_SIDES);
    let (bottom_y, bottom_r) = HEAD_THROAT[HEAD_THROAT.len() - 1];
    let bottom = ring(Vec3::new(0.0, foot + bottom_y, 0.0), HEAD_SIDES, |_| {
        bottom_r
    });
    shaper.cap(flesh, &bottom, Vec3::Y, SKIN_METRES);

    // Ten teeth round the lip, five deeper down.
    for k in 0..10 {
        let angle = TAU * (k as f32 + 0.5) / 10.0;
        fang(
            shaper,
            tooth,
            angle,
            (0.205, foot + 0.465),
            (0.045, 0.17, 0.09),
        );
    }
    for k in 0..5 {
        let angle = TAU * (k as f32 + 0.25) / 5.0;
        fang(
            shaper,
            tooth,
            angle,
            (0.105, foot + 0.305),
            (0.04, 0.14, 0.05),
        );
    }
}

/// A tooth at `angle` round the axis: a tetrahedron whose base sits in the wall at `(radius, y)`,
/// whose point rises and leans toward the axis by the last two of `size`, `(half width, up,
/// lean)`. Only its three outer faces are made.
fn fang(shaper: &mut Shaper, paint: Paint, angle: f32, at: (f32, f32), size: (f32, f32, f32)) {
    let (sin, cos) = sin_cos(angle);
    let (out, along) = (Vec3::new(cos, 0.0, sin), Vec3::new(-sin, 0.0, cos));
    let (radius, y) = at;
    let (half, up, lean) = size;
    let spot = |r: f32, side: f32, height: f32| out * r + along * side + Vec3::Y * height;
    let base = [
        spot(radius, -half, y),
        spot(radius, half, y),
        // Back in the wall, so the tooth has no gap behind it.
        spot(radius + 0.05, 0.0, y - 0.05),
    ];
    let point = spot(radius - lean, 0.0, y + up);
    let middle = (base[0] + base[1] + base[2] + point) * 0.25;
    for (a, b) in [(0, 1), (1, 2), (2, 0)] {
        let mut corners = [base[a], base[b], point];
        let mut normal = (corners[1] - corners[0]).cross(corners[2] - corners[0]);
        if normal.dot(corners[0] - middle) < 0.0 {
            corners.swap(1, 2);
            normal = -normal;
        }
        let normal = normal.normalize();
        let ids = corners
            .map(|p| shaper.vertex(paint, p, normal, Vec2::new(p.x + p.z, -p.y) / SKIN_METRES));
        shaper.triangle(paint, ids[0], ids[1], ids[2]);
    }
}

/// The heap of earth round the burrow: a lumpy dome, its skirt in the ground.
fn mound(dice: &mut Dice) -> Mesh {
    let mut shaper = Shaper::new(Light::new(0x6d6f_756e, 0.0, 0.5));
    let dome = Dome::new(4);
    let points: Vec<Vec3> = dome
        .dirs
        .iter()
        .map(|&d| {
            // The lumps pull the outline in, so the heap never leaves its circle.
            let lump = 1.0 - 0.18 * dice.unit();
            Vec3::new(
                d.x * MOUND_RADIUS * lump,
                d.y * MOUND_HEIGHT * (1.0 - 0.12 * dice.unit()),
                d.z * MOUND_RADIUS * lump,
            )
        })
        .collect();
    let ground = TextureId::RavineGround.layer() as u8;
    let dirt = TextureId::RedDirt.layer() as u8;
    shaper.shell(&dome, &points, MOUND_SINK, 1.5, |normal| {
        let weight = (smoothstep(0.3, 0.9, normal.y) * 0.25 * 255.0).round() as u8;
        Paint {
            materials: Materials {
                layers: [ground, dirt, ground, ground],
                weights: [255 - weight, weight, 0, 0],
            },
            colour: Vec3::ONE,
        }
    });
    shaper.finish().opaque
}

#[cfg(test)]
mod tests {
    use super::super::shapes::assert_faces_outward;
    use super::*;

    /// Every vertex of the worm's chain (not the mound) in a pose.
    fn chain_points(rig: &Rig, pose: &[Mat4]) -> Vec<Vec3> {
        let mut points = Vec::new();
        for (part, matrix) in rig.parts.iter().zip(pose).skip(1) {
            points.extend(
                part.mesh
                    .vertices
                    .iter()
                    .map(|v| matrix.transform_point3(v.position())),
            );
        }
        points
    }

    /// The middle of the mouth's opening (0.5 m above the head's joint in the rest pose) in a pose.
    fn mouth_at(pose: &[Mat4]) -> Vec3 {
        let head = SEGMENTS + 1;
        pose[head].transform_point3(Vec3::new(0.0, SEGMENTS as f32 * SEGMENT + 0.5, 0.0))
    }

    fn mound_points(rig: &Rig, pose: &[Mat4]) -> Vec<Vec3> {
        rig.parts[0]
            .mesh
            .vertices
            .iter()
            .map(|v| pose[0].transform_point3(v.position()))
            .collect()
    }

    fn top(points: &[Vec3]) -> f32 {
        points.iter().map(|p| p.y).fold(f32::MIN, f32::max)
    }

    fn assert_same(a: &[Mat4], b: &[Mat4], what: &str) {
        for (k, (x, y)) in a.iter().zip(b).enumerate() {
            let worst = x
                .to_cols_array()
                .iter()
                .zip(y.to_cols_array())
                .fold(0.0f32, |most, (p, q)| most.max((p - q).abs()));
            assert!(worst < 1e-4, "{what}: part {k} differs by {worst}");
        }
    }

    fn bytes(rig: &Rig) -> Vec<u8> {
        let mut all = Vec::new();
        for part in &rig.parts {
            all.extend_from_slice(part.mesh.vertex_bytes());
            all.extend_from_slice(part.mesh.index_bytes());
            for c in part.pivot.to_array() {
                all.extend_from_slice(&c.to_le_bytes());
            }
        }
        all
    }

    #[test]
    fn the_mawworm_is_the_same_twice() {
        let (a, b) = (Rig::mawworm(), Rig::mawworm());
        assert_eq!(a, b);
        assert_eq!(bytes(&a), bytes(&b));
    }

    #[test]
    fn every_part_is_valid_faces_outward_and_is_a_pale_worm_in_earth_within_its_budget() {
        let rig = Rig::mawworm();
        assert_eq!(rig.parts.len(), 1 + JOINTS);
        for (k, part) in rig.parts.iter().enumerate() {
            assert!(!part.mesh.is_empty(), "part {k} has a body");
            assert_eq!(part.mesh.validate(), Ok(()), "part {k}");
            assert_faces_outward(&part.mesh);
            assert!(part.parent.is_none_or(|parent| parent < k), "part {k}");
            for v in &part.mesh.vertices {
                assert!(
                    v.tint.iter().all(|c| (0.0..=1.6).contains(c)),
                    "part {k}: a tint of {:?}",
                    v.tint
                );
            }
            for t in part.mesh.indices.as_chunks::<3>().0 {
                let layers = part.mesh.vertices[t[0] as usize].layers;
                assert!(
                    t.iter()
                        .all(|&i| part.mesh.vertices[i as usize].layers == layers),
                    "part {k}: a triangle mixes layers"
                );
            }
        }
        assert!(
            rig.triangle_count() <= MAWWORM_BUDGET,
            "{} of {MAWWORM_BUDGET}",
            rig.triangle_count()
        );
        let used = |part: usize, texture: TextureId| {
            rig.parts[part]
                .mesh
                .vertices
                .iter()
                .any(|v| u32::from(v.layers[0]) == texture.layer())
        };
        assert!(used(0, TextureId::RavineGround), "the mound is earth");
        assert!(used(1, TextureId::PaleSkin), "the body is pale skin");
        assert!(used(SEGMENTS + 1, TextureId::Fungus), "the throat is flesh");
        // Ten teeth point up past the lip, three vertices at the point of each.
        let foot = SEGMENTS as f32 * SEGMENT;
        let pointing = rig.parts[SEGMENTS + 1]
            .mesh
            .vertices
            .iter()
            .filter(|v| v.position[1] > foot + HEAD_THROAT[0].0 + 0.05)
            .count();
        assert!(pointing >= 30, "the head has teeth: {pointing}");
    }

    #[test]
    fn every_pose_is_finite_and_has_a_matrix_for_each_part() {
        let rig = Rig::mawworm();
        for act in Act::ALL {
            for step in 0..=20 {
                for time in [0.0, 0.37, 5.0, 123.456, -2.5] {
                    let pose = rig.pose(act, step as f32 / 20.0, time);
                    assert_eq!(pose.len(), rig.parts.len());
                    for m in &pose {
                        assert!(
                            m.to_cols_array().iter().all(|c| c.is_finite()),
                            "{act:?} {step} {time}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn the_curves_meet_at_every_boundary() {
        let rig = Rig::mawworm();
        for time in [0.0, 0.4, 1.7, 9.99, 250.0] {
            let at = |act, progress| rig.pose(act, progress, time);
            let idle = at(Act::Idle, 0.0);
            let pairs = [
                (
                    "sleep is the start of rise",
                    at(Act::Sleep, 0.0),
                    at(Act::Rise, 0.0),
                ),
                ("rise ends at idle", at(Act::Rise, 1.0), idle.clone()),
                ("idle begins the windup", idle.clone(), at(Act::Windup, 0.0)),
                (
                    "windup ends at the strike",
                    at(Act::Windup, 1.0),
                    at(Act::Strike, 0.0),
                ),
                (
                    "strike ends at the recovery",
                    at(Act::Strike, 1.0),
                    at(Act::Recover, 0.0),
                ),
                ("recovery ends at idle", at(Act::Recover, 1.0), idle.clone()),
                (
                    "a flinch begins at idle",
                    at(Act::Flinch, 0.0),
                    idle.clone(),
                ),
                ("a flinch ends at idle", at(Act::Flinch, 1.0), idle.clone()),
                ("sinking begins at idle", at(Act::Sink, 0.0), idle.clone()),
                (
                    "sinking ends asleep",
                    at(Act::Sink, 1.0),
                    at(Act::Sleep, 0.5),
                ),
                ("death begins at idle", at(Act::Die, 0.0), idle),
            ];
            for (what, a, b) in pairs {
                assert_same(&a, &b, &format!("{what}, time {time}"));
            }
        }
    }

    #[test]
    fn a_sleeping_worm_is_a_low_mound_and_the_chain_is_out_of_sight() {
        let rig = Rig::mawworm();
        let pose = rig.pose(Act::Sleep, 0.0, 3.0);
        let mound = top(&mound_points(&rig, &pose));
        assert!((0.3..=0.5).contains(&mound), "the mound is {mound} m high");
        assert!(
            top(&chain_points(&rig, &pose)) < -0.1,
            "the chain is under the ground"
        );
        // Asleep it has no clock.
        assert_same(&pose, &rig.pose(Act::Sleep, 0.7, 40.0), "sleep");
    }

    #[test]
    fn a_risen_worm_stands_as_tall_as_it_says_and_leans_its_head_at_the_player() {
        let rig = Rig::mawworm();
        let pose = rig.pose(Act::Rise, 1.0, 2.0);
        let height = top(&chain_points(&rig, &pose));
        assert!(
            (height - MAWWORM_HEIGHT).abs() < 0.15,
            "{height} m against {MAWWORM_HEIGHT}"
        );
        let mouth = mouth_at(&pose);
        assert!(mouth.z < -0.7, "the mouth is forward: {mouth}");
        assert!(mouth.y > 1.2 && mouth.y < MAWWORM_HEIGHT, "{mouth}");
        // Half way up it is part way.
        let half = top(&chain_points(&rig, &rig.pose(Act::Rise, 0.5, 2.0)));
        assert!(half > 0.3 && half < height - 0.3, "{half}");
        // The mound has settled round it.
        assert!(top(&mound_points(&rig, &pose)) < 0.3);
    }

    #[test]
    fn idle_sways_with_the_time() {
        let rig = Rig::mawworm();
        let mouth = |time| mouth_at(&rig.pose(Act::Idle, 0.0, time));
        let sides: Vec<f32> = (0..30).map(|k| mouth(k as f32 * 0.1).x).collect();
        let (low, high) = sides
            .iter()
            .fold((f32::MAX, f32::MIN), |(l, h), &x| (l.min(x), h.max(x)));
        assert!(high - low > 0.15, "the head sways {} m", high - low);
        assert!(high - low < 0.8, "and not more than {} m", high - low);
    }

    #[test]
    fn the_windup_rears_up_and_back_and_the_strike_drops_forward_to_the_reach() {
        let rig = Rig::mawworm();
        let idle = rig.pose(Act::Idle, 0.0, 1.0);
        let wound = rig.pose(Act::Windup, 1.0, 1.0);
        assert!(
            top(&chain_points(&rig, &wound)) > top(&chain_points(&rig, &idle)) + 0.4,
            "it rears up"
        );
        assert!(mouth_at(&wound).y > mouth_at(&idle).y, "the head is higher");

        let struck = rig.pose(Act::Strike, 1.0, 1.0);
        let reach = chain_points(&rig, &struck)
            .iter()
            .map(|p| -p.z)
            .fold(f32::MIN, f32::max);
        assert!(
            (MAWWORM_REACH - 0.5..=MAWWORM_REACH + 0.5).contains(&reach),
            "the strike reaches {reach} m"
        );
        let mouth = mouth_at(&struck);
        assert!(mouth.y < 0.35, "the head is in the ground: {mouth}");
        assert!(mouth.z < -2.4, "{mouth}");
        // The strike only goes forward.
        let mut last = f32::MAX;
        for k in 0..=20 {
            let z = mouth_at(&rig.pose(Act::Strike, k as f32 / 20.0, 1.0)).z;
            assert!(z <= last + 1e-3, "step {k}: {z} after {last}");
            last = z;
        }
        // The landed worm lies in a straight strip as wide as the gameplay's strike, along where
        // it faces: what its strike hurts is what it lands on.
        let widest = chain_points(&rig, &struck)
            .iter()
            .map(|p| p.x.abs())
            .fold(0.0, f32::max);
        assert!(
            (2.0 * widest - MAWWORM_WIDTH).abs() < 0.05,
            "the landed worm is {} m wide",
            2.0 * widest
        );
        // The head reaches the ground only at the end of the strike, the moment the game's
        // strike lands (the Mawworm's impact time in `src/game/monsters.rs`): before it, in each
        // of the strike's twelve steps of 1/60 s, the head is still above the ground.
        for k in 0..12 {
            let mouth = mouth_at(&rig.pose(Act::Strike, k as f32 / 12.0, 1.0));
            assert!(mouth.y >= 0.35, "step {k} of 12: {mouth}");
        }
        // Recovering, the head stays down for most of it.
        for p in [0.0, 0.3, 0.6] {
            let held = mouth_at(&rig.pose(Act::Recover, p, 1.0));
            assert!((held - mouth).length() < 1e-3, "{p}: {held}");
        }
    }

    #[test]
    fn a_flinch_pulls_the_head_back_and_comes_back() {
        let rig = Rig::mawworm();
        let at = |p| mouth_at(&rig.pose(Act::Flinch, p, 1.0));
        let (start, peak) = (at(0.0), at(0.2));
        assert!(
            (peak - start).length() > 0.25,
            "the head moves {peak} {start}"
        );
        assert!(peak.z > start.z, "it recoils away from the player");
    }

    // ---- The jolt of a blow

    /// The acts a blow pushes back: every one but those that move on their own or show no worm.
    fn jolted_acts() -> impl Iterator<Item = Act> {
        Act::ALL
            .into_iter()
            .filter(|act| !matches!(act, Act::Sleep | Act::Flinch | Act::Die))
    }

    /// How far a jolt moves the worm's mouth from where its act, at `progress`, puts it.
    fn pushed(rig: &Rig, act: Act, progress: f32, jolt: Jolt) -> f32 {
        let plain = mouth_at(&rig.pose(act, progress, 1.0));
        (mouth_at(&rig.pose_with_jolt(act, progress, 1.0, jolt)) - plain).length()
    }

    #[test]
    fn a_jolt_adds_nothing_at_its_ends_with_no_strength_or_from_a_pose_with_none() {
        let rig = Rig::mawworm();
        assert_eq!(Jolt::default(), Jolt::NONE);
        let nothing = [
            Jolt::NONE,
            // Settled or not begun, however hard the blow was.
            Jolt {
                progress: 0.0,
                strength: 1.0,
            },
            Jolt {
                progress: 1.0,
                strength: 1.0,
            },
            Jolt {
                progress: -0.5,
                strength: 1.0,
            },
            Jolt {
                progress: 1.5,
                strength: 1.0,
            },
            // A blow with no strength, or a negative one, at its peak.
            Jolt {
                progress: 0.2,
                strength: 0.0,
            },
            Jolt {
                progress: 0.2,
                strength: -1.0,
            },
        ];
        for act in Act::ALL {
            for progress in [0.0, 0.3, 0.8, 1.0] {
                for time in [0.0, 1.7, 40.0] {
                    let plain = rig.pose(act, progress, time);
                    for jolt in nothing {
                        assert_same(
                            &rig.pose_with_jolt(act, progress, time, jolt),
                            &plain,
                            &format!("{act:?} at {progress}, time {time}, {jolt:?}"),
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn every_jolted_pose_is_finite_and_has_a_matrix_for_each_part() {
        let rig = Rig::mawworm();
        for act in Act::ALL {
            for strength in [-1.0, 0.0, 0.25, 1.0, 5.0] {
                for step in 0..=20 {
                    let jolt = Jolt {
                        progress: step as f32 / 20.0,
                        strength,
                    };
                    let pose = rig.pose_with_jolt(act, step as f32 / 7.0, 3.3, jolt);
                    assert_eq!(pose.len(), rig.parts.len());
                    assert!(
                        pose.iter()
                            .all(|m| m.to_cols_array().iter().all(|c| c.is_finite())),
                        "{act:?} {strength} {step}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_jolt_pushes_the_head_back_fast_and_lets_it_settle_slowly() {
        let rig = Rig::mawworm();
        let at = |step: usize| {
            let jolt = Jolt {
                progress: step as f32 / 20.0,
                strength: 1.0,
            };
            pushed(&rig, Act::Idle, 0.0, jolt)
        };
        assert!(at(0) < 1e-5, "it starts where the act is");
        // The peak is a fifth of the way in: four steps of twenty.
        for step in 1..=4 {
            assert!(at(step) > at(step - 1), "pushing, step {step}");
        }
        for step in 5..=20 {
            assert!(at(step) < at(step - 1), "settling, step {step}");
        }
        assert!(at(20) < 1e-5, "it ends where the act is");
        assert!(at(4) > 0.25, "and the push is seen: {} m", at(4));
        // Back and away from the player, as the flinch's recoil is.
        let jolted = Jolt {
            progress: 0.2,
            strength: 1.0,
        };
        let plain = mouth_at(&rig.pose(Act::Idle, 0.0, 1.0));
        assert!(mouth_at(&rig.pose_with_jolt(Act::Idle, 0.0, 1.0, jolted)).z > plain.z);
    }

    #[test]
    fn a_jolt_is_the_flinchs_recoil_scaled_by_the_strength() {
        let rig = Rig::mawworm();
        for time in [0.0, 0.9, 7.3] {
            let jolted = |progress, strength| {
                rig.pose_with_jolt(Act::Idle, 0.0, time, Jolt { progress, strength })
            };
            // The whole of it at its peak, and half of it half way up to that (the curve's own
            // half way is a tenth of the way in).
            assert_same(
                &jolted(0.2, 1.0),
                &rig.pose(Act::Flinch, 0.2, time),
                "the flinch's peak",
            );
            assert_same(
                &jolted(0.2, 0.5),
                &rig.pose(Act::Flinch, 0.1, time),
                "half of the flinch's peak",
            );
            assert_same(
                &jolted(0.5, 1.0),
                &rig.pose(Act::Flinch, 0.5, time),
                "the same curve on the way back",
            );
            // A strength is held between 0 and 1.
            assert_eq!(jolted(0.2, 3.0), jolted(0.2, 1.0));
            assert_eq!(jolted(0.2, -3.0), jolted(0.2, 0.0));
        }
    }

    #[test]
    fn a_harder_blow_pushes_further_in_every_act_a_blow_pushes() {
        let rig = Rig::mawworm();
        let strengths = [0.25, 0.5, 0.75, 1.0];
        for act in jolted_acts() {
            // A point of each act where the worm is risen, or on its way.
            for progress in [0.3, 0.6, 1.0] {
                let pushes = strengths.map(|strength| {
                    let jolt = Jolt {
                        progress: 0.2,
                        strength,
                    };
                    pushed(&rig, act, progress, jolt)
                });
                assert!(
                    pushes.windows(2).all(|pair| pair[0] < pair[1]),
                    "{act:?} at {progress}: {pushes:?}"
                );
                assert!(pushes[0] > 0.01, "{act:?} at {progress}: {pushes:?}");
            }
        }
    }

    #[test]
    fn a_flinch_a_death_and_a_sleep_take_no_jolt_and_no_mound_moves_with_one() {
        let rig = Rig::mawworm();
        let blow = Jolt {
            progress: 0.2,
            strength: 1.0,
        };
        for act in [Act::Sleep, Act::Flinch, Act::Die] {
            for progress in [0.0, 0.2, 0.5, 1.0] {
                assert_eq!(
                    rig.pose_with_jolt(act, progress, 1.0, blow),
                    rig.pose(act, progress, 1.0),
                    "{act:?} at {progress}"
                );
            }
        }
        for act in Act::ALL {
            let jolted = rig.pose_with_jolt(act, 0.5, 1.0, blow);
            let plain = rig.pose(act, 0.5, 1.0);
            assert_eq!(jolted[0], plain[0], "{act:?}: the mound stays as it is");
        }
    }

    #[test]
    fn a_jolt_moves_the_chain_of_the_acts_that_take_one_and_keeps_its_curves_continuous() {
        let rig = Rig::mawworm();
        let blow = Jolt {
            progress: 0.2,
            strength: 1.0,
        };
        for act in jolted_acts() {
            let plain = rig.pose(act, 0.5, 1.0);
            let jolted = rig.pose_with_jolt(act, 0.5, 1.0, blow);
            let moved = chain_points(&rig, &plain)
                .iter()
                .zip(chain_points(&rig, &jolted))
                .map(|(before, after)| (after - *before).length())
                .fold(0.0f32, f32::max);
            assert!(moved > 0.05, "{act:?}: the chain moves {moved} m");
        }
        // The jolt is the same on both sides of an act's boundary, so the curves still meet: a
        // blow that lands as one act ends goes on from where it was.
        for time in [0.0, 1.7, 250.0] {
            for progress in [0.0, 0.05, 0.2, 0.6, 1.0] {
                let jolt = Jolt {
                    progress,
                    strength: 0.8,
                };
                let at = |act, act_progress| rig.pose_with_jolt(act, act_progress, time, jolt);
                for (what, ended, begun) in [
                    ("rise into idle", at(Act::Rise, 1.0), at(Act::Idle, 0.0)),
                    ("idle into windup", at(Act::Idle, 0.0), at(Act::Windup, 0.0)),
                    (
                        "windup into strike",
                        at(Act::Windup, 1.0),
                        at(Act::Strike, 0.0),
                    ),
                    (
                        "strike into recovery",
                        at(Act::Strike, 1.0),
                        at(Act::Recover, 0.0),
                    ),
                    (
                        "recovery into idle",
                        at(Act::Recover, 1.0),
                        at(Act::Idle, 0.0),
                    ),
                    ("idle into sinking", at(Act::Idle, 0.0), at(Act::Sink, 0.0)),
                ] {
                    assert_same(&ended, &begun, &format!("{what}, {jolt:?}, time {time}"));
                }
            }
        }
    }

    #[test]
    fn a_dead_worm_falls_and_ends_under_the_ground() {
        let rig = Rig::mawworm();
        let end = rig.pose(Act::Die, 1.0, 1.0);
        let highest = top(&chain_points(&rig, &end));
        assert!(highest <= 0.0, "it ends {highest} m above the ground");
        let heap = top(&mound_points(&rig, &end));
        assert!(heap <= 0.0, "its mound ends {heap} m above the ground");
        // The mound sinks with the chain and never rises again on the way.
        let mut last = f32::MAX;
        for k in 0..=20 {
            let now = top(&mound_points(
                &rig,
                &rig.pose(Act::Die, k as f32 / 20.0, 1.0),
            ));
            assert!(now <= last + 1e-5, "step {k}: {now} after {last}");
            last = now;
        }
        let half = rig.pose(Act::Die, 0.4, 1.0);
        assert!(
            top(&chain_points(&rig, &half)) < MAWWORM_HEIGHT - 0.5,
            "it has fallen by 40 %"
        );
        // It lies along the ground on its side.
        let side = chain_points(&rig, &half)
            .iter()
            .map(|p| p.x.abs())
            .fold(0.0f32, f32::max);
        assert!(side > 1.5, "it lies to the side: {side}");
    }
}
