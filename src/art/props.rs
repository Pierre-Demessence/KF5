//! The rocks and the props: every solid or decorative thing of the level that is neither a tree nor
//! the ground. Each builder works in its own frame (the origin on the ground at its place, the
//! front toward -z, `shapes.rs`) and is told its size by a [`PropSpec`], made from what the level
//! says of the prop (the footprint and the height of its `PropKind`), or by a [`RockSpec`]. A
//! builder never reads the level: `world/objects.rs` hands it the sizes.
//!
//! **What each is.** Triangle counts are the most each may have; `docs/technical/meshes.md` lists
//! what each has.
//!
//! | Builder | Shape | Textures | At most |
//! | --- | --- | --- | --- |
//! | [`rock`] | a lumpy dome with a skirt into the ground, or a flat-topped one for the stranger's seat | `MossRock` on top, `RavineCliffRock` on the sides | 200 |
//! | [`ravine_doorway`] | four steps up to a stone facade with moulded jambs, lintel and cornice, a shut door set back with iron bands, a parapet on corbels | `CarvedStone`, `Wood`, `RustedIron` | 600 |
//! | [`doorway_lining`] | the two walls of masonry that line the notch the doorway stands in, in slices as high as the rock beside them | `CarvedStone` | 320 |
//! | [`torch`] | two poles crossed in an X with an iron clamp and a cup between them | `Wood`, `RustedIron` | 100 |
//! | [`campfire`] | a ring of stones, logs leaning on each other, a bed of ash | `RavineCliffRock`, `Wood`, `RavineGround` | 300 |
//! | [`waystone`] | a hooded figure in a robe with its arms folded, on a plinth | `StatueStone` | 500 |
//! | [`standing_stone`] | a rough seven-sided monolith that tapers and has two carved bands | `StatueStone`, `CarvedStone` | 200 |
//! | [`body`] | a fallen traveller lying along the front: coat, legs, boots, a pale head and hand | `Cloth`, `Leather`, `PaleSkin` | 300 |
//! | [`gate_pillar`], [`gate_wing`], [`gate_lintel`], [`gate_slab`] | the gate's pillars, walls, beam and shutting slab | `CarvedStone`, `RustedIron` | 180, 230, 100, 120 |
//! | [`gate_passage`] | the floor, walls, ceiling and end of the dark way behind the doorway | `CarvedStone` | 20 |
//!
//! A prop in the ground reaches down `sink` metres below its place, so that it never floats on
//! uneven ground; the rest of what it says about the ground is in `shapes.rs`.

use glam::{Vec2, Vec3};

use super::mesh::Materials;
use super::noise::{plane, scramble};
use super::paint::smoothstep;
use super::shapes::{
    CONTACT_METRES, Dice, Dome, Face, Light, Paint, Parts, Shaper, frame, ring, ring_in,
};
use super::textures::TextureId;
use super::trig::sin_cos;

/// What the builder of a prop is told.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PropSpec {
    /// Half of its footprint: across (`x`) and along its front (`y`); a circle's radius in both;
    /// zero for a prop with no footprint.
    pub half: Vec2,
    /// How tall it is, from the ground to its top, in metres.
    pub height: f32,
    /// The number of its own, for its brightness and its small variations.
    pub seed: u32,
    /// How much of the ground at its foot lies in a tree's shadow, from 0 to 1.
    pub shadow: f32,
    /// How far below its place it reaches, in metres: at least 1.
    pub sink: f32,
}

impl PropSpec {
    fn light(&self) -> Light {
        Light::new(
            self.seed,
            self.shadow,
            (0.5 * self.height).min(CONTACT_METRES),
        )
    }
}

/// What the builder of a rock is told.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RockSpec {
    /// The radius of its base and its height, in metres: its collider's circle and its top.
    pub radius: f32,
    pub height: f32,
    pub seed: u32,
    pub shadow: f32,
    /// A flat top, for something to sit on.
    pub flat_top: bool,
    /// How mossy it is: 0 is bare cliff rock, 1 has moss wherever it faces up.
    pub moss: f32,
    /// How far below its place its skirt reaches, in metres.
    pub sink: f32,
}

/// The most triangles of each builder, in one table that `world/objects.rs` reads
/// (`docs/technical/meshes.md`, How big, how many, has them against what each makes). The gate's
/// pieces add up to at most 1000 without the slab.
pub const ROCK_BUDGET: usize = 200;
pub const DOORWAY_BUDGET: usize = 600;
pub const DOORWAY_LINING_BUDGET: usize = 320;
pub const TORCH_BUDGET: usize = 100;
pub const CAMPFIRE_BUDGET: usize = 300;
pub const WAYSTONE_BUDGET: usize = 500;
pub const STANDING_STONE_BUDGET: usize = 200;
pub const BODY_BUDGET: usize = 300;
pub const GATE_PILLAR_BUDGET: usize = 180;
pub const GATE_WING_BUDGET: usize = 230;
pub const GATE_LINTEL_BUDGET: usize = 100;
pub const GATE_SLAB_BUDGET: usize = 120;
pub const GATE_PASSAGE_BUDGET: usize = 20;

/// How many metres one repeat of each texture covers on a prop.
const STONE_METRES: f32 = 2.0;
const STATUE_METRES: f32 = 3.0;
const WOOD_METRES: f32 = 1.5;
const IRON_METRES: f32 = 1.0;
const ROCK_METRES: f32 = 2.5;
const CLOTH_METRES: f32 = 0.6;
const SKIN_METRES: f32 = 0.5;

/// A flat rectangle facing -z at depth `z`, from `(x0, y0)` to `(x1, y1)`.
fn front_wall(shaper: &mut Shaper, paint: Paint, x: (f32, f32), y: (f32, f32), z: f32, m: f32) {
    shaper.quad_flat(
        paint,
        [
            Vec3::new(x.0, y.0, z),
            Vec3::new(x.0, y.1, z),
            Vec3::new(x.1, y.1, z),
            Vec3::new(x.1, y.0, z),
        ],
        m,
    );
}

/// A round pole from `from` to `to`, thick `radii` at its two ends, closed at the far end.
fn pole(
    shaper: &mut Shaper,
    paint: Paint,
    (from, to): (Vec3, Vec3),
    radii: (f32, f32),
    sides: usize,
    metres: f32,
) {
    shaper.tube(
        paint,
        &[from, to],
        &[radii.0, radii.1],
        sides,
        Vec2::splat(metres),
    );
    let direction = (to - from).normalize();
    let end = ring_in(to, frame(direction), sides, radii.1);
    shaper.cap(paint, &end, direction, metres);
}

/// A small dome-shaped body of `radii` at `centre`, with a skirt to the ground, all one paint.
fn blob(shaper: &mut Shaper, dome: &Dome, at: (Vec3, Vec3), sink: f32, paint: Paint, m: f32) {
    let points: Vec<Vec3> = dome.dirs.iter().map(|&d| at.0 + d * at.1).collect();
    shaper.shell(dome, &points, sink, m, |_| paint);
}

/// The triangles a rock's dome is cut into: six cells to each edge of the octahedron.
const ROCK_FREQUENCY: usize = 6;
/// How high the rock's widest ring is, as a share of its height, how far its outline's lumps pull
/// the plan in (so a rock never leaves its footprint) and how far the lumps of its surface lower
/// the skin.
const ROCK_EQUATOR: f32 = 0.3;
const ROCK_LUMPS: f32 = 0.3;
const ROCK_BUMPS: f32 = 0.2;

/// A lump of noise on the unit sphere, 0 to 1, from three planes of the plane noise.
fn rock_noise(seed: u32, d: Vec3) -> f32 {
    const F: f32 = 1.7;
    let a = plane::fractal(seed, d.x * F + 5.3, d.z * F + 2.1, 2, 0.5);
    let b = plane::fractal(seed ^ 0x9e37, d.x * F + 9.7, d.y * F * 1.4 + 4.4, 2, 0.5);
    let c = plane::fractal(seed ^ 0x85eb, d.y * F * 1.4 + 1.9, d.z * F + 7.2, 2, 0.5);
    (a + b + c) / 3.0
}

/// A lump of noise round the compass, 0 to 1, of a horizontal unit direction.
fn rock_outline(seed: u32, around: Vec2) -> f32 {
    const F: f32 = 1.1;
    plane::fractal(seed, around.x * F + 5.3, around.y * F + 2.1, 2, 0.5)
}

/// A rock: a dome of 4 * 36 triangles round the middle of its place, with a skirt of vertical wall
/// down to `-sink`, so that it sits on a slope without a gap. Its outline is pulled in by noise of
/// the compass direction, the same share on every ring of a column, so that no part of the skin
/// overhangs however flat the rock is (the scatter makes some 0.5 m high and 4 m across); its
/// surface is lumpy by noise of the whole direction. Moss grows on what faces up, by vertex
/// weights between two fixed layers (so every triangle has one set of layers). Its widest ring is
/// a third of the way up, its top is `height` exactly, and no part of it is further than `radius`
/// from its middle on the plan. At most [`ROCK_BUDGET`].
pub fn rock(spec: &RockSpec) -> Parts {
    let light = Light::new(
        spec.seed,
        spec.shadow,
        (0.5 * spec.height).min(CONTACT_METRES),
    );
    let mut shaper = Shaper::new(light);
    let dome = Dome::new(ROCK_FREQUENCY);
    let seed = scramble(spec.seed ^ 0x726f_636b);
    let equator = ROCK_EQUATOR * spec.height;
    // A flat top is a dome that would rise a lot higher, cut off at the top.
    let rise = (spec.height - equator) * if spec.flat_top { 1.6 } else { 1.0 };
    let mut points: Vec<Vec3> = dome
        .dirs
        .iter()
        .map(|&d| {
            let around = Vec2::new(d.x, d.z).try_normalize().unwrap_or(Vec2::X);
            let shrink = 1.0 - ROCK_LUMPS * smoothstep(0.25, 0.75, rock_outline(seed, around));
            let bump = 1.0 - ROCK_BUMPS * smoothstep(0.25, 0.75, rock_noise(seed, d));
            Vec3::new(
                d.x * spec.radius * shrink,
                equator + d.y * rise * bump,
                d.z * spec.radius * shrink,
            )
        })
        .collect();
    if spec.flat_top {
        for p in &mut points {
            p.y = p.y.min(spec.height);
        }
    } else {
        let top = points.iter().fold(equator, |top, p| top.max(p.y));
        let scale = (spec.height - equator) / (top - equator);
        for p in &mut points {
            p.y = equator + (p.y - equator) * scale;
        }
    }
    let cliff = TextureId::RavineCliffRock.layer() as u8;
    let moss = TextureId::MossRock.layer() as u8;
    shaper.shell(&dome, &points, spec.sink, ROCK_METRES, |normal| {
        let share = spec.moss * smoothstep(0.35, 0.85, normal.y);
        let weight = (share * 255.0).round() as u8;
        Paint {
            materials: Materials {
                layers: [cliff, moss, cliff, cliff],
                weights: [255 - weight, weight, 0, 0],
            },
            colour: Vec3::ONE,
        }
    });
    shaper.finish()
}

/// How thick each wall of the notch's lining is, and how deep the facade's body is: the lining
/// stands from the notch's inner faces (`LINING_THICK` in from the footprint's sides) out into the
/// rock, and the facade is as wide as the notch and the first metre of the lining.
pub const LINING_THICK: f32 = 2.0;
pub const FACADE_DEPTH: f32 = 2.0;
/// How much of the lining's thickness the facade reaches into on each side: its outer end is
/// this far outside the notch's inner faces, hidden in the lining.
const FACADE_IN_LINING: f32 = 1.0;
/// The slices a lining wall is cut into along its length, each as high as the rock beside it.
pub const LINING_SLICES: usize = 20;
/// The steps of the ravine doorway: how many, how high each rises and how deep each is; they fill
/// the front of the footprint, so the facade stands `STEPS * STEP_RUN` in from it.
pub const STEPS: usize = 4;
pub const STEP_RISE: f32 = 0.2;
pub const STEP_RUN: f32 = 0.4;
/// The share of the sky's light that the doorway's masonry gets: it stands in a notch deep in the
/// cliff, so it is near black but for what its torches light, which no paint dims (the shader
/// multiplies the ambient light by a vertex's tint, not the lamps').
const DOORWAY_SKY: f32 = 0.5;
/// Half the steps' width.
pub const STEPS_HALF: f32 = 1.9;
/// The door: half its width, where its threshold and its top are, and how far it is set back.
const DOOR_HALF: f32 = 1.0;
const DOOR_TOP: f32 = 3.7;
pub const DOOR_SETBACK: f32 = 0.45;

/// The shut stone doorway at the back of the notch in the ravine's west cliff: four steps up to a
/// facade of carved stone, a door of dark planks set back in it with three iron bands, pilasters
/// (jambs) with a base and a capital on each side, a moulded lintel and cornice over them, and a
/// parapet on ten corbels. The footprint is the whole notch: the facade stands at its back, its
/// body [`FACADE_DEPTH`] deep and as wide as the notch's inner faces and the first metre of the
/// lining, which hides its sides; its back is not drawn, it is in the rock. At most
/// [`DOORWAY_BUDGET`].
pub fn ravine_doorway(spec: &PropSpec) -> Parts {
    let mut shaper = Shaper::new(spec.light());
    let (stone, wood, iron) = (
        Paint::of(TextureId::CarvedStone).dimmed(DOORWAY_SKY),
        Paint::of(TextureId::Wood).dimmed(DOORWAY_SKY),
        Paint::of(TextureId::RustedIron).dimmed(DOORWAY_SKY),
    );
    let (hx, hz, top, sink) = (
        spec.half.x - LINING_THICK + FACADE_IN_LINING,
        spec.half.y,
        spec.height,
        spec.sink,
    );
    let face = hz - FACADE_DEPTH;
    let sill = STEPS as f32 * STEP_RISE;
    let door = face + DOOR_SETBACK;
    let eaves = top - 0.6;

    // The steps, each a block that reaches the facade, so that its riser, tread and ends show.
    for k in 0..STEPS {
        let front = face - (STEPS - k) as f32 * STEP_RUN;
        shaper.cuboid(
            stone,
            Vec3::new(-STEPS_HALF, -sink, front),
            Vec3::new(STEPS_HALF, STEP_RISE * (k + 1) as f32, face),
            STONE_METRES,
            &[Face::Front, Face::Top, Face::Left, Face::Right],
        );
    }
    // The facade as three rectangles round the opening.
    front_wall(
        &mut shaper,
        stone,
        (-hx, -DOOR_HALF),
        (-sink, eaves),
        face,
        STONE_METRES,
    );
    front_wall(
        &mut shaper,
        stone,
        (DOOR_HALF, hx),
        (-sink, eaves),
        face,
        STONE_METRES,
    );
    front_wall(
        &mut shaper,
        stone,
        (-DOOR_HALF, DOOR_HALF),
        (DOOR_TOP, eaves),
        face,
        STONE_METRES,
    );
    // The opening's sides, top and sill, and the door in it.
    let (low, high) = (sill, DOOR_TOP);
    shaper.quad_flat(
        stone,
        [
            Vec3::new(-DOOR_HALF, low, door),
            Vec3::new(-DOOR_HALF, low, face),
            Vec3::new(-DOOR_HALF, high, face),
            Vec3::new(-DOOR_HALF, high, door),
        ],
        STONE_METRES,
    );
    shaper.quad_flat(
        stone,
        [
            Vec3::new(DOOR_HALF, low, face),
            Vec3::new(DOOR_HALF, low, door),
            Vec3::new(DOOR_HALF, high, door),
            Vec3::new(DOOR_HALF, high, face),
        ],
        STONE_METRES,
    );
    shaper.quad_flat(
        stone,
        [
            Vec3::new(-DOOR_HALF, high, face),
            Vec3::new(DOOR_HALF, high, face),
            Vec3::new(DOOR_HALF, high, door),
            Vec3::new(-DOOR_HALF, high, door),
        ],
        STONE_METRES,
    );
    shaper.quad_flat(
        stone,
        [
            Vec3::new(-DOOR_HALF, low, face),
            Vec3::new(-DOOR_HALF, low, door),
            Vec3::new(DOOR_HALF, low, door),
            Vec3::new(DOOR_HALF, low, face),
        ],
        STONE_METRES,
    );
    front_wall(
        &mut shaper,
        wood,
        (-DOOR_HALF, DOOR_HALF),
        (low, high),
        door,
        WOOD_METRES,
    );
    for centre in [1.35, 2.25, 3.15] {
        shaper.cuboid(
            iron,
            Vec3::new(-DOOR_HALF + 0.02, centre - 0.09, door - 0.05),
            Vec3::new(DOOR_HALF - 0.02, centre + 0.09, door),
            IRON_METRES,
            &[
                Face::Front,
                Face::Top,
                Face::Bottom,
                Face::Left,
                Face::Right,
            ],
        );
    }
    // The jambs with their bases and capitals, then the lintel and the cornice over them.
    for side in [-1.0f32, 1.0] {
        let (near, far) = (DOOR_HALF, DOOR_HALF + 0.5);
        let (x0, x1) = if side < 0.0 {
            (-far, -near)
        } else {
            (near, far)
        };
        shaper.cuboid(
            stone,
            Vec3::new(x0, low, face - 0.18),
            Vec3::new(x1, high, face),
            STONE_METRES,
            &[Face::Front, Face::Left, Face::Right],
        );
        let (b0, b1) = if side < 0.0 {
            (-far - 0.1, -near)
        } else {
            (near, far + 0.1)
        };
        for (y0, y1) in [(low, low + 0.35), (high - 0.3, high)] {
            shaper.cuboid(
                stone,
                Vec3::new(b0, y0, face - 0.26),
                Vec3::new(b1, y1, face),
                STONE_METRES,
                &[
                    Face::Front,
                    Face::Top,
                    Face::Bottom,
                    Face::Left,
                    Face::Right,
                ],
            );
        }
    }
    for (reach, y0, y1, out) in [
        (DOOR_HALF + 0.75, DOOR_TOP, DOOR_TOP + 0.45, 0.3),
        (DOOR_HALF + 0.95, DOOR_TOP + 0.45, DOOR_TOP + 0.7, 0.45),
    ] {
        shaper.cuboid(
            stone,
            Vec3::new(-reach, y0, face - out),
            Vec3::new(reach, y1, face),
            STONE_METRES,
            &[
                Face::Front,
                Face::Top,
                Face::Bottom,
                Face::Left,
                Face::Right,
            ],
        );
    }
    // A string course along the facade on each side of the jambs, the parapet and the corbels that
    // carry it.
    for (x0, x1) in [(-hx, -DOOR_HALF - 0.5), (DOOR_HALF + 0.5, hx)] {
        shaper.cuboid(
            stone,
            Vec3::new(x0, 1.7, face - 0.08),
            Vec3::new(x1, 1.85, face),
            STONE_METRES,
            &[
                Face::Front,
                Face::Top,
                Face::Bottom,
                Face::Left,
                Face::Right,
            ],
        );
    }
    shaper.cuboid(
        stone,
        Vec3::new(-hx, eaves, face - 0.3),
        Vec3::new(hx, top, hz),
        STONE_METRES,
        &[
            Face::Front,
            Face::Bottom,
            Face::Left,
            Face::Right,
            Face::Top,
        ],
    );
    for k in 0..10 {
        let x = lerp_across(hx - 0.35, k, 10);
        shaper.cuboid(
            stone,
            Vec3::new(x - 0.14, eaves - 0.3, face - 0.26),
            Vec3::new(x + 0.14, eaves, face),
            STONE_METRES,
            &[Face::Front, Face::Bottom, Face::Left, Face::Right],
        );
    }
    shaper.finish()
}

/// The two walls of masonry that line the notch the doorway stands in, from the mouth at the front
/// of the footprint to its back: each [`LINING_THICK`] thick, its inner face that far inside the
/// footprint's side (1 m inside the notch's own edge), cut into [`LINING_SLICES`] slices along its
/// length. `tops` says how high each slice is (the left wall's, then the right's; from the front),
/// from the prop's own ground; the level makes it the height of the rock beside the slice's outer
/// face, so the lining never stands above the rock it is cut into, and a slice of 0 or less is not
/// built. A slice shows its inner face, its top and what stands above the slices before and after
/// it; its outer face is in the rock and is not drawn. Neighbours meet corner to corner, so the
/// wall has no gaps. At most [`DOORWAY_LINING_BUDGET`].
pub fn doorway_lining(spec: &PropSpec, tops: &[[f32; LINING_SLICES]; 2]) -> Parts {
    let mut shaper = Shaper::new(spec.light());
    let stone = Paint::of(TextureId::CarvedStone).dimmed(DOORWAY_SKY);
    let (outer, hz) = (spec.half.x, spec.half.y);
    let inner = outer - LINING_THICK;
    let width = 2.0 * hz / LINING_SLICES as f32;
    for (wall, side) in [-1.0f32, 1.0].into_iter().enumerate() {
        let (x0, x1) = (side * inner, side * outer);
        let (left, right) = (x0.min(x1), x0.max(x1));
        let foot = -spec.sink;
        // How high the wall stands at a slice: its foot where none is built.
        let top_of = |slice: Option<usize>| match slice.and_then(|k| tops[wall].get(k)) {
            Some(&top) if top > 0.0 => top,
            _ => foot,
        };
        for (slice, &height) in tops[wall].iter().enumerate() {
            if height <= 0.0 {
                continue;
            }
            let (before, after) = (top_of(slice.checked_sub(1)), top_of(Some(slice + 1)));
            // Both neighbours work a shared edge out the same way, to the last bit.
            let [near, far] = [slice, slice + 1].map(|k| -hz + width * k as f32);
            // The inner face's upright edges, each with a point where the neighbour's top meets it.
            let upright = |z: f32, neighbour: f32| -> Vec<Vec3> {
                let meets = (neighbour > foot && neighbour < height).then_some(neighbour);
                [Some(foot), meets, Some(height)]
                    .into_iter()
                    .flatten()
                    .map(|y| Vec3::new(x0, y, z))
                    .collect()
            };
            let (near_edge, far_edge) = (upright(near, before), upright(far, after));
            if side < 0.0 {
                shaper.strip_flat(stone, &far_edge, &near_edge, STONE_METRES);
            } else {
                shaper.strip_flat(stone, &near_edge, &far_edge, STONE_METRES);
            }
            if before < height {
                shaper.cuboid(
                    stone,
                    Vec3::new(left, before, near),
                    Vec3::new(right, height, far),
                    STONE_METRES,
                    &[Face::Front],
                );
            }
            // The last slice's end is against the facade.
            if slice + 1 < LINING_SLICES && after < height {
                shaper.cuboid(
                    stone,
                    Vec3::new(left, after, near),
                    Vec3::new(right, height, far),
                    STONE_METRES,
                    &[Face::Back],
                );
            }
            shaper.cuboid(
                stone,
                Vec3::new(left, foot, near),
                Vec3::new(right, height, far),
                STONE_METRES,
                &[Face::Top],
            );
        }
    }
    shaper.finish()
}

/// The `k`th of `count` evenly spaced values from `-half` to `half`.
fn lerp_across(half: f32, k: usize, count: usize) -> f32 {
    -half + 2.0 * half * k as f32 / (count - 1) as f32
}

/// The lines of the torch's poles: each starts 0.4 m to one side of the middle, 0.3 m below the
/// ground, and ends 0.22 m past the middle at its top; the builder carries the lines on down to
/// the sink.
const TORCH_SPREAD: f32 = 0.40;
const TORCH_LEAN: f32 = 0.22;
const TORCH_FOOT: f32 = -0.3;

/// A torch on crossed poles: two poles that lean toward each other and cross a little over a metre
/// up, held by an iron clamp, and a cup in the fork above whose top is at `flame` metres, where the
/// torch's light is (`world/lights.rs`). The poles are as tall as `spec.height` and go down
/// `spec.sink` metres along the same lines. At most [`TORCH_BUDGET`].
pub fn torch(spec: &PropSpec, flame: f32) -> Parts {
    let mut shaper = Shaper::new(spec.light());
    let (wood, iron) = (Paint::of(TextureId::Wood), Paint::of(TextureId::RustedIron));
    let tip = spec.height;
    let foot = -spec.sink;
    // How far each metre up moves a pole toward the other one, and where its line is at the sink.
    let slant = (TORCH_SPREAD + TORCH_LEAN) / (tip - TORCH_FOOT);
    let spread = TORCH_SPREAD + slant * (TORCH_FOOT - foot);
    for side in [-1.0f32, 1.0] {
        let from = Vec3::new(side * spread, foot, 0.0);
        let to = Vec3::new(-side * TORCH_LEAN, tip, 0.0);
        pole(&mut shaper, wood, (from, to), (0.05, 0.04), 5, WOOD_METRES);
    }
    // Where the poles cross: x = 0, a fraction of the way up each.
    let cross = foot + (tip - foot) * (spread / (spread + TORCH_LEAN));
    shaper.cuboid(
        iron,
        Vec3::new(-0.08, cross - 0.07, -0.065),
        Vec3::new(0.08, cross + 0.07, 0.065),
        IRON_METRES,
        &Face::ALL,
    );
    let rows: Vec<Vec<Vec3>> = [(flame - 0.22, 0.04), (flame - 0.12, 0.085), (flame, 0.11)]
        .iter()
        .map(|&(y, r)| ring(Vec3::new(0.0, y, 0.0), 8, |_| r))
        .collect();
    shaper.surface(iron, &rows, true, |r, c| {
        Vec2::new(c as f32 / 8.0, -rows[r][0].y / IRON_METRES)
    });
    shaper.cap(iron.dimmed(0.5), &rows[2], Vec3::Y, IRON_METRES);
    shaper.finish()
}

/// The stranger's campfire: seven stones set round a ring a third of a metre across, four logs
/// that lean on each other over the middle, and a bed of ash inside the stones. The flame is a
/// sprite the renderer draws, not a mesh. At most [`CAMPFIRE_BUDGET`].
pub fn campfire(spec: &PropSpec) -> Parts {
    let mut dice = Dice::new(spec.seed ^ 0x6669_7265);
    let mut shaper = Shaper::new(spec.light());
    let (rock, wood, ash) = (
        Paint::of(TextureId::RavineCliffRock).dimmed(1.5),
        Paint::of(TextureId::Wood),
        Paint::of(TextureId::RavineGround).dimmed(0.45),
    );
    let dome = Dome::new(2);
    let turn = dice.unit();
    for k in 0..7 {
        let (sin, cos) = sin_cos(std::f32::consts::TAU * (k as f32 + turn) / 7.0);
        let size = Vec3::new(0.11, 0.09, 0.09) * dice.between(0.85, 1.15);
        let at = Vec3::new(cos, 0.0, sin) * 0.33 + Vec3::Y * 0.02;
        blob(&mut shaper, &dome, (at, size), spec.sink, rock, ROCK_METRES);
    }
    let spin = dice.unit();
    // The highest log's end ring tops out at the prop's height (its tip is a hand's breadth lower).
    for (k, share) in [0.82, 0.93, 0.87, 0.78].into_iter().enumerate() {
        let top = share * spec.height;
        let (sin, cos) = sin_cos(std::f32::consts::TAU * (k as f32 + spin) / 4.0);
        let foot = Vec3::new(cos, 0.0, sin) * 0.3 + Vec3::Y * 0.05;
        let tip = Vec3::new(-cos, 0.0, -sin) * 0.04 + Vec3::Y * top;
        pole(
            &mut shaper,
            wood,
            (foot, tip),
            (0.05, 0.045),
            5,
            WOOD_METRES,
        );
    }
    let reach: Vec<f32> = (0..10).map(|_| 0.25 + 0.06 * dice.unit()).collect();
    let bed = ring(Vec3::new(0.0, 0.03, 0.0), 10, |i| reach[i]);
    shaper.cap(ash, &bed, Vec3::Y, IRON_METRES);
    shaper.finish()
}

/// The robe's rings from the plinth up to the shoulders: height and radius.
const ROBE: [(f32, f32); 5] = [
    (0.6, 0.48),
    (1.0, 0.43),
    (1.6, 0.36),
    (2.1, 0.34),
    (2.5, 0.26),
];
/// The hood's rings: height, radius and how far back the ring sits, so the hood sweeps back.
const HOOD: [(f32, f32, f32); 5] = [
    (2.35, 0.27, 0.0),
    (2.6, 0.285, 0.02),
    (2.9, 0.25, 0.06),
    (3.1, 0.15, 0.1),
    (3.2, 0.05, 0.12),
];

/// The two ends of the dark opening in the hood, as (height, z) on its slanting front.
const FACE_OPENING: [(f32, f32); 2] = [(2.62, -0.275), (2.96, -0.158)];

/// A waystone: a weathered hooded figure in a long robe with its arms folded at the waist, on a
/// plinth of two stages. The face is a dark opening in the hood. Everything is `StatueStone`.
/// The footprint is the plinth's, and the light of the statue sits at the middle of the robe
/// (1.6 m). At most [`WAYSTONE_BUDGET`].
pub fn waystone(spec: &PropSpec) -> Parts {
    let mut dice = Dice::new(spec.seed ^ 0x7761_7973);
    let mut shaper = Shaper::new(spec.light());
    let stone = Paint::of(TextureId::StatueStone);
    let radius = spec.half.x;
    let fold = scramble(spec.seed ^ 0x666f_6c64);

    // The plinth: an octagon in two stages, with a chamfer between them, and a top at the robe's
    // foot (the robe is a smaller 12-gon).
    let stages = [
        (-spec.sink, 0.97),
        (0.40, 0.97),
        (0.50, 0.80),
        (ROBE[0].0, 0.80),
    ];
    let plinth: Vec<Vec<Vec3>> = stages
        .iter()
        .map(|&(y, r)| ring(Vec3::new(0.0, y, 0.0), 8, |_| r * radius))
        .collect();
    shaper.surface(stone, &plinth, true, |r, c| {
        Vec2::new(c as f32 / 8.0 * 2.0, -stages[r].0 / STATUE_METRES)
    });
    shaper.cap(
        stone,
        plinth.last().expect("a plinth has rings"),
        Vec3::Y,
        STATUE_METRES,
    );

    // The robe, its folds the plane noise of the angle and the height.
    let sides = 12;
    let robe: Vec<Vec<Vec3>> = ROBE
        .iter()
        .map(|&(y, r)| {
            ring(Vec3::new(0.0, y, 0.0), sides, |i| {
                let pleat = plane::gradient(fold, i as f32 * 0.9, y * 1.6) * 2.0 - 1.0;
                r * (1.0 + 0.07 * pleat)
            })
        })
        .collect();
    shaper.surface(stone, &robe, true, |r, c| {
        Vec2::new(c as f32 / sides as f32, -ROBE[r].0 / STATUE_METRES)
    });

    // The hood, a dome swept back, with a dark opening at the front and a cap on top.
    let hood: Vec<Vec<Vec3>> = HOOD
        .iter()
        .map(|&(y, r, back)| ring(Vec3::new(0.0, y, back), sides, |_| r))
        .collect();
    shaper.surface(stone, &hood, true, |r, c| {
        Vec2::new(c as f32 / sides as f32, -HOOD[r].0 / STATUE_METRES)
    });
    shaper.cap(
        stone,
        hood.last().expect("a hood has rings"),
        Vec3::Y,
        STATUE_METRES,
    );
    // The opening: a dark quad a centimetre clear of the hood's front, which slants back.
    let (low, high) = (FACE_OPENING[0], FACE_OPENING[1]);
    shaper.quad_flat(
        stone.dimmed(0.16),
        [
            Vec3::new(-0.1, low.0, low.1),
            Vec3::new(-0.09, high.0, high.1),
            Vec3::new(0.09, high.0, high.1),
            Vec3::new(0.1, low.0, low.1),
        ],
        STATUE_METRES,
    );

    // The arms: sleeves from the shoulders down to the hands, which meet at the waist.
    let width = dice.between(0.08, 0.12);
    for side in [-1.0f32, 1.0] {
        let path = [
            Vec3::new(side * 0.30, 2.30, -0.05),
            Vec3::new(side * 0.34, 1.90, -0.30),
            Vec3::new(side * 0.10, 1.55, -0.42),
        ];
        shaper.tube(
            stone,
            &path,
            &[0.11, 0.10, width],
            6,
            Vec2::splat(STATUE_METRES),
        );
        let end = ring_in(path[2], frame((path[2] - path[1]).normalize()), 6, width);
        shaper.cap(stone, &end, path[2] - path[1], STATUE_METRES);
    }
    shaper.finish()
}

/// The sides of a standing stone.
const STONE_SIDES: usize = 7;

/// One of the twelve standing stones of the guardian's ring: a rough seven-sided monolith, each
/// corner at its own distance from the middle, tapering to 0.55 of its base and leaning a little,
/// its top cut at a slant, with two raised bands of carved stone (a metre up and two) round it.
/// At most [`STANDING_STONE_BUDGET`].
pub fn standing_stone(spec: &PropSpec) -> Parts {
    let mut dice = Dice::new(spec.seed ^ 0x7374_6f6e);
    let mut shaper = Shaper::new(spec.light());
    let (body, band) = (
        Paint::of(TextureId::StatueStone),
        Paint::of(TextureId::CarvedStone),
    );
    let reach: Vec<f32> = (0..STONE_SIDES).map(|_| dice.between(0.74, 1.0)).collect();
    let lean = dice.turn() * dice.between(0.01, 0.03);
    let (radius, top) = (spec.half.x, spec.height);
    // The outline at height `y`, `out` metres wider (the carved bands stand out of the stone).
    let outline = |&(y, out): &(f32, f32)| -> Vec<Vec3> {
        let up = y.max(0.0);
        let taper = 1.0 - 0.45 * up / top;
        let shift = lean * up;
        ring(Vec3::new(shift.x, y, shift.y), STONE_SIDES, |i| {
            reach[i] * radius * taper + out
        })
    };
    // A surface over `rows` whose texture repeats every `metres`, round the stone and up it.
    let loft = |shaper: &mut Shaper, paint: Paint, rows: &[Vec<Vec3>], metres: f32| {
        let repeats = (std::f32::consts::TAU * radius / metres).round().max(1.0);
        shaper.surface(paint, rows, true, |r, c| {
            Vec2::new(
                c as f32 / STONE_SIDES as f32 * repeats,
                -rows[r][c % STONE_SIDES].y / metres,
            )
        });
    };
    let place = |shaper: &mut Shaper, paint: Paint, steps: &[(f32, f32)], metres: f32| {
        let rows: Vec<Vec<Vec3>> = steps.iter().map(outline).collect();
        loft(shaper, paint, &rows, metres);
    };
    place(
        &mut shaper,
        body,
        &[(-spec.sink, 0.0), (0.0, 0.0), (1.0, 0.0), (1.9, 0.0)],
        STATUE_METRES,
    );
    place(
        &mut shaper,
        band,
        &[(1.9, 0.0), (1.95, 0.05), (2.35, 0.05), (2.4, 0.0)],
        STONE_METRES,
    );
    place(&mut shaper, body, &[(2.4, 0.0), (3.2, 0.0)], STATUE_METRES);
    place(
        &mut shaper,
        band,
        &[(3.2, 0.0), (3.25, 0.05), (3.55, 0.05), (3.6, 0.0)],
        STONE_METRES,
    );
    // The top is cut at a slant: the last ring has its first corner at the stone's height and each
    // of the others up to 0.35 m lower. The walls loft up to that ring, so the cap closes them
    // with no gap.
    let mut head: Vec<Vec<Vec3>> = [(3.6, 0.0), (top - 0.5, 0.0), (top, 0.0)]
        .iter()
        .map(outline)
        .collect();
    let cut = head.last_mut().expect("the head has rings");
    for corner in cut.iter_mut().skip(1) {
        corner.y -= 0.35 * dice.unit();
    }
    loft(&mut shaper, body, &head, STATUE_METRES);
    shaper.cap(body, &head[2], Vec3::Y, STATUE_METRES);
    shaper.finish()
}

/// The fallen traveller, lying on his back along the front with his head toward it: a coat of
/// cloth, trousers of rags, leather boots, a pale head and one pale hand flung out beside him. No
/// part is higher than the coat's 0.4 m. At most [`BODY_BUDGET`].
pub fn body(spec: &PropSpec) -> Parts {
    let mut dice = Dice::new(spec.seed ^ 0x626f_6479);
    let mut shaper = Shaper::new(spec.light());
    let (coat, rags, leather, skin) = (
        Paint::of(TextureId::Cloth),
        Paint::of(TextureId::Cloth).dimmed(0.8),
        Paint::of(TextureId::Leather),
        Paint::of(TextureId::PaleSkin),
    );
    let (big, small) = (Dome::new(3), Dome::new(2));
    let top = spec.height;
    let sink = spec.sink;
    // The torso: the widest ring 0.1 m up, its top the traveller's highest point.
    blob(
        &mut shaper,
        &big,
        (Vec3::new(0.0, 0.1, -0.05), Vec3::new(0.23, top - 0.1, 0.42)),
        sink,
        coat,
        CLOTH_METRES,
    );
    blob(
        &mut shaper,
        &small,
        (Vec3::new(0.0, 0.1, -0.62), Vec3::new(0.11, 0.1, 0.13)),
        sink,
        skin,
        SKIN_METRES,
    );
    // The legs, a little apart, with a boot at the end of each; the arms.
    let apart = dice.between(0.09, 0.14);
    for side in [-1.0f32, 1.0] {
        let hip = Vec3::new(side * 0.09, 0.09, 0.38);
        let foot = Vec3::new(side * apart, 0.07, 0.98);
        shaper.tube(
            rags,
            &[hip, foot],
            &[0.085, 0.07],
            5,
            Vec2::splat(CLOTH_METRES),
        );
        blob(
            &mut shaper,
            &small,
            (
                Vec3::new(side * apart, 0.06, 1.05),
                Vec3::new(0.07, 0.06, 0.12),
            ),
            sink,
            leather,
            CLOTH_METRES,
        );
    }
    let (shoulder, hand) = (Vec3::new(0.25, 0.17, -0.3), Vec3::new(0.31, 0.09, 0.14));
    pole(
        &mut shaper,
        coat,
        (shoulder, hand),
        (0.075, 0.06),
        5,
        CLOTH_METRES,
    );
    let (shoulder, reaching) = (Vec3::new(-0.25, 0.17, -0.3), Vec3::new(-0.58, 0.08, -0.62));
    pole(
        &mut shaper,
        coat,
        (shoulder, reaching),
        (0.075, 0.06),
        5,
        CLOTH_METRES,
    );
    blob(
        &mut shaper,
        &small,
        (
            reaching + Vec3::new(-0.04, 0.0, -0.04),
            Vec3::new(0.06, 0.04, 0.07),
        ),
        sink,
        skin,
        SKIN_METRES,
    );
    // A scrap of cloak on the ground beside him.
    let reach: Vec<f32> = (0..6).map(|_| 0.18 + 0.12 * dice.unit()).collect();
    let scrap = ring(Vec3::new(0.38, 0.02, 0.15), 6, |i| reach[i]);
    shaper.cap(rags, &scrap, Vec3::Y, CLOTH_METRES);
    shaper.finish()
}

/// A pillar of the gate: a plinth, a shaft set in a hand's breadth, a band round the middle and a
/// capital of two stages, all carved stone, the footprint's size at the plinth and the band, and
/// the capital's top 2 cm inside it and under the height. At most [`GATE_PILLAR_BUDGET`].
pub fn gate_pillar(spec: &PropSpec) -> Parts {
    let mut shaper = Shaper::new(spec.light());
    let stone = Paint::of(TextureId::CarvedStone);
    let (hx, hz, top, sink) = (spec.half.x, spec.half.y, spec.height, spec.sink);
    let sides = [Face::Front, Face::Back, Face::Left, Face::Right];
    let (plinth, capital) = (0.7, top - 0.8);
    let inset = |by: f32| {
        (
            Vec3::new(-hx + by, 0.0, -hz + by),
            Vec3::new(hx - by, 0.0, hz - by),
        )
    };
    let (lo, hi) = inset(0.0);
    shaper.cuboid(
        stone,
        lo + Vec3::Y * -sink,
        hi + Vec3::Y * plinth,
        STONE_METRES,
        &Face::STANDING,
    );
    let (lo, hi) = inset(0.1);
    shaper.cuboid(
        stone,
        lo + Vec3::Y * plinth,
        hi + Vec3::Y * capital,
        STONE_METRES,
        &sides,
    );
    let (lo, hi) = inset(0.0);
    shaper.cuboid(
        stone,
        lo + Vec3::Y * 2.5,
        hi + Vec3::Y * 2.7,
        STONE_METRES,
        &Face::STANDING,
    );
    let (lo, hi) = inset(0.04);
    shaper.cuboid(
        stone,
        lo + Vec3::Y * capital,
        hi + Vec3::Y * (capital + 0.4),
        STONE_METRES,
        &sides,
    );
    // The top block stands 2 cm inside the footprint and under `top`: the lintel's cornice has the
    // footprint's sides and `top`, and a face of each in one plane would flicker. The cornice
    // covers it.
    let (lo, hi) = inset(0.02);
    shaper.cuboid(
        stone,
        lo + Vec3::Y * (capital + 0.4),
        hi + Vec3::Y * (top - 0.02),
        STONE_METRES,
        &Face::ALL,
    );
    shaper.finish()
}

/// A wall of the gate: a plinth, a wall of coursed stone with three pilasters on its front, and a
/// coping, the footprint's size at the plinth and the coping. At most [`GATE_WING_BUDGET`].
pub fn gate_wing(spec: &PropSpec) -> Parts {
    let mut shaper = Shaper::new(spec.light());
    let stone = Paint::of(TextureId::CarvedStone);
    let (hx, hz, top, sink) = (spec.half.x, spec.half.y, spec.height, spec.sink);
    let (plinth, coping) = (0.8, top - 0.4);
    let sides = [Face::Front, Face::Back, Face::Left, Face::Right];
    shaper.cuboid(
        stone,
        Vec3::new(-hx, -sink, -hz),
        Vec3::new(hx, plinth, hz),
        STONE_METRES,
        &Face::STANDING,
    );
    shaper.cuboid(
        stone,
        Vec3::new(-hx, plinth, -hz + 0.08),
        Vec3::new(hx, coping, hz - 0.08),
        STONE_METRES,
        &sides,
    );
    for x in [-hx + 0.8, 0.0, hx - 0.8] {
        shaper.cuboid(
            stone,
            Vec3::new(x - 0.25, plinth, -hz),
            Vec3::new(x + 0.25, coping, -hz + 0.08),
            STONE_METRES,
            &[Face::Front, Face::Left, Face::Right],
        );
    }
    shaper.cuboid(
        stone,
        Vec3::new(-hx, coping, -hz),
        Vec3::new(hx, top, hz),
        STONE_METRES,
        &Face::ALL,
    );
    shaper.finish()
}

/// The beam over the gate's opening: `spec.half` is half its width and half its depth, `spec.height`
/// its thickness and `base` the height of its underside. A lower course, a recessed middle and a
/// cornice, with its underside drawn. At most [`GATE_LINTEL_BUDGET`].
pub fn gate_lintel(spec: &PropSpec, base: f32) -> Parts {
    let mut shaper = Shaper::new(spec.light());
    let stone = Paint::of(TextureId::CarvedStone);
    let (hx, hz, thick) = (spec.half.x, spec.half.y, spec.height);
    let (lower, middle) = (base + 0.5 * thick, base + 0.8 * thick);
    shaper.cuboid(
        stone,
        Vec3::new(-hx, base, -hz),
        Vec3::new(hx, lower, hz),
        STONE_METRES,
        &Face::ALL,
    );
    shaper.cuboid(
        stone,
        Vec3::new(-hx, lower, -hz + 0.07),
        Vec3::new(hx, middle, hz - 0.07),
        STONE_METRES,
        &[Face::Front, Face::Back, Face::Left, Face::Right],
    );
    shaper.cuboid(
        stone,
        Vec3::new(-hx, middle, -hz),
        Vec3::new(hx, base + thick, hz),
        STONE_METRES,
        &Face::ALL,
    );
    shaper.finish()
}

/// The slab that shuts the gate, built at its own origin (the ground at its middle, facing -z) so
/// that the renderer can sink it: a panel of carved stone between a raised frame of the
/// footprint's size, three iron straps across it, and half a metre of its foot below the ground.
/// At most [`GATE_SLAB_BUDGET`].
pub fn gate_slab(spec: &PropSpec) -> Parts {
    let mut shaper = Shaper::new(spec.light());
    let (stone, iron) = (
        Paint::of(TextureId::CarvedStone),
        Paint::of(TextureId::RustedIron),
    );
    let (hx, hz, top) = (spec.half.x, spec.half.y, spec.height);
    let (foot, frame_width, panel) = (-0.5, 0.3, hz - 0.06);
    let faces = [Face::Front, Face::Back, Face::Left, Face::Right, Face::Top];
    shaper.cuboid(
        stone,
        Vec3::new(-hx + frame_width, foot, -panel),
        Vec3::new(hx - frame_width, top - frame_width, panel),
        STONE_METRES,
        &[Face::Front, Face::Back],
    );
    for side in [-1.0f32, 1.0] {
        let (x0, x1) = if side < 0.0 {
            (-hx, -hx + frame_width)
        } else {
            (hx - frame_width, hx)
        };
        shaper.cuboid(
            stone,
            Vec3::new(x0, foot, -hz),
            Vec3::new(x1, top, hz),
            STONE_METRES,
            &faces,
        );
    }
    shaper.cuboid(
        stone,
        Vec3::new(-hx + frame_width, top - frame_width, -hz),
        Vec3::new(hx - frame_width, top, hz),
        STONE_METRES,
        &[Face::Front, Face::Back, Face::Top, Face::Bottom],
    );
    for centre in [0.9, 2.0, 3.0] {
        shaper.cuboid(
            iron,
            Vec3::new(-hx + frame_width, centre - 0.07, -panel - 0.03),
            Vec3::new(hx - frame_width, centre + 0.07, panel + 0.03),
            IRON_METRES,
            &[Face::Front, Face::Back, Face::Top, Face::Bottom],
        );
    }
    shaper.finish()
}

/// The share of the sky's light that the passage behind the gate gets on its floor and walls, and
/// on its end: next to none, so that the open gate is a way into the dark. The torches stand too
/// far off to light it.
const PASSAGE_SKY: f32 = 0.16;
const PASSAGE_END_SKY: f32 = 0.1;
/// How far above its ground the passage's floor lies: the slot's ground, which rises toward the
/// hill and its sides, is under it.
pub const PASSAGE_FLOOR: f32 = 0.18;

/// The dark way behind the gate's doorway, seen only from inside it, since its faces look inward:
/// a floor, two walls, a ceiling and an end. `spec.half` is half its width outside and half its
/// depth, its mouth toward -z, and `spec.height` the height of its ceiling; its walls are
/// `wall` thick, so that it is `2 * (spec.half.x - wall)` wide inside. At most
/// [`GATE_PASSAGE_BUDGET`].
pub fn gate_passage(spec: &PropSpec, wall: f32) -> Parts {
    let mut shaper = Shaper::new(spec.light());
    let stone = Paint::of(TextureId::CarvedStone).dimmed(PASSAGE_SKY);
    let end = Paint::of(TextureId::CarvedStone).dimmed(PASSAGE_END_SKY);
    let (hx, hz, top) = (spec.half.x, spec.half.y, spec.height);
    let (inner, foot) = (hx - wall, -spec.sink);
    shaper.cuboid(
        stone,
        Vec3::new(-inner, foot, -hz),
        Vec3::new(inner, PASSAGE_FLOOR, hz),
        STONE_METRES,
        &[Face::Top],
    );
    shaper.cuboid(
        stone,
        Vec3::new(-hx, foot, -hz),
        Vec3::new(-inner, top, hz),
        STONE_METRES,
        &[Face::Right],
    );
    shaper.cuboid(
        stone,
        Vec3::new(inner, foot, -hz),
        Vec3::new(hx, top, hz),
        STONE_METRES,
        &[Face::Left],
    );
    shaper.cuboid(
        stone,
        Vec3::new(-inner, top, -hz),
        Vec3::new(inner, top + wall, hz),
        STONE_METRES,
        &[Face::Bottom],
    );
    shaper.cuboid(
        end,
        Vec3::new(-inner, foot, hz - wall),
        Vec3::new(inner, top, hz),
        STONE_METRES,
        &[Face::Front],
    );
    shaper.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::art::mesh::{Mesh, Vertex};
    use crate::art::shapes::assert_faces_outward;

    /// The collider of a prop as the level draws it. `world/props.rs` has the real numbers, which
    /// `art` cannot import: these are copies, and `world/objects.rs` checks every builder against
    /// the real kinds.
    #[derive(Clone, Copy, Debug)]
    enum Foot {
        Circle(f32),
        Box(f32, f32),
        None,
    }

    impl Foot {
        fn half(self) -> Vec2 {
            match self {
                Foot::Circle(r) => Vec2::splat(r),
                Foot::Box(x, z) => Vec2::new(x, z),
                Foot::None => Vec2::ZERO,
            }
        }
    }

    struct Case {
        name: &'static str,
        foot: Foot,
        height: f32,
        budget: usize,
        build: fn(&PropSpec) -> Parts,
    }

    /// Where `world/lights.rs` puts the torch's light.
    const FLAME: f32 = 1.7;

    fn rock_spec(spec: &PropSpec) -> RockSpec {
        RockSpec {
            radius: spec.half.x,
            height: spec.height,
            seed: spec.seed,
            shadow: spec.shadow,
            flat_top: true,
            moss: 1.0,
            sink: spec.sink,
        }
    }

    /// The doorway with its lining as high as the prop: every slice of both walls built.
    fn doorway_in_full(spec: &PropSpec) -> Parts {
        let mut parts = ravine_doorway(spec);
        let lining = doorway_lining(spec, &[[spec.height; LINING_SLICES]; 2]);
        parts.opaque.append(&lining.opaque);
        parts
    }

    /// Every prop that has a footprint of its kind or none, at the size its kind has.
    fn cases() -> Vec<Case> {
        vec![
            Case {
                name: "doorway",
                foot: Foot::Box(4.6, 2.95),
                height: 5.0,
                budget: DOORWAY_BUDGET + DOORWAY_LINING_BUDGET,
                build: doorway_in_full,
            },
            Case {
                name: "torch",
                foot: Foot::None,
                height: 1.9,
                budget: TORCH_BUDGET,
                build: |spec| torch(spec, FLAME),
            },
            Case {
                name: "stranger's rock",
                foot: Foot::Circle(1.1),
                height: 1.4,
                budget: ROCK_BUDGET,
                build: |spec| rock(&rock_spec(spec)),
            },
            Case {
                name: "campfire",
                foot: Foot::Circle(0.5),
                height: 0.45,
                budget: CAMPFIRE_BUDGET,
                build: campfire,
            },
            Case {
                name: "waystone",
                foot: Foot::Circle(0.75),
                height: 3.2,
                budget: WAYSTONE_BUDGET,
                build: waystone,
            },
            Case {
                name: "standing stone",
                foot: Foot::Circle(0.9),
                height: 4.6,
                budget: STANDING_STONE_BUDGET,
                build: standing_stone,
            },
            Case {
                name: "body",
                foot: Foot::None,
                height: 0.4,
                budget: BODY_BUDGET,
                build: body,
            },
            Case {
                name: "gate pillar",
                foot: Foot::Box(0.7, 0.9),
                height: 5.6,
                budget: GATE_PILLAR_BUDGET,
                build: gate_pillar,
            },
            Case {
                name: "gate wing",
                foot: Foot::Box(3.6, 0.6),
                height: 4.2,
                budget: GATE_WING_BUDGET,
                build: gate_wing,
            },
            Case {
                name: "gate passage",
                foot: Foot::None,
                height: 4.4,
                budget: GATE_PASSAGE_BUDGET,
                build: |spec| {
                    let spec = PropSpec {
                        half: Vec2::new(1.9, 2.55),
                        ..*spec
                    };
                    gate_passage(&spec, 0.3)
                },
            },
        ]
    }

    /// The case of the prop called `name`.
    fn case(name: &str) -> Case {
        cases()
            .into_iter()
            .find(|c| c.name == name)
            .expect("a known case")
    }

    fn spec(case: &Case, seed: u32, sink: f32) -> PropSpec {
        PropSpec {
            half: case.foot.half(),
            height: case.height,
            seed,
            shadow: 0.0,
            sink,
        }
    }

    /// The height of every up-facing triangle of `mesh` at the plan point `(x, z)`: what a ray
    /// dropped from above meets, but for the faces that look sideways or down.
    fn tops_at(mesh: &Mesh, x: f32, z: f32) -> Vec<f32> {
        let mut found = Vec::new();
        for t in mesh.indices.as_chunks::<3>().0 {
            let [a, b, c] = t.map(|k| mesh.vertices[k as usize].position());
            if (b - a).cross(c - a).y <= 0.0 {
                continue;
            }
            let (ab, ac, ap) = (
                Vec2::new(b.x - a.x, b.z - a.z),
                Vec2::new(c.x - a.x, c.z - a.z),
                Vec2::new(x - a.x, z - a.z),
            );
            let area = ab.perp_dot(ac);
            let (u, v) = (ap.perp_dot(ac) / area, ab.perp_dot(ap) / area);
            if u >= 0.0 && v >= 0.0 && u + v <= 1.0 {
                found.push(a.y + u * (b.y - a.y) + v * (c.y - a.y));
            }
        }
        found
    }

    fn bytes(parts: &Parts) -> Vec<u8> {
        let mut all = parts.opaque.vertex_bytes().to_vec();
        all.extend_from_slice(parts.opaque.index_bytes());
        all.extend_from_slice(parts.cutout.vertex_bytes());
        all.extend_from_slice(parts.cutout.index_bytes());
        all
    }

    /// A mesh that is valid, faces outward, has one set of layers to each triangle and sane tints.
    fn check_mesh(mesh: &Mesh, what: &str) {
        assert!(!mesh.is_empty(), "{what} has a body");
        assert_eq!(mesh.validate(), Ok(()), "{what}");
        assert_faces_outward(mesh);
        for t in mesh.indices.as_chunks::<3>().0 {
            let layers = mesh.vertices[t[0] as usize].layers;
            assert!(
                t.iter()
                    .all(|&k| mesh.vertices[k as usize].layers == layers),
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

    /// The textures a mesh uses (the first layer of each vertex), in layer order.
    fn used(mesh: &Mesh) -> Vec<TextureId> {
        let mut textures: Vec<TextureId> = mesh
            .vertices
            .iter()
            .map(|v| TextureId::ALL[usize::from(v.layers[0])])
            .collect();
        textures.sort_by_key(|t| t.layer());
        textures.dedup();
        textures
    }

    fn is(v: &Vertex, texture: TextureId) -> bool {
        u32::from(v.layers[0]) == texture.layer()
    }

    /// The highest point of the vertices of `mesh` that use `texture`.
    fn top_of(mesh: &Mesh, texture: TextureId) -> f32 {
        mesh.vertices
            .iter()
            .filter(|v| is(v, texture))
            .map(|v| v.position[1])
            .fold(f32::MIN, f32::max)
    }

    fn plan_reach(mesh: &Mesh) -> f32 {
        mesh.vertices
            .iter()
            .map(|v| Vec2::new(v.position[0], v.position[2]).length())
            .fold(0.0, f32::max)
    }

    #[test]
    fn every_prop_is_valid_outward_one_layer_set_a_triangle_and_within_its_budget() {
        for case in cases() {
            for seed in 0..6 {
                let parts = (case.build)(&spec(&case, seed, 1.0));
                check_mesh(&parts.opaque, case.name);
                assert!(parts.cutout.is_empty(), "{} has no cut-outs", case.name);
                assert!(
                    parts.triangle_count() <= case.budget,
                    "{}: {} of {}",
                    case.name,
                    parts.triangle_count(),
                    case.budget
                );
            }
        }
    }

    #[test]
    fn a_prop_is_the_same_twice_and_another_for_another_seed() {
        for case in cases() {
            let one = (case.build)(&spec(&case, 1, 1.0));
            assert!(
                bytes(&one) == bytes(&(case.build)(&spec(&case, 1, 1.0))),
                "{}",
                case.name
            );
            assert!(
                bytes(&one) != bytes(&(case.build)(&spec(&case, 2, 1.0))),
                "{}",
                case.name
            );
        }
    }

    #[test]
    fn a_prop_keeps_to_its_footprint_and_is_as_tall_as_its_kind() {
        for case in cases() {
            for seed in 0..6 {
                let parts = (case.build)(&spec(&case, seed, 1.0));
                let bounds = parts.bounds().expect("a prop has a body");
                let what = format!("{} (seed {seed})", case.name);
                match case.foot {
                    Foot::Circle(r) => {
                        let reach = plan_reach(&parts.opaque);
                        assert!(reach <= r + 0.01, "{what} reaches {reach} of {r}");
                        assert!(reach >= 0.7 * r, "{what} fills only {reach} of {r}");
                    }
                    Foot::Box(hx, hz) => {
                        let most = |low: f32, high: f32| high.max(-low);
                        assert!(
                            most(bounds.min.x, bounds.max.x) <= hx + 0.01,
                            "{what} is wide"
                        );
                        assert!(
                            most(bounds.min.z, bounds.max.z) <= hz + 0.01,
                            "{what} is deep"
                        );
                        let size = bounds.size();
                        assert!(
                            size.x >= 1.4 * hx,
                            "{what} is {} wide of {}",
                            size.x,
                            2.0 * hx
                        );
                        assert!(
                            size.z >= 1.4 * hz,
                            "{what} is {} deep of {}",
                            size.z,
                            2.0 * hz
                        );
                    }
                    Foot::None => {}
                }
                assert!(
                    (bounds.max.y - case.height).abs() <= 0.1 * case.height,
                    "{what} is {} tall of {}",
                    bounds.max.y,
                    case.height
                );
            }
        }
    }

    #[test]
    fn a_prop_reaches_down_by_its_sink() {
        for case in cases() {
            for sink in [1.0, 1.75] {
                let parts = (case.build)(&spec(&case, 3, sink));
                let low = parts.bounds().unwrap().min.y;
                // At least the sink down; the torch's tilted poles end in rings that dip a
                // centimetre under their foot.
                assert!(
                    low <= 1e-4 - sink && low >= -sink - 0.02,
                    "{} reaches {low} for a sink of {sink}",
                    case.name
                );
            }
        }
    }

    #[test]
    fn a_torch_is_a_small_crossed_pair_with_its_cup_at_the_flame() {
        let case = &cases()[1];
        let parts = torch(&spec(case, 5, 1.0), FLAME);
        // The cup (iron) tops out at the flame, where the torch's light is; the poles at 1.9 m.
        assert!((top_of(&parts.opaque, TextureId::RustedIron) - FLAME).abs() < 1e-5);
        assert!((top_of(&parts.opaque, TextureId::Wood) - 1.9).abs() < 0.05);
        assert_eq!(
            used(&parts.opaque),
            [TextureId::Wood, TextureId::RustedIron]
        );
        let bounds = parts.bounds().unwrap();
        assert!(bounds.max.x.max(-bounds.min.x) < 0.7, "{}", bounds.size());
        assert!(bounds.max.z.max(-bounds.min.z) < 0.15, "{}", bounds.size());
        // Another flame height moves the cup and nothing else.
        let low = torch(&spec(case, 5, 1.0), 1.5);
        assert!((top_of(&low.opaque, TextureId::RustedIron) - 1.5).abs() < 1e-5);
        assert_eq!(
            top_of(&low.opaque, TextureId::Wood),
            top_of(&parts.opaque, TextureId::Wood)
        );
        // A deeper sink carries the poles on along the same lines, so the clamp where they cross
        // stays where it was.
        let deep = torch(&spec(case, 5, 1.8), FLAME);
        let clamp = |parts: &Parts| {
            let heights: Vec<f32> = parts
                .opaque
                .vertices
                .iter()
                .filter(|v| is(v, TextureId::RustedIron))
                .filter(|v| v.position[1] < 1.4)
                .map(|v| v.position[1])
                .collect();
            assert!(!heights.is_empty());
            heights.iter().sum::<f32>() / heights.len() as f32
        };
        assert!((clamp(&deep) - clamp(&parts)).abs() < 1e-4);
    }

    #[test]
    fn a_rock_keeps_to_its_circle_reaches_its_height_and_is_mossy_where_it_faces_up() {
        let (cliff, moss) = (
            TextureId::RavineCliffRock.layer() as u8,
            TextureId::MossRock.layer() as u8,
        );
        // The corners and the middle of the sizes the scatter makes (radius and height are drawn
        // apart, so a rock 2 m across at the foot may be 0.5 m high), and the stranger's seat.
        let mut sizes = vec![(1.1, 1.4, true), (0.5, 1.0, true)];
        for radius in [0.5, 1.0, 2.0] {
            for height in [0.5, 1.0, 2.0] {
                sizes.push((radius, height, false));
            }
        }
        for (radius, height, flat_top) in sizes {
            for seed in 0..40 {
                let what = format!("a rock of {radius} by {height}, seed {seed}");
                let parts = rock(&RockSpec {
                    radius,
                    height,
                    seed,
                    shadow: 0.0,
                    flat_top,
                    moss: 1.0,
                    sink: 1.0,
                });
                check_mesh(&parts.opaque, &what);
                assert!(parts.cutout.is_empty());
                assert!(parts.triangle_count() <= ROCK_BUDGET, "{what}");
                let bounds = parts.bounds().unwrap();
                assert!(
                    (bounds.max.y - height).abs() < 1e-4,
                    "{what} tops out at {}",
                    bounds.max.y
                );
                assert!(
                    (bounds.min.y + 1.0).abs() < 1e-5,
                    "{what} reaches {}",
                    bounds.min.y
                );
                let reach = plan_reach(&parts.opaque);
                assert!(
                    reach <= radius + 1e-4 && reach >= 0.7 * radius,
                    "{what} reaches {reach}"
                );
                for v in &parts.opaque.vertices {
                    assert_eq!(v.layers, [cliff, moss, cliff, cliff], "{what}");
                    assert_eq!(v.weights[2], 0);
                    assert_eq!(v.weights[3], 0);
                    assert_eq!(u16::from(v.weights[0]) + u16::from(v.weights[1]), 255);
                    // Moss is full where a face looks up and none where it looks aside or down.
                    let up = v.normal().y;
                    if up >= 0.86 {
                        assert_eq!(v.weights[1], 255, "{what}");
                    }
                    if up <= 0.34 {
                        assert_eq!(v.weights[1], 0, "{what}");
                    }
                }
                // A flat top has many places at its height; a round one has its one highest point
                // (a place can hold several vertices).
                let mut places: Vec<[u32; 3]> = parts
                    .opaque
                    .vertices
                    .iter()
                    .filter(|v| (v.position[1] - height).abs() < 1e-5)
                    .map(|v| v.position.map(f32::to_bits))
                    .collect();
                places.sort_unstable();
                places.dedup();
                assert_eq!(
                    places.len() >= 8,
                    flat_top,
                    "{what}: {} places at the top",
                    places.len()
                );
            }
        }
        // No moss means bare cliff rock everywhere.
        let bare = rock(&RockSpec {
            radius: 1.0,
            height: 1.0,
            seed: 3,
            shadow: 0.0,
            flat_top: false,
            moss: 0.0,
            sink: 1.0,
        });
        assert!(
            bare.opaque
                .vertices
                .iter()
                .all(|v| v.weights[0] == 255 && v.weights[1] == 0)
        );
    }

    #[test]
    fn rocks_of_other_seeds_have_other_outlines_and_a_shadow_only_darkens_them() {
        let make = |seed, shadow| {
            rock(&RockSpec {
                radius: 1.2,
                height: 1.2,
                seed,
                shadow,
                flat_top: false,
                moss: 0.5,
                sink: 1.0,
            })
        };
        let (one, two) = (make(1, 0.0), make(2, 0.0));
        let positions = |parts: &Parts| -> Vec<[f32; 3]> {
            parts.opaque.vertices.iter().map(|v| v.position).collect()
        };
        assert_ne!(positions(&one), positions(&two));
        let dark = make(1, 1.0);
        assert_eq!(positions(&dark), positions(&one));
        assert!(dark.opaque.vertices[0].tint[0] < one.opaque.vertices[0].tint[0]);
    }

    #[test]
    fn each_prop_is_made_of_the_textures_its_kind_calls_for() {
        let cases = cases();
        let of = |name: &str| {
            let case = cases.iter().find(|c| c.name == name).expect("a known case");
            used(&(case.build)(&spec(case, 4, 1.0)).opaque)
        };
        assert_eq!(
            of("doorway"),
            [
                TextureId::CarvedStone,
                TextureId::Wood,
                TextureId::RustedIron
            ]
        );
        assert_eq!(
            of("campfire"),
            [
                TextureId::RavineCliffRock,
                TextureId::RavineGround,
                TextureId::Wood
            ]
        );
        assert_eq!(of("waystone"), [TextureId::StatueStone]);
        assert_eq!(
            of("standing stone"),
            [TextureId::StatueStone, TextureId::CarvedStone]
        );
        assert_eq!(
            of("body"),
            [TextureId::Leather, TextureId::Cloth, TextureId::PaleSkin]
        );
        assert_eq!(of("gate pillar"), [TextureId::CarvedStone]);
        assert_eq!(of("gate wing"), [TextureId::CarvedStone]);
        assert_eq!(of("gate passage"), [TextureId::CarvedStone]);
    }

    #[test]
    fn the_doorway_has_steps_in_front_and_a_door_set_back_behind_them() {
        let case = &cases()[0];
        let parts = ravine_doorway(&spec(case, 2, 1.0));
        let facade = case.foot.half().y - FACADE_DEPTH;
        let front = facade - STEPS as f32 * STEP_RUN;
        // Below the cornice, everything in front of the facade is a step: four treads up to 0.8 m.
        let steps: Vec<&Vertex> = parts
            .opaque
            .vertices
            .iter()
            .filter(|v| v.position[2] < facade - 0.3 && v.position[1] < 2.0)
            .collect();
        assert!(!steps.is_empty());
        assert!(
            steps
                .iter()
                .all(|v| v.position[1] <= STEPS as f32 * STEP_RISE + 1e-4)
        );
        assert!(steps.iter().any(|v| (v.position[2] - front).abs() < 1e-5));
        // The door's planks are behind the facade, the iron bands in front of them.
        let door = facade + DOOR_SETBACK;
        for v in &parts.opaque.vertices {
            if is(v, TextureId::Wood) {
                assert!((v.position[2] - door).abs() < 1e-5);
                assert!(
                    v.position[0].abs() <= DOOR_HALF + 1e-5 && v.position[1] <= DOOR_TOP + 1e-5
                );
            }
        }
        assert!(
            parts
                .opaque
                .vertices
                .iter()
                .filter(|v| is(v, TextureId::RustedIron))
                .all(|v| v.position[2] <= door + 1e-5 && v.position[2] >= door - 0.06)
        );
    }

    #[test]
    fn the_lining_is_two_walls_cut_into_slices_as_high_as_they_are_told() {
        let case = &cases()[0];
        let spec = spec(case, 2, 1.0);
        let (outer, inner) = (spec.half.x, spec.half.x - LINING_THICK);
        let mut tops = [[0.0; LINING_SLICES]; 2];
        // The left wall stands on its last four slices, 3 m high; the right on its first, 1 m.
        for top in &mut tops[0][LINING_SLICES - 4..] {
            *top = 3.0;
        }
        tops[1][0] = 1.0;
        let parts = doorway_lining(&spec, &tops);
        assert!(parts.triangle_count() <= DOORWAY_LINING_BUDGET);
        assert!(parts.cutout.is_empty());
        let slice = 2.0 * spec.half.y / LINING_SLICES as f32;
        let (mut left, mut right) = (Vec::new(), Vec::new());
        for v in &parts.opaque.vertices {
            let x = v.position[0];
            assert!(
                (inner - 1e-4..=outer + 1e-4).contains(&x.abs()),
                "a wall of the lining is {} to {} from the middle: {x}",
                inner,
                outer
            );
            if x < 0.0 {
                left.push(v.position);
            } else {
                right.push(v.position);
            }
        }
        let high = |walls: &[[f32; 3]]| walls.iter().map(|p| p[1]).fold(f32::MIN, f32::max);
        let first = |walls: &[[f32; 3]]| walls.iter().map(|p| p[2]).fold(f32::MAX, f32::min);
        assert!((high(&left) - 3.0).abs() < 1e-5 && (high(&right) - 1.0).abs() < 1e-5);
        assert!((first(&left) - (spec.half.y - 4.0 * slice)).abs() < 1e-4);
        assert!((first(&right) + spec.half.y).abs() < 1e-4);
        // A wall with no height is not built at all.
        let none = doorway_lining(&spec, &[[0.0; LINING_SLICES]; 2]);
        assert_eq!(none.triangle_count(), 0);
    }

    /// A corner of one slice that lies along another slice's edge leaves a gap of a pixel here and
    /// there, through which the dark behind the wall shows as dots.
    #[test]
    fn the_linings_slices_meet_corner_to_corner_whatever_their_heights() {
        let spec = spec(&cases()[0], 2, 1.0);
        let inner = spec.half.x - LINING_THICK;
        let mut tops = [[0.0; LINING_SLICES]; 2];
        for (slice, top) in tops[0].iter_mut().enumerate() {
            // Up, down and level steps, and a slice that is not built.
            *top = [0.0, 1.3, 1.3, 2.9, 4.7, 3.1, 5.0][slice % 7];
        }
        tops[1] = tops[0];
        tops[1].reverse();
        let mesh = doorway_lining(&spec, &tops).opaque;
        check_mesh(&mesh, "the lining");
        let corners: Vec<Vec3> = mesh
            .vertices
            .iter()
            .map(|v| v.position())
            .filter(|p| (p.x.abs() - inner).abs() < 1e-5)
            .collect();
        for t in mesh.indices.chunks(3) {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                let [a, b] = [a, b].map(|k| mesh.vertices[k as usize].position());
                for &p in &corners {
                    let (ap, pb) = (p - a, b - p);
                    let on_the_edge = ap.length() > 1e-6
                        && pb.length() > 1e-6
                        && ap.normalize().dot(pb.normalize()) > 0.999_999;
                    assert!(!on_the_edge, "{p} lies along the edge from {a} to {b}");
                    // And two corners at one place are the same to the last bit.
                    assert!(p == a || ap.length() > 1e-4, "{p} and {a} differ");
                }
            }
        }
    }

    #[test]
    fn a_standing_stone_tapers_and_a_stone_of_another_seed_has_another_outline() {
        let case = &cases()[5];
        let width = |mesh: &Mesh, low: f32, high: f32| {
            let xs: Vec<f32> = mesh
                .vertices
                .iter()
                .filter(|v| (low..=high).contains(&v.position[1]))
                .map(|v| v.position[0])
                .collect();
            xs.iter().fold(f32::MIN, |a, &b| a.max(b)) - xs.iter().fold(f32::MAX, |a, &b| a.min(b))
        };
        for seed in 0..8 {
            let stone = standing_stone(&spec(case, seed, 1.0));
            assert!(width(&stone.opaque, 4.0, 4.6) < 0.8 * width(&stone.opaque, 0.0, 0.5));
        }
        let positions = |seed| -> Vec<[f32; 3]> {
            standing_stone(&spec(case, seed, 1.0))
                .opaque
                .vertices
                .iter()
                .map(|v| v.position)
                .collect()
        };
        assert_ne!(positions(1), positions(2));
    }

    #[test]
    fn a_standing_stones_walls_end_in_the_slanted_rim_of_its_cap() {
        let case = case("standing stone");
        for seed in 0..8 {
            let mesh = standing_stone(&spec(&case, seed, 1.0)).opaque;
            // The cap is the last thing built: a hub, then the seven corners of its rim.
            let built = mesh.vertices.len();
            let rim = &mesh.vertices[built - STONE_SIDES..];
            assert!(
                rim.iter().all(|v| v.normal == [0.0, 1.0, 0.0]),
                "seed {seed}"
            );
            let (low, high) = rim.iter().fold((f32::MAX, f32::MIN), |(low, high), v| {
                (low.min(v.position[1]), high.max(v.position[1]))
            });
            assert!(high - low > 0.02, "seed {seed}: a rim cut {} m", high - low);
            // Each corner of it is also where the walls end, so no gap lies between the two.
            let walls = &mesh.vertices[..built - STONE_SIDES - 1];
            for v in rim {
                assert!(
                    walls.iter().any(|w| w.position == v.position),
                    "seed {seed}: the walls stop short of the cap at {:?}",
                    v.position
                );
            }
        }
    }

    #[test]
    fn the_waystones_plinth_has_a_top_between_its_walls_and_the_robes_foot() {
        let case = case("waystone");
        // The plinth's upper stage is an octagon of 0.8 of the circle's radius, so its walls are
        // 0.55 m from the middle at the least; the robe's first ring never reaches 0.52 m
        // (0.48 m, 7 % either way). Between the two the ground would show through.
        for seed in 0..6 {
            let mesh = waystone(&spec(&case, seed, 1.0)).opaque;
            for k in 0..36 {
                let (sin, cos) = sin_cos(std::f32::consts::TAU * (k as f32 + 0.3) / 36.0);
                for reach in [0.52, 0.535, 0.55] {
                    let tops = tops_at(&mesh, reach * cos, reach * sin);
                    assert!(
                        tops.iter().any(|&y| (y - ROBE[0].0).abs() < 1e-4),
                        "seed {seed}: no plinth top at {reach} m, turn {k}: {tops:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_body_is_a_person_long_and_nothing_of_it_rises_above_its_height() {
        let case = &cases()[6];
        let bounds = body(&spec(case, 6, 1.0)).bounds().unwrap();
        assert!((bounds.max.y - 0.4).abs() < 1e-4, "{}", bounds.max.y);
        assert!((1.7..2.4).contains(&bounds.size().z), "{}", bounds.size());
        assert!(bounds.size().x < 1.6, "{}", bounds.size());
    }

    #[test]
    fn the_campfire_has_stones_logs_and_ash_in_a_circle() {
        let case = &cases()[3];
        let parts = campfire(&spec(case, 8, 1.0));
        assert!(parts.triangle_count() >= 150, "{}", parts.triangle_count());
        assert!((top_of(&parts.opaque, TextureId::Wood) - 0.45).abs() < 0.02);
        // The ash is a flat bed a hand's breadth above the ground, inside the stones.
        let bed: Vec<&Vertex> = parts
            .opaque
            .vertices
            .iter()
            .filter(|v| is(v, TextureId::RavineGround))
            .collect();
        assert!(!bed.is_empty());
        assert!(bed.iter().all(|v| (v.position[1] - 0.03).abs() < 1e-5));
        assert!(
            bed.iter()
                .all(|v| Vec2::new(v.position[0], v.position[2]).length() < 0.32)
        );
    }

    #[test]
    fn the_lintel_is_a_beam_of_the_size_it_is_told_and_the_gate_stays_under_a_thousand_triangles() {
        let pillar = &cases()[7];
        let wing = &cases()[8];
        let half = Vec2::new(3.0, 0.9);
        let lintel_spec = PropSpec {
            half,
            height: 1.2,
            seed: 3,
            shadow: 0.0,
            sink: 1.0,
        };
        let lintel = gate_lintel(&lintel_spec, 4.4);
        check_mesh(&lintel.opaque, "the lintel");
        let bounds = lintel.bounds().unwrap();
        assert!((bounds.min.y - 4.4).abs() < 1e-5 && (bounds.max.y - 5.6).abs() < 1e-5);
        assert!((bounds.max.x - 3.0).abs() < 1e-5 && (bounds.min.x + 3.0).abs() < 1e-5);
        assert!((bounds.max.z - 0.9).abs() < 1e-5 && (bounds.min.z + 0.9).abs() < 1e-5);
        assert!(lintel.triangle_count() <= GATE_LINTEL_BUDGET);
        // The underside is drawn: some face looks down.
        assert!(lintel.opaque.vertices.iter().any(|v| v.normal().y < -0.99));

        let pieces = 2 * (pillar.build)(&spec(pillar, 1, 1.0)).triangle_count()
            + 2 * (wing.build)(&spec(wing, 1, 1.0)).triangle_count()
            + lintel.triangle_count();
        assert!(pieces <= 1000, "the gate is {pieces} triangles");
    }

    #[test]
    fn the_slab_is_at_its_own_origin_with_its_foot_half_a_metre_down() {
        let slab_spec = PropSpec {
            half: Vec2::new(1.65, 0.3),
            height: 4.0,
            seed: 9,
            shadow: 0.0,
            sink: 1.0,
        };
        let slab = gate_slab(&slab_spec);
        check_mesh(&slab.opaque, "the slab");
        assert!(
            slab.triangle_count() <= GATE_SLAB_BUDGET,
            "{}",
            slab.triangle_count()
        );
        let bounds = slab.bounds().unwrap();
        assert!((bounds.min.y + 0.5).abs() < 1e-5 && (bounds.max.y - 4.0).abs() < 1e-5);
        assert!((bounds.max.x - 1.65).abs() < 1e-5 && (bounds.min.x + 1.65).abs() < 1e-5);
        assert!(bounds.max.z <= 0.3 + 1e-5 && bounds.min.z >= -0.3 - 1e-5);
        assert!(
            bounds.size().z > 0.55,
            "the frame is the slab's whole thickness"
        );
        assert_eq!(
            used(&slab.opaque),
            [TextureId::CarvedStone, TextureId::RustedIron]
        );
    }
}
