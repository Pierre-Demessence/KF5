//! The hand that holds the weapon in the view, and the forearm behind it. [`hand_mesh`] builds the
//! right hand closed round a weapon's grip, with its wrist in a leather cuff, in the weapon's own
//! frame (`items.rs`: the grip at the origin, the haft along +y, the head toward +x), so the matrix
//! that poses the weapon poses the hand and the two never part. [`forearm_mesh`] is a sleeve of
//! cloth one unit long, and [`forearm_matrix`] stretches it each frame from the wrist to
//! [`SHOULDER`], a point fixed below and right of the view, so the arm always leaves the picture
//! through its lower edge and neither of its ends shows.
//!
//! **The fist.** Seen down the haft from the head, the back of the hand is at +x (the side the
//! edge faces), the wrist at +z and the palm against the haft. Four fingers, the index nearest the
//! head, leave the knuckles at the front of the hand and curl round the haft's front (-z) toward
//! the palm (-x), each a rod of rings that rests a little into the leather, so no light shows
//! between the hand and the haft; the heel of the palm wraps the back of the grip and the thumb
//! closes over the index finger. The hand is about 9 cm across the knuckles and the same for both
//! weapons; only how far round the grip the fingers reach, the turn of the wrist, and where the
//! hand sits on the grip (the maul's 3 cm nearer its butt) differ.
//!
//! **The wrist** bends: the hand's own axis runs from the knuckles toward +z and a little down, and
//! the cuff round the wrist points the direction that keeps the forearm nearest it over every pose
//! of the swing ([`Hold::arm`]), so the forearm, which leaves it toward [`SHOULDER`] at the angle
//! each pose gives, is within 32 degrees of the cuff's own axis and starts inside the cuff: at a
//! small bend it comes out of the cuff's far end, at a larger one through its wall.
//!
//! Pure: only exactly rounded float operations and the trigonometry of [`super::trig`], so the
//! same arguments always give the same bytes.

use glam::{Mat4, Vec3};

use super::humanoid::{Station, rings, st};
use super::items::{Grip, ViewModelPose, WeaponKind, flat_cap, loft_uv, middle};
use super::mesh::Mesh;
use super::shapes::{Light, Paint, Shaper, frame, ring, ring_in};
use super::textures::TextureId;
use super::trig::sin_cos;

/// The most triangles of the hand with its cuff, for either weapon.
pub const HAND_BUDGET: usize = 600;
/// The most triangles of the forearm.
pub const FOREARM_BUDGET: usize = 80;

/// The point the forearm runs to, in the camera's frame (x right, y up, the view toward -z):
/// below the view's lower edge by nearly twice the view's half height at its depth, whatever
/// the window's shape, and right of the middle but inside the view's width at 4:3, so the arm
/// leaves the picture through the lower edge. It is near the eye's depth of the grip, so the
/// forearm stands up from below rather than reaching in from behind the eye, and the wrist bends
/// no more than a wrist does in any pose of either swing.
pub const SHOULDER: Vec3 = Vec3::new(0.35, -0.85, -0.45);

/// How high the hand is built above the ground its light assumes, as the weapons are, so that none
/// of it gets the dark foot of a thing on the ground.
const LIFT: f32 = 0.5;
/// How many metres one repeat of each texture covers on the hand, its cuff and the sleeve.
const SKIN_METRES: f32 = 0.18;
const LEATHER_METRES: f32 = 0.2;
const CLOTH_METRES: f32 = 0.3;

/// The colour of the skin over the pale-skin texture: a weathered, sun-browned hand.
const SKIN: Vec3 = Vec3::new(0.90, 0.76, 0.64);

/// One finger: its height on the haft from the middle of the fist, its radius and its length from
/// the knuckle to the tip, in metres.
struct Finger {
    height: f32,
    radius: f32,
    length: f32,
}

/// The four fingers, from the index (nearest the head) to the little finger. Each is a little
/// thicker than the gap to the next, so they press together.
const FINGERS: [Finger; 4] = [
    Finger {
        height: 0.0315,
        radius: 0.0107,
        length: 0.095,
    },
    Finger {
        height: 0.0105,
        radius: 0.0112,
        length: 0.103,
    },
    Finger {
        height: -0.0105,
        radius: 0.0106,
        length: 0.097,
    },
    Finger {
        height: -0.0305,
        radius: 0.0093,
        length: 0.080,
    },
];

/// Where a finger's rings are along it, as shares of its length from the knuckle, and its radius
/// there as a share of its own: the knuckle, the first joint swollen a little, the tip narrower.
const FINGER_ROWS: [(f32, f32); 6] = [
    (0.0, 1.0),
    (0.12, 1.12),
    (0.38, 1.0),
    (0.6, 1.07),
    (0.84, 0.97),
    (1.0, 0.8),
];

/// The angle round the haft of the knuckles, from +x toward +z, in radians (-20 degrees: a little
/// in front of the back of the hand), and how far beyond the wide rings of the grip they stand.
const KNUCKLE_ANGLE: f32 = -20.0 * std::f32::consts::PI / 180.0;
const KNUCKLE_OUT: f32 = 0.011;
/// How far into the leather a finger rests, as a share of its radius: enough that the grip's
/// eight flat faces, which lie a little inside its rings, never show a gap under it.
const FINGER_SINK: f32 = 0.4;
/// The most a finger reaches round the haft, in radians: a thin grip lets a long finger come back
/// to the heel of the palm, and no further.
const MOST_SWEEP: f32 = 3.2;
/// How far the wrist is from the knuckles, in metres.
const HAND_LENGTH: f32 = 0.08;

/// How a hand sits on one weapon's grip.
struct Hold {
    /// The height of the middle of the fist on the haft.
    middle: f32,
    /// The way the cuff points, in the weapon's frame: of all the ways the forearm leaves the wrist
    /// over the weapon's swing, the one that leaves the widest bend least. A test holds every
    /// pose's forearm within 32 degrees of it.
    arm: Vec3,
}

const HATCHET_HOLD: Hold = Hold {
    middle: 0.0,
    arm: Vec3::new(0.010, -0.789, 0.614),
};

const MAUL_HOLD: Hold = Hold {
    middle: -0.03,
    arm: Vec3::new(-0.008, -0.580, 0.814),
};

/// How the hand sits on the weapon's grip.
fn hold(kind: WeaponKind) -> &'static Hold {
    match kind {
        WeaponKind::Hatchet => &HATCHET_HOLD,
        WeaponKind::Maul => &MAUL_HOLD,
    }
}

impl Hold {
    /// The unit direction of the cuff.
    fn arm(&self) -> Vec3 {
        self.arm.normalize()
    }

    /// The middle of the knuckles' row, in the weapon's frame.
    fn knuckles(&self, grip: &Grip) -> Vec3 {
        let (sin, cos) = sin_cos(KNUCKLE_ANGLE);
        let reach = grip.wide + KNUCKLE_OUT;
        Vec3::new(reach * cos, self.middle - 0.004, reach * sin)
    }

    /// The hand's own axis from the knuckles to the wrist: halfway between square to the haft
    /// and the forearm's way, which is what the wrist's bend leaves it.
    fn axis(&self) -> Vec3 {
        let arm = self.arm();
        let level = Vec3::new(arm.x, 0.0, arm.z).normalize();
        (level + arm * 0.5).normalize()
    }

    /// The middle of the wrist, in the weapon's frame: where the forearm starts.
    fn wrist(&self, grip: &Grip) -> Vec3 {
        self.knuckles(grip) + self.axis() * HAND_LENGTH
    }
}

/// The middle of the wrist of the hand on the weapon, in the weapon's frame.
pub fn wrist(kind: WeaponKind) -> Vec3 {
    hold(kind).wrist(kind.grip())
}

/// A point of the weapon's frame in the frame the light is baked in.
fn lifted(p: Vec3) -> Vec3 {
    p + Vec3::Y * LIFT
}

/// The right hand closed round the grip of `kind`, with its cuff, in the weapon's frame (see the
/// module's text), opaque.
pub fn hand_mesh(kind: WeaponKind) -> Mesh {
    let hold = hold(kind);
    let grip = kind.grip();
    let mut shaper = Shaper::new(Light::new(0x6861_6e64 ^ kind as u32, 0.0, 0.1));
    let skin = Paint {
        colour: SKIN,
        ..Paint::of(TextureId::PaleSkin)
    };
    fingers(&mut shaper, skin, hold, grip);
    back(&mut shaper, skin, hold, grip);
    heel(&mut shaper, skin, hold, grip);
    thumb(&mut shaper, skin, hold, grip);
    cuff(&mut shaper, hold, grip);
    let parts = shaper.finish();
    assert!(parts.cutout.is_empty(), "a hand has no alpha-tested part");
    let mut mesh = parts.opaque;
    mesh.translate(Vec3::new(0.0, -LIFT, 0.0));
    mesh
}

/// The point at the angle `angle` round the haft (from +x toward +z), `reach` from its axis, at
/// the height `y`.
fn round_haft(angle: f32, reach: f32, y: f32) -> Vec3 {
    let (sin, cos) = sin_cos(angle);
    Vec3::new(reach * cos, y, reach * sin)
}

/// The four fingers, from the knuckles round the front of the haft toward the palm.
fn fingers(shaper: &mut Shaper, skin: Paint, hold: &Hold, grip: &Grip) {
    let knuckle_reach = grip.wide + KNUCKLE_OUT;
    for finger in &FINGERS {
        let y = hold.middle + finger.height;
        let rest = grip.radius_at(y) + finger.radius * (1.0 - FINGER_SINK);
        let sweep = (finger.length / rest).min(MOST_SWEEP);
        let path: Vec<Vec3> = FINGER_ROWS
            .iter()
            .map(|&(share, _)| {
                // Off the knuckle the finger comes down onto the leather and stays on it.
                let off = (1.0 - share / 0.35).max(0.0);
                let reach = rest + (knuckle_reach - rest) * off * off;
                lifted(round_haft(KNUCKLE_ANGLE - sweep * share, reach, y))
            })
            .collect();
        let radii: Vec<f32> = FINGER_ROWS
            .iter()
            .map(|&(_, size)| finger.radius * size)
            .collect();
        // The knuckles a little lighter; the sides that press on the next finger darker, so that
        // each finger reads apart from its neighbours.
        limb(
            shaper,
            |row, normal| {
                let knuckle = if row == 1 || row == 3 { 1.08 } else { 1.0 };
                skin.dimmed(knuckle * (1.0 - CREASE * normal.y.abs()))
            },
            &path,
            &radii,
            6,
        );
    }
}

/// How much darker a finger or the thumb is where it faces straight along the haft, toward its
/// neighbour, than where it faces out.
const CREASE: f32 = 0.5;

/// A round limb of skin along `path` (`radii[k]` thick at `path[k]`, `sides` sided), closed at both
/// ends, each point painted `paint_at(row, normal)`.
fn limb(
    shaper: &mut Shaper,
    paint_at: impl Fn(usize, Vec3) -> Paint,
    path: &[Vec3],
    radii: &[f32],
    sides: usize,
) {
    let last = path.len() - 1;
    let direction = |k: usize| (path[(k + 1).min(last)] - path[k.saturating_sub(1)]).normalize();
    let rows: Vec<Vec<Vec3>> = (0..=last)
        .map(|k| ring_in(path[k], frame(direction(k)), sides, radii[k]))
        .collect();
    shaper.surface_painted(
        |row, _, normal| paint_at(row, normal),
        &rows,
        true,
        loft_uv(&rows, true, SKIN_METRES),
    );
    shaper.cap(
        paint_at(0, -direction(0)),
        &rows[0],
        -direction(0),
        SKIN_METRES,
    );
    shaper.cap(
        paint_at(last, direction(last)),
        &rows[last],
        direction(last),
        SKIN_METRES,
    );
}

/// The back of the hand: from the knuckles to the wrist, wide across the fingers and narrowing to
/// the wrist, its palm side resting on the haft.
fn back(shaper: &mut Shaper, skin: Paint, hold: &Hold, grip: &Grip) {
    const STATIONS: [Station; 5] = [
        st(-0.08, 0.042, 0.011),
        st(0.0, 0.047, 0.014),
        st(0.45, 0.044, 0.016),
        st(0.8, 0.031, 0.017),
        st(1.0, 0.022, 0.015),
    ];
    let from = lifted(hold.knuckles(grip));
    let to = lifted(hold.wrist(grip));
    let rows = rings((from, to), Vec3::X, &STATIONS, 8, 0.0);
    // The broad back lighter than its edges, so that it reads round and not as a board.
    shaper.surface_painted(
        |_, _, normal| skin.dimmed(0.78 + 0.22 * normal.x.max(0.0)),
        &rows,
        true,
        loft_uv(&rows, true, SKIN_METRES),
    );
    flat_cap(
        shaper,
        skin,
        &rows[0],
        middle(&rows[0]) - middle(&rows[1]),
        SKIN_METRES,
    );
}

/// The heel of the palm, wrapped round the back of the grip between the back of the hand and the
/// wrist's side of the haft.
fn heel(shaper: &mut Shaper, skin: Paint, hold: &Hold, grip: &Grip) {
    const ANGLE: f32 = 55.0 * std::f32::consts::PI / 180.0;
    const STATIONS: [Station; 4] = [
        st(0.0, 0.012, 0.008),
        st(0.15, 0.019, 0.011),
        st(0.85, 0.019, 0.011),
        st(1.0, 0.012, 0.008),
    ];
    let reach = grip.radius_at(hold.middle) + 0.009;
    let from = lifted(round_haft(ANGLE, reach, hold.middle - 0.040));
    let to = lifted(round_haft(ANGLE, reach, hold.middle + 0.038));
    let outward = round_haft(ANGLE, 1.0, 0.0);
    let rows = rings((from, to), outward, &STATIONS, 8, 0.0);
    shaper.surface(skin, &rows, true, loft_uv(&rows, true, SKIN_METRES));
    let last = rows.len() - 1;
    flat_cap(shaper, skin, &rows[0], -Vec3::Y, SKIN_METRES);
    flat_cap(shaper, skin, &rows[last], Vec3::Y, SKIN_METRES);
}

/// The thumb: from the ball of the thumb on the hand, round the wrist's side of the haft just
/// above the index finger, its tip over the index finger at the palm's side.
fn thumb(shaper: &mut Shaper, skin: Paint, hold: &Hold, grip: &Grip) {
    const DEGREES: f32 = std::f32::consts::PI / 180.0;
    const RADII: [f32; 5] = [0.0125, 0.0118, 0.0108, 0.0100, 0.0088];
    let knuckles = hold.knuckles(grip);
    let root = knuckles + (hold.wrist(grip) - knuckles) * 0.55 + Vec3::new(-0.006, 0.022, 0.0);
    let y = hold.middle + 0.044;
    let reach = grip.radius_at(y) + RADII[2] * 0.6;
    let path: Vec<Vec3> = [
        root,
        round_haft(60.0 * DEGREES, reach + 0.004, y - 0.004),
        round_haft(110.0 * DEGREES, reach, y),
        round_haft(160.0 * DEGREES, reach, y - 0.002),
        round_haft(195.0 * DEGREES, reach, y - 0.006),
    ]
    .into_iter()
    .map(lifted)
    .collect();
    limb(
        shaper,
        |_, normal| skin.dimmed(1.0 - CREASE * 0.5 * normal.y.abs()),
        &path,
        &RADII,
        5,
    );
}

/// The leather cuff round the wrist, along [`Hold::arm`] and closed at both ends: the
/// forearm passes through its far end.
fn cuff(shaper: &mut Shaper, hold: &Hold, grip: &Grip) {
    const STATIONS: [Station; 4] = [
        st(-0.030, 0.024, 0.019),
        st(-0.018, 0.033, 0.029),
        st(0.030, 0.034, 0.030),
        st(0.045, 0.031, 0.027),
    ];
    let leather = Paint::of(TextureId::Leather).dimmed(0.75);
    let wrist = lifted(hold.wrist(grip));
    let rows = rings((wrist, wrist + hold.arm()), Vec3::X, &STATIONS, 8, 0.0);
    shaper.surface_painted(
        |row, _, _| leather.dimmed(if row == 1 || row == 2 { 1.0 } else { 0.8 }),
        &rows,
        true,
        loft_uv(&rows, true, LEATHER_METRES),
    );
    let last = rows.len() - 1;
    flat_cap(
        shaper,
        leather.dimmed(0.8),
        &rows[0],
        middle(&rows[0]) - middle(&rows[1]),
        LEATHER_METRES,
    );
    flat_cap(
        shaper,
        leather.dimmed(0.8),
        &rows[last],
        middle(&rows[last]) - middle(&rows[last - 1]),
        LEATHER_METRES,
    );
}

/// The forearm's rings along its length, as shares of it from the wrist, and their radii: narrow
/// inside the cuff, widening toward the elbow.
const FOREARM_ROWS: [(f32, f32); 4] = [(0.0, 0.024), (0.06, 0.028), (0.3, 0.036), (1.0, 0.040)];

/// The forearm: a sleeve of dark cloth along +y from the wrist (y = 0) to the far end (y = 1), its
/// radii in metres, closed at both ends. Its side toward +z is the one [`forearm_matrix`] turns to
/// the eye, and is the lighter.
pub fn forearm_mesh() -> Mesh {
    let mut shaper = Shaper::new(Light::new(0x6172_6d00, 0.0, 0.1));
    let cloth = Paint::of(TextureId::Cloth).dimmed(0.8);
    let rows: Vec<Vec<Vec3>> = FOREARM_ROWS
        .iter()
        .map(|&(share, radius)| ring(Vec3::new(0.0, share + LIFT, 0.0), 8, |_| radius))
        .collect();
    shaper.surface_painted(
        |_, _, normal| cloth.dimmed(0.7 + 0.3 * normal.z.max(0.0)),
        &rows,
        true,
        loft_uv(&rows, true, CLOTH_METRES),
    );
    let last = rows.len() - 1;
    flat_cap(&mut shaper, cloth, &rows[0], -Vec3::Y, CLOTH_METRES);
    flat_cap(&mut shaper, cloth, &rows[last], Vec3::Y, CLOTH_METRES);
    let mut mesh = shaper.finish().opaque;
    mesh.translate(Vec3::new(0.0, -LIFT, 0.0));
    mesh
}

/// The matrix that stretches [`forearm_mesh`] from the wrist of the hand on `kind`, posed by
/// `pose`, to [`SHOULDER`], in the camera's frame: its y axis is the arm, its z axis the side of
/// the arm that faces the eye. Built from square roots only.
pub fn forearm_matrix(kind: WeaponKind, pose: &ViewModelPose) -> Mat4 {
    let wrist = pose.matrix().transform_point3(wrist(kind));
    let arm = SHOULDER - wrist;
    let along = arm.normalize();
    let facing = (Vec3::Z - along * along.z).normalize();
    let side = along.cross(facing);
    Mat4::from_cols(
        side.extend(0.0),
        arm.extend(0.0),
        facing.extend(0.0),
        wrist.extend(1.0),
    )
}

#[cfg(test)]
mod tests {
    use super::super::items::{SwingStage, swing_pose, weapon_mesh};
    use super::super::shapes::assert_faces_outward;
    use super::*;

    /// The half height of the view at a depth of 1 m: the tangent of half the camera's vertical
    /// angle of view of 65 degrees. The renderer's own projection is checked in `viewmodel.rs`.
    const HALF_HEIGHT: f32 = 0.637_07;
    /// The window shapes the view is drawn at: 4:3, 16:9 and 21:9.
    const ASPECTS: [f32; 3] = [4.0 / 3.0, 16.0 / 9.0, 21.0 / 9.0];

    fn bytes(mesh: &Mesh) -> Vec<u8> {
        let mut all = mesh.vertex_bytes().to_vec();
        all.extend_from_slice(mesh.index_bytes());
        all
    }

    /// Every pose a swing passes through, many times over: each stage at 41 progresses, at
    /// several clocks and bobs.
    fn every_pose(kind: WeaponKind) -> Vec<(SwingStage, f32, ViewModelPose)> {
        let mut poses = Vec::new();
        for stage in SwingStage::ALL {
            for step in 0..=40 {
                let progress = step as f32 / 40.0;
                for (time, bob) in [(0.0, 0.0), (1.37, 0.03), (52.9, -0.03), (7.7, 0.012)] {
                    poses.push((
                        stage,
                        progress,
                        swing_pose(kind, stage, progress, time, bob),
                    ));
                }
            }
        }
        poses
    }

    /// A point of the camera's frame on the plane 1 m in front of the eye: the view runs from
    /// -`HALF_HEIGHT` to `HALF_HEIGHT` up it, and that times the aspect across it.
    fn on_view(p: Vec3) -> (f32, f32) {
        assert!(p.z < 0.0, "{p} is in front of the eye");
        (p.x / -p.z, p.y / -p.z)
    }

    /// The texture of each vertex's first layer.
    fn textures_of(mesh: &Mesh) -> Vec<TextureId> {
        mesh.vertices
            .iter()
            .map(|v| TextureId::ALL[usize::from(v.layers[0])])
            .collect()
    }

    #[test]
    fn a_hand_and_the_forearm_are_the_same_twice_and_each_weapon_has_its_own_hand() {
        for kind in WeaponKind::ALL {
            assert_eq!(bytes(&hand_mesh(kind)), bytes(&hand_mesh(kind)), "{kind:?}");
            let pose = swing_pose(kind, SwingStage::Active, 0.37, 2.1, 0.01);
            assert_eq!(
                forearm_matrix(kind, &pose).to_cols_array(),
                forearm_matrix(kind, &pose).to_cols_array()
            );
        }
        assert_eq!(bytes(&forearm_mesh()), bytes(&forearm_mesh()));
        assert_ne!(
            bytes(&hand_mesh(WeaponKind::Hatchet)),
            bytes(&hand_mesh(WeaponKind::Maul))
        );
    }

    #[test]
    fn the_hand_and_the_forearm_are_valid_outward_one_set_of_layers_a_triangle_in_budget_and_made_of_skin_leather_and_cloth()
     {
        let hands = WeaponKind::ALL.map(|kind| (format!("{kind:?}'s hand"), hand_mesh(kind)));
        let forearm = ("the forearm".to_string(), forearm_mesh());
        for (what, mesh) in hands.iter().chain([&forearm]) {
            assert_eq!(mesh.validate(), Ok(()), "{what}");
            assert_faces_outward(mesh);
            let budget = if what == "the forearm" {
                FOREARM_BUDGET
            } else {
                HAND_BUDGET
            };
            let count = mesh.triangle_count();
            assert!(
                count <= budget && count > budget / 2,
                "{what}: {count} of {budget}"
            );
            for t in mesh.indices.as_chunks::<3>().0 {
                let layers = mesh.vertices[t[0] as usize].layers;
                assert!(
                    t.iter()
                        .all(|&i| mesh.vertices[i as usize].layers == layers),
                    "{what}: a triangle mixes layers"
                );
            }
            for v in &mesh.vertices {
                assert!(
                    v.tint.iter().all(|c| (0.0..=1.6).contains(c)),
                    "{what}: a tint of {:?}",
                    v.tint
                );
            }
        }
        for (what, mesh) in &hands {
            let textures = textures_of(mesh);
            for texture in [TextureId::PaleSkin, TextureId::Leather] {
                assert!(textures.contains(&texture), "{what} has {texture:?}");
            }
            assert!(
                textures
                    .iter()
                    .all(|t| [TextureId::PaleSkin, TextureId::Leather].contains(t)),
                "{what} is skin and a leather cuff"
            );
        }
        assert!(
            textures_of(&forearm.1)
                .iter()
                .all(|&t| t == TextureId::Cloth),
            "the forearm is a sleeve of cloth"
        );
    }

    #[test]
    fn the_hand_closes_round_the_grip_all_round_and_rests_on_its_leather_with_no_gap() {
        for kind in WeaponKind::ALL {
            let grip = kind.grip();
            let hand = hand_mesh(kind);
            let bounds = hand.bounds().unwrap();
            // It is on the grip: its box overlaps the box of the leather wrap.
            let (low, high) = (grip.bands[0], grip.bands[grip.bands.len() - 1]);
            assert!(
                bounds.min.y < high && bounds.max.y > low,
                "{kind:?}: the hand is from {} to {} up the haft, the grip from {low} to {high}",
                bounds.min.y,
                bounds.max.y
            );
            for (least, most) in [(bounds.min.x, bounds.max.x), (bounds.min.z, bounds.max.z)] {
                assert!(
                    least < -grip.wide && most > grip.wide,
                    "{kind:?}: {bounds:?}"
                );
            }
            let middle = hold(kind).middle;
            let skin: Vec<Vec3> = hand
                .vertices
                .iter()
                .filter(|v| TextureId::ALL[usize::from(v.layers[0])] == TextureId::PaleSkin)
                .map(|v| v.position())
                .collect();
            let fist: Vec<Vec3> = skin
                .iter()
                .copied()
                .filter(|p| (p.x * p.x + p.z * p.z).sqrt() < grip.wide + 0.03)
                .collect();
            // About 9 cm across the four fingers, and 11 with the thumb over the index finger.
            let (top, bottom) = fist
                .iter()
                .fold((f32::MIN, f32::MAX), |(t, b), p| (t.max(p.y), b.min(p.y)));
            assert!(
                top - bottom > 0.095 && top - bottom < 0.12,
                "{kind:?}: the fist is {} m across",
                top - bottom
            );
            // All round the haft, in each eighth of a turn, some of the hand is on the grip.
            for eighth in 0..8 {
                let found = fist.iter().any(|p| {
                    let angle = p.z.atan2(p.x).rem_euclid(std::f32::consts::TAU);
                    (p.y - middle).abs() < 0.05
                        && (angle / std::f32::consts::FRAC_PI_4) as usize == eighth
                });
                assert!(found, "{kind:?}: nothing of the hand in eighth {eighth}");
            }
            // Each finger rests in the leather: at its height some of it is nearer the haft's
            // axis than the flat faces of the wrap there, 0.924 of its rings.
            for finger in &FINGERS {
                let y = middle + finger.height;
                let nearest = skin
                    .iter()
                    .filter(|p| (p.y - y).abs() < 0.003)
                    .map(|p| (p.x * p.x + p.z * p.z).sqrt())
                    .fold(f32::MAX, f32::min);
                assert!(
                    nearest < 0.924 * grip.radius_at(y),
                    "{kind:?}: the finger at {y} is {nearest} from the axis, the leather {}",
                    grip.radius_at(y)
                );
            }
        }
    }

    #[test]
    fn the_cuff_is_clear_of_the_haft_and_the_hand_is_well_below_the_head() {
        for kind in WeaponKind::ALL {
            let hand = hand_mesh(kind);
            let grip = kind.grip();
            for v in &hand.vertices {
                let p = v.position();
                if TextureId::ALL[usize::from(v.layers[0])] == TextureId::Leather {
                    assert!(
                        (p.x * p.x + p.z * p.z).sqrt() > grip.wide,
                        "{kind:?}: the cuff at {p} is in the haft"
                    );
                }
            }
            let head_low = weapon_mesh(kind)
                .vertices
                .iter()
                .map(|v| v.position())
                .filter(|p| (p.x * p.x + p.z * p.z).sqrt() > 0.045 && p.y > 0.3)
                .fold(f32::MAX, |m, p| m.min(p.y));
            let hand_high = hand.bounds().unwrap().max.y;
            assert!(
                hand_high < head_low - 0.15,
                "{kind:?}: the hand reaches {hand_high}, the head starts at {head_low}"
            );
        }
    }

    #[test]
    fn the_forearm_runs_from_the_wrist_to_the_shoulder_and_bends_from_the_cuff_like_a_wrist() {
        let forearm = forearm_mesh();
        for kind in WeaponKind::ALL {
            let cuff = hold(kind).arm();
            let mut widest = 0.0f32;
            for (stage, progress, pose) in every_pose(kind) {
                let m = forearm_matrix(kind, &pose);
                let wrist_at = pose.matrix().transform_point3(wrist(kind));
                assert!(
                    (m.transform_point3(Vec3::ZERO) - wrist_at).length() < 1e-5,
                    "{kind:?} {stage:?} {progress}"
                );
                assert!(
                    (m.transform_point3(Vec3::Y) - SHOULDER).length() < 1e-5,
                    "{kind:?} {stage:?} {progress}"
                );
                // A turn and a stretch along the arm: the sleeve keeps its girth and faces out,
                // its lighter side (+z) toward the eye.
                let (x, z) = (m.x_axis.truncate(), m.z_axis.truncate());
                assert!((x.length() - 1.0).abs() < 1e-4 && (z.length() - 1.0).abs() < 1e-4);
                assert!(x.dot(z).abs() < 1e-4 && x.dot(m.y_axis.truncate()).abs() < 1e-4);
                assert!(m.determinant() > 0.0, "{kind:?} {stage:?} {progress}");
                assert!(z.z > 0.0, "{kind:?} {stage:?} {progress}");
                // The wrist bends from the cuff's way no more than a wrist does.
                let to_weapon = pose.matrix().inverse();
                let arm = to_weapon.transform_vector3(SHOULDER - wrist_at).normalize();
                widest = widest.max(arm.dot(cuff).clamp(-1.0, 1.0).acos().to_degrees());
                // The forearm's near end is inside the cuff, which reaches 4.5 cm past the wrist
                // and whose last ring is 5.4 cm through at its narrowest.
                for v in forearm.vertices.iter().filter(|v| v.position[1] < 0.001) {
                    let local =
                        to_weapon.transform_point3(m.transform_point3(v.position())) - wrist(kind);
                    let along = local.dot(cuff);
                    let off = (local - cuff * along).length();
                    assert!(
                        along > -0.035 && along < 0.04 && off < 0.027,
                        "{kind:?} {stage:?} {progress}: {along} along, {off} off"
                    );
                }
            }
            assert!(widest < 32.0, "{kind:?}: the wrist bends {widest} degrees");
        }
    }

    #[test]
    fn the_arm_leaves_the_view_through_its_lower_edge_at_every_shape_and_its_far_end_never_shows() {
        let far: Vec<Vec3> = forearm_mesh()
            .vertices
            .iter()
            .filter(|v| v.position[1] > 0.999)
            .map(|v| v.position())
            .collect();
        assert!(!far.is_empty());
        for kind in WeaponKind::ALL {
            for (stage, progress, pose) in every_pose(kind) {
                let m = forearm_matrix(kind, &pose);
                // Every point of the far end is below the lower edge, which is at the same height
                // whatever the shape of the window: only its sides move.
                for &p in &far {
                    let (_, y) = on_view(m.transform_point3(p));
                    assert!(
                        y < -HALF_HEIGHT,
                        "{kind:?} {stage:?} {progress}: the far end shows at {y}"
                    );
                }
                // Where the arm's line meets the lower edge, it is inside the view's width at
                // the narrowest shape, so it leaves through the lower edge and not a side.
                let (wx, wy) = on_view(m.transform_point3(Vec3::ZERO));
                let (sx, sy) = on_view(SHOULDER);
                if wy > -HALF_HEIGHT {
                    let x = wx + (sx - wx) * (wy + HALF_HEIGHT) / (wy - sy);
                    for aspect in ASPECTS {
                        assert!(
                            x.abs() < HALF_HEIGHT * aspect,
                            "{kind:?} {stage:?} {progress}: it leaves at {x} across, at {aspect}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn neither_the_hand_nor_the_forearm_covers_the_weapons_head_in_any_pose() {
        let widest = FOREARM_ROWS.iter().fold(0.0f32, |m, &(_, r)| m.max(r));
        for kind in WeaponKind::ALL {
            let head: Vec<Vec3> = weapon_mesh(kind)
                .vertices
                .iter()
                .map(|v| v.position())
                .filter(|p| (p.x * p.x + p.z * p.z).sqrt() > 0.045 && p.y > 0.3)
                .collect();
            assert!(!head.is_empty(), "{kind:?} has a head to keep clear");
            let hand: Vec<Vec3> = hand_mesh(kind)
                .vertices
                .iter()
                .map(|v| v.position())
                .collect();
            for (stage, progress, pose) in every_pose(kind) {
                let held = pose.matrix();
                // The head's box on the view.
                let (low, high) = head.iter().fold(
                    ((f32::MAX, f32::MAX), (f32::MIN, f32::MIN)),
                    |(low, high), &p| {
                        let (x, y) = on_view(held.transform_point3(p));
                        ((low.0.min(x), low.1.min(y)), (high.0.max(x), high.1.max(y)))
                    },
                );
                let inside = |(x, y): (f32, f32), margin: f32| {
                    x > low.0 - margin
                        && x < high.0 + margin
                        && y > low.1 - margin
                        && y < high.1 + margin
                };
                for &p in &hand {
                    let at = on_view(held.transform_point3(p));
                    assert!(
                        !inside(at, 0.0),
                        "{kind:?} {stage:?} {progress}: the hand covers the head at {at:?}"
                    );
                }
                let m = forearm_matrix(kind, &pose);
                for k in 0..=60 {
                    let p = m.transform_point3(Vec3::Y * (k as f32 / 60.0));
                    let at = on_view(p);
                    assert!(
                        !inside(at, widest / -p.z),
                        "{kind:?} {stage:?} {progress}: the forearm covers the head at {at:?}"
                    );
                }
            }
        }
    }
}
