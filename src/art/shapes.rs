//! The tools the builders of trees and props share (`trees.rs`, `props.rs`): the baked light of an
//! object ([`Light`]), the paint of a face ([`Paint`]), the [`Shaper`] that turns shapes (flat faces,
//! boxes, lofts of rings, tubes, domes) into vertices, and the seeded [`Dice`] of a builder.
//!
//! **The frame.** A builder works in its object's own frame: the origin is on the ground at the
//! object's position, y is up and the front is -z, so a yaw of 0 faces north as the level does. The
//! caller turns the finished [`Parts`] to the object's yaw and moves them to its position; neither
//! changes a tint, which was baked here from the height above the ground and the way a face looks
//! up or down.
//!
//! **What a vertex gets.** Its tint is `brightness * foot * sky * shade` (see [`Light::tint`]) times
//! the paint's colour, so a builder never writes a tint by hand. Its uv is in tile units, from the
//! vertex's own position over the metres one repeat of its texture covers, so a wall made of
//! several boxes shows one continuous texture; `v` runs down (`-y`), so a texture stands upright.
//! Every triangle's three vertices carry the same layers (a shape is one paint, or a mix with
//! fixed layers and varying weights), and a paint whose first layer is a cut-out goes to the
//! cut-out mesh of the [`Parts`], the others to the opaque one.
//!
//! Pure: only exactly rounded float operations (`+ - * /`, `sqrt`, `floor`, comparisons) and the
//! trigonometry of [`super::trig`], so the same arguments always give the same bytes.

use std::f32::consts::TAU;

use glam::{Vec2, Vec3};

use super::mesh::{Aabb, Materials, Mesh, Vertex};
use super::noise::{hash, lerp, scramble, unit};
use super::paint::smoothstep;
use super::terrain::TINT;
use super::textures::TextureId;
use super::trig::sin_cos;

/// The tint at the very foot of an object, where it meets the ground: the foot is darker than the
/// body (the references' trunks go dark toward their bases), and the dark fades over
/// [`Light::contact`] metres.
pub const CONTACT_TINT: f32 = 0.55;
/// The most metres the dark of the ground contact reaches up an object.
pub const CONTACT_METRES: f32 = 2.0;
/// The heights, in metres, between which the ground's tree shadow fades out on an object: all of
/// it up to the first, none of it from the second.
pub const SHADOW_FADE: (f32, f32) = (1.0, 6.0);
/// How far an instance's own brightness is from 1, at most.
pub const BRIGHTNESS_SPREAD: f32 = 0.04;
/// The share of the sky's light that reaches a face turned straight down.
pub const UNDERSIDE: f32 = 0.45;

/// The baked light of one object, the same rule for every vertex of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    /// The instance's own brightness: 1 plus or minus [`BRIGHTNESS_SPREAD`], from its seed.
    pub brightness: f32,
    /// How much of the ground at the object's foot lies in a tree's shadow, from 0 to 1 (what
    /// `terrain::shadow_at` says there).
    pub shadow: f32,
    /// How far up the dark of the ground contact reaches, in metres: at most [`CONTACT_METRES`],
    /// less for a low object, whose whole body would otherwise be dark.
    pub contact: f32,
}

impl Light {
    /// The light of the instance of `seed` whose foot has `shadow` over it.
    pub fn new(seed: u32, shadow: f32, contact: f32) -> Light {
        let draw = unit(hash(seed, 0x6c69, 0x7468)) * 2.0 - 1.0;
        Light {
            brightness: 1.0 + BRIGHTNESS_SPREAD * draw,
            shadow: shadow.clamp(0.0, 1.0),
            contact: contact.clamp(0.1, CONTACT_METRES),
        }
    }

    /// The tint of a vertex `y` metres above the object's ground, facing `normal`:
    ///
    /// - `foot` goes from [`CONTACT_TINT`] at the ground to 1 over [`Light::contact`] metres;
    /// - `shade` is the ground's tree shadow, the terrain's own shadow colour, fading out between
    ///   the heights of [`SHADOW_FADE`];
    /// - `sky` is the terrain's `ambient` of the normal: 1 facing up, [`TINT`]'s `ambient_side` on
    ///   a wall, [`UNDERSIDE`] facing down, so an object is lit like the ground it stands on.
    pub fn tint(&self, y: f32, normal: Vec3) -> Vec3 {
        let foot = lerp(CONTACT_TINT, 1.0, smoothstep(0.0, self.contact, y));
        let shadow = self.shadow * (1.0 - smoothstep(SHADOW_FADE.0, SHADOW_FADE.1, y));
        let shade = Vec3::ONE.lerp(TINT.shadow_colour, shadow);
        let up = normal.y.clamp(-1.0, 1.0);
        let sky = if up >= 0.0 {
            lerp(TINT.ambient_side, 1.0, up)
        } else {
            lerp(TINT.ambient_side, UNDERSIDE, -up)
        };
        shade * (self.brightness * foot * sky)
    }
}

/// What a face is made of: its materials and a colour multiplier on top of the texture's (1 leaves
/// it as painted; a recess or a hood's opening uses less).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paint {
    pub materials: Materials,
    pub colour: Vec3,
}

impl Paint {
    /// One texture as painted.
    pub fn of(texture: TextureId) -> Paint {
        Paint {
            materials: Materials::single(texture),
            colour: Vec3::ONE,
        }
    }

    /// The same, darkened (or, above 1, lightened) by `by`.
    pub fn dimmed(self, by: f32) -> Paint {
        Paint {
            colour: self.colour * by,
            ..self
        }
    }
}

/// A stream of numbers that belongs to a seed: the same seed gives the same numbers in the same
/// order, on every machine. Each call takes the next number.
#[derive(Clone, Debug)]
pub struct Dice {
    seed: u32,
    next: i32,
}

impl Dice {
    pub fn new(seed: u32) -> Dice {
        Dice {
            seed: scramble(seed ^ 0x6f62_6a31),
            next: 0,
        }
    }

    /// A number from 0 up to, not including, 1.
    pub fn unit(&mut self) -> f32 {
        let value = unit(hash(self.seed, self.next, 0x0b1e));
        self.next += 1;
        value
    }

    /// A number from -1 up to, not including, 1.
    pub fn signed(&mut self) -> f32 {
        self.unit() * 2.0 - 1.0
    }

    /// A number from `low` up to `high`.
    pub fn between(&mut self, low: f32, high: f32) -> f32 {
        lerp(low, high, self.unit())
    }

    /// A whole number from 0 to `count - 1`.
    pub fn below(&mut self, count: u32) -> u32 {
        ((self.unit() * count as f32) as u32).min(count - 1)
    }

    /// The unit direction of a turn drawn at random, on the ground plan (x, z).
    pub fn turn(&mut self) -> Vec2 {
        let (sin, cos) = sin_cos(TAU * self.unit());
        Vec2::new(cos, sin)
    }
}

/// What an object is made of, after building: the solid mesh and the alpha-tested one, in the
/// object's frame until the caller moves them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Parts {
    pub opaque: Mesh,
    pub cutout: Mesh,
}

impl Parts {
    /// How many triangles both meshes hold.
    pub fn triangle_count(&self) -> usize {
        self.opaque.triangle_count() + self.cutout.triangle_count()
    }

    /// How many vertices both meshes hold.
    pub fn vertex_count(&self) -> usize {
        self.opaque.vertices.len() + self.cutout.vertices.len()
    }

    /// The box that holds both meshes, or `None` for nothing.
    pub fn bounds(&self) -> Option<Aabb> {
        match (self.opaque.bounds(), self.cutout.bounds()) {
            (Some(a), Some(b)) => Some(a.union(b)),
            (a, b) => a.or(b),
        }
    }

    /// Moves both meshes by `by`.
    pub fn translate(&mut self, by: Vec3) {
        self.opaque.translate(by);
        self.cutout.translate(by);
    }

    /// Turns both meshes to a yaw (see [`Mesh::rotate_yaw`]).
    pub fn rotate_yaw(&mut self, yaw: f32) {
        self.opaque.rotate_yaw(yaw);
        self.cutout.rotate_yaw(yaw);
    }
}

/// A side of a box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    /// -z.
    Front,
    /// +z.
    Back,
    /// -x.
    Left,
    /// +x.
    Right,
    /// +y.
    Top,
    /// -y.
    Bottom,
}

impl Face {
    /// The five sides of a thing that stands on the ground, with no bottom.
    pub const STANDING: [Face; 5] = [Face::Front, Face::Back, Face::Left, Face::Right, Face::Top];
    /// All six sides.
    pub const ALL: [Face; 6] = [
        Face::Front,
        Face::Back,
        Face::Left,
        Face::Right,
        Face::Top,
        Face::Bottom,
    ];
}

/// The two unit vectors `(t1, t2)` perpendicular to a unit `direction` and to each other with
/// `t1 x t2 = direction`: the axes a ring of points round that direction is laid on. A ring
/// `centre + r * (t1 * cos - t2 * sin)` runs the way [`ring`] does, so a lofted surface of such rings faces out.
pub fn frame(direction: Vec3) -> (Vec3, Vec3) {
    let helper = if direction.y.abs() < 0.9 {
        Vec3::Y
    } else {
        Vec3::X
    };
    let first = helper.cross(direction).normalize();
    (first, direction.cross(first))
}

/// A ring of `sides` points round the vertical line through `centre`, at the angles
/// `TAU * i / sides` from +x toward +z (clockwise seen from above), point `i` at `radius(i)`.
pub fn ring(centre: Vec3, sides: usize, radius: impl Fn(usize) -> f32) -> Vec<Vec3> {
    (0..sides)
        .map(|i| {
            let (sin, cos) = sin_cos(TAU * i as f32 / sides as f32);
            centre + Vec3::new(cos, 0.0, sin) * radius(i)
        })
        .collect()
}

/// A ring of `sides` points of one radius round `centre`, in the plane of `axes`.
pub fn ring_in(centre: Vec3, axes: (Vec3, Vec3), sides: usize, radius: f32) -> Vec<Vec3> {
    (0..sides)
        .map(|i| {
            let (sin, cos) = sin_cos(TAU * i as f32 / sides as f32);
            centre + (axes.0 * cos - axes.1 * sin) * radius
        })
        .collect()
}

/// The texture coordinate of a point of a face that looks along `normal`, flat: the plane the face
/// is nearest to, over `metres`. `v` runs down.
fn planar(point: Vec3, normal: Vec3, metres: f32) -> Vec2 {
    let (ax, ay, az) = (normal.x.abs(), normal.y.abs(), normal.z.abs());
    let (u, v) = if ay >= ax && ay >= az {
        (point.x, point.z)
    } else if ax >= az {
        (point.z, -point.y)
    } else {
        (point.x, -point.y)
    };
    Vec2::new(u, v) / metres
}

/// The upper half of an octahedron whose faces are cut into `frequency * frequency` triangles each,
/// its points pushed out to the unit sphere: the starting shape of a rock, a stone or a limb. The
/// rim is on the ground plane; a caller shapes `dirs` into points and hands them to
/// [`Shaper::shell`].
#[derive(Clone, Debug, PartialEq)]
pub struct Dome {
    /// The points, unit vectors with `y >= 0`: the apex first, then ring by ring down to the rim.
    pub dirs: Vec<Vec3>,
    /// The triangles over `dirs`, counter-clockwise seen from outside.
    pub triangles: Vec<[u32; 3]>,
    /// The rim, `4 * frequency` points at the angles of [`ring`], so a skirt can run down from it.
    pub rim: Vec<u32>,
}

impl Dome {
    pub fn new(frequency: usize) -> Dome {
        let n = frequency as i32;
        assert!(n >= 1, "a dome has at least one cell per edge");
        let side = (2 * n + 1) as usize;
        let slot = |x: i32, z: i32| (x + n) as usize * side + (z + n) as usize;
        let mut index = vec![u32::MAX; side * side];
        let mut dirs = Vec::new();
        let mut rim = Vec::new();
        let add = |x: i32, z: i32, dirs: &mut Vec<Vec3>, index: &mut [u32]| {
            let y = n - x.abs() - z.abs();
            index[slot(x, z)] = dirs.len() as u32;
            dirs.push(Vec3::new(x as f32, y as f32, z as f32).normalize());
        };
        add(0, 0, &mut dirs, &mut index);
        for k in 1..=n {
            // The ring of points with |x| + |z| = k, from (k, 0) toward +z.
            for j in 0..k {
                add(k - j, j, &mut dirs, &mut index);
            }
            for j in 0..k {
                add(-j, k - j, &mut dirs, &mut index);
            }
            for j in 0..k {
                add(-k + j, -j, &mut dirs, &mut index);
            }
            for j in 0..k {
                add(j, -k + j, &mut dirs, &mut index);
            }
        }
        for j in 0..n {
            rim.push(index[slot(n - j, j)]);
        }
        for j in 0..n {
            rim.push(index[slot(-j, n - j)]);
        }
        for j in 0..n {
            rim.push(index[slot(-n + j, -j)]);
        }
        for j in 0..n {
            rim.push(index[slot(j, -n + j)]);
        }

        let mut triangles = Vec::new();
        for (sx, sz) in [(1, 1), (-1, 1), (-1, -1), (1, -1)] {
            for i in 0..n {
                for j in 0..n - i {
                    let at = |a: i32, b: i32| index[slot(sx * a, sz * b)];
                    let (a, b, c) = (at(i, j), at(i + 1, j), at(i, j + 1));
                    triangles.push([a, b, c]);
                    if i + j + 1 < n {
                        triangles.push([b, at(i + 1, j + 1), c]);
                    }
                }
            }
        }
        // Wind each one outward: the quadrants mirror each other, so half are the wrong way round.
        for triangle in &mut triangles {
            let [a, b, c] = triangle.map(|k| dirs[k as usize]);
            if (b - a).cross(c - a).dot(a + b + c) < 0.0 {
                triangle.swap(1, 2);
            }
        }
        Dome {
            dirs,
            triangles,
            rim,
        }
    }
}

/// Turns shapes into vertices with their light baked in, into the opaque or the cut-out mesh by
/// the paint's first layer.
pub struct Shaper {
    light: Light,
    solid: Mesh,
    cut: Mesh,
}

impl Shaper {
    pub fn new(light: Light) -> Shaper {
        Shaper {
            light,
            solid: Mesh::default(),
            cut: Mesh::default(),
        }
    }

    /// What was shaped.
    pub fn finish(self) -> Parts {
        Parts {
            opaque: self.solid,
            cutout: self.cut,
        }
    }

    /// How many triangles both meshes hold so far.
    pub fn triangle_count(&self) -> usize {
        self.solid.triangle_count() + self.cut.triangle_count()
    }

    fn mesh_of(&mut self, paint: &Paint) -> &mut Mesh {
        if TextureId::ALL[usize::from(paint.materials.layers[0])].is_cutout() {
            &mut self.cut
        } else {
            &mut self.solid
        }
    }

    /// One vertex, its tint baked from its height and normal, in the mesh the paint belongs to.
    pub fn vertex(&mut self, paint: Paint, position: Vec3, normal: Vec3, uv: Vec2) -> u32 {
        let tint = self.light.tint(position.y, normal) * paint.colour;
        let vertex = Vertex::new(position, normal, uv, tint, paint.materials);
        self.mesh_of(&paint).push_vertex(vertex)
    }

    /// One triangle of vertices made by [`Shaper::vertex`] with the same paint.
    pub fn triangle(&mut self, paint: Paint, a: u32, b: u32, c: u32) {
        self.mesh_of(&paint).push_triangle(a, b, c);
    }

    /// A flat four-sided face, `corners` counter-clockwise seen from outside, with `uv` per
    /// corner. The normal is the one the corners' diagonals make.
    pub fn quad(&mut self, paint: Paint, corners: [Vec3; 4], uv: [Vec2; 4]) {
        let normal = (corners[2] - corners[0])
            .cross(corners[3] - corners[1])
            .normalize();
        let ids = [0, 1, 2, 3].map(|k| self.vertex(paint, corners[k], normal, uv[k]));
        self.triangle(paint, ids[0], ids[1], ids[2]);
        self.triangle(paint, ids[0], ids[2], ids[3]);
    }

    /// A quad whose uv is flat over `metres`, seen along its own normal.
    pub fn quad_flat(&mut self, paint: Paint, corners: [Vec3; 4], metres: f32) {
        let normal = (corners[2] - corners[0])
            .cross(corners[3] - corners[1])
            .normalize();
        self.quad(paint, corners, corners.map(|p| planar(p, normal, metres)));
    }

    /// A flat face between two edges, `first` and `second`, each a line of points from its foot to
    /// its top, seen counter-clockwise as first foot, second foot, second top, first top; its uv is
    /// flat over `metres`. A face that meets others along an edge gives that edge a point at each of
    /// their corners, so that no corner lies along an edge, where it would leave gaps.
    pub fn strip_flat(&mut self, paint: Paint, first: &[Vec3], second: &[Vec3], metres: f32) {
        let (foot, last) = (first[0], first.len() - 1);
        let normal = (second[0] - foot).cross(first[last] - foot).normalize();
        let [first_ids, second_ids] = [first, second].map(|edge| {
            edge.iter()
                .map(|&p| self.vertex(paint, p, normal, planar(p, normal, metres)))
                .collect::<Vec<u32>>()
        });
        let (mut a, mut b) = (0, 0);
        while a < last || b + 1 < second.len() {
            // Climb the edge whose next point is the lower.
            if a == last || (b + 1 < second.len() && second[b + 1].y <= first[a + 1].y) {
                self.triangle(paint, first_ids[a], second_ids[b], second_ids[b + 1]);
                b += 1;
            } else {
                self.triangle(paint, first_ids[a], second_ids[b], first_ids[a + 1]);
                a += 1;
            }
        }
    }

    /// A quad that shows from both sides: the face, then its back (reversed winding and normal).
    pub fn quad_double(&mut self, paint: Paint, corners: [Vec3; 4], uv: [Vec2; 4]) {
        self.quad(paint, corners, uv);
        self.quad(
            paint,
            [corners[0], corners[3], corners[2], corners[1]],
            [uv[0], uv[3], uv[2], uv[1]],
        );
    }

    /// A flat card of leaves or strands that shows from both sides, its uv running over its own
    /// plane at `metres` per repeat from `offset`, so that two cards of one tree differ.
    pub fn card(&mut self, paint: Paint, corners: [Vec3; 4], metres: f32, offset: Vec2) {
        let along = (corners[1] - corners[0]).normalize();
        let normal = (corners[2] - corners[0]).cross(corners[3] - corners[1]);
        let across = normal.cross(along).normalize();
        let uv = corners.map(|p| {
            let d = p - corners[0];
            Vec2::new(d.dot(along), -d.dot(across)) / metres + offset
        });
        self.quad_double(paint, corners, uv);
    }

    /// The sides of a box from `min` to `max` that are in `faces`, each a quad of its own with a
    /// hard edge, its uv flat over `metres` by position (so boxes that touch show one texture).
    pub fn cuboid(&mut self, paint: Paint, min: Vec3, max: Vec3, metres: f32, faces: &[Face]) {
        let corner = |x: bool, y: bool, z: bool| {
            Vec3::new(
                if x { max.x } else { min.x },
                if y { max.y } else { min.y },
                if z { max.z } else { min.z },
            )
        };
        for &face in faces {
            // Counter-clockwise seen from outside: the corners as (x, y, z) picks of max or min.
            let corners = match face {
                Face::Front => [
                    corner(false, false, false),
                    corner(false, true, false),
                    corner(true, true, false),
                    corner(true, false, false),
                ],
                Face::Back => [
                    corner(true, false, true),
                    corner(true, true, true),
                    corner(false, true, true),
                    corner(false, false, true),
                ],
                Face::Left => [
                    corner(false, false, false),
                    corner(false, false, true),
                    corner(false, true, true),
                    corner(false, true, false),
                ],
                Face::Right => [
                    corner(true, false, true),
                    corner(true, false, false),
                    corner(true, true, false),
                    corner(true, true, true),
                ],
                Face::Top => [
                    corner(false, true, false),
                    corner(false, true, true),
                    corner(true, true, true),
                    corner(true, true, false),
                ],
                Face::Bottom => [
                    corner(false, false, false),
                    corner(true, false, false),
                    corner(true, false, true),
                    corner(false, false, true),
                ],
            };
            self.quad_flat(paint, corners, metres);
        }
    }

    /// A lofted surface: `rows` of points, all of one length, joined row to row and point to point.
    /// With `wrap` the last point of a row joins the first (a closed tube), and the row's first
    /// vertex is made twice so that its uv can run on to the end; `uv(row, column)` is asked for
    /// that extra column too. The normals come from the points' neighbours, so they are smooth
    /// across rows and, with `wrap`, across the seam. A row of the loft runs up and a column runs
    /// the way [`ring`] does, which faces the surface outward; a surface laid with its rows the
    /// other way faces the other way.
    pub fn surface(
        &mut self,
        paint: Paint,
        rows: &[Vec<Vec3>],
        wrap: bool,
        uv: impl Fn(usize, usize) -> Vec2,
    ) {
        self.surface_with(|_| paint, rows, wrap, uv);
    }

    /// [`Shaper::surface`] with a paint that depends on the normal at each vertex (a rock's moss,
    /// which grows on what faces up). The paints may differ in their weights only.
    pub fn surface_with(
        &mut self,
        paint_at: impl Fn(Vec3) -> Paint,
        rows: &[Vec<Vec3>],
        wrap: bool,
        uv: impl Fn(usize, usize) -> Vec2,
    ) {
        self.surface_painted(|_, _, normal| paint_at(normal), rows, wrap, uv);
    }

    /// [`Shaper::surface`] with a paint for each point: `paint_at(row, column, normal)`, the column
    /// of a wrapped seam's extra vertex being the first's (so the two agree). The paints may differ
    /// in their colour and weights only, since every triangle keeps one set of layers: a quilt's
    /// seams, a cap's panels and a wrapped band's stripes are colours of the points.
    pub fn surface_painted(
        &mut self,
        paint_at: impl Fn(usize, usize, Vec3) -> Paint,
        rows: &[Vec<Vec3>],
        wrap: bool,
        uv: impl Fn(usize, usize) -> Vec2,
    ) {
        let height = rows.len();
        let width = rows[0].len();
        assert!(
            height >= 2 && width >= 2 && rows.iter().all(|row| row.len() == width),
            "a surface is at least two rows of at least two points, all of one length"
        );
        let stride = if wrap { width + 1 } else { width };
        let mut ids = Vec::with_capacity(height * stride);
        let mut paints = Vec::with_capacity(height * stride);
        for r in 0..height {
            let (above, below) = ((r + 1).min(height - 1), r.saturating_sub(1));
            for c in 0..stride {
                let column = c % width;
                let (before, after) = if wrap {
                    ((column + width - 1) % width, (column + 1) % width)
                } else {
                    (column.saturating_sub(1), (column + 1).min(width - 1))
                };
                let along = rows[r][after] - rows[r][before];
                let up = rows[above][column] - rows[below][column];
                let normal = up.cross(along).try_normalize().unwrap_or(Vec3::Y);
                let paint = paint_at(r, column, normal);
                ids.push(self.vertex(paint, rows[r][column], normal, uv(r, c)));
                paints.push(paint);
            }
        }
        for r in 0..height - 1 {
            for c in 0..stride - 1 {
                let a = r * stride + c;
                let (b, d) = (a + 1, a + stride);
                let e = d + 1;
                self.triangle(paints[a], ids[a], ids[d], ids[e]);
                self.triangle(paints[a], ids[a], ids[e], ids[b]);
            }
        }
    }

    /// A surface that shows from both sides: [`Shaper::surface`] and, after it, the same points
    /// with the rows taken the other way round.
    pub fn surface_double(
        &mut self,
        paint: Paint,
        rows: &[Vec<Vec3>],
        uv: impl Fn(usize, usize) -> Vec2,
    ) {
        self.surface(paint, rows, false, &uv);
        let last = rows.len() - 1;
        let reversed: Vec<Vec<Vec3>> = rows.iter().rev().cloned().collect();
        self.surface(paint, &reversed, false, |r, c| uv(last - r, c));
    }

    /// A tube along `path`, `radii[k]` thick at `path[k]` and `sides` sided, its uv `metres.x`
    /// round (a whole number of repeats, at least one) and `metres.y` along. The rings are laid
    /// across the path's direction; the tube is open at both ends.
    pub fn tube(&mut self, paint: Paint, path: &[Vec3], radii: &[f32], sides: usize, metres: Vec2) {
        assert!(path.len() >= 2 && path.len() == radii.len());
        let last = path.len() - 1;
        let rows: Vec<Vec<Vec3>> = (0..=last)
            .map(|k| {
                let direction = (path[(k + 1).min(last)] - path[k.saturating_sub(1)]).normalize();
                ring_in(path[k], frame(direction), sides, radii[k])
            })
            .collect();
        let widest = radii.iter().fold(0.0f32, |most, &r| most.max(r));
        let repeats = (TAU * widest / metres.x).round().max(1.0);
        let mut along = vec![0.0f32; path.len()];
        for k in 1..path.len() {
            along[k] = along[k - 1] + (path[k] - path[k - 1]).length();
        }
        self.surface(paint, &rows, true, |r, c| {
            Vec2::new(c as f32 / sides as f32 * repeats, along[r] / metres.y)
        });
    }

    /// A flat cap over a ring of points: a fan from their middle, facing `toward`.
    pub fn cap(&mut self, paint: Paint, ring: &[Vec3], toward: Vec3, metres: f32) {
        let middle = ring.iter().fold(Vec3::ZERO, |sum, &p| sum + p) / ring.len() as f32;
        let normal = toward.normalize();
        let hub = self.vertex(paint, middle, normal, planar(middle, normal, metres));
        let ids: Vec<u32> = ring
            .iter()
            .map(|&p| self.vertex(paint, p, normal, planar(p, normal, metres)))
            .collect();
        for k in 0..ring.len() {
            let (a, b) = (ids[k], ids[(k + 1) % ring.len()]);
            let facing = (ring[(k + 1) % ring.len()] - middle).cross(ring[k] - middle);
            if facing.dot(normal) >= 0.0 {
                self.triangle(paint, hub, b, a);
            } else {
                self.triangle(paint, hub, a, b);
            }
        }
    }

    /// A [`Dome`] shaped into `points` (one per `dome.dirs`), as a shell with smooth normals, a
    /// flat uv per triangle over `metres`, and a skirt of vertical wall from the rim down to the
    /// height `-sink`, so it never floats on uneven ground. `paint_at` picks the paint from the
    /// normal.
    pub fn shell(
        &mut self,
        dome: &Dome,
        points: &[Vec3],
        sink: f32,
        metres: f32,
        paint_at: impl Fn(Vec3) -> Paint,
    ) {
        assert_eq!(points.len(), dome.dirs.len());
        let at = |k: u32| points[k as usize];
        let mut normals = vec![Vec3::ZERO; points.len()];
        for &[a, b, c] in &dome.triangles {
            let face = (at(b) - at(a)).cross(at(c) - at(a));
            for k in [a, b, c] {
                normals[k as usize] += face;
            }
        }
        for normal in &mut normals {
            *normal = normal.try_normalize().unwrap_or(Vec3::Y);
        }
        for &[a, b, c] in &dome.triangles {
            let face = (at(b) - at(a)).cross(at(c) - at(a)).normalize();
            let ids = [a, b, c].map(|k| {
                let paint = paint_at(normals[k as usize]);
                self.vertex(
                    paint,
                    at(k),
                    normals[k as usize],
                    planar(at(k), face, metres),
                )
            });
            let paint = paint_at(normals[a as usize]);
            self.triangle(paint, ids[0], ids[1], ids[2]);
        }
        let upper: Vec<Vec3> = dome.rim.iter().map(|&k| at(k)).collect();
        let lower: Vec<Vec3> = upper.iter().map(|p| Vec3::new(p.x, -sink, p.z)).collect();
        let mut around = vec![0.0f32; upper.len() + 1];
        for k in 0..upper.len() {
            let next = upper[(k + 1) % upper.len()];
            around[k + 1] = around[k] + (next - upper[k]).length();
        }
        let rows = [lower, upper];
        self.surface_with(&paint_at, &rows, true, |r, c| {
            let y = rows[r][c % rows[r].len()].y;
            Vec2::new(around[c] / metres, -y / metres)
        });
    }
}

#[cfg(test)]
pub(crate) fn assert_faces_outward(mesh: &Mesh) {
    // Every triangle's winding agrees with the normals its vertices carry: a face drawn the wrong
    // way round is culled, and a normal the wrong way lights the inside.
    for (number, triangle) in mesh.indices.as_chunks::<3>().0.iter().enumerate() {
        let [a, b, c] = triangle.map(|k| mesh.vertices[k as usize]);
        let face = (b.position() - a.position()).cross(c.position() - a.position());
        let normal = a.normal() + b.normal() + c.normal();
        assert!(
            face.dot(normal) > 0.0,
            "triangle {number} is wound against its normals: {a:?} {b:?} {c:?}"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shaper() -> Shaper {
        Shaper::new(Light::new(7, 0.0, CONTACT_METRES))
    }

    fn stone() -> Paint {
        Paint::of(TextureId::CarvedStone)
    }

    #[test]
    fn the_light_darkens_the_foot_fades_the_shadow_and_shades_by_the_normal() {
        let light = Light {
            brightness: 1.0,
            shadow: 0.0,
            contact: 2.0,
        };
        let at = |y: f32, normal: Vec3| light.tint(y, normal).x;
        assert!((at(0.0, Vec3::Y) - CONTACT_TINT).abs() < 1e-6);
        assert!((at(2.0, Vec3::Y) - 1.0).abs() < 1e-6);
        assert!(at(0.5, Vec3::Y) < at(1.0, Vec3::Y));
        // A wall gets the terrain's ambient, a face turned down the least.
        assert!((at(5.0, Vec3::X) - TINT.ambient_side).abs() < 1e-6);
        assert!((at(5.0, -Vec3::Y) - UNDERSIDE).abs() < 1e-6);
        // A full shadow band is the terrain's shadow colour at the foot and gone at 6 m.
        let shaded = Light {
            shadow: 1.0,
            ..light
        };
        let foot = shaded.tint(0.0, Vec3::Y);
        assert!((foot.x - CONTACT_TINT * TINT.shadow_colour.x).abs() < 1e-6);
        assert!(foot.x < foot.z * 1.5 && foot.z < foot.y);
        assert_eq!(shaded.tint(6.0, Vec3::Y), light.tint(6.0, Vec3::Y));
        // A low object's contact is short.
        assert!(
            Light::new(1, 0.0, 0.3).tint(0.5, Vec3::Y).x
                > Light::new(1, 0.0, 2.0).tint(0.5, Vec3::Y).x
        );
    }

    #[test]
    fn brightness_is_the_instances_own_and_stays_within_its_spread() {
        let values: Vec<f32> = (0..200)
            .map(|seed| Light::new(seed, 0.0, 2.0).brightness)
            .collect();
        assert!(
            values
                .iter()
                .all(|b| (1.0 - BRIGHTNESS_SPREAD..=1.0 + BRIGHTNESS_SPREAD).contains(b))
        );
        let least = values.iter().fold(f32::MAX, |a, &b| a.min(b));
        let most = values.iter().fold(f32::MIN, |a, &b| a.max(b));
        assert!(most - least > BRIGHTNESS_SPREAD, "{least} to {most}");
        assert_eq!(Light::new(5, 0.0, 2.0), Light::new(5, 0.0, 2.0));
        assert_ne!(Light::new(5, 0.0, 2.0), Light::new(6, 0.0, 2.0));
    }

    #[test]
    fn dice_give_the_same_numbers_for_a_seed_and_other_ones_for_another() {
        let draw = |seed| {
            let mut dice = Dice::new(seed);
            (0..8).map(|_| dice.unit()).collect::<Vec<_>>()
        };
        assert_eq!(draw(3), draw(3));
        assert_ne!(draw(3), draw(4));
        let mut dice = Dice::new(9);
        for _ in 0..500 {
            assert!((0.0..1.0).contains(&dice.unit()));
            assert!((-1.0..1.0).contains(&dice.signed()));
            assert!((2.0..5.0).contains(&dice.between(2.0, 5.0)));
            assert!(dice.below(4) < 4);
            assert!((dice.turn().length() - 1.0).abs() < 1e-5);
        }
    }

    #[test]
    fn a_box_has_six_outward_faces_that_enclose_its_volume() {
        let mut s = shaper();
        s.cuboid(
            stone(),
            Vec3::new(-1.0, 0.0, -2.0),
            Vec3::new(1.0, 3.0, 2.0),
            2.0,
            &Face::ALL,
        );
        let parts = s.finish();
        assert_eq!(parts.opaque.triangle_count(), 12);
        assert!(parts.cutout.is_empty());
        assert_eq!(parts.opaque.validate(), Ok(()));
        assert_faces_outward(&parts.opaque);
        // Each vertex's normal is the face's, an axis.
        for v in &parts.opaque.vertices {
            assert!(v.normal().abs().max_element() > 0.999);
        }
        // The signed volume of a closed outward surface is the box's: 2 * 3 * 4.
        let volume: f32 = parts
            .opaque
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|k| parts.opaque.vertices[k as usize].position());
                a.dot(b.cross(c)) / 6.0
            })
            .sum();
        assert!((volume - 24.0).abs() < 1e-4, "{volume}");
        // Only the faces asked for.
        let mut s = shaper();
        s.cuboid(stone(), Vec3::ZERO, Vec3::ONE, 1.0, &Face::STANDING);
        assert_eq!(s.finish().opaque.triangle_count(), 10);
    }

    #[test]
    fn a_surface_wraps_into_a_tube_with_smooth_outward_normals_and_a_seam_that_agrees() {
        let mut s = shaper();
        let rows: Vec<Vec<Vec3>> = [0.0, 1.0, 2.0]
            .iter()
            .map(|&y| ring(Vec3::new(0.0, y, 0.0), 8, |_| 0.5))
            .collect();
        s.surface(stone(), &rows, true, |r, c| {
            Vec2::new(c as f32 / 8.0, r as f32)
        });
        let mesh = s.finish().opaque;
        assert_eq!(mesh.triangle_count(), 2 * 8 * 2);
        assert_eq!(
            mesh.vertices.len(),
            3 * 9,
            "the seam's vertex is made twice"
        );
        assert_eq!(mesh.validate(), Ok(()));
        assert_faces_outward(&mesh);
        for v in &mesh.vertices {
            let radial = Vec3::new(v.position[0], 0.0, v.position[2]).normalize();
            assert!(v.normal().dot(radial) > 0.999, "a tube's normal is radial");
        }
        let (first, last) = (&mesh.vertices[0], &mesh.vertices[8]);
        assert_eq!(first.position, last.position);
        assert_eq!(first.normal, last.normal, "no shading seam");
        assert_eq!((first.uv[0], last.uv[0]), (0.0, 1.0));
    }

    #[test]
    fn a_painted_surface_colours_each_point_by_its_row_and_column_and_its_seam_agrees() {
        let mut s = shaper();
        let rows: Vec<Vec<Vec3>> = [0.0, 1.0, 2.0]
            .iter()
            .map(|&y| ring(Vec3::new(0.0, y, 0.0), 8, |_| 0.5))
            .collect();
        // The first column of every row is half as bright as the others, the middle row a quarter
        // as bright as the outer ones (colour only: the layers stay one set).
        s.surface_painted(
            |r, c, normal| {
                assert!(
                    normal.y.abs() < 1e-3,
                    "the paint is given the point's normal"
                );
                stone().dimmed(if r == 1 { 0.25 } else { 1.0 } * if c == 0 { 0.5 } else { 1.0 })
            },
            &rows,
            true,
            |r, c| Vec2::new(c as f32 / 8.0, r as f32),
        );
        let mesh = s.finish().opaque;
        assert_eq!(mesh.triangle_count(), 2 * 8 * 2);
        assert_eq!(mesh.validate(), Ok(()));
        assert_faces_outward(&mesh);
        for row in 0..3 {
            let first = &mesh.vertices[row * 9];
            let second = &mesh.vertices[row * 9 + 1];
            let seam = &mesh.vertices[row * 9 + 8];
            assert!(
                (first.tint[0] / second.tint[0] - 0.5).abs() < 1e-5,
                "row {row}"
            );
            assert_eq!(
                first.tint, seam.tint,
                "the seam's extra vertex has the first's paint"
            );
            assert_eq!(first.layers, second.layers);
        }
        // The same height and normal give the middle row a quarter of an outer row's tint.
        let light = Light::new(7, 0.0, CONTACT_METRES);
        let (outer, middle) = (&mesh.vertices[1], &mesh.vertices[9 + 1]);
        let ratio = (middle.tint[0] / light.tint(1.0, middle.normal()).x)
            / (outer.tint[0] / light.tint(0.0, outer.normal()).x);
        assert!((ratio - 0.25).abs() < 1e-5, "{ratio}");
    }

    #[test]
    fn a_double_sided_surface_has_a_face_and_its_back() {
        let mut s = shaper();
        let rows = vec![
            vec![Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.0, 0.0)],
            vec![Vec3::new(0.0, 1.0, 0.0), Vec3::new(1.0, 1.0, 0.0)],
        ];
        s.surface_double(Paint::of(TextureId::LeafCard), &rows, |r, c| {
            Vec2::new(c as f32, r as f32)
        });
        let parts = s.finish();
        assert!(parts.opaque.is_empty(), "a leaf card is a cut-out");
        let mesh = &parts.cutout;
        assert_eq!(mesh.triangle_count(), 4);
        assert_eq!(mesh.validate(), Ok(()));
        assert_faces_outward(mesh);
        let facing: Vec<f32> = mesh.vertices.iter().map(|v| v.normal().z).collect();
        assert!(facing.iter().any(|&z| z > 0.99) && facing.iter().any(|&z| z < -0.99));
    }

    #[test]
    fn a_dome_has_4_n_squared_outward_triangles_and_a_rim_of_4_n_points() {
        for n in [1usize, 2, 3, 6] {
            let dome = Dome::new(n);
            assert_eq!(dome.triangles.len(), 4 * n * n);
            assert_eq!(dome.dirs.len(), 2 * n * n + 2 * n + 1);
            assert_eq!(dome.rim.len(), 4 * n);
            let mut seen = vec![0u32; dome.dirs.len()];
            for t in &dome.triangles {
                for &k in t {
                    seen[k as usize] += 1;
                }
                let [a, b, c] = t.map(|k| dome.dirs[k as usize]);
                let face = (b - a).cross(c - a);
                assert!(face.length() > 1e-4, "a triangle has area");
                assert!(
                    face.dot(a + b + c) > 0.0,
                    "counter-clockwise seen from outside"
                );
            }
            assert!(seen.iter().all(|&count| count > 0), "every point is used");
            for &k in &dome.dirs {
                assert!((k.length() - 1.0).abs() < 1e-5 && k.y >= 0.0);
            }
            // The rim is on the ground plane, in the order of `ring`.
            for (i, &k) in dome.rim.iter().enumerate() {
                let d = dome.dirs[k as usize];
                assert!(d.y.abs() < 1e-6);
                let (sin, cos) = sin_cos(TAU * i as f32 / dome.rim.len() as f32);
                if n == 1 || i % n == 0 {
                    // The corners of the octahedron's equator lie at the quarter turns.
                    let quarter = i / n;
                    let corner = [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)][quarter];
                    assert!((d.x - corner.0).abs() < 1e-5 && (d.z - corner.1).abs() < 1e-5);
                }
                assert!(
                    d.x * cos + d.z * sin > 0.7,
                    "point {i} of the rim is near angle {i}"
                );
            }
        }
    }

    #[test]
    fn a_shell_over_a_dome_is_a_smooth_closed_skin_with_a_skirt() {
        let dome = Dome::new(3);
        let points: Vec<Vec3> = dome
            .dirs
            .iter()
            .map(|&d| d * Vec3::new(1.0, 0.8, 1.2) + Vec3::Y * 0.2)
            .collect();
        let mut s = shaper();
        s.shell(&dome, &points, 0.5, 2.0, |_| stone());
        let mesh = s.finish().opaque;
        assert_eq!(mesh.triangle_count(), 4 * 9 + 12 * 2);
        assert_eq!(mesh.validate(), Ok(()));
        assert_faces_outward(&mesh);
        let bounds = mesh.bounds().unwrap();
        assert!(
            (bounds.min.y + 0.5).abs() < 1e-6,
            "the skirt reaches the sink"
        );
        assert!((bounds.max.y - 1.0).abs() < 1e-5);
        // Smooth: the apex's normal is up.
        let top = mesh
            .vertices
            .iter()
            .max_by(|a, b| a.position[1].total_cmp(&b.position[1]))
            .unwrap();
        assert!(top.normal().y > 0.99);
    }

    #[test]
    fn a_tube_follows_its_path_and_a_cap_closes_it() {
        let path = [
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 0.5, 0.0),
            Vec3::new(2.0, 0.5, 0.5),
        ];
        let mut s = shaper();
        s.tube(stone(), &path, &[0.2, 0.15, 0.1], 6, Vec2::new(1.0, 1.0));
        let ring = ring_in(path[2], frame(Vec3::new(1.0, 0.0, 0.5).normalize()), 6, 0.1);
        s.cap(stone(), &ring, Vec3::new(1.0, 0.0, 0.5), 1.0);
        let mesh = s.finish().opaque;
        assert_eq!(mesh.triangle_count(), 2 * 6 * 2 + 6);
        assert_eq!(mesh.validate(), Ok(()));
        assert_faces_outward(&mesh);
    }

    #[test]
    fn a_frame_is_a_right_handed_set_of_unit_axes_for_any_direction() {
        for d in [
            Vec3::Y,
            Vec3::X,
            Vec3::new(1.0, 2.0, 3.0),
            -Vec3::Y,
            Vec3::new(0.1, 0.99, 0.0),
        ] {
            let d = d.normalize();
            let (a, b) = frame(d);
            assert!((a.length() - 1.0).abs() < 1e-5 && (b.length() - 1.0).abs() < 1e-5);
            assert!(a.dot(d).abs() < 1e-5 && b.dot(d).abs() < 1e-5 && a.dot(b).abs() < 1e-5);
            assert!((a.cross(b) - d).length() < 1e-5);
        }
    }

    #[test]
    fn parts_move_and_turn_both_meshes() {
        let mut s = shaper();
        s.quad_flat(
            stone(),
            [Vec3::ZERO, Vec3::Y, Vec3::new(1.0, 1.0, 0.0), Vec3::X],
            1.0,
        );
        s.card(
            Paint::of(TextureId::LeafCard),
            [Vec3::ZERO, Vec3::X, Vec3::new(1.0, 1.0, 0.0), Vec3::Y],
            2.0,
            Vec2::ZERO,
        );
        let one = s.finish();
        assert_eq!(
            (one.opaque.triangle_count(), one.cutout.triangle_count()),
            (2, 4)
        );
        assert_eq!(one.triangle_count(), 6);
        let mut moved = one.clone();
        moved.translate(Vec3::new(0.0, 5.0, 0.0));
        assert_eq!(moved.bounds().unwrap().min.y, 5.0);
        assert_eq!(moved.vertex_count(), one.vertex_count());
        // A quarter turn clockwise takes what lay along +x to +z.
        moved.rotate_yaw(std::f32::consts::FRAC_PI_2);
        let b = moved.bounds().unwrap();
        assert!(b.max.x.abs() < 1e-5 && b.min.x.abs() < 1e-5, "{b:?}");
        assert!(
            (b.max.z - 1.0).abs() < 1e-5 && b.min.z.abs() < 1e-5,
            "{b:?}"
        );
        assert_eq!(Parts::default().bounds(), None);
    }
}
