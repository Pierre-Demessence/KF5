//! The stranger: a weathered man in a hooded cloak who sits on his rock by a small fire. He is the
//! people's rig ([`super::humanoid`]) with a body, a face and clothes of his own, in a pose that
//! sits.
//!
//! **The frame.** The origin is on the ground at the middle of his rock, y up and his front toward
//! -z. He sits on the rock's front edge, [`SEAT_HEIGHT`] above the ground, with his boots on the
//! ground in front of it, his body bent forward and his hands at his knees.
//!
//! **The parts** are the sixteen of [`Joint`], in their order. A part's mesh is made in the
//! figure's rest pose, standing, and holds the piece of the body with the clothes it carries, so a
//! frame draws sixteen meshes. The cloth over his lap is the exception: it is shaped as he sits and
//! belongs to the pelvis, which only moves. What the clothes cover is painted as cloth, so that no
//! skin shows where a turned joint opens a seam.
//!
//! **The pose** ([`Stranger::pose`]) is where he sits, his breath and his [`Gaze`]: the way his
//! face looks, which the neck and the head share. The arms and the legs are laid from the body to
//! the places where the joints are as he sits ([`ELBOW_AT`] and the others), each by the shortest
//! turn.
//!
//! Pure: only exactly rounded float operations and the trigonometry of [`super::trig`], so the
//! same arguments always give the same bytes.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use glam::{Mat4, Quat, Vec2, Vec3, Vec4};

use super::creatures::{Part, SKIN_METRES, clock, pitch_matrix};
use super::humanoid::{
    ANKLE, ELBOW, HAND_AXIS, HIP, Joint, KNEE, SHOULDER, Station, WAIST, WRIST, body_parts, boots,
    chest_at, mirrored, posed, rings, st, st_ahead,
};
use super::items::{CLOTH_METRES, HIDE_METRES, flat_cap, loft_uv, middle, rod};
use super::mesh::Mesh;
use super::noise::{hash, unit};
use super::shapes::{Light, Paint, Shaper};
use super::textures::TextureId;
use super::trig::sin_cos;

/// The most triangles of the stranger, all his parts together.
pub const STRANGER_BUDGET: usize = 3200;
/// How high the seat is above the ground at its middle, in metres: the flat top of his rock.
pub const SEAT_HEIGHT: f32 = 0.50;
/// How high his eyes are above the ground as he looks straight ahead, in metres.
pub const EYES_HEIGHT: f32 = 1.31;
/// How far in front of his rock's middle his eyes are then, in metres: he sits on its edge and
/// leans forward.
pub const EYES_AHEAD: f32 = 0.85;
/// How far his face turns to each side and up or down at most, in radians: past it he would look
/// over his shoulder.
pub const TURN_LIMIT: f32 = 75.0 * DEGREE;
pub const TILT_LIMIT: f32 = 35.0 * DEGREE;

const DEGREE: f32 = PI / 180.0;
const SEED: u32 = 0x6f72_7265;
/// How high above the ground the dark of the ground contact reaches on him, in metres.
const CONTACT: f32 = 0.2;

/// Which way his face looks, from his own front: `turn` grows to his right, `tilt` grows up, both in
/// radians.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gaze {
    pub turn: f32,
    pub tilt: f32,
}

impl Gaze {
    /// Straight ahead of him and level.
    pub const AHEAD: Gaze = Gaze {
        turn: 0.0,
        tilt: 0.0,
    };

    /// The gaze `share` of the way from this one to `other`.
    pub fn toward(self, other: Gaze, share: f32) -> Gaze {
        Gaze {
            turn: self.turn + (other.turn - self.turn) * share,
            tilt: self.tilt + (other.tilt - self.tilt) * share,
        }
    }

    /// The gaze held to what his neck can do.
    pub fn limited(self) -> Gaze {
        Gaze {
            turn: self.turn.clamp(-TURN_LIMIT, TURN_LIMIT),
            tilt: self.tilt.clamp(-TILT_LIMIT, TILT_LIMIT),
        }
    }
}

// ---- The pose ----

// The places below go together: a seat of another height wants them all moved with it.

/// How far his pelvis is from where it stands: down onto the seat and forward to its edge.
const SIT: Vec3 = Vec3::new(0.0, -0.330, -0.60);
/// How far his back leans forward, and how much a breath adds to it, in radians.
const LEAN: f32 = 21.0 * DEGREE;
const BREATH: f32 = 0.9 * DEGREE;
/// How many breaths he takes in a second.
pub(crate) const BREATH_RATE: f32 = 0.22;
/// Where the joints of his right side are as he sits, in his own frame (the left is the mirror).
const KNEE_AT: Vec3 = Vec3::new(0.190, 0.471, -0.999);
const ANKLE_AT: Vec3 = Vec3::new(0.200, 0.083, -1.124);
const ELBOW_AT: Vec3 = Vec3::new(0.268, 0.780, -0.830);
const WRIST_AT: Vec3 = Vec3::new(0.110, 0.650, -0.962);
/// The way his right hand hangs from the wrist, and his right boot points, in his own frame.
const HAND_TOWARD: Vec3 = Vec3::new(-0.66, -0.36, -0.56);
const BOOT_TOWARD: Vec3 = Vec3::new(0.12, 0.0, -1.0);
/// The share of a gaze that the neck does; the head does the rest.
const NECK_SHARE: f32 = 0.4;

/// A turn about the y axis that takes -z (the front) toward +x (the right) by `angle` radians.
fn yaw_matrix(angle: f32) -> Mat4 {
    let (s, c) = sin_cos(angle);
    Mat4::from_cols(
        Vec4::new(c, 0.0, s, 0.0),
        Vec4::Y,
        Vec4::new(-s, 0.0, c, 0.0),
        Vec4::W,
    )
}

/// The shortest turn that takes the direction `from` to the direction `to`.
fn arc(from: Vec3, to: Vec3) -> Mat4 {
    Mat4::from_quat(Quat::from_rotation_arc(from.normalize(), to.normalize()))
}

/// `turn` seen in a mirror across the plane x = 0: a left joint's turn for the right one's.
fn mirror_turn(turn: Mat4) -> Mat4 {
    let flip = Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0));
    flip * turn * flip
}

/// The stranger: his parts, in the order of [`Joint::ALL`].
#[derive(Clone, Debug, PartialEq)]
pub struct Stranger {
    pub parts: Vec<Part>,
    /// The turn of each limb's joint as he sits.
    seated: [Mat4; 16],
}

impl Default for Stranger {
    fn default() -> Stranger {
        Stranger::new()
    }
}

impl Stranger {
    pub fn new() -> Stranger {
        let mut parts = body_parts(|joint| match joint {
            Joint::Head | Joint::Neck | Joint::RightHand => skin(),
            _ => robe().dimmed(0.55),
        });
        let mut wear = |joint: Joint, mesh: &Mesh| parts[joint.index()].mesh.append(mesh);
        for boot in boots() {
            wear(boot.carrier, &boot.mesh);
        }
        wear(Joint::Head, &face());
        wear(Joint::Head, &hood());
        wear(Joint::Chest, &robe_body());
        wear(Joint::Chest, &mantle());
        wear(Joint::Pelvis, &robe_seat());
        wear(Joint::Pelvis, &lap());
        for (joint, sleeve) in [
            (Joint::RightUpperArm, upper_sleeve()),
            (Joint::RightForearm, fore_sleeve()),
        ] {
            wear(joint, &sleeve);
            wear(joint.mirror(), &mirrored(&sleeve));
        }
        Stranger {
            parts,
            seated: seated_turns(),
        }
    }

    /// His pose at `time` seconds of the play clock, looking along `gaze` (held to
    /// [`TURN_LIMIT`] and [`TILT_LIMIT`]): one model matrix for each part, in his own frame.
    pub fn pose(&self, gaze: Gaze, time: f32) -> Vec<Mat4> {
        let gaze = gaze.limited();
        let lean = LEAN + BREATH * sin_cos(clock(time, BREATH_RATE)).0;
        // How the chest, the neck and the head are turned in his own frame: the neck and the head
        // take the lean back, so that a level gaze is level.
        let chest = pitch_matrix(lean);
        let neck = yaw_matrix(gaze.turn * NECK_SHARE)
            * pitch_matrix(lean * (1.0 - NECK_SHARE) - gaze.tilt * NECK_SHARE);
        let head = yaw_matrix(gaze.turn) * pitch_matrix(-gaze.tilt);
        posed(
            &self.parts,
            Mat4::from_translation(SIT),
            |joint| match joint {
                Joint::Chest => chest,
                Joint::Neck => chest.transpose() * neck,
                Joint::Head => neck.transpose() * head,
                other => self.seated[other.index()],
            },
        )
    }

    /// What of him keeps the fire's light off what is behind him, in his own frame: his body at
    /// rest as one mesh. A ball in the middle of the hood stands for the whole head: the shadow
    /// maps are drawn once, and a face that turns must not lie in the shadow of where the hood was.
    pub fn shadow(&self) -> Mesh {
        let pose = self.pose(Gaze::AHEAD, 0.0);
        let ball = head_ball();
        let mut whole = Mesh::default();
        for ((part, matrix), joint) in self.parts.iter().zip(&pose).zip(Joint::ALL) {
            let source = if joint == Joint::Head {
                &ball
            } else {
                &part.mesh
            };
            let mut placed = source.clone();
            for vertex in &mut placed.vertices {
                vertex.position = matrix.transform_point3(vertex.position()).to_array();
                vertex.normal = matrix.transform_vector3(vertex.normal()).to_array();
            }
            whole.append(&placed);
        }
        whole
    }

    /// How many triangles his parts hold.
    pub fn triangle_count(&self) -> usize {
        self.parts.iter().map(|p| p.mesh.triangle_count()).sum()
    }
}

/// The turn of each limb's joint as he sits, inside what its parent carries: the turn that lays the
/// limb the way it goes, seen from its parent.
fn seated_turns() -> [Mat4; 16] {
    let mut turns = [Mat4::IDENTITY; 16];
    let lean = pitch_matrix(LEAN);
    let shoulder = SIT + WAIST + lean.transform_vector3(SHOULDER - WAIST);
    let hip = SIT + HIP;
    // A chain of limbs from the turn of what carries it: each one's rest direction and its own.
    let mut lay = |parent: Mat4, chain: &[(Joint, Vec3, Vec3)]| {
        let mut carried = parent;
        for &(joint, rest, to) in chain {
            let whole = arc(rest, to);
            let turn = carried.transpose() * whole;
            turns[joint.index()] = turn;
            turns[joint.mirror().index()] = mirror_turn(turn);
            carried = whole;
        }
    };
    lay(
        lean,
        &[
            (Joint::RightUpperArm, ELBOW - SHOULDER, ELBOW_AT - shoulder),
            (Joint::RightForearm, WRIST - ELBOW, WRIST_AT - ELBOW_AT),
            (Joint::RightHand, HAND_AXIS, HAND_TOWARD),
        ],
    );
    lay(
        Mat4::IDENTITY,
        &[
            (Joint::RightThigh, KNEE - HIP, KNEE_AT - hip),
            (Joint::RightShin, ANKLE - KNEE, ANKLE_AT - KNEE_AT),
            (Joint::RightFoot, Vec3::NEG_Z, BOOT_TOWARD),
        ],
    );
    turns
}

// ---- What he is made of ----

fn tinted(texture: TextureId, colour: Vec3) -> Paint {
    Paint {
        colour,
        ..Paint::of(texture)
    }
}

/// Weathered skin.
fn skin() -> Paint {
    tinted(TextureId::PaleSkin, Vec3::new(1.10, 0.86, 0.66))
}

/// The robe under the cloak, and the cloak with its hood, a colder cloth.
fn robe() -> Paint {
    tinted(TextureId::Cloth, Vec3::new(1.42, 1.17, 0.88))
}

fn cloak() -> Paint {
    tinted(TextureId::Cloth, Vec3::new(0.94, 1.12, 1.08))
}

fn hair() -> Paint {
    tinted(TextureId::Cloth, Vec3::new(1.75, 1.72, 1.66))
}

fn shaper() -> Shaper {
    Shaper::new(Light::new(SEED, 0.0, CONTACT))
}

fn opaque(shaper: Shaper) -> Mesh {
    shaper.finish().opaque
}

/// The vertical line through the origin, the axis of the parts of the trunk.
const UPRIGHT: (Vec3, Vec3) = (Vec3::ZERO, Vec3::Y);

/// Lays cloth over `rows` as a closed tube, column `c` of row `r` painted `paint_of(r, c)`.
fn tube(shaper: &mut Shaper, rows: &[Vec<Vec3>], paint_of: impl Fn(usize, usize) -> Paint) {
    shaper.surface_painted(
        |r, c, _| paint_of(r, c),
        rows,
        true,
        loft_uv(rows, true, CLOTH_METRES),
    );
}

/// Lays cloth over `rows` as an open sheet that faces out as [`Shaper::surface`] says.
fn sheet(shaper: &mut Shaper, rows: &[Vec<Vec3>], paint_of: impl Fn(usize, usize) -> Paint) {
    shaper.surface_painted(
        |r, c, _| paint_of(r, c),
        rows,
        false,
        loft_uv(rows, false, CLOTH_METRES),
    );
}

/// A number from -1 to 1 that belongs to a place of a cloth: its frays and its worn patches.
fn fray(row: usize, column: usize) -> f32 {
    unit(hash(SEED, row as i32, column as i32)) * 2.0 - 1.0
}

/// 1 for an even column and -1 for an odd one: the ridges and the valleys of a cloth's folds.
fn ridge(column: usize) -> f32 {
    if column.is_multiple_of(2) { 1.0 } else { -1.0 }
}

/// The features of the face on the bare head: the nose, the brows, the eyes under them and a grey
/// beard.
fn face() -> Mesh {
    let mut shaper = shaper();
    let (skin, hair) = (skin(), hair());
    rod(
        &mut shaper,
        |_| skin.dimmed(0.92),
        &[
            Vec3::new(0.0, 1.676, -0.092),
            Vec3::new(0.0, 1.650, -0.106),
            Vec3::new(0.0, 1.632, -0.112),
        ],
        &[0.007, 0.011, 0.015],
        6,
        SKIN_METRES,
        (false, true),
    );
    for side in [-1.0, 1.0] {
        rod(
            &mut shaper,
            |_| hair.dimmed(0.55),
            &[
                Vec3::new(side * 0.008, 1.683, -0.095),
                Vec3::new(side * 0.034, 1.687, -0.090),
                Vec3::new(side * 0.056, 1.678, -0.070),
            ],
            &[0.008, 0.009, 0.006],
            5,
            CLOTH_METRES,
            (true, true),
        );
        // An eye in its shadow: three almonds one over the other, on the head's slope.
        let almond = |half: Vec2, ahead: f32| -> Vec<Vec3> {
            (0..8)
                .map(|i| {
                    let (sin, cos) = sin_cos(TAU * i as f32 / 8.0);
                    let x = 0.031 + half.x * cos;
                    // The face falls away to the side.
                    let z = -0.0965 - ahead + 9.0 * x * x;
                    Vec3::new(side * x, 1.665 + half.y * sin, z)
                })
                .collect()
        };
        let toward = Vec3::new(side * 0.35, 0.0, -1.0);
        for (half, ahead, bright) in [
            (Vec2::new(0.021, 0.0125), 0.0, 0.48),
            (Vec2::new(0.0125, 0.0050), 0.001, 0.95),
            (Vec2::new(0.0045, 0.0048), 0.002, 0.10),
        ] {
            let paint = skin.dimmed(bright);
            shaper.cap(paint, &almond(half, ahead), toward, SKIN_METRES);
        }
    }
    const BEARD: [Station; 7] = [
        st_ahead(1.395, 0.006, 0.007, 0.092),
        st_ahead(1.435, 0.020, 0.018, 0.086),
        st_ahead(1.490, 0.036, 0.030, 0.074),
        st_ahead(1.540, 0.049, 0.042, 0.060),
        st_ahead(1.580, 0.060, 0.056, 0.044),
        st_ahead(1.608, 0.068, 0.070, 0.028),
        st_ahead(1.622, 0.070, 0.074, 0.022),
    ];
    const LIP: usize = BEARD.len() - 1;
    let mut rows = rings(UPRIGHT, -Vec3::Z, &BEARD, 16, 0.0);
    for row in &mut rows[LIP - 1..] {
        // The beard climbs the cheeks and leaves the mouth's middle under the nose.
        for p in row {
            p.y += 6.0 * p.x * p.x;
        }
    }
    // Locks: bright and dark down the columns.
    tube(&mut shaper, &rows, |r, c| {
        hair.dimmed(0.84 + 0.14 * ridge(c) + 0.06 * fray(r, c))
    });
    for side in [-1.0, 1.0] {
        rod(
            &mut shaper,
            |_| hair.dimmed(0.92),
            &[
                Vec3::new(0.0, 1.621, -0.104),
                Vec3::new(side * 0.022, 1.615, -0.103),
                Vec3::new(side * 0.041, 1.590, -0.092),
            ],
            &[0.009, 0.010, 0.004],
            6,
            CLOTH_METRES,
            (false, true),
        );
    }
    for (row, hint) in [(0, -Vec3::Y), (LIP, Vec3::Y)] {
        flat_cap(
            &mut shaper,
            hair.dimmed(0.7),
            &rows[row],
            hint,
            CLOTH_METRES,
        );
    }
    opaque(shaper)
}

/// The hood's arches, from the rim round the face to the back of the head: how far back each is
/// (z), the height of its middle, half its width and its height above the middle.
const HOOD: [(f32, f32, f32, f32); 7] = [
    (-0.128, 1.622, 0.084, 0.128),
    (-0.112, 1.626, 0.100, 0.146),
    (-0.050, 1.626, 0.118, 0.162),
    (0.020, 1.616, 0.122, 0.162),
    (0.082, 1.596, 0.106, 0.144),
    (0.124, 1.566, 0.068, 0.100),
    (0.138, 1.540, 0.016, 0.026),
];
/// How many points an arch has, and how far round from the top it goes to each side (radians).
const HOOD_POINTS: usize = 13;
const HOOD_SWEEP: f32 = 148.0 * DEGREE;

/// The first `take` arches of the hood, their width and height `size` times the hood's own.
fn arches(size: f32, take: usize) -> Vec<Vec<Vec3>> {
    HOOD[..take]
        .iter()
        .enumerate()
        .map(|(r, &(z, y, half, high))| {
            (0..HOOD_POINTS)
                .map(|c| {
                    let share = c as f32 / (HOOD_POINTS - 1) as f32 * 2.0 - 1.0;
                    let (sin, cos) = sin_cos(HOOD_SWEEP * share);
                    let fold = 1.0 + 0.025 * fray(r + 40, c);
                    Vec3::new(
                        size * half * fold * sin,
                        y + size * high * cos,
                        // The top of the hood hangs over the face and its sides sweep back.
                        z + 0.030 * (1.0 - cos),
                    )
                })
                .collect()
        })
        .collect()
}

/// The hood: a shell of arches, dark inside, open round the face and under the chin, where it goes
/// into the cloak's collar.
fn hood() -> Mesh {
    let mut shaper = shaper();
    let cloth = cloak();
    let outside = arches(1.0, HOOD.len());
    sheet(&mut shaper, &outside, |r, c| {
        cloth.dimmed(if r == 0 {
            0.72
        } else {
            1.0 + 0.10 * fray(r + 20, c)
        })
    });
    // The other way round, to face in.
    let mut inside = arches(0.95, HOOD.len() - 1);
    inside.reverse();
    let rim = inside.len() - 1;
    sheet(&mut shaper, &inside, |r, _| {
        cloth.dimmed(if r == rim { 0.5 } else { 0.22 })
    });
    opaque(shaper)
}

/// The cloak over the shoulders with its collar round the neck, from the ragged hem up.
fn mantle() -> Mesh {
    const COLUMNS: usize = 20;
    const ROWS: [Station; 7] = [
        st_ahead(1.150, 0.340, 0.250, 0.070),
        st_ahead(1.265, 0.330, 0.236, 0.056),
        st_ahead(1.365, 0.302, 0.198, 0.032),
        st_ahead(1.440, 0.246, 0.152, 0.014),
        st_ahead(1.472, 0.160, 0.124, 0.010),
        st_ahead(1.506, 0.118, 0.122, 0.012),
        st_ahead(1.545, 0.104, 0.116, 0.010),
    ];
    // For each row, how deep its folds are and how bright it is: the folds fall from the shoulders.
    const FOLDS: [f32; 7] = [0.050, 0.042, 0.024, 0.008, 0.020, 0.016, 0.010];
    const BRIGHT: [f32; 7] = [0.72, 0.96, 1.05, 1.08, 0.80, 0.92, 0.70];
    let mut shaper = shaper();
    let mut rows = rings(UPRIGHT, -Vec3::Z, &ROWS, COLUMNS, 0.0);
    for (r, row) in rows.iter_mut().enumerate() {
        for (c, p) in row.iter_mut().enumerate() {
            let out = 1.0 + FOLDS[r] * ridge(c) * (0.75 + 0.25 * fray(60, c));
            p.x *= out;
            p.z *= out;
            if r == 0 {
                p.y += 0.022 * fray(61, c);
            }
        }
    }
    let cloth = cloak();
    tube(&mut shaper, &rows, |r, c| {
        cloth.dimmed(BRIGHT[r] * (0.87 + 0.13 * ridge(c)))
    });
    // The hem is seen from below: a dark lining closes it.
    let mut lining = [rows[2].clone(), rows[0].clone()];
    for p in lining.iter_mut().flatten() {
        p.x *= 0.97;
        p.z *= 0.97;
    }
    tube(&mut shaper, &lining, |_, _| cloth.dimmed(0.30));
    // A clasp of old iron holds it under the beard.
    let clasp: Vec<Vec3> = (0..8)
        .map(|i| {
            let (sin, cos) = sin_cos(TAU * i as f32 / 8.0);
            // It lies on the cloak's slope.
            Vec3::new(0.024 * cos, 1.425 + 0.020 * sin, -0.192 + 0.015 * sin)
        })
        .collect();
    let iron = Paint::of(TextureId::RustedIron).dimmed(1.3);
    shaper.cap(iron, &clasp, Vec3::new(0.0, 0.6, -0.8), HIDE_METRES);
    opaque(shaper)
}

/// The robe over the chest, and the belt round its waist.
fn robe_body() -> Mesh {
    const HEIGHTS: [f32; 5] = [1.050, 1.120, 1.200, 1.300, 1.390];
    const BELT: [Station; 2] = [st(1.070, 0.170, 0.132), st(1.115, 0.172, 0.134)];
    let mut shaper = shaper();
    let stations = HEIGHTS.map(|y| {
        let (half, deep) = chest_at(y);
        st(y, half + 0.024, deep + 0.026)
    });
    let rows = rings(UPRIGHT, -Vec3::Z, &stations, 12, 0.0);
    let cloth = robe();
    // The front of every ring is a seam, a little darker: where the robe closes.
    tube(&mut shaper, &rows, |r, c| {
        cloth.dimmed(if c == 0 {
            0.7
        } else {
            0.96 + 0.10 * fray(r + 80, c)
        })
    });
    let belt = rings(UPRIGHT, -Vec3::Z, &BELT, 12, 0.0);
    shaper.surface_painted(
        |_, _, _| Paint::of(TextureId::Leather).dimmed(0.8),
        &belt,
        true,
        loft_uv(&belt, true, HIDE_METRES),
    );
    opaque(shaper)
}

/// The robe round the hips, down to the seat.
fn robe_seat() -> Mesh {
    const ROWS: [Station; 4] = [
        st(0.800, 0.205, 0.150),
        st(0.900, 0.208, 0.158),
        st(1.000, 0.180, 0.142),
        st(1.090, 0.158, 0.120),
    ];
    const BRIGHT: [f32; 4] = [0.62, 0.86, 0.94, 0.80];
    let mut shaper = shaper();
    let rows = rings(UPRIGHT, -Vec3::Z, &ROWS, 12, 0.0);
    let cloth = robe();
    tube(&mut shaper, &rows, |r, c| {
        cloth.dimmed(BRIGHT[r] + 0.08 * fray(r + 90, c))
    });
    opaque(shaper)
}

/// A row of the cloth over his lap, as he sits: the height of the thighs' tops and how far back it
/// is, half its width, how far it sags between the legs, and how far its sides fall and go back.
struct Fold {
    y: f32,
    z: f32,
    half: f32,
    sag: f32,
    fall: f32,
    back: f32,
}

const fn fold(y: f32, z: f32, half: f32, sag: f32, fall: f32, back: f32) -> Fold {
    Fold {
        y,
        z,
        half,
        sag,
        fall,
        back,
    }
}

/// The robe over his lap: a sheet from the waist over both thighs and the knees that hangs to the
/// middle of the shins, shaped as he sits.
fn lap() -> Mesh {
    const COLUMNS: usize = 15;
    const ROWS: [Fold; 9] = [
        fold(0.750, -0.690, 0.130, 0.000, 0.160, 0.000),
        fold(0.710, -0.760, 0.205, 0.010, 0.200, 0.000),
        fold(0.672, -0.850, 0.240, 0.030, 0.190, 0.000),
        fold(0.625, -0.940, 0.262, 0.046, 0.175, 0.000),
        fold(0.582, -1.010, 0.276, 0.054, 0.165, 0.010),
        fold(0.530, -1.062, 0.280, 0.050, 0.160, 0.040),
        fold(0.450, -1.096, 0.280, 0.020, 0.130, 0.085),
        fold(0.360, -1.124, 0.284, 0.000, 0.060, 0.120),
        fold(0.270, -1.146, 0.290, 0.000, 0.000, 0.135),
    ];
    /// The row at the knees: the cloth lies up to it and hangs past it.
    const KNEES: usize = 5;
    const HEM: usize = ROWS.len() - 1;
    let point = |r: usize, c: usize| {
        let row = &ROWS[r];
        let t = c as f32 / (COLUMNS - 1) as f32 * 2.0 - 1.0;
        // The thighs run at 0.62 of the half width: between them the cloth sags and outside them
        // it falls.
        let inner = (1.0 - t.abs() / 0.62).max(0.0);
        let outer = ((t.abs() - 0.70) / 0.30).max(0.0);
        let hanging = r.saturating_sub(KNEES) as f32 / (HEM - KNEES) as f32;
        let frayed = if r == HEM { 0.024 * fray(70, c) } else { 0.0 };
        let y = row.y - row.sag * inner - row.fall * outer * outer.sqrt() + frayed;
        let z = row.z + row.back * outer + hanging * (0.030 * inner - 0.016 * ridge(c));
        // The mesh is the pelvis's, which the pose moves by `SIT`.
        Vec3::new(row.half * t, y, z) - SIT
    };
    let rows: Vec<Vec<Vec3>> = (0..ROWS.len())
        .map(|r| (0..COLUMNS).map(|c| point(r, c)).collect())
        .collect();
    let mut shaper = shaper();
    let cloth = robe();
    // The rows run away from the waist, so they are taken the other way round to face up.
    let over: Vec<Vec<Vec3>> = rows.iter().rev().cloned().collect();
    sheet(&mut shaper, &over, |r, c| {
        let r = HEM - r;
        let valley = if r > KNEES {
            0.87 + 0.13 * ridge(c)
        } else {
            1.0
        };
        cloth.dimmed(valley * (0.94 + 0.10 * fray(r + 100, c)))
    });
    // Its inside shows between the shins.
    sheet(&mut shaper, &rows[KNEES..], |_, _| cloth.dimmed(0.25));
    opaque(shaper)
}

/// The sleeve of the upper arm.
fn upper_sleeve() -> Mesh {
    const ROWS: [Station; 4] = [
        st(-0.10, 0.046, 0.048),
        st(0.14, 0.062, 0.064),
        st(0.60, 0.066, 0.068),
        st(1.06, 0.060, 0.062),
    ];
    let mut shaper = shaper();
    let rows = rings((SHOULDER, ELBOW), -Vec3::Z, &ROWS, 10, 0.0);
    let cloth = robe();
    tube(&mut shaper, &rows, |r, c| {
        cloth.dimmed(0.92 + 0.12 * fray(r + 110, c))
    });
    opaque(shaper)
}

/// The sleeve of the forearm, wide at the cuff, with the dark of its inside behind the wrist.
fn fore_sleeve() -> Mesh {
    const ROWS: [Station; 5] = [
        st(-0.14, 0.030, 0.032),
        st(-0.02, 0.061, 0.063),
        st(0.35, 0.062, 0.064),
        st(0.75, 0.066, 0.070),
        st(1.00, 0.072, 0.078),
    ];
    const CUFF: usize = ROWS.len() - 1;
    let mut shaper = shaper();
    let rows = rings((ELBOW, WRIST), -Vec3::Z, &ROWS, 10, 0.0);
    let cloth = robe();
    tube(&mut shaper, &rows, |r, c| {
        cloth.dimmed(if r == CUFF {
            0.72
        } else {
            0.92 + 0.12 * fray(r + 120, c)
        })
    });
    let cuff = &rows[CUFF];
    let along = (WRIST - ELBOW).normalize();
    let centre = middle(cuff);
    let deep: Vec<Vec3> = cuff
        .iter()
        .map(|&p| centre + (p - centre) * 0.8 - along * 0.06)
        .collect();
    tube(&mut shaper, &[cuff.clone(), deep.clone()], |_, _| {
        cloth.dimmed(0.28)
    });
    flat_cap(&mut shaper, cloth.dimmed(0.12), &deep, along, CLOTH_METRES);
    opaque(shaper)
}

/// A ball in the middle of the head, inside the hood whichever way it turns.
fn head_ball() -> Mesh {
    let stations: Vec<Station> = (0..=6)
        .map(|k| {
            let (sin, cos) = sin_cos(PI * k as f32 / 6.0 - FRAC_PI_2);
            let wide = 0.070 * cos.max(0.05);
            st(1.640 + 0.088 * sin, wide, wide)
        })
        .collect();
    let mut shaper = shaper();
    let rows = rings(UPRIGHT, -Vec3::Z, &stations, 10, 0.0);
    tube(&mut shaper, &rows, |_, _| cloak());
    opaque(shaper)
}

#[cfg(test)]
mod tests {
    use super::super::mesh::Aabb;
    use super::super::shapes::assert_faces_outward;
    use super::*;

    /// His parts' vertices as `pose` puts them.
    fn placed(stranger: &Stranger, gaze: Gaze, joint: Joint) -> Vec<Vec3> {
        let matrix = stranger.pose(gaze, 0.0)[joint.index()];
        let mesh = &stranger.parts[joint.index()].mesh;
        let vertices = mesh.vertices.iter();
        vertices
            .map(|v| matrix.transform_point3(v.position()))
            .collect()
    }

    fn whole(stranger: &Stranger, gaze: Gaze) -> Aabb {
        let points = Joint::ALL.map(|joint| placed(stranger, gaze, joint));
        Aabb::from_points(points.into_iter().flatten()).expect("he has vertices")
    }

    /// Which way his face looks in `gaze`: where the head's front goes.
    fn facing(stranger: &Stranger, gaze: Gaze) -> Vec3 {
        stranger.pose(gaze, 0.0)[Joint::Head.index()].transform_vector3(Vec3::NEG_Z)
    }

    #[test]
    fn he_is_the_same_twice_valid_and_within_his_budget() {
        let stranger = Stranger::new();
        let again = Stranger::new();
        assert_eq!(stranger, again);
        for (part, twin) in stranger.parts.iter().zip(&again.parts) {
            assert_eq!(part.mesh.vertex_bytes(), twin.mesh.vertex_bytes());
        }
        assert_eq!(stranger.parts.len(), Joint::ALL.len());
        for (part, joint) in stranger.parts.iter().zip(Joint::ALL) {
            assert_eq!(part.mesh.validate(), Ok(()), "{joint:?}");
            assert_eq!(part.parent, joint.parent().map(Joint::index));
        }
        let triangles = stranger.triangle_count();
        assert!(triangles <= STRANGER_BUDGET, "{triangles} triangles");
    }

    #[test]
    fn his_parts_face_outward() {
        let stranger = Stranger::new();
        for part in &stranger.parts {
            assert_faces_outward(&part.mesh);
        }
    }

    #[test]
    fn he_sits_on_the_edge_of_the_seat_with_both_boots_on_the_ground() {
        let stranger = Stranger::new();
        let bounds = whole(&stranger, Gaze::AHEAD);
        // Shorter than a man who stands and taller than his rock.
        assert!((1.35..1.60).contains(&bounds.max.y), "{} m", bounds.max.y);
        assert!(bounds.size().x < 0.8, "{} m wide", bounds.size().x);
        let seat = Aabb::from_points(placed(&stranger, Gaze::AHEAD, Joint::Pelvis)).unwrap();
        // The hips are pressed a little into the rock's top, which hides their open end.
        let hips = SIT.y + 0.800;
        assert!((-0.05..0.0).contains(&(hips - SEAT_HEIGHT)), "{hips}");
        assert!(seat.max.y > SEAT_HEIGHT + 0.2);
        for foot in [Joint::RightFoot, Joint::LeftFoot] {
            let boot = Aabb::from_points(placed(&stranger, Gaze::AHEAD, foot)).unwrap();
            assert!(boot.min.y.abs() < 0.02, "{foot:?} is at {}", boot.min.y);
            assert!(boot.max.z < -0.95, "{foot:?} is under the rock's rim");
            // The boots are inside what the rock's circle keeps the player out of (its 1.1 m and
            // the player's 0.3 m).
            assert!(boot.min.z > -1.42, "{foot:?} reaches {}", boot.min.z);
        }
    }

    #[test]
    fn his_two_sides_are_mirrored_and_his_limbs_keep_their_joints_together() {
        let stranger = Stranger::new();
        let pose = stranger.pose(Gaze::AHEAD, 0.0);
        let at = |joint: Joint, point: Vec3| pose[joint.index()].transform_point3(point);
        for joint in Joint::ALL {
            let pivot = stranger.parts[joint.index()].pivot;
            // The part turns about a point that its parent holds.
            if let Some(parent) = joint.parent() {
                assert!((at(joint, pivot) - at(parent, pivot)).length() < 1e-5);
            }
            let other = joint.mirror();
            let there = at(other, stranger.parts[other.index()].pivot);
            let here = at(joint, pivot) * Vec3::new(-1.0, 1.0, 1.0);
            assert!((here - there).length() < 1e-5, "{joint:?}");
        }
        // The joints are where the pose means them to be, so no limb is asked to be longer than
        // it is.
        for (joint, there) in [
            (Joint::RightShin, KNEE_AT),
            (Joint::RightFoot, ANKLE_AT),
            (Joint::RightForearm, ELBOW_AT),
            (Joint::RightHand, WRIST_AT),
        ] {
            let here = at(joint, stranger.parts[joint.index()].pivot);
            assert!((here - there).length() < 0.015, "{joint:?}: {here}");
        }
        // The hands meet before him, over his lap.
        let (right, left) = (
            at(Joint::RightHand, WRIST + HAND_AXIS * 0.15),
            at(
                Joint::LeftHand,
                (WRIST + HAND_AXIS * 0.15) * Vec3::new(-1.0, 1.0, 1.0),
            ),
        );
        assert!((right - left).length() < 0.08, "{right} {left}");
        assert!((0.52..0.72).contains(&right.y), "{right}");
    }

    #[test]
    fn his_face_turns_to_the_gaze_as_far_as_his_neck_can_and_the_rest_of_him_stays() {
        let stranger = Stranger::new();
        assert!((facing(&stranger, Gaze::AHEAD) - Vec3::NEG_Z).length() < 1e-5);
        for (turn, tilt) in [(0.8f32, 0.0f32), (-1.1, 0.3), (0.4, -0.5)] {
            let to = Vec3::new(
                turn.sin() * tilt.cos(),
                tilt.sin(),
                -turn.cos() * tilt.cos(),
            );
            let looks = facing(&stranger, Gaze { turn, tilt });
            assert!((looks - to).length() < 1e-4, "{looks} is not {to}");
        }
        let far = Gaze {
            turn: 3.0,
            tilt: -2.0,
        };
        let held = Gaze {
            turn: TURN_LIMIT,
            tilt: -TILT_LIMIT,
        };
        assert_eq!(stranger.pose(far, 0.0), stranger.pose(held, 0.0));
        let (ahead, aside) = (stranger.pose(Gaze::AHEAD, 0.0), stranger.pose(held, 0.0));
        for joint in Joint::ALL {
            let moves = matches!(joint, Joint::Neck | Joint::Head);
            assert_eq!(ahead[joint.index()] != aside[joint.index()], moves);
        }
    }

    #[test]
    fn his_eyes_are_where_the_game_looks_for_them() {
        // The middle between the two eyes of the face's mesh, in the frame it is made in.
        let between = Vec3::new(0.0, 1.665, -0.089);
        let pose = Stranger::new().pose(Gaze::AHEAD, 0.0);
        let eyes = pose[Joint::Head.index()].transform_point3(between);
        let there = Vec3::new(0.0, EYES_HEIGHT, -EYES_AHEAD);
        assert!((eyes - there).length() < 0.015, "{eyes}");
    }

    #[test]
    fn he_breathes_a_few_millimetres_and_his_breath_comes_round() {
        let stranger = Stranger::new();
        let head = |time: f32| {
            stranger.pose(Gaze::AHEAD, time)[Joint::Head.index()]
                .transform_point3(Vec3::new(0.0, 1.64, 0.0))
        };
        let quarter = head(0.25 / BREATH_RATE);
        let moved = (quarter - head(0.0)).length();
        assert!((0.003..0.03).contains(&moved), "{moved} m");
        assert!((head(1.0 / BREATH_RATE) - head(0.0)).length() < 1e-4);
    }

    #[test]
    fn a_gaze_goes_the_share_of_the_way_that_is_asked() {
        let other = Gaze {
            turn: 1.0,
            tilt: -0.4,
        };
        assert_eq!(Gaze::AHEAD.toward(other, 0.0), Gaze::AHEAD);
        assert_eq!(Gaze::AHEAD.toward(other, 1.0), other);
        assert_eq!(Gaze::AHEAD.toward(other, 0.5).turn, 0.5);
    }

    #[test]
    fn what_throws_his_shadow_is_his_body_with_a_small_head_that_no_gaze_leaves() {
        let stranger = Stranger::new();
        let shadow = stranger.shadow();
        assert_eq!(shadow.validate(), Ok(()));
        let body = whole(&stranger, Gaze::AHEAD);
        let bounds = shadow.bounds().expect("a mesh");
        assert!(bounds.min.cmpge(body.min - 1e-4).all() && bounds.max.cmple(body.max).all());
        // The ball stands in for the head and is nearer the head's axis than the brow and the
        // cheeks, so his face does not lie in its own shadow.
        let ball = head_ball();
        let head = &stranger.parts[Joint::Head.index()].mesh;
        assert_eq!(
            shadow.triangle_count() + head.triangle_count(),
            stranger.triangle_count() + ball.triangle_count()
        );
        let axis = |p: Vec3| Vec2::new(p.x, p.z).length();
        let widest = ball.vertices.iter().map(|v| axis(v.position()));
        let widest = widest.fold(0.0f32, f32::max);
        assert!(widest < 0.0715, "{widest}");
    }
}
