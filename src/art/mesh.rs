//! The mesh core: the [`Vertex`] every mesh of the level shares, the [`Mesh`] that holds vertices
//! and triangles, and the [`Aabb`] that bounds one. `docs/technical/meshes.md` is the long form,
//! with the byte layout the renderer reads.
//!
//! **Conventions.** Metres, x east, y up, z south, as the level. A triangle is wound
//! counter-clockwise seen from outside, so `(b - a) x (c - a)` points out of the surface and the
//! renderer culls back faces. A cut-out that must show from both sides (a leaf card) is emitted
//! twice: the same face, then its back (reversed winding, negated normals), which
//! `Shaper::quad_double` and `Shaper::card` of `shapes.rs` do. A uv is in tile units: one unit is
//! one repeat of a 256 x 256 texture, and how many metres that is depends on the mesh's use (the
//! terrain's are in `terrain.rs`). A tint is a display-value multiplier of the texture's colour,
//! light and shade baked in, where 1 leaves the texture as painted.
//!
//! **Materials.** A vertex names up to three layers of the texture array and how much of each it
//! shows ([`Materials`]); a surface made of one texture has one layer at the full weight. On the
//! ground the layers of a triangle's three vertices differ, so a renderer must not interpolate
//! them there: it turns each vertex's layers and weights into weights over a fixed set of layers
//! (in the vertex shader) and interpolates those. An object's triangle has the same layers on all
//! three vertices (where two paints meet, the object repeats its vertices instead of sharing
//! them), so only its weights vary.
//!
//! Pure: only exactly rounded float operations (and the trigonometry of [`super::trig`]), so the
//! same arguments always give the same bytes.

use std::mem::{offset_of, size_of};

use bytemuck::{Pod, Zeroable};
use glam::{Vec2, Vec3};

use super::textures::TextureId;
use super::trig::sin_cos;

/// One corner of a triangle. 52 bytes, no padding: the order, the sizes and the offsets are the
/// vertex buffer's layout (`docs/technical/meshes.md`).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Vertex {
    /// Where it is, in metres.
    pub position: [f32; 3],
    /// The unit vector the surface faces here.
    pub normal: [f32; 3],
    /// The texture coordinate, in tile units.
    pub uv: [f32; 2],
    /// The baked light and shade: a multiplier of the texture's colour, never negative.
    pub tint: [f32; 3],
    /// The texture-array layers of up to three materials, the heaviest first (a rock keeps its
    /// two layers in fixed slots instead, whatever their weights). A slot with no weight repeats
    /// the first layer, so every slot names a layer that exists. The three vertices of a ground
    /// triangle differ in them; those of an object's triangle do not.
    pub layers: [u8; 4],
    /// How much of each layer shows, as a unit fraction of 255. The four sum to 255.
    pub weights: [u8; 4],
}

impl Vertex {
    /// The size of a vertex in bytes: the vertex buffer's stride.
    pub const SIZE: usize = size_of::<Vertex>();
    /// Where each field starts, in bytes.
    pub const POSITION_OFFSET: usize = offset_of!(Vertex, position);
    pub const NORMAL_OFFSET: usize = offset_of!(Vertex, normal);
    pub const UV_OFFSET: usize = offset_of!(Vertex, uv);
    pub const TINT_OFFSET: usize = offset_of!(Vertex, tint);
    pub const LAYERS_OFFSET: usize = offset_of!(Vertex, layers);
    pub const WEIGHTS_OFFSET: usize = offset_of!(Vertex, weights);

    /// A vertex of the given attributes.
    pub fn new(position: Vec3, normal: Vec3, uv: Vec2, tint: Vec3, materials: Materials) -> Vertex {
        Vertex {
            position: position.to_array(),
            normal: normal.to_array(),
            uv: uv.to_array(),
            tint: tint.to_array(),
            layers: materials.layers,
            weights: materials.weights,
        }
    }

    /// Where it is.
    pub fn position(&self) -> Vec3 {
        Vec3::from_array(self.position)
    }

    /// The way the surface faces here.
    pub fn normal(&self) -> Vec3 {
        Vec3::from_array(self.normal)
    }
}

/// The textures of a vertex: up to [`Materials::MAX`] layers and their weights, in the form
/// [`Vertex`] stores.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Materials {
    /// The layers: the heaviest first when [`Materials::mix`] makes them, a rock's two in slots of
    /// its own whatever their weights. A slot with no weight repeats the first layer.
    pub layers: [u8; 4],
    /// The weights, in the order of `layers`, summing to 255.
    pub weights: [u8; 4],
}

/// The most materials [`Materials::mix`] weighs in one call, after merging a texture listed twice.
const MAX_CANDIDATES: usize = 8;

impl Materials {
    /// How many layers a vertex shows at once. The fourth slot of [`Vertex::layers`] is never used.
    pub const MAX: usize = 3;

    /// One texture at the full weight.
    pub fn single(texture: TextureId) -> Materials {
        let layer = texture.layer() as u8;
        Materials {
            layers: [layer; 4],
            weights: [255, 0, 0, 0],
        }
    }

    /// The [`Materials::MAX`] heaviest of `candidates` (a texture listed twice counts once, with
    /// the sum), renormalised to sum to 255 by the largest-remainder rule, so a weight is within
    /// one unit of its share. A candidate that is not a positive number is dropped; there must
    /// be at least one. The same candidates always give the same bytes: a tie goes to the lower
    /// layer.
    pub fn mix(candidates: &[(TextureId, f32)]) -> Materials {
        let mut merged = [(0u8, 0.0f32); MAX_CANDIDATES];
        let mut count = 0;
        for &(texture, weight) in candidates {
            if !weight.is_finite() || weight <= 0.0 {
                continue;
            }
            let layer = texture.layer() as u8;
            match merged[..count].iter_mut().find(|entry| entry.0 == layer) {
                Some(entry) => entry.1 += weight,
                None => {
                    assert!(count < MAX_CANDIDATES, "too many materials to weigh");
                    merged[count] = (layer, weight);
                    count += 1;
                }
            }
        }
        assert!(count > 0, "a vertex needs a material with a weight above 0");
        merged[..count].sort_unstable_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        let kept = &merged[..count.min(Self::MAX)];
        let total: f32 = kept.iter().map(|entry| entry.1).sum();

        let mut weights = [0u8; 4];
        let mut remainders = [0.0f32; Self::MAX];
        let mut given = 0u32;
        for (slot, entry) in kept.iter().enumerate() {
            let share = entry.1 / total * 255.0;
            let whole = share.floor();
            weights[slot] = whole as u8;
            remainders[slot] = share - whole;
            given += u32::from(weights[slot]);
        }
        // At most `MAX - 1` units are left; each goes to the largest remainder, the heavier first
        // on a tie.
        for _ in given..255 {
            let best = (0..kept.len()).fold(0, |best, slot| {
                if remainders[slot] > remainders[best] {
                    slot
                } else {
                    best
                }
            });
            weights[best] += 1;
            remainders[best] = -1.0;
        }

        let first = kept[0].0;
        let mut layers = [first; 4];
        for (slot, entry) in kept.iter().enumerate() {
            if weights[slot] > 0 {
                layers[slot] = entry.0;
            }
        }
        Materials { layers, weights }
    }
}

/// An axis-aligned box: what a chunk of a level fills, so that the renderer can cull it by the
/// view's frustum and by its distance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aabb {
    pub min: Vec3,
    pub max: Vec3,
}

impl Aabb {
    /// The smallest box that holds every point, or `None` for no points.
    pub fn from_points(points: impl IntoIterator<Item = Vec3>) -> Option<Aabb> {
        let mut points = points.into_iter();
        let first = points.next()?;
        Some(points.fold(
            Aabb {
                min: first,
                max: first,
            },
            |bounds, p| Aabb {
                min: bounds.min.min(p),
                max: bounds.max.max(p),
            },
        ))
    }

    /// The smallest box that holds both.
    pub fn union(self, other: Aabb) -> Aabb {
        Aabb {
            min: self.min.min(other.min),
            max: self.max.max(other.max),
        }
    }

    /// Whether the point is inside the box or on its surface.
    pub fn contains(&self, p: Vec3) -> bool {
        p.cmpge(self.min).all() && p.cmple(self.max).all()
    }

    /// The box's length along each axis.
    pub fn size(&self) -> Vec3 {
        self.max - self.min
    }
}

/// A fault of a mesh that [`Mesh::validate`] found, with where it is.
#[derive(Clone, Debug, PartialEq)]
pub enum MeshError {
    /// The index list does not make whole triangles.
    PartialTriangle { indices: usize },
    /// A triangle names a vertex that does not exist.
    IndexOutOfRange {
        triangle: usize,
        index: u32,
        vertices: usize,
    },
    /// A position, normal, uv or tint is not a finite number.
    NotFinite {
        vertex: usize,
        attribute: &'static str,
    },
    /// A normal is not a unit vector, within [`Mesh::NORMAL_TOLERANCE`].
    NormalNotUnit { vertex: usize, length: f32 },
    /// A tint channel is below 0: it is a multiplier of light.
    NegativeTint { vertex: usize },
    /// The four weights of a vertex do not sum to 255.
    WeightsDoNotSumTo255 { vertex: usize, sum: u32 },
    /// A vertex names a layer the texture array does not have.
    LayerOutOfRange { vertex: usize, layer: u8 },
    /// A vertex shows the same layer in two slots that have weight.
    DuplicateLayer { vertex: usize, layer: u8 },
    /// A triangle has no area (under [`Mesh::MIN_AREA`]).
    DegenerateTriangle { triangle: usize },
}

/// Triangles with their vertices. Indices are `u32`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub vertices: Vec<Vertex>,
    /// Three indices per triangle, counter-clockwise seen from outside.
    pub indices: Vec<u32>,
}

impl Mesh {
    /// How far from 1 the length of a normal may be.
    pub const NORMAL_TOLERANCE: f32 = 1e-3;
    /// The smallest area of a triangle, in square metres.
    pub const MIN_AREA: f32 = 5e-7;

    /// An empty mesh with room for this many vertices and indices.
    pub fn with_capacity(vertices: usize, indices: usize) -> Mesh {
        Mesh {
            vertices: Vec::with_capacity(vertices),
            indices: Vec::with_capacity(indices),
        }
    }

    /// Adds a vertex and gives its index.
    pub fn push_vertex(&mut self, vertex: Vertex) -> u32 {
        let index = u32::try_from(self.vertices.len()).expect("a mesh has under 2^32 vertices");
        self.vertices.push(vertex);
        index
    }

    /// Adds a triangle of three vertices already in the mesh. It is counter-clockwise seen from
    /// outside when `(b - a) x (c - a)` points outward.
    pub fn push_triangle(&mut self, a: u32, b: u32, c: u32) {
        self.indices.extend([a, b, c]);
    }

    /// Adds the triangles of `other` after those of `self`, its indices moved by the vertices
    /// `self` already has.
    pub fn append(&mut self, other: &Mesh) {
        let total = self.vertices.len() + other.vertices.len();
        assert!(
            u32::try_from(total).is_ok(),
            "a mesh has under 2^32 vertices"
        );
        let first = self.vertices.len() as u32;
        self.vertices.extend_from_slice(&other.vertices);
        self.indices
            .extend(other.indices.iter().map(|&index| first + index));
    }

    /// Moves every vertex by `by`.
    pub fn translate(&mut self, by: Vec3) -> &mut Mesh {
        for vertex in &mut self.vertices {
            vertex.position = (vertex.position() + by).to_array();
        }
        self
    }

    /// Turns the mesh about the vertical axis through the origin, clockwise seen from above, so
    /// that a thing that faced north (-z) faces [`forward_of`](super::trig::forward_of)`(yaw)`.
    /// Within 1e-6 of the true turn for a yaw up to two turns from zero ([`sin_cos`]).
    pub fn rotate_yaw(&mut self, yaw: f32) -> &mut Mesh {
        let (sin, cos) = sin_cos(yaw);
        let turn = |v: [f32; 3]| [v[0] * cos - v[2] * sin, v[1], v[0] * sin + v[2] * cos];
        for vertex in &mut self.vertices {
            vertex.position = turn(vertex.position);
            vertex.normal = turn(vertex.normal);
        }
        self
    }

    /// The box that holds every vertex, or `None` for a mesh with none.
    pub fn bounds(&self) -> Option<Aabb> {
        Aabb::from_points(self.vertices.iter().map(Vertex::position))
    }

    /// How many triangles the index list makes.
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    /// Whether the mesh has no triangle.
    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    /// The vertices as the bytes the vertex buffer holds.
    pub fn vertex_bytes(&self) -> &[u8] {
        bytemuck::cast_slice(&self.vertices)
    }

    /// The indices as the bytes the index buffer holds (`u32`, little endian on the machines the
    /// game runs on).
    pub fn index_bytes(&self) -> &[u8] {
        bytemuck::cast_slice(&self.indices)
    }

    /// Checks what a renderer relies on and gives the first fault: whole triangles whose indices
    /// name vertices; finite positions, normals, uvs and tints; unit normals; no negative tint;
    /// four weights that sum to 255; layers the array has (and no layer twice among the slots that
    /// have weight); and no triangle without area.
    pub fn validate(&self) -> Result<(), MeshError> {
        if !self.indices.len().is_multiple_of(3) {
            return Err(MeshError::PartialTriangle {
                indices: self.indices.len(),
            });
        }
        for (number, vertex) in self.vertices.iter().enumerate() {
            let attributes: [(&'static str, &[f32]); 4] = [
                ("position", &vertex.position),
                ("normal", &vertex.normal),
                ("uv", &vertex.uv),
                ("tint", &vertex.tint),
            ];
            for (attribute, values) in attributes {
                if values.iter().any(|v| !v.is_finite()) {
                    return Err(MeshError::NotFinite {
                        vertex: number,
                        attribute,
                    });
                }
            }
            let length = vertex.normal().length();
            if (length - 1.0).abs() > Self::NORMAL_TOLERANCE {
                return Err(MeshError::NormalNotUnit {
                    vertex: number,
                    length,
                });
            }
            if vertex.tint.iter().any(|&t| t < 0.0) {
                return Err(MeshError::NegativeTint { vertex: number });
            }
            let sum: u32 = vertex.weights.iter().map(|&w| u32::from(w)).sum();
            if sum != 255 {
                return Err(MeshError::WeightsDoNotSumTo255 {
                    vertex: number,
                    sum,
                });
            }
            for (slot, &layer) in vertex.layers.iter().enumerate() {
                if usize::from(layer) >= TextureId::COUNT {
                    return Err(MeshError::LayerOutOfRange {
                        vertex: number,
                        layer,
                    });
                }
                let repeated = vertex.weights[slot] > 0
                    && (0..slot)
                        .any(|first| vertex.weights[first] > 0 && vertex.layers[first] == layer);
                if repeated {
                    return Err(MeshError::DuplicateLayer {
                        vertex: number,
                        layer,
                    });
                }
            }
        }
        for (number, triangle) in self.indices.as_chunks::<3>().0.iter().enumerate() {
            let mut corners = [Vec3::ZERO; 3];
            for (corner, &index) in corners.iter_mut().zip(triangle) {
                let Some(vertex) = self.vertices.get(index as usize) else {
                    return Err(MeshError::IndexOutOfRange {
                        triangle: number,
                        index,
                        vertices: self.vertices.len(),
                    });
                };
                *corner = vertex.position();
            }
            let doubled_area = (corners[1] - corners[0])
                .cross(corners[2] - corners[0])
                .length();
            if doubled_area < 2.0 * Self::MIN_AREA {
                return Err(MeshError::DegenerateTriangle { triangle: number });
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::FRAC_PI_2;

    use super::*;

    fn material(texture: TextureId) -> Materials {
        Materials::single(texture)
    }

    /// A vertex facing up at `position`, fully the ravine's ground.
    fn vertex(x: f32, y: f32, z: f32) -> Vertex {
        Vertex::new(
            Vec3::new(x, y, z),
            Vec3::Y,
            Vec2::new(x, z),
            Vec3::ONE,
            material(TextureId::RavineGround),
        )
    }

    /// One triangle lying flat, wound so that it faces up: counter-clockwise seen from above.
    fn flat_triangle() -> Mesh {
        let mut mesh = Mesh::default();
        let a = mesh.push_vertex(vertex(0.0, 0.0, 0.0));
        let b = mesh.push_vertex(vertex(1.0, 0.0, 1.0));
        let c = mesh.push_vertex(vertex(1.0, 0.0, 0.0));
        mesh.push_triangle(a, b, c);
        mesh
    }

    /// The way triangle `t` faces by its winding: the cross product of its edges.
    fn facing(mesh: &Mesh, t: usize) -> Vec3 {
        let p = |k: usize| mesh.vertices[mesh.indices[3 * t + k] as usize].position();
        (p(1) - p(0)).cross(p(2) - p(0)).normalize()
    }

    #[test]
    fn a_vertex_is_52_bytes_with_no_padding_at_the_offsets_the_doc_gives() {
        assert_eq!(Vertex::SIZE, 52);
        assert_eq!(
            Vertex::SIZE,
            3 * 4 + 3 * 4 + 2 * 4 + 3 * 4 + 4 + 4,
            "the fields fill it: no padding"
        );
        assert_eq!(
            [
                Vertex::POSITION_OFFSET,
                Vertex::NORMAL_OFFSET,
                Vertex::UV_OFFSET,
                Vertex::TINT_OFFSET,
                Vertex::LAYERS_OFFSET,
                Vertex::WEIGHTS_OFFSET
            ],
            [0, 12, 24, 32, 44, 48]
        );
        assert_eq!(size_of::<Vertex>() % 4, 0, "a stride the GPU accepts");
        // The bytes are the fields' bytes in order.
        let v = Vertex::new(
            Vec3::new(1.0, 2.0, 3.0),
            Vec3::Y,
            Vec2::new(0.25, 0.5),
            Vec3::new(0.5, 0.75, 1.0),
            Materials {
                layers: [4, 5, 6, 4],
                weights: [200, 40, 15, 0],
            },
        );
        let bytes = bytemuck::bytes_of(&v);
        assert_eq!(bytes.len(), 52);
        assert_eq!(&bytes[0..4], &1.0f32.to_ne_bytes());
        assert_eq!(&bytes[20..24], &0.0f32.to_ne_bytes());
        assert_eq!(&bytes[24..28], &0.25f32.to_ne_bytes());
        assert_eq!(&bytes[40..44], &1.0f32.to_ne_bytes());
        assert_eq!(&bytes[44..48], &[4, 5, 6, 4]);
        assert_eq!(&bytes[48..52], &[200, 40, 15, 0]);
    }

    #[test]
    fn one_texture_is_one_layer_at_the_full_weight() {
        let m = Materials::single(TextureId::MossRock);
        assert_eq!(m.layers, [3; 4]);
        assert_eq!(m.weights, [255, 0, 0, 0]);
        assert_eq!(Materials::mix(&[(TextureId::MossRock, 0.01)]), m);
    }

    #[test]
    fn a_mix_keeps_the_three_heaviest_renormalised_to_255() {
        let m = Materials::mix(&[
            (TextureId::ForestFloor, 0.2),
            (TextureId::MossRock, 0.5),
            (TextureId::PathDirt, 0.05),
            (TextureId::RedDirt, 0.25),
        ]);
        assert_eq!(m.layers[..3], [3, 2, 4], "the heaviest first");
        assert_eq!(m.layers[3], 3, "the unused slot repeats the first layer");
        assert_eq!(m.weights.iter().map(|&w| u32::from(w)).sum::<u32>(), 255);
        assert_eq!(m.weights[3], 0);
        // 0.5, 0.25 and 0.2 of 0.95: 134.2, 67.1 and 53.7 of 255.
        assert_eq!(&m.weights[..3], &[134, 67, 54]);
    }

    #[test]
    fn the_units_left_over_go_to_the_largest_remainders_and_ties_to_the_lower_layer() {
        // Halves: 127.5 each, one unit left, to the first of the two (the lower layer).
        let m = Materials::mix(&[(TextureId::MossRock, 1.0), (TextureId::RedDirt, 1.0)]);
        assert_eq!((m.layers[0], m.layers[1]), (2, 3));
        assert_eq!(&m.weights[..2], &[128, 127]);
        // Thirds: 85 each, nothing left.
        let m = Materials::mix(&[
            (TextureId::RedDirt, 1.0),
            (TextureId::MossRock, 1.0),
            (TextureId::PathDirt, 1.0),
        ]);
        assert_eq!(&m.weights[..3], &[85, 85, 85]);
        // The order of the candidates changes nothing.
        let again = Materials::mix(&[
            (TextureId::PathDirt, 1.0),
            (TextureId::RedDirt, 1.0),
            (TextureId::MossRock, 1.0),
        ]);
        assert_eq!(m, again);
    }

    #[test]
    fn a_texture_listed_twice_counts_once_and_a_weight_that_is_no_number_is_dropped() {
        let m = Materials::mix(&[
            (TextureId::RavineGround, 0.25),
            (TextureId::RedDirt, 0.5),
            (TextureId::RavineGround, 0.25),
            (TextureId::PathDirt, f32::NAN),
            (TextureId::Bark, -1.0),
            (TextureId::Wood, 0.0),
            (TextureId::Cloth, f32::INFINITY),
        ]);
        assert_eq!(m.weights, [128, 127, 0, 0]);
        assert_eq!(
            m.layers,
            [1, 2, 1, 1],
            "a slot with no weight repeats layer 0 of the mix"
        );
    }

    #[test]
    #[should_panic(expected = "needs a material")]
    fn a_vertex_with_no_material_is_refused() {
        let _ = Materials::mix(&[(TextureId::Bark, 0.0)]);
    }

    #[test]
    fn a_weight_too_small_to_show_leaves_its_slot_empty() {
        let m = Materials::mix(&[(TextureId::RavineGround, 1000.0), (TextureId::RedDirt, 0.5)]);
        assert_eq!(m.weights, [255, 0, 0, 0]);
        assert_eq!(m.layers, [1, 1, 1, 1], "no layer is named without a weight");
        assert!(
            Mesh {
                vertices: vec![Vertex::new(Vec3::ZERO, Vec3::Y, Vec2::ZERO, Vec3::ONE, m)],
                indices: vec![],
            }
            .validate()
            .is_ok()
        );
    }

    #[test]
    fn append_moves_the_indices_by_the_vertices_already_there() {
        let mut mesh = flat_triangle();
        let other = flat_triangle();
        mesh.append(&other);
        assert_eq!(mesh.vertices.len(), 6);
        assert_eq!(mesh.indices, vec![0, 1, 2, 3, 4, 5]);
        assert_eq!(mesh.triangle_count(), 2);
        mesh.append(&Mesh::default());
        assert_eq!(mesh.triangle_count(), 2, "an empty mesh adds nothing");
    }

    #[test]
    fn translate_moves_the_positions_and_nothing_else() {
        let mut mesh = flat_triangle();
        let before = mesh.clone();
        mesh.translate(Vec3::new(10.0, -2.0, 5.0));
        for (a, b) in before.vertices.iter().zip(&mesh.vertices) {
            assert_eq!(b.position(), a.position() + Vec3::new(10.0, -2.0, 5.0));
            assert_eq!((b.normal, b.uv, b.tint), (a.normal, a.uv, a.tint));
            assert_eq!((b.layers, b.weights), (a.layers, a.weights));
        }
        assert_eq!(mesh.indices, before.indices);
    }

    #[test]
    fn a_yaw_turns_clockwise_seen_from_above_so_north_becomes_the_way_the_yaw_faces() {
        // A vertex at the north (-z) turned by a quarter turn faces east (+x), by a half turn south.
        let mut mesh = Mesh::default();
        let mut v = vertex(0.0, 1.0, -1.0);
        v.normal = [0.0, 0.0, -1.0];
        mesh.push_vertex(v);
        let mut east = mesh.clone();
        east.rotate_yaw(FRAC_PI_2);
        assert!((east.vertices[0].position() - Vec3::new(1.0, 1.0, 0.0)).length() < 1e-6);
        assert!((east.vertices[0].normal() - Vec3::X).length() < 1e-6);
        let mut south = mesh.clone();
        south.rotate_yaw(2.0 * FRAC_PI_2);
        assert!((south.vertices[0].position() - Vec3::new(0.0, 1.0, 1.0)).length() < 1e-6);
        // It agrees with `forward_of`: the direction of a yaw is where north is sent.
        for yaw in [0.3f32, 1.0, 2.5, -1.2, 5.0] {
            let mut turned = mesh.clone();
            turned.rotate_yaw(yaw);
            let forward = super::super::trig::forward_of(yaw);
            let p = turned.vertices[0].position();
            assert!((p.x - forward.x).abs() < 1e-6 && (p.z - forward.y).abs() < 1e-6);
        }
    }

    #[test]
    fn a_yaw_keeps_lengths_heights_and_the_way_a_triangle_faces() {
        let mut mesh = flat_triangle();
        mesh.translate(Vec3::new(2.0, 3.0, -4.0));
        let before = mesh.clone();
        mesh.rotate_yaw(1.1);
        for (a, b) in before.vertices.iter().zip(&mesh.vertices) {
            assert_eq!(a.position[1], b.position[1]);
            // The turn is within 1e-6 of a true one, so a length of about 5 m moves by a few 1e-6.
            let (pa, pb) = (a.position(), b.position());
            assert!((Vec2::new(pa.x, pa.z).length() - Vec2::new(pb.x, pb.z).length()).abs() < 1e-5);
            assert!((b.normal().length() - 1.0).abs() < 2e-6);
        }
        assert!(
            facing(&mesh, 0).y > 0.999,
            "a turn about the vertical keeps it up"
        );
        assert_eq!(mesh.indices, before.indices);
        // No turn is no change at all.
        let mut still = before.clone();
        still.rotate_yaw(0.0);
        assert_eq!(still.vertex_bytes(), before.vertex_bytes());
    }

    #[test]
    fn bounds_hold_every_vertex_and_an_empty_mesh_has_none() {
        assert_eq!(Mesh::default().bounds(), None);
        let mut mesh = flat_triangle();
        mesh.translate(Vec3::new(5.0, 2.0, -3.0));
        let bounds = mesh.bounds().unwrap();
        assert_eq!(bounds.min, Vec3::new(5.0, 2.0, -3.0));
        assert_eq!(bounds.max, Vec3::new(6.0, 2.0, -2.0));
        assert!(mesh.vertices.iter().all(|v| bounds.contains(v.position())));
    }

    #[test]
    fn a_box_unites_measures_and_tells_what_it_holds() {
        let a = Aabb::from_points([Vec3::new(0.0, 0.0, 0.0), Vec3::new(2.0, 4.0, 6.0)]).unwrap();
        let b = Aabb::from_points([Vec3::new(-1.0, 1.0, 1.0), Vec3::new(1.0, 2.0, 9.0)]).unwrap();
        let both = a.union(b);
        assert_eq!(both.min, Vec3::new(-1.0, 0.0, 0.0));
        assert_eq!(both.max, Vec3::new(2.0, 4.0, 9.0));
        assert_eq!(a.size(), Vec3::new(2.0, 4.0, 6.0));
        assert!(a.contains(Vec3::new(1.0, 2.0, 3.0)) && a.contains(a.max) && a.contains(a.min));
        assert!(!a.contains(Vec3::new(2.1, 2.0, 3.0)));
        assert_eq!(Aabb::from_points(std::iter::empty::<Vec3>()), None);
    }

    #[test]
    fn a_bytes_view_is_the_vertices_and_the_indices_as_stored() {
        let mesh = flat_triangle();
        assert_eq!(mesh.vertex_bytes().len(), 3 * 52);
        assert_eq!(mesh.index_bytes().len(), 3 * 4);
        assert_eq!(&mesh.index_bytes()[4..8], &1u32.to_ne_bytes());
    }

    /// Each kind of fault is found, and a good mesh passes.
    #[test]
    fn validate_catches_each_kind_of_fault() {
        let good = flat_triangle();
        assert_eq!(good.validate(), Ok(()));
        assert_eq!(Mesh::default().validate(), Ok(()));

        let mut partial = good.clone();
        partial.indices.pop();
        assert_eq!(
            partial.validate(),
            Err(MeshError::PartialTriangle { indices: 2 })
        );

        let mut outside = good.clone();
        outside.indices[2] = 3;
        assert_eq!(
            outside.validate(),
            Err(MeshError::IndexOutOfRange {
                triangle: 0,
                index: 3,
                vertices: 3
            })
        );

        for (attribute, edit) in [
            (
                "position",
                (|v: &mut Vertex| v.position[1] = f32::NAN) as fn(&mut Vertex),
            ),
            ("normal", |v| v.normal[0] = f32::INFINITY),
            ("uv", |v| v.uv[1] = f32::NAN),
            ("tint", |v| v.tint[2] = f32::NEG_INFINITY),
        ] {
            let mut bad = good.clone();
            edit(&mut bad.vertices[1]);
            assert_eq!(
                bad.validate(),
                Err(MeshError::NotFinite {
                    vertex: 1,
                    attribute
                })
            );
        }

        let mut long = good.clone();
        long.vertices[2].normal = [0.0, 1.5, 0.0];
        assert_eq!(
            long.validate(),
            Err(MeshError::NormalNotUnit {
                vertex: 2,
                length: 1.5
            })
        );
        let mut zero = good.clone();
        zero.vertices[0].normal = [0.0; 3];
        assert!(matches!(
            zero.validate(),
            Err(MeshError::NormalNotUnit { vertex: 0, .. })
        ));

        let mut dark = good.clone();
        dark.vertices[0].tint[1] = -0.1;
        assert_eq!(dark.validate(), Err(MeshError::NegativeTint { vertex: 0 }));

        let mut weights = good.clone();
        weights.vertices[1].weights = [200, 54, 0, 0];
        assert_eq!(
            weights.validate(),
            Err(MeshError::WeightsDoNotSumTo255 {
                vertex: 1,
                sum: 254
            })
        );

        let mut layer = good.clone();
        layer.vertices[2].layers[1] = 19;
        assert_eq!(
            layer.validate(),
            Err(MeshError::LayerOutOfRange {
                vertex: 2,
                layer: 19
            })
        );

        let mut twice = good.clone();
        twice.vertices[0].layers = [1, 1, 1, 1];
        twice.vertices[0].weights = [100, 155, 0, 0];
        assert_eq!(
            twice.validate(),
            Err(MeshError::DuplicateLayer {
                vertex: 0,
                layer: 1
            })
        );

        let mut repeated = good.clone();
        repeated.indices = vec![0, 1, 1];
        assert_eq!(
            repeated.validate(),
            Err(MeshError::DegenerateTriangle { triangle: 0 })
        );
        let mut line = good.clone();
        line.vertices[1].position = [0.5, 0.0, 0.0];
        line.vertices[2].position = [1.0, 0.0, 0.0];
        assert_eq!(
            line.validate(),
            Err(MeshError::DegenerateTriangle { triangle: 0 }),
            "three points in a line"
        );
    }
}
