//! The walkers: the Husk, a walking dead in rags with a club, and the Hollow Warden, a guardian in
//! rusted plate with a long iron maul. Each is the people's rig ([`super::humanoid`]) with a body,
//! clothes and a weapon of its own merged into its sixteen parts, as the stranger does, so a frame
//! draws sixteen meshes. The Warden is [`WARDEN_SCALE`] times the size of the others.
//!
//! **The frame.** The origin on the ground between the feet, y up, the front toward -z and the
//! weapon in the right hand, at +x. A part's mesh is made in the figure's rest pose, standing, with
//! the weapon held forward and up.
//!
//! **The pose** ([`Walker::pose`]) is a function of what the walker does ([`Act`]), how far through
//! it is, the time, the walk ([`Walk`]), whether the attack is the sweep and the blow it took
//! ([`Jolt`]). It is not a list of joint angles: a `Stance` says where the body is, where the
//! weapon's grip is and which way it points, and where the feet and the free hand are, and the arms
//! and the legs are laid from the body to those places by their two bones. So a weapon's head is
//! where the stance puts it, which the reaches below hold the game to.
//!
//! | Act | What it does | Ends at |
//! | --- | --- | --- |
//! | `Sleep` | stands unaware: the Husk slumped, its club dragging; the Warden with the maul on its shoulder | |
//! | `Idle` | alert, the weapon ready, breathing | |
//! | `Rise` | it has noticed: it brings its weapon up from where `Sleep` has it | `Idle` |
//! | `Sink` | back at its post: it lowers it again | `Sleep` |
//! | `Windup` | the weapon goes up over the head, or back to the right for the sweep, and trembles | the start of `Strike` |
//! | `Strike` | it comes down ahead by [`HUSK_IMPACT`] or [`WARDEN_SMASH_IMPACT`] of it and stays; the sweep crosses from the right to the left, ahead at [`WARDEN_SWEEP_IMPACT`] | the start of `Recover` |
//! | `Recover` | the weapon stays where it landed, then comes back | `Idle` |
//! | `Flinch` | the body is thrown back and settles | `Idle` |
//! | `Die` | it falls on its back, the weapon beside it, and sinks | fully under the ground |
//!
//! The names are the worm's. `Sink` is `Rise` backwards: `Sink` at a progress is `Rise` at one
//! less it. The poses meet at every boundary at the same `time`, `walk` and `sweep`. A walk
//! moves the legs under any act, so that one that eases out as an attack begins does so without a
//! jump.
//!
//! Pure: only exactly rounded float operations and the trigonometry of [`super::trig`], so the
//! same arguments always give the same bytes.

use std::f32::consts::{PI, TAU};

use glam::{Mat3, Mat4, Vec3};

use super::creatures::{Act, Jolt, Part, bump, clock, ease, pitch_matrix, roll_matrix, yaw_matrix};
use super::humanoid::{
    GRIP_ALONG, HAND_AXIS, Joint, Station, WRIST, body_parts, chest_at, hand_frame, mirrored,
    posed, rings, st, st_ahead,
};
use super::items::{CLOTH_METRES, HIDE_METRES, flat_cap, loft_uv, middle, rod};
use super::mesh::Mesh;
use super::shapes::{Face, Light, Paint, Shaper, ring_in};
use super::stranger::{UPRIGHT, fray, opaque, ridge, sheet, tinted, tube};
use super::textures::TextureId;
use super::trig::sin_cos;

/// The most triangles of each walker, all its parts together, its weapon included.
pub const HUSK_BUDGET: usize = 2600;
pub const WARDEN_BUDGET: usize = 3500;
/// The Warden's size as a share of the other people's.
pub const WARDEN_SCALE: f32 = 1.35;

/// How far from its middle the head of each attack's weapon lands, in metres, and how far into the
/// strike, as a share of it: what the rows of the game's monsters are held to.
pub const HUSK_REACH: f32 = 1.8;
pub const HUSK_IMPACT: f32 = 0.2 / 0.25;
pub const WARDEN_SMASH_REACH: f32 = 3.2;
pub const WARDEN_SMASH_IMPACT: f32 = 0.25 / 0.3;
pub const WARDEN_SWEEP_REACH: f32 = 3.6;
pub const WARDEN_SWEEP_IMPACT: f32 = 0.15 / 0.3;
/// How far to each side of straight ahead the sweep takes the maul's head at its reach, in radians.
pub const WARDEN_SWEEP_SIDE: f32 = 75.0 * DEGREE;

/// How many metres a walker goes in one cycle of its walk, two steps.
pub const HUSK_CYCLE: f32 = 1.2;
pub const WARDEN_CYCLE: f32 = 1.7;
/// How many breaths a walker takes in a second as it stands.
pub const WALKER_BREATH_RATE: f32 = 0.3;

const DEGREE: f32 = PI / 180.0;
/// How high above the ground the dark of the ground contact reaches on a walker, in metres.
const CONTACT: f32 = 0.2;
const HUSK_SEED: u32 = 0x6875_736b;
const WARDEN_SEED: u32 = 0x7761_7264;

/// From the right fist along the haft to the middle of the weapon's head, in metres.
const CLUB_HEAD: f32 = 0.85;
const MAUL_HEAD: f32 = 2.2;
/// How far below the right fist, toward the butt, the Warden's left hand holds the haft.
const LEFT_GRIP: f32 = 0.40;
/// The share of the neck in the head's turn.
const NECK_SHARE: f32 = 0.4;
/// The share of a walk's cycle that each foot is on the ground.
const PLANTED: f32 = 0.62;
/// How far to each side the Warden's sweep starts and ends, in radians.
const SWEEP_FROM: f32 = 110.0 * DEGREE;
/// How much of a recovery the weapon stays where it landed.
const SMASH_HOLD: f32 = 0.45;
const SWEEP_HOLD: f32 = 0.2;
/// How much of a death the fall takes; the rest lies and sinks.
const FALL: f32 = 0.6;
/// How fast a windup trembles, in turns a second.
const TREMBLE_RATE: f32 = 7.0;

/// Which walker.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WalkerKind {
    Husk,
    Warden,
}

/// How a walker walks in a pose.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Walk {
    /// The metres walked, from any start: the walk's cycle is counted by them, so a planted foot
    /// stays where it is on the ground.
    pub stride: f32,
    /// How much it walks, from 0 (standing) to 1: the game eases it.
    pub gait: f32,
}

impl Walk {
    pub const NONE: Walk = Walk {
        stride: 0.0,
        gait: 0.0,
    };
}

/// A walker: its parts, in the order of [`Joint::ALL`].
#[derive(Clone, Debug, PartialEq)]
pub struct Walker {
    pub kind: WalkerKind,
    pub parts: Vec<Part>,
}

impl Walker {
    /// The Husk. At most [`HUSK_BUDGET`] triangles.
    pub fn husk() -> Walker {
        let mut parts = body_parts(|joint| match joint {
            Joint::Pelvis | Joint::RightThigh | Joint::LeftThigh => rags().dimmed(0.55),
            Joint::RightHand | Joint::LeftHand | Joint::RightFoot | Joint::LeftFoot => {
                dead_skin().dimmed(0.65)
            }
            _ => dead_skin(),
        });
        gaunt(&mut parts);
        dress_husk(&mut parts);
        parts[Joint::RightHand.index()].mesh.append(&club());
        Walker {
            kind: WalkerKind::Husk,
            parts,
        }
    }

    /// The Hollow Warden. At most [`WARDEN_BUDGET`] triangles.
    pub fn warden() -> Walker {
        let mut parts = body_parts(|joint| match joint {
            Joint::RightHand | Joint::LeftHand | Joint::RightFoot | Joint::LeftFoot => plate(1.0),
            _ => Paint::of(TextureId::Leather).dimmed(0.5),
        });
        // Gauntlets and sabatons are the hands and feet, made bigger.
        for joint in [Joint::RightHand, Joint::LeftHand] {
            let part = &mut parts[joint.index()];
            let about = part.pivot;
            grow(&mut part.mesh, about, Vec3::new(1.35, 1.15, 1.30));
        }
        for joint in [Joint::RightFoot, Joint::LeftFoot] {
            let part = &mut parts[joint.index()];
            let about = Vec3::new(part.pivot.x, 0.0, part.pivot.z);
            grow(&mut part.mesh, about, Vec3::new(1.45, 1.30, 1.18));
        }
        dress_warden(&mut parts);
        bulk(&mut parts);
        for part in &mut parts {
            grow(&mut part.mesh, Vec3::ZERO, Vec3::splat(WARDEN_SCALE));
            part.pivot *= WARDEN_SCALE;
        }
        parts[Joint::RightHand.index()].mesh.append(&maul());
        Walker {
            kind: WalkerKind::Warden,
            parts,
        }
    }

    pub fn new(kind: WalkerKind) -> Walker {
        match kind {
            WalkerKind::Husk => Walker::husk(),
            WalkerKind::Warden => Walker::warden(),
        }
    }

    /// How many triangles the parts hold.
    pub fn triangle_count(&self) -> usize {
        self.parts.iter().map(|p| p.mesh.triangle_count()).sum()
    }

    /// The walker doing `act`, `progress` (0 to 1) of the way through it, at `time` seconds of the
    /// caller's one clock, walking as `walk` says, its attack the sweep if `sweep` (the Husk has
    /// none) and pushed back by `jolt` (which a flinch and a death, moving on their own, take no
    /// notice of): one model matrix for each part, in the walker's own frame.
    pub fn pose(
        &self,
        act: Act,
        progress: f32,
        time: f32,
        walk: Walk,
        sweep: bool,
        jolt: Jolt,
    ) -> Vec<Mat4> {
        let p = progress.clamp(0.0, 1.0);
        let push = match act {
            Act::Flinch => bump(p),
            Act::Die => 0.0,
            _ => jolt.strength.clamp(0.0, 1.0) * bump(jolt.progress.clamp(0.0, 1.0)),
        };
        let mut stance = self.stance(act, p, time, sweep);
        // A dying walker's legs give up the walk as it falls.
        let walking = match act {
            Act::Die => 1.0 - fallen(p),
            _ => 1.0,
        };
        self.walk(&mut stance, walk, walking);
        self.lay(&stance, push)
    }

    /// The middle of the weapon's head where `pose` puts it, in the walker's frame.
    pub fn weapon_head(&self, pose: &[Mat4]) -> Vec3 {
        let along = match self.kind {
            WalkerKind::Husk => CLUB_HEAD,
            WalkerKind::Warden => MAUL_HEAD,
        };
        let haft = hand_frame().1;
        pose[Joint::RightHand.index()].transform_point3(self.fist() + haft * along)
    }

    /// The middle of the right fist in the rest pose.
    fn fist(&self) -> Vec3 {
        (WRIST + HAND_AXIS * GRIP_ALONG) * self.size()
    }

    fn size(&self) -> f32 {
        match self.kind {
            WalkerKind::Husk => 1.0,
            WalkerKind::Warden => WARDEN_SCALE,
        }
    }

    /// Where an act puts the body, before the walk and any blow.
    fn stance(&self, act: Act, p: f32, time: f32, sweep: bool) -> Stance {
        let kind = self.kind;
        let sweep = sweep && kind == WalkerKind::Warden;
        let unaware = |breath: f32| breathing(unaware(kind), breath, time);
        let ready = |breath: f32| breathing(ready(kind), breath, time);
        let wound = if sweep {
            swept(SWEEP_FROM)
        } else {
            wound(kind)
        };
        // Where the strike ends, which the recovery starts from.
        let landed = if sweep {
            swept(-SWEEP_FROM)
        } else {
            struck(kind)
        };
        let tremble = |stance: &mut Stance, much: f32| {
            stance.weapon.y += 0.025 * much * sin_cos(clock(time, TREMBLE_RATE)).0;
        };
        match act {
            Act::Sleep => unaware(1.0),
            Act::Idle | Act::Flinch => ready(1.0),
            Act::Rise => unaware(1.0 - ease(p)).toward(&ready(ease(p)), ease(p)),
            Act::Sink => ready(1.0 - ease(p)).toward(&unaware(ease(p)), ease(p)),
            Act::Windup => {
                let e = ease(p);
                let mut stance = ready(1.0 - e).toward(&wound, e);
                tremble(&mut stance, e);
                stance
            }
            Act::Strike => {
                let impact = match (kind, sweep) {
                    (WalkerKind::Husk, _) => HUSK_IMPACT,
                    (WalkerKind::Warden, false) => WARDEN_SMASH_IMPACT,
                    (WalkerKind::Warden, true) => WARDEN_SWEEP_IMPACT,
                };
                // The sweep crosses evenly about straight ahead; a blow from above falls ever
                // faster, lands at its impact and stays.
                let (mut stance, gone) = if sweep {
                    (swept(SWEEP_FROM * (1.0 - 2.0 * ease(p))), p)
                } else {
                    let t = (p / impact).min(1.0);
                    (wound.toward(&landed, t * t), t)
                };
                tremble(&mut stance, 1.0 - gone);
                stance
            }
            Act::Recover => {
                let hold = if sweep { SWEEP_HOLD } else { SMASH_HOLD };
                let back = ease(((p - hold) / (1.0 - hold)).clamp(0.0, 1.0));
                landed.toward(&ready(back), back)
            }
            Act::Die => {
                let fall = fallen(p);
                let mut stance = ready(1.0 - fall).toward(&dead(kind), fall);
                let sunk = ease(((p - 0.7) / 0.3).clamp(0.0, 1.0));
                stance.sink = sunk
                    * match kind {
                        WalkerKind::Husk => 0.75,
                        WalkerKind::Warden => 1.15,
                    };
                stance
            }
        }
    }

    /// Lays the walk over a stance, `share` of it.
    fn walk(&self, stance: &mut Stance, walk: Walk, share: f32) {
        let gait = walk.gait.clamp(0.0, 1.0) * share;
        if gait <= 0.0 {
            return;
        }
        let gaitway = match self.kind {
            WalkerKind::Husk => Gaitway {
                cycle: HUSK_CYCLE,
                apart: 0.15,
                lift: 0.06,
                crouch: 0.05,
                bob: 0.025,
                sway: 0.035,
                twist: 0.09,
                swing: 0.10,
            },
            WalkerKind::Warden => Gaitway {
                cycle: WARDEN_CYCLE,
                apart: 0.23,
                lift: 0.13,
                crouch: 0.07,
                bob: 0.045,
                sway: 0.06,
                twist: 0.07,
                swing: 0.06,
            },
        };
        let phase = (walk.stride / gaitway.cycle).rem_euclid(1.0);
        let half = 0.5 * PLANTED * gaitway.cycle;
        let ankle = self.parts[Joint::RightFoot.index()].pivot.y;
        for (k, side) in [1.0, -1.0].into_iter().enumerate() {
            let u = (phase + 0.5 * k as f32).rem_euclid(1.0);
            // A planted foot goes back under the body as fast as the body goes on; a lifted one
            // comes forward.
            let (z, up) = if u < PLANTED {
                (-half + gaitway.cycle * u, 0.0)
            } else {
                let t = (u - PLANTED) / (1.0 - PLANTED);
                (half - 2.0 * half * ease(t), 4.0 * t * (1.0 - t))
            };
            let foot = Vec3::new(side * gaitway.apart, ankle + gaitway.lift * up, z);
            stance.feet[k] = stance.feet[k].lerp(foot, gait);
            stance.toes[k] += (0.35 * up - stance.toes[k]) * gait;
        }
        let (side, twice) = (sin_cos(TAU * phase).0, sin_cos(2.0 * TAU * phase).1);
        let shift = Vec3::new(
            gaitway.sway * side,
            -gaitway.crouch - gaitway.bob * (0.5 + 0.5 * twice),
            0.0,
        ) * gait;
        stance.pelvis += shift;
        stance.grip += shift + Vec3::new(0.0, 0.0, 0.4 * gaitway.swing * side * gait);
        stance.off += shift + Vec3::new(0.0, 0.0, -gaitway.swing * side * gait);
        stance.chest.y += gaitway.twist * side * gait;
        stance.weapon.y += 0.05 * twice * gait;
    }

    /// One matrix for each part: the body of `stance` with the arms and the legs laid to its hands
    /// and feet, and then everything above the waist thrown back by `push` (0 to 1).
    fn lay(&self, stance: &Stance, push: f32) -> Vec<Mat4> {
        let size = self.size();
        let pivot = |joint: Joint| self.parts[joint.index()].pivot;
        let about = |joint: Joint, turn: Mat4| {
            Mat4::from_translation(pivot(joint)) * turn * Mat4::from_translation(-pivot(joint))
        };
        let mut turns = [Mat4::IDENTITY; 16];
        let back = Vec3::new(0.0, 0.0, 0.07 * size * push);
        let root = Mat4::from_translation(stance.pelvis + back - Vec3::Y * stance.sink);
        let hips = turned(stance.hips);
        let pelvis = root * about(Joint::Pelvis, hips);
        let chest_turn = turned(stance.chest);
        let chest_world = hips * chest_turn;
        let chest = pelvis * about(Joint::Chest, chest_turn);
        turns[Joint::Pelvis.index()] = hips;
        turns[Joint::Chest.index()] = chest_turn;
        let head = stance.head - Vec3::new(0.3 * push, 0.0, 0.0);
        let neck = turned(head * NECK_SHARE);
        turns[Joint::Neck.index()] = neck;
        turns[Joint::Head.index()] = neck.transpose() * turned(head);

        // The hands' places sink with the body, as the feet's do.
        let grip = stance.grip - Vec3::Y * stance.sink;
        let off = stance.off - Vec3::Y * stance.sink;
        // The weapon's frame: the haft's direction and the way its head strikes.
        let (haft, face) = weapon_axes(stance.weapon);
        let (rest_thumb, rest_fingers) = (hand_frame().1, HAND_AXIS.normalize());
        let grip_offset = GRIP_ALONG * size;
        for (k, side) in [Joint::RightUpperArm, Joint::LeftUpperArm]
            .into_iter()
            .enumerate()
        {
            let (upper, fore, hand) = match side {
                Joint::RightUpperArm => (side, Joint::RightForearm, Joint::RightHand),
                _ => (side, Joint::LeftForearm, Joint::LeftHand),
            };
            let shoulder = chest.transform_point3(pivot(upper));
            // The rest directions of the hand: the left one is the right one's mirror.
            let mirror = if k == 0 { 1.0 } else { -1.0 };
            let flip = Vec3::new(mirror, 1.0, 1.0);
            let (fist, fingers, thumb) = if k == 0 {
                (grip, face, haft)
            } else {
                let held = grip - haft * LEFT_GRIP;
                let fist = off.lerp(held, stance.hold);
                let free = (fist - shoulder).normalize_or(Vec3::NEG_Y);
                let fingers = free.lerp(face, stance.hold).normalize_or(free);
                let thumb = Vec3::NEG_Z.lerp(haft, stance.hold);
                (fist, fingers, thumb)
            };
            let wrist = fist - fingers * grip_offset;
            let pole = chest_world.transform_vector3(stance.elbows[k]);
            let (turn_upper, turn_fore) = limb(
                [pivot(upper), pivot(fore), pivot(hand)],
                Vec3::Z,
                shoulder,
                wrist,
                pole,
            );
            let turn_hand = orient((rest_fingers * flip, rest_thumb * flip), (fingers, thumb));
            turns[upper.index()] = chest_world.transpose() * turn_upper;
            turns[fore.index()] = turn_upper.transpose() * turn_fore;
            turns[hand.index()] = turn_fore.transpose() * turn_hand;
        }
        for (k, (thigh, shin, foot)) in [
            (Joint::RightThigh, Joint::RightShin, Joint::RightFoot),
            (Joint::LeftThigh, Joint::LeftShin, Joint::LeftFoot),
        ]
        .into_iter()
        .enumerate()
        {
            let hip = pelvis.transform_point3(pivot(thigh));
            let ankle = stance.feet[k] - Vec3::Y * stance.sink;
            let pole = hips.transform_vector3(stance.knees[k]);
            let (turn_thigh, turn_shin) = limb(
                [pivot(thigh), pivot(shin), pivot(foot)],
                Vec3::NEG_Z,
                hip,
                ankle,
                pole,
            );
            turns[thigh.index()] = hips.transpose() * turn_thigh;
            turns[shin.index()] = turn_thigh.transpose() * turn_shin;
            turns[foot.index()] = turn_shin.transpose() * pitch_matrix(stance.toes[k]);
        }
        let mut pose = posed(&self.parts, root, |joint| turns[joint.index()]);
        if push > 0.0 {
            let recoil = match self.kind {
                WalkerKind::Husk => 0.35,
                WalkerKind::Warden => 0.20,
            };
            let waist = chest.transform_point3(pivot(Joint::Chest));
            let thrown = Mat4::from_translation(waist)
                * pitch_matrix(-recoil * push)
                * Mat4::from_translation(-waist);
            // The chest, the neck, the head and the arms stand in the parts' order before the legs.
            for matrix in &mut pose[Joint::Chest.index()..Joint::RightThigh.index()] {
                *matrix = thrown * *matrix;
            }
        }
        pose
    }
}

/// How far through its fall a dying walker is, at `progress` of its death: it gathers speed.
fn fallen(progress: f32) -> f32 {
    let t = (progress / FALL).clamp(0.0, 1.0);
    t * t
}

/// The turn of `angles`: a lean forward (x), then a roll to the right (z), then a turn to the right
/// (y), all about the body's own axes from the outside in.
fn turned(angles: Vec3) -> Mat4 {
    yaw_matrix(angles.y) * pitch_matrix(angles.x) * roll_matrix(angles.z)
}

/// The haft's direction from the fist to the head, and the way the head strikes (across it), for
/// a weapon's `(azimuth, elevation, roll)`: the azimuth grows to the right from straight ahead,
/// the elevation up (past a quarter turn the weapon is over the shoulder), and the roll turns the
/// striking way about the haft, from upward along the swing through the right.
fn weapon_axes(weapon: Vec3) -> (Vec3, Vec3) {
    let (sin_az, cos_az) = sin_cos(weapon.x);
    let (sin_up, cos_up) = sin_cos(weapon.y);
    let (sin_roll, cos_roll) = sin_cos(weapon.z);
    let haft = Vec3::new(sin_az * cos_up, sin_up, -cos_az * cos_up);
    let upward = Vec3::new(-sin_az * sin_up, cos_up, cos_az * sin_up);
    let across = Vec3::new(cos_az, 0.0, sin_az);
    (haft, upward * cos_roll + across * sin_roll)
}

/// The turn that takes the direction `rest.0` to `to.0`, and as near as that lets it `rest.1` to
/// `to.1`.
fn orient(rest: (Vec3, Vec3), to: (Vec3, Vec3)) -> Mat4 {
    let basis = |(first, second): (Vec3, Vec3)| {
        let first = first.normalize();
        let aside = second - first * first.dot(second);
        let aside = aside
            .try_normalize()
            .unwrap_or_else(|| first.any_orthonormal_vector());
        Mat3::from_cols(first, aside, first.cross(aside))
    };
    Mat4::from_mat3(basis(to) * basis(rest).transpose())
}

/// The turns, in the figure's frame, of the two bones of a limb whose joints are at `rest` (its
/// root, its middle and its end) and whose middle points toward `rest_pole` then, so that it goes
/// from `root` to `end` with its middle toward `pole`. An end too far or too near is taken along
/// the same line as far as the bones go.
fn limb(rest: [Vec3; 3], rest_pole: Vec3, root: Vec3, end: Vec3, pole: Vec3) -> (Mat4, Mat4) {
    let [from, middle, to] = rest;
    let (first, second) = (middle - from, to - middle);
    let (a, b) = (first.length(), second.length());
    let line = end - root;
    let far = line.length().clamp((a - b).abs() + 0.01, (a + b) - 0.001);
    let along = line.normalize_or(Vec3::NEG_Y);
    let near = (a * a - b * b + far * far) / (2.0 * far);
    let out = (a * a - near * near).max(0.0).sqrt();
    let aside = |pole: Vec3, along: Vec3| {
        (pole - along * along.dot(pole))
            .try_normalize()
            .unwrap_or_else(|| along.any_orthonormal_vector())
    };
    let side = aside(pole, along);
    let bend = root + along * near + side * out;
    // The normal of the plane the limb bends in, the same for both bones.
    let normal = along.cross(side);
    let rest_along = (to - from).normalize();
    let rest_normal = rest_along.cross(aside(rest_pole, rest_along));
    (
        orient((first, rest_normal), (bend - root, normal)),
        orient((second, rest_normal), (root + along * far - bend, normal)),
    )
}

/// How a walker's legs and body move as it walks.
struct Gaitway {
    cycle: f32,
    /// Half the distance between the feet, across.
    apart: f32,
    lift: f32,
    crouch: f32,
    bob: f32,
    sway: f32,
    twist: f32,
    swing: f32,
}

/// Where a walker's body is: what every act is in the end. Places are in the walker's frame in
/// metres and angles in radians; the two of each pair are the right one, then the left.
#[derive(Clone, Copy, Debug)]
struct Stance {
    /// How far the pelvis is moved from where it stands.
    pelvis: Vec3,
    /// The turn of the pelvis, and of the chest on it, as `turned` takes them.
    hips: Vec3,
    chest: Vec3,
    /// The turn of the head from the chest.
    head: Vec3,
    /// The middle of the right fist.
    grip: Vec3,
    /// The weapon's azimuth, elevation and roll (see `weapon_axes`).
    weapon: Vec3,
    /// How much the left hand holds the haft, from 0 (free) to 1.
    hold: f32,
    /// The middle of the left fist when it is free.
    off: Vec3,
    /// The ways the elbows point, seen from the chest, and the knees, seen from the pelvis.
    elbows: [Vec3; 2],
    knees: [Vec3; 2],
    /// The ankles.
    feet: [Vec3; 2],
    /// How far each foot's toes point down.
    toes: [f32; 2],
    /// How far the whole walker is under the ground.
    sink: f32,
}

impl Stance {
    /// The stance `share` of the way from this one to `other`.
    fn toward(&self, other: &Stance, share: f32) -> Stance {
        let v = |a: Vec3, b: Vec3| a.lerp(b, share);
        let pair = |a: [Vec3; 2], b: [Vec3; 2]| [v(a[0], b[0]), v(a[1], b[1])];
        let f = |a: f32, b: f32| a + (b - a) * share;
        Stance {
            pelvis: v(self.pelvis, other.pelvis),
            hips: v(self.hips, other.hips),
            chest: v(self.chest, other.chest),
            head: v(self.head, other.head),
            grip: v(self.grip, other.grip),
            weapon: v(self.weapon, other.weapon),
            hold: f(self.hold, other.hold),
            off: v(self.off, other.off),
            elbows: pair(self.elbows, other.elbows),
            knees: pair(self.knees, other.knees),
            feet: pair(self.feet, other.feet),
            toes: [
                f(self.toes[0], other.toes[0]),
                f(self.toes[1], other.toes[1]),
            ],
            sink: f(self.sink, other.sink),
        }
    }
}

/// `stance` with `much` (0 to 1) of its breath at `time`.
fn breathing(mut stance: Stance, much: f32, time: f32) -> Stance {
    let breath = sin_cos(clock(time, WALKER_BREATH_RATE)).1 * much;
    stance.chest.x += 0.025 * breath;
    stance.head.x -= 0.02 * breath;
    stance.grip.y += 0.012 * breath;
    stance.off.y += 0.012 * breath;
    stance
}

const fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

/// A weapon's `(azimuth, elevation, roll)`, in degrees.
fn aim(azimuth: f32, elevation: f32, roll: f32) -> Vec3 {
    Vec3::new(azimuth, elevation, roll) * DEGREE
}

/// Standing unaware.
fn unaware(kind: WalkerKind) -> Stance {
    match kind {
        WalkerKind::Husk => Stance {
            pelvis: v(0.0, -0.04, 0.02),
            hips: v(0.08, 0.0, 0.0),
            chest: v(0.34, 0.0, 0.03),
            head: v(0.18, 0.12, 0.16),
            grip: v(0.31, 0.80, -0.14),
            weapon: aim(8.0, -53.0, 180.0),
            hold: 0.0,
            off: v(-0.27, 0.78, -0.14),
            elbows: [v(0.6, -0.2, 1.0), v(-0.6, -0.2, 1.0)],
            knees: [v(0.15, 0.0, -1.0), v(-0.15, 0.0, -1.0)],
            feet: [v(0.16, 0.083, 0.05), v(-0.17, 0.083, -0.07)],
            toes: [0.0; 2],
            sink: 0.0,
        },
        WalkerKind::Warden => Stance {
            pelvis: v(0.0, -0.04, 0.0),
            hips: v(0.0, 0.0, 0.0),
            chest: v(0.05, 0.0, 0.0),
            head: v(0.10, 0.0, 0.0),
            grip: v(0.42, 1.48, -0.42),
            // Behind the shoulder, written past a half turn and not as -170, so that the maul
            // comes to the ready round his right and never through his helm.
            weapon: aim(190.0, 54.0, 180.0),
            hold: 0.0,
            off: v(-0.46, 1.16, -0.06),
            elbows: [v(0.8, -0.8, 0.3), v(-0.6, -0.2, 1.0)],
            knees: [v(0.15, 0.0, -1.0), v(-0.15, 0.0, -1.0)],
            feet: [v(0.27, 0.112, 0.04), v(-0.27, 0.112, -0.04)],
            toes: [0.0; 2],
            sink: 0.0,
        },
    }
}

/// Alert, the weapon ready.
fn ready(kind: WalkerKind) -> Stance {
    match kind {
        WalkerKind::Husk => Stance {
            pelvis: v(0.0, -0.07, 0.0),
            hips: v(0.10, 0.0, 0.0),
            chest: v(0.36, -0.12, 0.0),
            head: v(-0.30, 0.10, 0.08),
            grip: v(0.34, 1.05, -0.36),
            weapon: aim(16.0, 46.0, 180.0),
            off: v(-0.20, 1.02, -0.52),
            elbows: [v(0.8, -0.5, 0.6), v(-0.8, -0.5, 0.6)],
            feet: [v(0.19, 0.083, 0.13), v(-0.17, 0.083, -0.17)],
            ..unaware(kind)
        },
        WalkerKind::Warden => Stance {
            pelvis: v(0.0, -0.09, 0.02),
            hips: v(0.05, 0.0, 0.0),
            chest: v(0.11, -0.14, 0.0),
            head: v(-0.02, 0.14, 0.0),
            grip: v(0.24, 1.50, -0.56),
            weapon: aim(50.0, 44.0, 180.0),
            hold: 1.0,
            elbows: [v(1.0, -0.6, 0.4), v(-1.0, -0.8, 0.2)],
            feet: [v(0.30, 0.112, 0.22), v(-0.27, 0.112, -0.25)],
            ..unaware(kind)
        },
    }
}

/// The blow from above, drawn back.
fn wound(kind: WalkerKind) -> Stance {
    match kind {
        WalkerKind::Husk => Stance {
            pelvis: v(0.0, -0.05, 0.05),
            hips: v(0.0, 0.15, 0.0),
            chest: v(0.04, 0.36, 0.0),
            head: v(0.02, -0.38, 0.0),
            grip: v(0.29, 1.68, 0.02),
            weapon: aim(6.0, 140.0, 180.0),
            off: v(-0.24, 1.22, -0.50),
            elbows: [v(1.0, -0.2, -0.1), v(-0.8, -0.5, 0.6)],
            ..ready(kind)
        },
        WalkerKind::Warden => Stance {
            pelvis: v(0.0, -0.06, 0.14),
            hips: v(-0.05, 0.05, 0.0),
            chest: v(-0.18, 0.08, 0.0),
            head: v(0.22, -0.08, 0.0),
            grip: v(0.18, 2.42, -0.04),
            weapon: aim(4.0, 137.0, 180.0),
            elbows: [v(1.0, -0.2, -0.3), v(-1.0, -0.2, -0.3)],
            ..ready(kind)
        },
    }
}

/// The blow from above, landed.
fn struck(kind: WalkerKind) -> Stance {
    match kind {
        WalkerKind::Husk => Stance {
            pelvis: v(0.0, -0.16, -0.30),
            hips: v(0.30, -0.10, 0.0),
            chest: v(0.52, -0.22, 0.0),
            head: v(-0.50, 0.24, 0.0),
            grip: v(0.15, 0.82, -1.0),
            weapon: aim(-4.0, -33.0, 180.0),
            off: v(-0.40, 0.95, -0.18),
            elbows: [v(0.8, -0.5, 0.6), v(-1.0, -0.2, 0.8)],
            feet: [v(0.19, 0.128, 0.12), v(-0.17, 0.083, -0.50)],
            toes: [0.35, 0.0],
            ..ready(kind)
        },
        WalkerKind::Warden => Stance {
            pelvis: v(0.0, -0.28, -0.42),
            hips: v(0.30, -0.05, 0.0),
            chest: v(0.55, -0.05, 0.0),
            head: v(-0.60, 0.06, 0.0),
            grip: v(0.08, 0.98, -1.18),
            weapon: aim(0.0, -22.0, 180.0),
            elbows: [v(1.0, -0.4, 0.4), v(-1.0, -0.4, 0.4)],
            feet: [v(0.30, 0.205, 0.12), v(-0.27, 0.112, -0.75)],
            toes: [0.35, 0.0],
            ..ready(kind)
        },
    }
}

/// The Warden's sweep with its maul `azimuth` radians to the right of ahead: everything above the
/// hips goes round with it, so the head stays as far out all the way.
fn swept(azimuth: f32) -> Stance {
    let round = yaw_matrix(azimuth);
    let at = |point: Vec3| round.transform_point3(point);
    // The maul lifts a little toward both ends of the swing.
    let out = azimuth / SWEEP_FROM;
    Stance {
        pelvis: at(v(0.0, -0.26, -0.30)),
        hips: v(0.0, 0.3 * azimuth, 0.0),
        chest: v(0.52, 0.7 * azimuth, 0.0),
        head: v(-0.45, -0.6 * azimuth, 0.0),
        grip: at(v(0.04, 1.34 + 0.10 * out * out, -1.20)),
        weapon: Vec3::new(azimuth, (-6.0 + 16.0 * out * out) * DEGREE, 270.0 * DEGREE),
        elbows: [v(1.0, -0.8, 0.3), v(-1.0, -0.8, 0.3)],
        feet: [v(0.46, 0.112, 0.02), v(-0.46, 0.112, -0.12)],
        ..ready(WalkerKind::Warden)
    }
}

/// Lying dead on its back, its weapon beside it.
fn dead(kind: WalkerKind) -> Stance {
    match kind {
        WalkerKind::Husk => Stance {
            pelvis: v(0.0, -0.80, 0.35),
            hips: v(-1.46, 0.10, 0.04),
            chest: v(-0.10, 0.12, 0.0),
            head: v(-0.06, 0.55, 0.12),
            grip: v(0.60, 0.07, 0.62),
            weapon: aim(24.0, 0.0, 90.0),
            off: v(-0.62, 0.08, 0.55),
            elbows: [v(1.0, 0.0, 0.3), v(-1.0, 0.0, 0.3)],
            knees: [v(0.3, 0.0, -1.0), v(-0.8, 0.0, -0.6)],
            feet: [v(0.24, 0.07, -0.28), v(-0.34, 0.07, -0.36)],
            toes: [-0.4, -0.6],
            ..ready(kind)
        },
        WalkerKind::Warden => Stance {
            pelvis: v(0.0, -1.04, 0.45),
            hips: v(-1.50, 0.0, 0.04),
            chest: v(-0.05, 0.10, 0.0),
            head: v(0.0, 0.45, 0.0),
            grip: v(0.80, 0.19, 0.90),
            weapon: aim(12.0, -1.0, 90.0),
            hold: 0.0,
            off: v(-0.80, 0.19, 0.85),
            elbows: [v(1.0, 0.0, 0.3), v(-1.0, 0.0, 0.3)],
            knees: [v(0.3, 0.0, -1.0), v(-0.7, 0.0, -0.7)],
            feet: [v(0.38, 0.12, -0.36), v(-0.42, 0.12, -0.48)],
            toes: [-0.4, -0.6],
            ..ready(kind)
        },
    }
}

// ---- What they are made of ----

/// The Husk's grey-green skin.
fn dead_skin() -> Paint {
    tinted(TextureId::PaleSkin, Vec3::new(0.66, 0.74, 0.60))
}

/// Torn brown rags.
fn rags() -> Paint {
    tinted(TextureId::Cloth, Vec3::new(1.30, 0.98, 0.70))
}

/// The Warden's iron, `bright` times as light as the texture.
fn plate(bright: f32) -> Paint {
    tinted(TextureId::RustedIron, Vec3::new(0.84, 0.94, 1.06) * bright)
}

/// Iron with rust on it in patches, for the point `(row, column)` of a plate.
fn rusted(bright: f32, row: usize, column: usize) -> Paint {
    let wear = 1.0 + 0.16 * fray(row + 140, column);
    if fray(row + 160, column) > 0.35 {
        tinted(TextureId::RustedIron, Vec3::new(0.96, 0.68, 0.51) * bright)
    } else {
        plate(bright * wear)
    }
}

fn shaper(seed: u32) -> Shaper {
    Shaper::new(Light::new(seed, 0.0, CONTACT))
}

/// Stretches `mesh` by `by` away from `about`, its normals following.
fn grow(mesh: &mut Mesh, about: Vec3, by: Vec3) {
    for vertex in &mut mesh.vertices {
        vertex.position = (about + (vertex.position() - about) * by).to_array();
        vertex.normal = (vertex.normal() / by).normalize().to_array();
    }
}

/// Takes the vertices of `mesh` to `share` of their way out from the line from `from` to `to`:
/// under 1 it thins a limb, over 1 it thickens it.
fn thinned(mesh: &mut Mesh, from: Vec3, to: Vec3, share: f32) {
    let along = (to - from).normalize();
    for vertex in &mut mesh.vertices {
        let p = vertex.position();
        let on_line = from + along * along.dot(p - from);
        vertex.position = (on_line + (p - on_line) * share).to_array();
    }
}

/// Starves a body: its limbs, its neck and its trunk drawn in.
fn gaunt(parts: &mut [Part]) {
    let pivots: Vec<Vec3> = parts.iter().map(|p| p.pivot).collect();
    let at = |joint: Joint| pivots[joint.index()];
    for (joint, next, share) in [
        (Joint::RightUpperArm, Joint::RightForearm, 0.72),
        (Joint::LeftUpperArm, Joint::LeftForearm, 0.72),
        (Joint::RightForearm, Joint::RightHand, 0.78),
        (Joint::LeftForearm, Joint::LeftHand, 0.78),
        (Joint::RightThigh, Joint::RightShin, 0.74),
        (Joint::LeftThigh, Joint::LeftShin, 0.74),
        (Joint::RightShin, Joint::RightFoot, 0.76),
        (Joint::LeftShin, Joint::LeftFoot, 0.76),
        (Joint::Neck, Joint::Head, 0.75),
    ] {
        thinned(&mut parts[joint.index()].mesh, at(joint), at(next), share);
    }
    for joint in [Joint::Pelvis, Joint::Chest] {
        grow(
            &mut parts[joint.index()].mesh,
            Vec3::ZERO,
            Vec3::new(0.88, 1.0, 0.82),
        );
    }
    let skull = at(Joint::Head);
    grow(
        &mut parts[Joint::Head.index()].mesh,
        skull,
        Vec3::new(0.90, 1.0, 0.95),
    );
}

/// Thickens a body in armour: its limbs and its trunk drawn out, its height as it was.
fn bulk(parts: &mut [Part]) {
    let pivots: Vec<Vec3> = parts.iter().map(|p| p.pivot).collect();
    let at = |joint: Joint| pivots[joint.index()];
    for (joint, next) in [
        (Joint::RightUpperArm, Joint::RightForearm),
        (Joint::LeftUpperArm, Joint::LeftForearm),
        (Joint::RightForearm, Joint::RightHand),
        (Joint::LeftForearm, Joint::LeftHand),
        (Joint::RightThigh, Joint::RightShin),
        (Joint::LeftThigh, Joint::LeftShin),
        (Joint::RightShin, Joint::RightFoot),
        (Joint::LeftShin, Joint::LeftFoot),
    ] {
        thinned(&mut parts[joint.index()].mesh, at(joint), at(next), 1.22);
    }
    for joint in [Joint::Pelvis, Joint::Chest] {
        grow(
            &mut parts[joint.index()].mesh,
            Vec3::ZERO,
            Vec3::new(1.10, 1.0, 1.14),
        );
    }
}

/// Appends `mesh` to the part of `joint`, and its mirror to the part on the other side.
fn wear_both(parts: &mut [Part], joint: Joint, mesh: &Mesh) {
    parts[joint.index()].mesh.append(mesh);
    parts[joint.mirror().index()].mesh.append(&mirrored(mesh));
}

/// A closed band of cloth or plate round the line from `from` to `to`, its rings at `stations`
/// with `sides` points, each point painted as `paint_of(row, column)` says.
fn band(
    shaper: &mut Shaper,
    line: (Vec3, Vec3),
    stations: &[Station],
    sides: usize,
    paint_of: impl Fn(usize, usize) -> Paint,
) {
    let rows = rings(line, -Vec3::Z, stations, sides, 0.0);
    tube(shaper, &rows, paint_of);
}

/// A round rod bent along `path` in one plane, `side` being the direction across that plane. The
/// items' `rod` chooses its rings' axes from each ring's own direction, which twists a path that
/// turns from level to upright.
fn bent(
    shaper: &mut Shaper,
    paint: Paint,
    path: &[Vec3],
    radii: &[f32],
    sides: usize,
    side: Vec3,
    metres: f32,
) {
    let last = path.len() - 1;
    let direction = |k: usize| (path[(k + 1).min(last)] - path[k.saturating_sub(1)]).normalize();
    let rows: Vec<Vec<Vec3>> = (0..=last)
        .map(|k| {
            let other = direction(k).cross(side).normalize();
            ring_in(path[k], (side, other), sides, radii[k])
        })
        .collect();
    shaper.surface_painted(|_, _, _| paint, &rows, true, loft_uv(&rows, true, metres));
    shaper.cap(paint, &rows[0], -direction(0), metres);
    shaper.cap(paint, &rows[last], direction(last), metres);
}

/// A strip that hangs: from `top` down to `bottom`, `wide` and `wider` across along x at those,
/// its sides bent `curve` metres toward +z, its lower edge torn, seen from both sides.
fn tatter(
    shaper: &mut Shaper,
    seed: usize,
    top: Vec3,
    bottom: Vec3,
    (wide, wider, curve): (f32, f32, f32),
    paint: Paint,
) {
    const COLUMNS: usize = 5;
    let rows: Vec<Vec<Vec3>> = [0.0, 0.55, 1.0]
        .into_iter()
        .enumerate()
        .map(|(r, share)| {
            let half = 0.5 * (wide + (wider - wide) * share);
            (0..COLUMNS)
                .map(|c| {
                    let across = c as f32 / (COLUMNS - 1) as f32 * 2.0 - 1.0;
                    let mut p = top.lerp(bottom, share)
                        + Vec3::new(half * across, 0.0, curve * across * across);
                    if r == 2 {
                        p.y += 0.07 * fray(seed + 170, c);
                    }
                    p
                })
                .collect()
        })
        .collect();
    // The rows run down, so they are taken both ways round to show from both sides.
    let up: Vec<Vec<Vec3>> = rows.iter().rev().cloned().collect();
    let shade = |r: usize, c: usize| paint.dimmed(0.90 + 0.16 * fray(seed + r + 180, c));
    sheet(shaper, &up, |r, c| shade(2 - r, c));
    sheet(shaper, &rows, |r, c| shade(r, c).dimmed(0.7));
}

/// The Husk's face, hair, rags and wraps.
fn dress_husk(parts: &mut [Part]) {
    let head = husk_head();
    parts[Joint::Head.index()].mesh.append(&head);
    let cloth = rags();
    let dark = Paint::of(TextureId::Leather).dimmed(0.8);

    // The remains of a tunic: the back and the right side of the chest, open over the left ribs.
    let mut s = shaper(HUSK_SEED);
    const COLUMNS: usize = 14;
    const HEIGHTS: [f32; 5] = [1.050, 1.140, 1.250, 1.360, 1.445];
    let stations = HEIGHTS.map(|y| {
        let (half, deep) = chest_at(y);
        st(y, half * 0.88 + 0.018, deep * 0.82 + 0.020)
    });
    let mut rows = rings(UPRIGHT, -Vec3::Z, &stations, COLUMNS, 0.0);
    for (r, row) in rows.iter_mut().enumerate() {
        for (c, p) in row.iter_mut().enumerate() {
            if r == 0 {
                p.y += 0.05 * fray(190, c);
            }
            // A stooped back, humped.
            if p.z > 0.0 && (2..4).contains(&r) {
                p.z += 0.030;
            }
        }
    }
    let open: Vec<Vec<Vec3>> = rows.iter().map(|row| row[..COLUMNS - 1].to_vec()).collect();
    sheet(&mut s, &open, |r, c| {
        cloth.dimmed(0.82 + 0.24 * fray(r + 200, c) + if r == 0 { -0.2 } else { 0.0 })
    });
    // A strap of hide across it, and the ribs that show.
    rod(
        &mut s,
        |_| dark,
        &[
            v(0.115, 1.415, -0.085),
            v(0.02, 1.27, -0.118),
            v(-0.115, 1.09, -0.095),
        ],
        &[0.014, 0.014, 0.014],
        5,
        HIDE_METRES,
        (true, true),
    );
    // The wound they show through, dark, then the ribs across it.
    let wound: Vec<Vec3> = (0..10)
        .map(|i| {
            let (sin, cos) = sin_cos(TAU * i as f32 / 10.0);
            let x = -0.062 + 0.048 * cos + 0.008 * fray(195, i);
            v(
                x,
                1.262 + 0.095 * sin,
                -0.0925 + 3.2 * (x + 0.02) * (x + 0.02),
            )
        })
        .collect();
    s.cap(dark.dimmed(0.35), &wound, -Vec3::Z, HIDE_METRES);
    for k in 0..4 {
        let y = 1.325 - 0.044 * k as f32;
        rod(
            &mut s,
            |_| dead_skin().dimmed(0.95),
            &[
                v(-0.012, y + 0.004, -0.092),
                v(-0.066, y - 0.006, -0.090),
                v(-0.114, y - 0.028, -0.056),
            ],
            &[0.004, 0.006, 0.004],
            5,
            HIDE_METRES,
            (true, true),
        );
    }
    parts[Joint::Chest.index()].mesh.append(&opaque(s));

    // Knobs of bone at the elbows and the knees.
    for (joint, radius) in [(Joint::RightForearm, 0.025), (Joint::RightShin, 0.033)] {
        for side in [joint, joint.mirror()] {
            let at = parts[side.index()].pivot;
            let mut s = shaper(HUSK_SEED);
            rod(
                &mut s,
                |_| dead_skin().dimmed(0.9),
                &[
                    at - Vec3::Y * radius,
                    at - Vec3::Y * radius * 0.5,
                    at + Vec3::Y * radius * 0.5,
                    at + Vec3::Y * radius,
                ],
                &[radius * 0.55, radius, radius, radius * 0.55],
                7,
                HIDE_METRES,
                (true, true),
            );
            parts[side.index()].mesh.append(&opaque(s));
        }
    }

    // What is left of the trousers: one leg torn off above the knee, the other below it.
    for (joint, next, from, to, wide, narrow) in [
        (
            Joint::RightThigh,
            Joint::RightShin,
            -0.04,
            0.82,
            0.070,
            0.047,
        ),
        (Joint::LeftThigh, Joint::LeftShin, -0.04, 1.08, 0.070, 0.046),
    ] {
        let line = (parts[joint.index()].pivot, parts[next.index()].pivot);
        let mut s = shaper(HUSK_SEED);
        let mut rows = rings(
            line,
            -Vec3::Z,
            &[
                st(from, wide, wide),
                st(
                    0.5 * (from + to),
                    0.5 * (wide + narrow),
                    0.5 * (wide + narrow),
                ),
                st(to, narrow, narrow),
            ],
            8,
            0.0,
        );
        for (c, p) in rows[2].iter_mut().enumerate() {
            p.y += 0.06 * fray(225, c);
        }
        tube(&mut s, &rows, |r, c| {
            cloth.dimmed(0.60 + 0.14 * fray(r + 226, c))
        });
        parts[joint.index()].mesh.append(&opaque(s));
    }

    // Round the hips, a rope and torn lengths that hang.
    let mut s = shaper(HUSK_SEED);
    const SKIRT: [Station; 3] = [
        st(0.800, 0.162, 0.118),
        st(0.930, 0.148, 0.106),
        st(1.080, 0.118, 0.084),
    ];
    let mut rows = rings(UPRIGHT, -Vec3::Z, &SKIRT, 12, 0.0);
    for (c, p) in rows[0].iter_mut().enumerate() {
        p.y += 0.07 * fray(210, c);
    }
    tube(&mut s, &rows, |r, c| {
        cloth.dimmed(0.72 + 0.14 * ridge(c) * fray(r + 215, c))
    });
    band(
        &mut s,
        UPRIGHT,
        &[st(1.005, 0.142, 0.104), st(1.035, 0.141, 0.103)],
        10,
        |_, _| dark,
    );
    for (seed, x, z, low, wide) in [
        (1, -0.055, -0.118, 0.50, 0.085),
        (2, 0.085, -0.100, 0.66, 0.070),
        (3, -0.010, 0.120, 0.55, 0.150),
    ] {
        tatter(
            &mut s,
            seed,
            v(x, 0.90, z),
            v(x * 1.3, low, z * 1.35),
            (wide, wide * 0.6, -0.5 * z.signum() * wide * 0.4),
            cloth.dimmed(0.8),
        );
    }
    parts[Joint::Pelvis.index()].mesh.append(&opaque(s));

    // A sleeve torn off above the elbow on the right arm only.
    let shoulder = parts[Joint::RightUpperArm.index()].pivot;
    let elbow = parts[Joint::RightForearm.index()].pivot;
    let mut s = shaper(HUSK_SEED);
    let mut rows = rings(
        (shoulder, elbow),
        -Vec3::Z,
        &[
            st(-0.18, 0.038, 0.040),
            st(0.05, 0.056, 0.058),
            st(0.62, 0.040, 0.042),
        ],
        8,
        0.0,
    );
    for (c, p) in rows[2].iter_mut().enumerate() {
        p.y += 0.05 * fray(220, c);
    }
    tube(&mut s, &rows, |r, c| {
        cloth.dimmed(0.85 + 0.15 * fray(r + 221, c))
    });
    parts[Joint::RightUpperArm.index()].mesh.append(&opaque(s));

    // Wraps on the left forearm and the right shin.
    for (joint, next, from, radius) in [
        (Joint::LeftForearm, Joint::LeftHand, 0.35, 0.034),
        (Joint::RightShin, Joint::RightFoot, 0.45, 0.040),
    ] {
        let line = (parts[joint.index()].pivot, parts[next.index()].pivot);
        let mut s = shaper(HUSK_SEED);
        let stations: Vec<Station> = (0..6)
            .map(|k| {
                let proud = if k % 2 == 0 { 0.0 } else { 0.006 };
                let r = radius - 0.0022 * k as f32 + proud;
                st(from + 0.11 * k as f32, r, r)
            })
            .collect();
        band(&mut s, line, &stations, 7, |r, _| {
            cloth.dimmed(if r % 2 == 0 { 0.6 } else { 1.0 })
        });
        parts[joint.index()].mesh.append(&opaque(s));
    }
}

/// The Husk's face: sunken eyes, a sharp nose, a hanging mouth and lank hair.
fn husk_head() -> Mesh {
    let mut s = shaper(HUSK_SEED);
    let skin = dead_skin();
    let pit = skin.dimmed(0.08);
    let patch = |x: f32, y: f32, half: f32, tall: f32, z: f32| -> Vec<Vec3> {
        (0..8)
            .map(|i| {
                let (sin, cos) = sin_cos(TAU * i as f32 / 8.0);
                let across = x + half * cos;
                // The face falls away to the side.
                v(across, y + tall * sin, z + 9.0 * across * across)
            })
            .collect()
    };
    for side in [-1.0, 1.0] {
        let socket = patch(side * 0.029, 1.660, 0.019, 0.017, -0.0975);
        s.cap(pit, &socket, v(side * 0.3, 0.0, -1.0), HIDE_METRES);
        let glint = patch(side * 0.027, 1.658, 0.003, 0.003, -0.0990);
        let pale = tinted(TextureId::PaleSkin, v(1.25, 1.30, 0.95));
        s.cap(pale, &glint, v(side * 0.3, 0.0, -1.0), HIDE_METRES);
        // The brow hangs over it.
        rod(
            &mut s,
            |_| skin.dimmed(0.55),
            &[
                v(side * 0.004, 1.679, -0.096),
                v(side * 0.030, 1.682, -0.094),
                v(side * 0.056, 1.675, -0.073),
            ],
            &[0.004, 0.005, 0.003],
            5,
            HIDE_METRES,
            (true, true),
        );
        // The cheek sunk under the bone.
        let cheek = patch(side * 0.043, 1.612, 0.008, 0.024, -0.0872);
        s.cap(
            skin.dimmed(0.68),
            &cheek,
            v(side * 0.7, 0.0, -1.0),
            HIDE_METRES,
        );
    }
    rod(
        &mut s,
        |_| skin.dimmed(0.80),
        &[v(0.0, 1.668, -0.095), v(0.0, 1.632, -0.105)],
        &[0.005, 0.009],
        5,
        HIDE_METRES,
        (false, true),
    );
    // The mouth hangs open, a few broken teeth left in it.
    let mouth = patch(0.003, 1.588, 0.017, 0.019, -0.0880);
    s.cap(pit, &mouth, v(0.0, -0.2, -1.0), HIDE_METRES);
    let tooth = tinted(TextureId::PaleSkin, v(1.05, 0.90, 0.55));
    for (x, low, high) in [
        (-0.007, 1.601, 1.606),
        (0.009, 1.599, 1.605),
        (0.0, 1.570, 1.575),
    ] {
        s.cuboid(
            tooth,
            v(x - 0.002, low, -0.0920),
            v(x + 0.002, high, -0.0870),
            HIDE_METRES,
            &[
                Face::Front,
                Face::Bottom,
                Face::Top,
                Face::Left,
                Face::Right,
            ],
        );
    }

    // Lank hair: a ragged mat over the back and the sides of the skull, the front of it bald, and
    // a few long locks.
    let hair = Paint::of(TextureId::Cloth).dimmed(0.52);
    const SIDES: usize = 16;
    let mut mat = rings(
        UPRIGHT,
        -Vec3::Z,
        &[
            st(1.575, 0.082, 0.104),
            st(1.655, 0.076, 0.103),
            st(1.722, 0.072, 0.094),
        ],
        SIDES,
        0.0,
    );
    for (c, p) in mat[0].iter_mut().enumerate() {
        p.y += 0.055 * fray(230, c);
    }
    // From beside one temple round the back to the other.
    let back: Vec<Vec<Vec3>> = mat.iter().map(|row| row[3..=SIDES - 3].to_vec()).collect();
    sheet(&mut s, &back, |r, c| {
        hair.dimmed(0.85 + 0.35 * fray(r + 231, c))
    });
    let mut crown = rings(
        UPRIGHT,
        -Vec3::Z,
        &[
            st(1.722, 0.072, 0.094),
            st(1.752, 0.052, 0.072),
            st(1.766, 0.012, 0.018),
        ],
        SIDES,
        0.0,
    );
    for row in &mut crown {
        row.truncate(SIDES - 3 + 1);
        row.drain(..3);
    }
    sheet(&mut s, &crown, |r, c| {
        hair.dimmed(0.85 + 0.35 * fray(r + 234, c))
    });
    // A thin tuft over the very top.
    let tuft = rings(
        UPRIGHT,
        -Vec3::Z,
        &[st(1.738, 0.044, 0.060), st(1.763, 0.008, 0.012)],
        SIDES,
        0.0,
    );
    tube(&mut s, &tuft, |_, c| {
        hair.dimmed(0.85 + 0.35 * fray(236, c))
    });
    flat_cap(&mut s, hair, &tuft[1], Vec3::Y, CLOTH_METRES);
    for (k, (turn, length)) in [(0.19, 0.20), (0.27, 0.15), (0.62, 0.17), (0.79, 0.23)]
        .into_iter()
        .enumerate()
    {
        // A turn of 0 is the face.
        let (sin, cos) = sin_cos(TAU * turn);
        let out = |wide: f32, deep: f32, y: f32| v(wide * sin, y, -deep * cos);
        let low = 1.690 - length + 0.02 * fray(237, k);
        bent(
            &mut s,
            hair,
            &[
                out(0.090, 0.108, low),
                out(0.080, 0.104, 1.650),
                out(0.062, 0.086, 1.735),
            ],
            &[0.002, 0.008, 0.008],
            4,
            v(cos, 0.0, sin),
            CLOTH_METRES,
        );
    }
    opaque(s)
}

/// The Husk's club, held in the right hand: a knotted length of wood that thickens to its end,
/// with an iron band and nails round it.
fn club() -> Mesh {
    let mut s = shaper(HUSK_SEED);
    let fist = WRIST + HAND_AXIS * GRIP_ALONG;
    let along = hand_frame().1;
    let at = |t: f32| fist + along * t;
    let wood = Paint::of(TextureId::Wood).dimmed(1.0);
    let iron = plate(1.2);
    rod(
        &mut s,
        |r| wood.dimmed(if r % 2 == 0 { 1.0 } else { 0.85 }),
        &[
            at(-0.14),
            at(-0.10),
            at(0.12),
            at(0.45),
            at(0.66),
            at(0.86),
            at(0.99),
        ],
        &[0.031, 0.022, 0.024, 0.033, 0.056, 0.068, 0.045],
        8,
        HIDE_METRES,
        (true, true),
    );
    rod(
        &mut s,
        |_| iron,
        &[at(0.78), at(0.80), at(0.85), at(0.87)],
        &[0.064, 0.078, 0.080, 0.068],
        8,
        HIDE_METRES,
        (false, false),
    );
    // Nails driven through, their points out.
    let (side, other) = super::shapes::frame(along);
    for (k, height) in [(0, 0.72), (2, 0.72), (4, 0.72), (1, 0.93), (3, 0.93)] {
        let (sin, cos) = sin_cos(TAU * k as f32 / 5.0);
        let out = side * cos + other * sin;
        rod(
            &mut s,
            |_| iron.dimmed(1.2),
            &[at(height) + out * 0.045, at(height) + out * 0.112],
            &[0.011, 0.002],
            4,
            HIDE_METRES,
            (false, false),
        );
    }
    opaque(s)
}

/// The Warden's plate, in the size of the other people, before it is made bigger.
fn dress_warden(parts: &mut [Part]) {
    let helm = helm();
    parts[Joint::Head.index()].mesh.append(&helm);
    let trim = plate(1.9);
    let pivots: Vec<Vec3> = parts.iter().map(|p| p.pivot).collect();
    let line = |from: Joint, to: Joint| (pivots[from.index()], pivots[to.index()]);
    let shine = |r: usize, c: usize, edge: bool| {
        if edge {
            trim.dimmed(0.9 + 0.15 * fray(r + 250, c))
        } else {
            rusted(1.0, r, c)
        }
    };

    // The cuirass, its ridge down the breast, and the collar plate round the neck.
    let mut s = shaper(WARDEN_SEED);
    const BREAST: [(f32, f32, f32); 7] = [
        (1.055, 0.150, 0.112),
        (1.085, 0.158, 0.118),
        (1.140, 0.160, 0.122),
        (1.250, 0.186, 0.142),
        (1.360, 0.200, 0.146),
        (1.420, 0.180, 0.124),
        (1.462, 0.096, 0.092),
    ];
    let stations = BREAST.map(|(y, across, deep)| st(y, across, deep));
    let mut rows = rings(UPRIGHT, -Vec3::Z, &stations, 14, 0.0);
    for (r, row) in rows.iter_mut().enumerate() {
        if (2..6).contains(&r) {
            row[0].z -= 0.026;
        }
    }
    tube(&mut s, &rows, |r, c| {
        if c == 0 {
            trim.dimmed(0.8)
        } else {
            shine(r, c, r == 1)
        }
    });
    band(
        &mut s,
        UPRIGHT,
        &[
            st(1.440, 0.104, 0.100),
            st(1.490, 0.092, 0.092),
            st(1.530, 0.078, 0.082),
        ],
        12,
        |r, c| shine(r + 20, c, r == 0),
    );
    parts[Joint::Chest.index()].mesh.append(&opaque(s));

    // The skirt of lames, the belt and the torn surcoat before and behind.
    let mut s = shaper(WARDEN_SEED);
    for (k, (low, high, wide, deep)) in [
        (0.975, 1.090, 0.166, 0.122),
        (0.915, 1.010, 0.186, 0.136),
        (0.850, 0.945, 0.204, 0.148),
    ]
    .into_iter()
    .enumerate()
    {
        band(
            &mut s,
            UPRIGHT,
            &[
                st(low, wide, deep),
                st(low + 0.016, wide, deep),
                st(high, wide - 0.028, deep - 0.022),
            ],
            12,
            |r, c| shine(r + 30 + 3 * k, c, r == 0),
        );
    }
    band(
        &mut s,
        UPRIGHT,
        &[st(1.040, 0.172, 0.130), st(1.090, 0.168, 0.126)],
        12,
        |_, _| Paint::of(TextureId::Leather).dimmed(0.7),
    );
    let surcoat = tinted(TextureId::Cloth, v(1.05, 0.40, 0.32));
    tatter(
        &mut s,
        11,
        v(0.0, 1.050, -0.146),
        v(0.0, 0.460, -0.178),
        (0.130, 0.165, 0.040),
        surcoat,
    );
    tatter(
        &mut s,
        12,
        v(0.0, 1.050, 0.140),
        v(0.0, 0.380, 0.180),
        (0.230, 0.300, -0.070),
        surcoat.dimmed(0.85),
    );
    parts[Joint::Pelvis.index()].mesh.append(&opaque(s));

    // Pauldrons: a broad cap over each shoulder and two lames below it.
    let arm = line(Joint::RightUpperArm, Joint::RightForearm);
    let mut s = shaper(WARDEN_SEED);
    let cap = rings(
        arm,
        -Vec3::Z,
        &[
            st(-0.36, 0.020, 0.022),
            st(-0.27, 0.080, 0.088),
            st(-0.08, 0.116, 0.120),
            st(0.14, 0.112, 0.112),
            st(0.22, 0.106, 0.106),
        ],
        12,
        0.0,
    );
    tube(&mut s, &cap, |r, c| shine(r + 40, c, r == 3));
    flat_cap(
        &mut s,
        plate(1.0),
        &cap[0],
        middle(&cap[0]) - middle(&cap[1]),
        HIDE_METRES,
    );
    // The inside of the shoulder cap, dark, so that it is not seen through from below.
    let mut under = [cap[4].clone(), cap[2].clone()];
    let centre = middle(&under[0]);
    for p in &mut under[0] {
        *p = centre + (*p - centre) * 0.97;
    }
    tube(&mut s, &under, |_, _| plate(0.35));
    for (k, (low, radius)) in [(0.36, 0.090), (0.50, 0.078)].into_iter().enumerate() {
        band(
            &mut s,
            arm,
            &[
                st(low - 0.18, radius - 0.022, radius - 0.022),
                st(low - 0.02, radius, radius),
                st(low, radius, radius),
            ],
            10,
            |r, c| shine(r + 50 + 3 * k, c, r == 2),
        );
    }
    // The upper arm and the couter at the elbow.
    band(
        &mut s,
        arm,
        &[st(0.30, 0.066, 0.068), st(0.90, 0.052, 0.054)],
        10,
        |r, c| shine(r + 60, c, false),
    );
    band(
        &mut s,
        arm,
        &[
            st(0.86, 0.044, 0.046),
            st_ahead(1.00, 0.066, 0.072, -0.012),
            st(1.12, 0.036, 0.038),
        ],
        8,
        |r, c| shine(r + 66, c, r == 1),
    );
    wear_both(parts, Joint::RightUpperArm, &opaque(s));

    // The vambraces, flaring at the wrist into the gauntlets' cuffs.
    let mut s = shaper(WARDEN_SEED);
    band(
        &mut s,
        line(Joint::RightForearm, Joint::RightHand),
        &[
            st(0.04, 0.052, 0.054),
            st(0.30, 0.056, 0.060),
            st(0.70, 0.043, 0.045),
            st(0.78, 0.062, 0.064),
            st(1.06, 0.046, 0.048),
        ],
        10,
        |r, c| shine(r + 70, c, r == 3),
    );
    wear_both(parts, Joint::RightForearm, &opaque(s));

    // Cuisses over the thighs.
    let mut s = shaper(WARDEN_SEED);
    band(
        &mut s,
        line(Joint::RightThigh, Joint::RightShin),
        &[
            st(-0.02, 0.082, 0.086),
            st(0.14, 0.100, 0.106),
            st(0.20, 0.090, 0.096),
            st(0.62, 0.078, 0.082),
            st(0.96, 0.060, 0.062),
        ],
        10,
        |r, c| shine(r + 80, c, r == 1),
    );
    wear_both(parts, Joint::RightThigh, &opaque(s));

    // Greaves with their knee cops.
    let shin = line(Joint::RightShin, Joint::RightFoot);
    let mut s = shaper(WARDEN_SEED);
    band(
        &mut s,
        shin,
        &[
            st(0.02, 0.058, 0.062),
            st(0.18, 0.064, 0.072),
            st(0.72, 0.048, 0.050),
            st(0.94, 0.056, 0.060),
            st(1.04, 0.050, 0.054),
        ],
        10,
        |r, c| shine(r + 90, c, r == 3),
    );
    band(
        &mut s,
        shin,
        &[
            st_ahead(-0.12, 0.030, 0.020, 0.052),
            st_ahead(0.02, 0.064, 0.048, 0.042),
            st_ahead(0.16, 0.030, 0.020, 0.058),
        ],
        8,
        |r, c| shine(r + 96, c, r == 1),
    );
    wear_both(parts, Joint::RightShin, &opaque(s));
}

/// The closed helm: a tall round skull, a dark slit to see through, a brow, a nose ridge and a
/// crest.
fn helm() -> Mesh {
    let mut s = shaper(WARDEN_SEED);
    let trim = plate(1.9);
    const SKULL: [Station; 7] = [
        st(1.505, 0.092, 0.100),
        st(1.545, 0.090, 0.108),
        st(1.640, 0.096, 0.116),
        st(1.700, 0.098, 0.116),
        st(1.748, 0.086, 0.102),
        st(1.780, 0.056, 0.068),
        st(1.796, 0.012, 0.014),
    ];
    let rows = rings(UPRIGHT, -Vec3::Z, &SKULL, 14, 0.0);
    tube(&mut s, &rows, |r, c| {
        if r == 0 {
            trim.dimmed(0.8)
        } else {
            rusted(1.0, r + 100, c)
        }
    });
    let top = &rows[SKULL.len() - 1];
    flat_cap(&mut s, plate(1.0), top, Vec3::Y, HIDE_METRES);
    // The slit, a strip of the dark just proud of the face, and the breathing holes under it.
    let strip = |low: f32, high: f32, spread: f32, proud: f32| -> Vec<Vec<Vec3>> {
        [low, high]
            .map(|y| {
                (0..7)
                    .map(|c| {
                        let (sin, cos) = sin_cos(spread * (c as f32 / 3.0 - 1.0));
                        v((0.096 + proud) * sin, y, -(0.116 + proud) * cos)
                    })
                    .collect()
            })
            .into()
    };
    let dark = plate(0.05);
    sheet(
        &mut s,
        &strip(1.652, 1.678, 62.0 * DEGREE, 0.004),
        |_, _| dark,
    );
    for x in [-0.040, -0.020, 0.020, 0.040] {
        let z = -0.114 + 5.0 * x * x;
        s.cuboid(
            dark,
            v(x - 0.005, 1.562, z - 0.003),
            v(x + 0.005, 1.610, z + 0.008),
            HIDE_METRES,
            &[Face::Front, Face::Left, Face::Right, Face::Top],
        );
    }
    // The brow over the slit and the ridge down the middle.
    let brow: Vec<Vec3> = strip(1.690, 1.690, 70.0 * DEGREE, 0.006).swap_remove(0);
    rod(
        &mut s,
        |_| trim,
        &brow,
        &[0.008; 7],
        5,
        HIDE_METRES,
        (true, true),
    );
    rod(
        &mut s,
        |_| trim,
        &[v(0.0, 1.648, -0.122), v(0.0, 1.530, -0.110)],
        &[0.011, 0.008],
        5,
        HIDE_METRES,
        (true, true),
    );
    bent(
        &mut s,
        trim.dimmed(0.85),
        &[
            v(0.0, 1.700, -0.118),
            v(0.0, 1.772, -0.092),
            v(0.0, 1.818, -0.010),
            v(0.0, 1.795, 0.072),
            v(0.0, 1.700, 0.120),
        ],
        &[0.009, 0.014, 0.017, 0.014, 0.008],
        6,
        Vec3::X,
        HIDE_METRES,
    );
    opaque(s)
}

/// The Warden's maul, in its size, held in the right hand: a long iron haft wrapped where the two
/// hands hold it, and a great iron head across its end with a spike past it.
fn maul() -> Mesh {
    let mut s = shaper(WARDEN_SEED);
    let fist = (WRIST + HAND_AXIS * GRIP_ALONG) * WARDEN_SCALE;
    let along = hand_frame().1;
    let across = HAND_AXIS.normalize();
    let at = |t: f32| fist + along * t;
    let iron = plate(1.2);
    let trim = plate(1.9);
    let leather = Paint::of(TextureId::Leather).dimmed(0.8);
    rod(
        &mut s,
        |_| iron,
        &[at(-0.60), at(-0.54), at(-0.52), at(MAUL_HEAD)],
        &[0.030, 0.060, 0.036, 0.040],
        8,
        CLOTH_METRES,
        (true, false),
    );
    for centre in [0.0, -LEFT_GRIP] {
        rod(
            &mut s,
            |r| leather.dimmed(if r % 2 == 0 { 0.8 } else { 1.1 }),
            &[
                at(centre - 0.10),
                at(centre - 0.05),
                at(centre),
                at(centre + 0.05),
                at(centre + 0.10),
            ],
            &[0.044, 0.049, 0.045, 0.049, 0.044],
            8,
            HIDE_METRES,
            (true, true),
        );
    }
    let head = at(MAUL_HEAD);
    let barrel = |t: f32| head + across * t;
    rod(
        &mut s,
        |r| rusted(1.0, r + 120, r),
        &[
            barrel(-0.31),
            barrel(-0.25),
            barrel(-0.16),
            barrel(0.16),
            barrel(0.25),
            barrel(0.31),
        ],
        &[0.125, 0.180, 0.160, 0.160, 0.180, 0.125],
        8,
        CLOTH_METRES,
        (true, true),
    );
    for centre in [-0.21, 0.21] {
        rod(
            &mut s,
            |_| trim,
            &[barrel(centre - 0.03), barrel(centre), barrel(centre + 0.03)],
            &[0.180, 0.196, 0.180],
            8,
            CLOTH_METRES,
            (false, false),
        );
    }
    // The collar under the head and the spike past it.
    rod(
        &mut s,
        |_| trim,
        &[at(MAUL_HEAD - 0.26), at(MAUL_HEAD - 0.18)],
        &[0.048, 0.072],
        8,
        CLOTH_METRES,
        (true, false),
    );
    rod(
        &mut s,
        |_| iron.dimmed(1.2),
        &[
            at(MAUL_HEAD + 0.12),
            at(MAUL_HEAD + 0.22),
            at(MAUL_HEAD + 0.45),
        ],
        &[0.075, 0.042, 0.004],
        6,
        CLOTH_METRES,
        (false, false),
    );
    opaque(s)
}

#[cfg(test)]
mod tests {
    use super::super::mesh::Aabb;
    use super::super::shapes::assert_faces_outward;
    use super::*;

    const BOTH: [WalkerKind; 2] = [WalkerKind::Husk, WalkerKind::Warden];

    const WALKING: Walk = Walk {
        stride: 0.8,
        gait: 1.0,
    };

    /// The attacks of a walker, each as whether it sweeps, its impact and its reach.
    fn attacks(kind: WalkerKind) -> Vec<(bool, f32, f32)> {
        match kind {
            WalkerKind::Husk => vec![(false, HUSK_IMPACT, HUSK_REACH)],
            WalkerKind::Warden => vec![
                (false, WARDEN_SMASH_IMPACT, WARDEN_SMASH_REACH),
                (true, WARDEN_SWEEP_IMPACT, WARDEN_SWEEP_REACH),
            ],
        }
    }

    fn plain(walker: &Walker, act: Act, progress: f32, time: f32) -> Vec<Mat4> {
        walker.pose(act, progress, time, Walk::NONE, false, Jolt::NONE)
    }

    fn placed(walker: &Walker, pose: &[Mat4], joint: Joint) -> Vec<Vec3> {
        let matrix = pose[joint.index()];
        let mesh = &walker.parts[joint.index()].mesh;
        let vertices = mesh.vertices.iter();
        vertices
            .map(|v| matrix.transform_point3(v.position()))
            .collect()
    }

    fn bounds(walker: &Walker, pose: &[Mat4]) -> Aabb {
        let points = Joint::ALL.map(|joint| placed(walker, pose, joint));
        Aabb::from_points(points.into_iter().flatten()).expect("it has vertices")
    }

    fn assert_same(a: &[Mat4], b: &[Mat4], what: &str) {
        for (k, (x, y)) in a.iter().zip(b).enumerate() {
            assert!(x.abs_diff_eq(*y, 1e-4), "{what}: part {k}: {x} and {y}");
        }
    }

    #[test]
    fn each_walker_is_the_same_twice_valid_faces_outward_and_within_its_budget() {
        for (kind, budget) in [
            (WalkerKind::Husk, HUSK_BUDGET),
            (WalkerKind::Warden, WARDEN_BUDGET),
        ] {
            let (walker, again) = (Walker::new(kind), Walker::new(kind));
            assert_eq!(walker, again);
            assert_eq!(walker.parts.len(), Joint::ALL.len());
            for (part, joint) in walker.parts.iter().zip(Joint::ALL) {
                assert_eq!(part.mesh.validate(), Ok(()), "{kind:?} {joint:?}");
                assert_eq!(part.parent, joint.parent().map(Joint::index));
                assert_faces_outward(&part.mesh);
                for v in &part.mesh.vertices {
                    assert!(
                        v.tint.iter().all(|c| (0.0..=2.6).contains(c)),
                        "{kind:?} {joint:?}: a tint of {:?}",
                        v.tint
                    );
                }
            }
            for (part, twin) in walker.parts.iter().zip(&again.parts) {
                assert_eq!(part.mesh.vertex_bytes(), twin.mesh.vertex_bytes());
                assert_eq!(part.mesh.index_bytes(), twin.mesh.index_bytes());
            }
            let triangles = walker.triangle_count();
            assert!(triangles <= budget, "{kind:?}: {triangles} of {budget}");
        }
    }

    #[test]
    fn every_pose_is_finite_and_its_parts_stay_joined() {
        for kind in BOTH {
            let walker = Walker::new(kind);
            let jolts = [
                Jolt::NONE,
                Jolt {
                    progress: 0.2,
                    strength: 1.0,
                },
            ];
            for act in Act::ALL {
                for step in 0..=10 {
                    for (walk, sweep, jolt) in [
                        (Walk::NONE, false, jolts[0]),
                        (WALKING, true, jolts[1]),
                        (WALKING, false, jolts[0]),
                    ] {
                        let p = step as f32 / 10.0;
                        let pose = walker.pose(act, p, 3.3, walk, sweep, jolt);
                        assert_eq!(pose.len(), walker.parts.len());
                        for (part, joint) in walker.parts.iter().zip(Joint::ALL) {
                            let matrix = pose[joint.index()];
                            assert!(matrix.is_finite(), "{kind:?} {act:?} {p}");
                            // A part turns about a point that its parent holds.
                            if let Some(parent) = joint.parent() {
                                let gap = matrix.transform_point3(part.pivot)
                                    - pose[parent.index()].transform_point3(part.pivot);
                                assert!(
                                    gap.length() < 1e-4,
                                    "{kind:?} {act:?} {p}: {joint:?} is {} off",
                                    gap.length()
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_pose_depends_only_on_what_it_is_given() {
        for kind in BOTH {
            let walker = Walker::new(kind);
            let pose = |w: &Walker| w.pose(Act::Windup, 0.4, 7.1, WALKING, true, Jolt::NONE);
            assert_eq!(pose(&walker), pose(&Walker::new(kind)));
        }
    }

    #[test]
    fn the_poses_meet_at_every_boundary() {
        let jolt = Jolt {
            progress: 0.3,
            strength: 0.8,
        };
        for kind in BOTH {
            let walker = Walker::new(kind);
            for sweep in [false, true] {
                for time in [0.0, 0.4, 9.99, 250.0] {
                    for (walk, jolt) in [(Walk::NONE, Jolt::NONE), (WALKING, jolt)] {
                        let at = |act, p| walker.pose(act, p, time, walk, sweep, jolt);
                        for (what, ended, begun) in [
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
                            ("sleep into rise", at(Act::Sleep, 0.0), at(Act::Rise, 0.0)),
                            ("rise into idle", at(Act::Rise, 1.0), at(Act::Idle, 0.0)),
                            ("idle into sink", at(Act::Idle, 0.0), at(Act::Sink, 0.0)),
                            ("sink into sleep", at(Act::Sink, 1.0), at(Act::Sleep, 0.0)),
                        ] {
                            let what = format!("{kind:?} {what}, time {time}, sweep {sweep}");
                            assert_same(&ended, &begun, &what);
                        }
                    }
                    // A flinch and a death take no jolt: they begin and end at the plain pose.
                    let at = |act, p| walker.pose(act, p, time, Walk::NONE, sweep, Jolt::NONE);
                    let idle = at(Act::Idle, 0.0);
                    assert_same(&at(Act::Flinch, 0.0), &idle, "a flinch begins");
                    assert_same(&at(Act::Flinch, 1.0), &idle, "a flinch ends");
                    assert_same(&at(Act::Die, 0.0), &idle, "a death begins");
                }
            }
        }
    }

    #[test]
    fn the_head_of_each_attacks_weapon_lands_at_its_reach_and_not_before_its_impact() {
        for kind in BOTH {
            let walker = Walker::new(kind);
            for (sweep, impact, reach) in attacks(kind) {
                let head = |p: f32| {
                    let pose = walker.pose(Act::Strike, p, 1.0, Walk::NONE, sweep, Jolt::NONE);
                    walker.weapon_head(&pose)
                };
                let landed = head(impact);
                let far = Vec3::new(landed.x, 0.0, landed.z).length();
                assert!(
                    (far - reach).abs() <= 0.35,
                    "{kind:?}, sweep {sweep}: {far} m against {reach}"
                );
                assert!(
                    landed.z < 0.0 && landed.x.abs() < 0.4,
                    "ahead of it: {landed}"
                );
                if sweep {
                    continue;
                }
                assert!(landed.y < 0.55, "{kind:?}: the head is down: {landed}");
                for k in 0..10 {
                    let before = head(impact * k as f32 / 10.0);
                    assert!(before.y > landed.y + 0.2, "{kind:?} step {k}: {before}");
                }
                // It stays where it landed through the strike and into the recovery.
                assert!((head(1.0) - landed).length() < 0.01);
            }
        }
    }

    #[test]
    fn the_sweep_takes_the_head_through_its_whole_angle_at_its_reach() {
        let walker = Walker::warden();
        let (mut right, mut left) = (0.0f32, 0.0f32);
        let mut last = f32::MAX;
        for k in 0..=60 {
            let p = k as f32 / 60.0;
            let pose = walker.pose(Act::Strike, p, 1.0, Walk::NONE, true, Jolt::NONE);
            let head = walker.weapon_head(&pose);
            let azimuth = head.x.atan2(-head.z);
            // It goes one way only, from the right to the left.
            assert!(azimuth < last + 1e-3, "step {k}: {azimuth} after {last}");
            last = azimuth;
            if azimuth.abs() <= WARDEN_SWEEP_SIDE + 0.02 {
                right = right.max(azimuth);
                left = left.min(azimuth);
                let far = Vec3::new(head.x, 0.0, head.z).length();
                assert!(
                    (far - WARDEN_SWEEP_REACH).abs() <= 0.35,
                    "step {k}: {far} m"
                );
                assert!((0.6..1.9).contains(&head.y), "step {k}: {} m up", head.y);
            }
        }
        assert!(right > WARDEN_SWEEP_SIDE - 5.0 * DEGREE, "{right}");
        assert!(left < -(WARDEN_SWEEP_SIDE - 5.0 * DEGREE), "{left}");
    }

    #[test]
    fn the_wardens_two_hands_stay_on_the_haft_while_it_fights() {
        let walker = Walker::warden();
        let left_fist = (WRIST + HAND_AXIS * GRIP_ALONG) * Vec3::new(-1.0, 1.0, 1.0);
        let haft = hand_frame().1;
        for sweep in [false, true] {
            for act in [Act::Idle, Act::Windup, Act::Strike, Act::Recover] {
                for k in 0..=10 {
                    let p = k as f32 / 10.0;
                    let pose = walker.pose(act, p, 1.0, WALKING, sweep, Jolt::NONE);
                    let hand = pose[Joint::RightHand.index()];
                    let from = hand.transform_point3(walker.fist() - haft);
                    let to = hand.transform_point3(walker.fist() + haft);
                    let along = (to - from).normalize();
                    let left =
                        pose[Joint::LeftHand.index()].transform_point3(left_fist * WARDEN_SCALE);
                    let off = (left - from) - along * along.dot(left - from);
                    assert!(
                        off.length() < 0.10,
                        "{act:?} {p}, sweep {sweep}: the left hand is {} m off",
                        off.length()
                    );
                }
            }
        }
    }

    #[test]
    fn a_planted_foot_stays_on_its_spot_as_the_walker_goes_on() {
        for (kind, cycle) in [
            (WalkerKind::Husk, HUSK_CYCLE),
            (WalkerKind::Warden, WARDEN_CYCLE),
        ] {
            let walker = Walker::new(kind);
            let ankle = walker.parts[Joint::RightFoot.index()].pivot;
            // Where the right ankle is on the ground when the walker has walked `stride` metres
            // toward -z.
            let spot = |stride: f32| {
                let walk = Walk { stride, gait: 1.0 };
                let pose = walker.pose(Act::Idle, 0.0, 0.0, walk, false, Jolt::NONE);
                pose[Joint::RightFoot.index()].transform_point3(ankle) - Vec3::Z * stride
            };
            let first = spot(0.02 * cycle);
            for k in 1..=10 {
                let now = spot((0.02 + 0.058 * k as f32) * cycle);
                assert!(
                    (now - first).length() < 0.02,
                    "{kind:?}: {first} then {now}"
                );
            }
            // And it is lifted and set down ahead in the rest of the cycle.
            let lifted = spot(0.81 * cycle);
            assert!(lifted.y > first.y + 0.03, "{kind:?}: {lifted}");
            let next = spot(1.02 * cycle);
            assert!(
                (first.z - next.z - cycle).abs() < 0.02,
                "{kind:?}: {first} {next}"
            );
        }
    }

    #[test]
    fn the_feet_of_a_standing_or_striking_walker_are_on_the_ground() {
        for kind in BOTH {
            let walker = Walker::new(kind);
            for (act, p) in [
                (Act::Sleep, 0.0),
                (Act::Idle, 0.0),
                (Act::Windup, 1.0),
                (Act::Strike, 1.0),
                (Act::Recover, 0.6),
            ] {
                for sweep in [false, true] {
                    let pose = walker.pose(act, p, 1.0, Walk::NONE, sweep, Jolt::NONE);
                    for foot in [Joint::RightFoot, Joint::LeftFoot] {
                        let low = placed(&walker, &pose, foot)
                            .into_iter()
                            .fold(f32::MAX, |low, point| low.min(point.y));
                        assert!(
                            (-0.05..0.05).contains(&low),
                            "{kind:?} {act:?} sweep {sweep}: {foot:?} is at {low}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_husk_is_a_stooped_person_and_the_warden_towers_over_it() {
        let top = |kind, joint| {
            let walker = Walker::new(kind);
            let pose = plain(&walker, Act::Idle, 0.0, 0.0);
            placed(&walker, &pose, joint)
                .into_iter()
                .fold(f32::MIN, |top, point| top.max(point.y))
        };
        let husk = top(WalkerKind::Husk, Joint::Head);
        let warden = top(WalkerKind::Warden, Joint::Head);
        assert!((1.45..1.70).contains(&husk), "{husk} m");
        assert!((2.20..2.50).contains(&warden), "{warden} m");
    }

    #[test]
    fn a_dead_walker_lies_down_and_ends_under_the_ground() {
        for kind in BOTH {
            let walker = Walker::new(kind);
            let standing = bounds(&walker, &plain(&walker, Act::Idle, 0.0, 1.0));
            let lying = bounds(&walker, &plain(&walker, Act::Die, FALL, 1.0));
            assert!(
                lying.max.y < 0.4 * standing.max.y,
                "{kind:?}: {}",
                lying.max.y
            );
            assert!(
                lying.min.y > -0.2,
                "{kind:?} lies on the ground: {}",
                lying.min.y
            );
            let gone = bounds(&walker, &plain(&walker, Act::Die, 1.0, 1.0));
            assert!(gone.max.y <= 0.0, "{kind:?}: {} m over", gone.max.y);
        }
    }

    #[test]
    fn the_weapon_passes_clear_of_the_head_and_the_trunk_as_it_is_brought_up_and_lowered() {
        for kind in BOTH {
            let walker = Walker::new(kind);
            let weapon = match kind {
                WalkerKind::Husk => club(),
                WalkerKind::Warden => maul(),
            };
            // Points all over the weapon, its long haft's too, which has few vertices.
            let mut points = Vec::new();
            for triangle in weapon.indices.as_chunks::<3>().0 {
                let [a, b, c] = triangle.map(|k| weapon.vertices[k as usize].position());
                const CUTS: usize = 24;
                for i in 0..=CUTS {
                    for j in 0..=CUTS - i {
                        let (u, v) = (i as f32 / CUTS as f32, j as f32 / CUTS as f32);
                        points.push(a + (b - a) * u + (c - a) * v);
                    }
                }
            }
            // The boxes of the head, the neck and the trunk in the rest pose, clothes and all;
            // what hangs from the hips below them is left out.
            let boxes = [Joint::Head, Joint::Neck, Joint::Chest, Joint::Pelvis].map(|joint| {
                let part = &walker.parts[joint.index()];
                let mut bounds = part.mesh.bounds().expect("a part has vertices");
                if joint == Joint::Pelvis {
                    bounds.min.y = part.pivot.y;
                }
                (joint, bounds)
            });
            for act in [Act::Rise, Act::Sink] {
                for step in 0..=40 {
                    let p = step as f32 / 40.0;
                    let pose = plain(&walker, act, p, 1.0);
                    let hand = pose[Joint::RightHand.index()];
                    for (joint, bounds) in boxes {
                        let into = pose[joint.index()].inverse() * hand;
                        let inside = points
                            .iter()
                            .filter(|&&point| bounds.contains(into.transform_point3(point)))
                            .count();
                        assert_eq!(inside, 0, "{kind:?} {act:?} {p}: in the {joint:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_dead_walker_sinks_all_of_a_piece() {
        for kind in BOTH {
            let walker = Walker::new(kind);
            let lying = plain(&walker, Act::Die, FALL, 1.0);
            for p in [0.75, 0.85, 1.0] {
                let sunk = plain(&walker, Act::Die, p, 1.0);
                let pelvis = Joint::Pelvis.index();
                let down = lying[pelvis].w_axis.y - sunk[pelvis].w_axis.y;
                assert!(down > 0.0, "{kind:?} {p}: sunk by {down}");
                let gone = Mat4::from_translation(Vec3::NEG_Y * down);
                let lowered: Vec<Mat4> = lying.iter().map(|m| gone * *m).collect();
                assert_same(&sunk, &lowered, &format!("{kind:?} {p}"));
            }
        }
    }

    #[test]
    fn a_blow_throws_a_walker_back_and_a_flinch_is_the_whole_of_it() {
        for kind in BOTH {
            let walker = Walker::new(kind);
            let head = |pose: &[Mat4]| {
                pose[Joint::Head.index()].transform_point3(walker.parts[Joint::Head.index()].pivot)
            };
            let still = head(&plain(&walker, Act::Idle, 0.0, 1.0));
            let blow = Jolt {
                progress: 0.2,
                strength: 1.0,
            };
            let jolted = walker.pose(Act::Idle, 0.0, 1.0, Walk::NONE, false, blow);
            assert!(head(&jolted).z > still.z + 0.08, "{kind:?}");
            assert_same(
                &jolted,
                &plain(&walker, Act::Flinch, 0.2, 1.0),
                "the flinch's peak",
            );
            // A flinch and a death move on their own.
            for act in [Act::Flinch, Act::Die] {
                assert_eq!(
                    walker.pose(act, 0.3, 1.0, Walk::NONE, false, blow),
                    plain(&walker, act, 0.3, 1.0)
                );
            }
        }
    }
}
