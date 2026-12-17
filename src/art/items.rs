//! The items' meshes and the curves of the weapons in hand: [`weapon_mesh`] builds the Rusted
//! Hatchet and the Grave Maul as the first-person view-model shows them, and [`swing_pose`] says
//! where each is, in the camera's frame, at any moment of a swing.
//!
//! **The weapon's frame.** The grip is the origin, the haft runs along +y with the head toward +y,
//! and the head faces +x: a hatchet's edge, a maul's striking face. Right-handed, as every mesh of
//! the art. The mesh is lit as baked, as a prop is, but it never touches the ground: its tint has no
//! dark foot.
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

use std::f32::consts::TAU;

use glam::{Mat4, Vec2, Vec3};

use super::mesh::Mesh;
use super::paint::smoothstep;
use super::shapes::{Light, Paint, Shaper, frame, ring_in};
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
const WOOD_METRES: f32 = 0.35;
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

/// A point of a weapon, `y` metres above its grip, in the frame the light is baked in.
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
const SWAY_RATE: f32 = 0.3;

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
}
