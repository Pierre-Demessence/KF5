//! The trees, rocks and props of the level as meshes in the world's frame: this file is the one
//! that asks `art::trees` and `art::props` for each thing, with the size, seed, light and sink
//! the level gives it, and moves what they make to its place. `meshes.rs` then puts each into the
//! chunk that holds its base; `docs/technical/meshes.md` is the long form.
//!
//! **What each is made from.** A giant, a trunk or a rock of the scatter is told its own radius,
//! height and seed (the seed is the scatter's, so another seed makes other trees); an authored
//! prop is told the size its kind has in `props.rs` (the footprint and the height) and, as its
//! seed, its number in [`World::props`], so the props are the same for every seed of the level, as
//! the world says they are. The weeping tree is a prop with a tree's builder.
//!
//! **What the ground does to them.** The terrain's baked light reaches them: each is told how much
//! of the ground at its foot lies in a giant's shadow ([`shadow_at`]), and darkens its foot and
//! its lower trunk by that (`art::shapes::Light`). A rock is mossier in the forest than in the
//! ravine ([`MOSS`], by the same forest weight as the ground's textures). Each thing reaches
//! down below its place far enough to meet the ground at the lowest point of its footprint
//! ([`drop_under`] looks at eight points on its rim): at least 1.5 m for a trunk and 1 m for a
//! prop, as in [`TREE_SINK`], [`ROCK_SINK`] and [`PROP_SINK`].
//!
//! **Order and threads.** The things are made on several threads, each taking every `n`th, and
//! put back in a fixed order: the giants, the trunks and the rocks as the scatter lists them, then
//! the props as the world lists them. The bytes never depend on the number of threads.
//!
//! **The gate's slab** is not part of [`Objects::items`]: it sinks into the ground when the gate
//! opens, so it is a mesh of its own at its own origin ([`GateSlab`]), with the place and yaw the
//! renderer needs to draw it.

use std::thread;

use glam::{Mat4, Vec2, Vec3, Vec4};

use super::World;
use super::lights::TORCH_AT;
use super::meshes::{casters_of, forest_at};
use super::props::{
    Footprint, GATE_LINTEL_BASE, GATE_LINTEL_WIDTH, PASSAGE_HALF, PASSAGE_WALL, PILLAR_HALF, Prop,
    PropKind, lining_tops,
};
use super::scatter::Instance;
use super::terrain::Terrain;
use crate::art::mesh::{Aabb, Mesh};
use crate::art::noise::lerp;
use crate::art::props::{
    BODY_BUDGET, CAMPFIRE_BUDGET, DOORWAY_BUDGET, DOORWAY_LINING_BUDGET, GATE_LINTEL_BUDGET,
    GATE_PASSAGE_BUDGET, GATE_PILLAR_BUDGET, GATE_SLAB_BUDGET, GATE_WING_BUDGET, PropSpec,
    ROCK_BUDGET, RockSpec, STANDING_STONE_BUDGET, TORCH_BUDGET, WAYSTONE_BUDGET, body, campfire,
    doorway_lining, gate_lintel, gate_passage, gate_pillar, gate_slab, gate_wing, ravine_doorway,
    rock, standing_stone, torch, waystone,
};
use crate::art::shapes::Parts;
use crate::art::terrain::{Caster, TINT, shadow_at};
use crate::art::trees::{
    GIANT_BUDGET, TRUNK_BUDGET, Tree, WEEPING_BUDGET, giant, trunk, weeping_tree,
};
use crate::art::trig::sin_cos;

/// How mossy a rock is, as the share of moss where it faces up: in the ravine and in the forest.
/// Between them, as much as the place is forest.
pub const MOSS: (f32, f32) = (0.35, 1.0);

/// How far below its base a trunk, a rock or a prop reaches, at least and at most, in metres: the
/// ground's fall under its footprint and [`SINK_MARGIN`] more, so that no gap shows on a slope. A
/// wall of the level falls 2.4 m for each metre across (67 degrees) and the scatter's widest thing
/// is 2 m in radius, so the 8 m of a tree or a rock is more than any of them needs; the props
/// stand on level ground.
pub const TREE_SINK: (f32, f32) = (1.5, 8.0);
pub const ROCK_SINK: (f32, f32) = (0.5, 8.0);
pub const PROP_SINK: (f32, f32) = (1.0, 3.0);
const SINK_MARGIN: f32 = 0.3;

/// What a thing is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObjectKind {
    /// A huge old trunk of the scatter.
    Giant,
    /// An ordinary trunk of the scatter, with its small crown.
    Trunk,
    /// A rock of the scatter.
    Rock,
    /// An authored prop.
    Prop(PropKind),
}

/// The most triangles a thing of each kind may have: the one table of the budgets, in the
/// builders' own constants. The gate's pieces add up to at most 1000 without its slab.
pub fn budget(kind: ObjectKind) -> usize {
    match kind {
        ObjectKind::Giant => GIANT_BUDGET,
        ObjectKind::Trunk => TRUNK_BUDGET,
        ObjectKind::Rock => ROCK_BUDGET,
        ObjectKind::Prop(prop) => match prop {
            PropKind::RavineDoorway => DOORWAY_BUDGET + DOORWAY_LINING_BUDGET,
            PropKind::Torch => TORCH_BUDGET,
            PropKind::StrangerRock => ROCK_BUDGET,
            PropKind::Campfire => CAMPFIRE_BUDGET,
            PropKind::Waystone => WAYSTONE_BUDGET,
            PropKind::StandingStone => STANDING_STONE_BUDGET,
            PropKind::WeepingTree => WEEPING_BUDGET,
            PropKind::Body => BODY_BUDGET,
            PropKind::GatePillar => GATE_PILLAR_BUDGET,
            PropKind::GateWing => GATE_WING_BUDGET,
            PropKind::GateLintel => GATE_LINTEL_BUDGET,
            PropKind::GateSlab => GATE_SLAB_BUDGET,
            PropKind::GatePassage => GATE_PASSAGE_BUDGET,
        },
    }
}

/// One thing, as meshes in the world's frame.
#[derive(Clone, Debug, PartialEq)]
pub struct Object {
    pub kind: ObjectKind,
    /// Where it stands: the middle of its base, with the ground's height as `y`.
    pub position: Vec3,
    /// The direction its front faces (0 faces north, clockwise); a tree or a rock has no front,
    /// and its yaw only varies how it looks.
    pub yaw: f32,
    pub parts: Parts,
}

impl Object {
    /// The box that holds it.
    pub fn bounds(&self) -> Aabb {
        self.parts.bounds().expect("a thing has a body")
    }
}

/// The gate's slab: a mesh at its own origin, facing -z (the ground at the middle of its foot,
/// its foot half a metre below), and where the level puts it.
#[derive(Clone, Debug, PartialEq)]
pub struct GateSlab {
    pub mesh: Mesh,
    /// Where it stands shut: the middle of the doorway, with the ground's height as `y`.
    pub position: Vec3,
    /// The direction its front faces: back toward the player arriving.
    pub yaw: f32,
}

impl GateSlab {
    /// How far down it goes to be out of sight: its top is 4 m up, so the ground covers it from
    /// here with half a metre to spare.
    pub const SUNK: f32 = 4.5;

    /// The matrix that puts its mesh in the world, sunk `drop` metres into the ground (0 shut,
    /// [`GateSlab::SUNK`] gone): the mesh turned to its yaw as `Mesh::rotate_yaw` does, then moved
    /// to its place, less `drop`.
    pub fn model(&self, drop: f32) -> Mat4 {
        let (sin, cos) = sin_cos(self.yaw);
        Mat4::from_cols(
            Vec4::new(cos, 0.0, sin, 0.0),
            Vec4::Y,
            Vec4::new(-sin, 0.0, cos, 0.0),
            (self.position - Vec3::Y * drop).extend(1.0),
        )
    }
}

/// How many things of a kind there are and what they add up to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KindStats {
    pub kind: ObjectKind,
    pub count: usize,
    pub vertices: usize,
    pub triangles: usize,
    /// The most triangles one of them has.
    pub most_triangles: usize,
}

/// Every tree, rock and prop of the level, and the gate's slab apart.
#[derive(Clone, Debug, PartialEq)]
pub struct Objects {
    /// The giants, the trunks and the rocks as the scatter lists them, then the props as the world
    /// lists them, but for the slab.
    pub items: Vec<Object>,
    pub slab: GateSlab,
}

/// What there is to make, each with what the maker needs.
enum Task<'a> {
    Tree(ObjectKind, &'a Instance),
    Rock(&'a Instance),
    Prop(usize, &'a Prop),
}

impl Objects {
    /// Makes every thing of `world` on up to `threads` threads (at least one): the same bytes
    /// whatever the number.
    pub fn build(world: &World, threads: usize) -> Objects {
        let casters = casters_of(world);
        let scatter = &world.scatter;
        let tasks: Vec<Task> = scatter
            .giants
            .iter()
            .map(|i| Task::Tree(ObjectKind::Giant, i))
            .chain(
                scatter
                    .trunks
                    .iter()
                    .map(|i| Task::Tree(ObjectKind::Trunk, i)),
            )
            .chain(scatter.rocks.iter().map(Task::Rock))
            .chain(
                world
                    .props
                    .iter()
                    .enumerate()
                    .filter(|(_, prop)| prop.kind != PropKind::GateSlab)
                    .map(|(number, prop)| Task::Prop(number, prop)),
            )
            .collect();
        let items = in_order(&tasks, threads, |task| make(world, &casters, task));
        let (number, prop) = world
            .props
            .iter()
            .enumerate()
            .find(|(_, prop)| prop.kind == PropKind::GateSlab)
            .expect("the level has the gate's slab");
        // The slab's own box is the markers': its place and the way it faces.
        let slab = &world.markers.gate.slab;
        let position = world.terrain.ground(slab.centre.x, slab.centre.y);
        let parts = parts_of_prop(world, &casters, number, prop);
        Objects {
            items,
            slab: GateSlab {
                mesh: parts.opaque,
                position,
                yaw: slab.yaw(),
            },
        }
    }

    /// The count and the size of each kind of thing, in the order each kind first appears, with
    /// the slab last.
    pub fn stats(&self) -> Vec<KindStats> {
        let mut stats: Vec<KindStats> = Vec::new();
        let mut add = |kind: ObjectKind, vertices: usize, triangles: usize| {
            let entry = match stats.iter().position(|s| s.kind == kind) {
                Some(found) => &mut stats[found],
                None => {
                    stats.push(KindStats {
                        kind,
                        count: 0,
                        vertices: 0,
                        triangles: 0,
                        most_triangles: 0,
                    });
                    stats.last_mut().expect("just pushed")
                }
            };
            entry.count += 1;
            entry.vertices += vertices;
            entry.triangles += triangles;
            entry.most_triangles = entry.most_triangles.max(triangles);
        };
        for item in &self.items {
            add(
                item.kind,
                item.parts.vertex_count(),
                item.parts.triangle_count(),
            );
        }
        add(
            ObjectKind::Prop(PropKind::GateSlab),
            self.slab.mesh.vertices.len(),
            self.slab.mesh.triangle_count(),
        );
        stats
    }
}

/// `work` of every item, in the order of the items, on up to `threads` threads. The items are
/// dealt out one by one, so that no thread gets all the big ones, and the results are put back in
/// order: they do not depend on the number of threads.
fn in_order<T: Sync, R: Send>(
    items: &[T],
    threads: usize,
    work: impl Fn(&T) -> R + Sync,
) -> Vec<R> {
    let threads = threads.clamp(1, items.len().max(1));
    let work = &work;
    let mut done: Vec<(usize, R)> = thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|first| {
                scope.spawn(move || {
                    (first..items.len())
                        .step_by(threads)
                        .map(|k| (k, work(&items[k])))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| worker.join().expect("a worker finishes"))
            .collect()
    });
    done.sort_unstable_by_key(|&(k, _)| k);
    done.into_iter().map(|(_, made)| made).collect()
}

fn plan_of(position: Vec3) -> Vec2 {
    Vec2::new(position.x, position.z)
}

/// Makes one thing and moves it to its place.
fn make(world: &World, casters: &[Caster], task: &Task) -> Object {
    let mut object = unplaced(world, casters, task);
    object.parts.rotate_yaw(object.yaw);
    object.parts.translate(object.position);
    object
}

/// One example in its own frame for the viewer. Use the first instance in level order so its
/// proportions, seed, shadow and buried foot are exactly those of a thing in the game.
pub(crate) fn sample(world: &World, kind: ObjectKind) -> Parts {
    let task = match kind {
        ObjectKind::Giant => Task::Tree(kind, &world.scatter.giants[0]),
        ObjectKind::Trunk => Task::Tree(kind, &world.scatter.trunks[0]),
        ObjectKind::Rock => Task::Rock(&world.scatter.rocks[0]),
        ObjectKind::Prop(kind) => {
            let (index, prop) = world
                .props
                .iter()
                .enumerate()
                .find(|(_, prop)| prop.kind == kind)
                .expect("every prop kind is in the level");
            Task::Prop(index, prop)
        }
    };
    unplaced(world, &casters_of(world), &task).parts
}

/// The meshes before the object's placement has been applied.
fn unplaced(world: &World, casters: &[Caster], task: &Task) -> Object {
    let (kind, position, yaw, parts) = match *task {
        Task::Tree(kind, instance) => {
            let fall = drop_under(
                &world.terrain,
                instance.position,
                instance.yaw,
                &rim_of(Vec2::splat(instance.radius), true),
            );
            let tree = Tree {
                radius: instance.radius,
                height: instance.height,
                seed: instance.seed,
                shadow: shadow_at(casters, &TINT, plan_of(instance.position)),
                sink: (fall + SINK_MARGIN).clamp(TREE_SINK.0, TREE_SINK.1),
            };
            let parts = if kind == ObjectKind::Giant {
                giant(&tree)
            } else {
                trunk(&tree)
            };
            (kind, instance.position, instance.yaw, parts)
        }
        Task::Rock(instance) => {
            let spec = rock_spec(
                world,
                casters,
                instance.position,
                instance.yaw,
                Size {
                    radius: instance.radius,
                    height: instance.height,
                    seed: instance.seed,
                },
                false,
            );
            (
                ObjectKind::Rock,
                instance.position,
                instance.yaw,
                rock(&spec),
            )
        }
        Task::Prop(number, prop) => (
            ObjectKind::Prop(prop.kind),
            prop.position,
            prop.yaw,
            parts_of_prop(world, casters, number, prop),
        ),
    };
    Object {
        kind,
        position,
        yaw,
        parts,
    }
}

/// The size and the number of a rock.
struct Size {
    radius: f32,
    height: f32,
    seed: u32,
}

/// What the builder of a rock at `position` is told.
fn rock_spec(
    world: &World,
    casters: &[Caster],
    position: Vec3,
    yaw: f32,
    size: Size,
    flat_top: bool,
) -> RockSpec {
    let near = world.path.project(position.x, position.z);
    let forest = forest_at(position.z, near.s, near.distance);
    let fall = drop_under(
        &world.terrain,
        position,
        yaw,
        &rim_of(Vec2::splat(size.radius), true),
    );
    RockSpec {
        radius: size.radius,
        height: size.height,
        seed: size.seed,
        shadow: shadow_at(casters, &TINT, plan_of(position)),
        flat_top,
        moss: lerp(MOSS.0, MOSS.1, forest),
        sink: (fall + SINK_MARGIN).clamp(ROCK_SINK.0, ROCK_SINK.1),
    }
}

/// The footprint of a kind as its builder is told it: half across and half along its front, and
/// the height. A kind with no collider has the size it takes up (the body), the
/// lintel its beam's.
fn size_of(kind: PropKind) -> (Vec2, f32) {
    let half = match kind.footprint() {
        Some(Footprint::Circle(radius)) => Vec2::splat(radius),
        Some(Footprint::Box(half)) => half,
        None => match kind {
            PropKind::GateLintel => Vec2::new(0.5 * GATE_LINTEL_WIDTH, PILLAR_HALF.y),
            PropKind::GatePassage => PASSAGE_HALF,
            _ => Vec2::ZERO,
        },
    };
    (half, kind.height())
}

/// The footprint a prop's foot has to meet the ground under: half its size (`(across, along)` of
/// its own axes) and whether it is a circle or a box. A prop with no collider has the size it takes
/// up on the ground (the body).
fn ground_footprint(kind: PropKind, half: Vec2) -> (Vec2, bool) {
    match kind.footprint() {
        Some(Footprint::Circle(_)) => (half, true),
        Some(Footprint::Box(_)) => (half, false),
        None => match kind {
            PropKind::Body => (Vec2::new(0.8, 1.2), false),
            _ => (half, false),
        },
    }
}

/// Where the ground is looked at to see how far a prop's foot has to reach: the rim of its
/// footprint.
fn ground_rim(kind: PropKind, half: Vec2) -> [Vec2; 8] {
    let (half, circle) = ground_footprint(kind, half);
    rim_of(half, circle)
}

/// Eight points on the rim of a circle of radius `half` or of a box of half size `half`: its
/// corners and the middles of its sides.
fn rim_of(half: Vec2, circle: bool) -> [Vec2; 8] {
    const DIAGONAL: f32 = std::f32::consts::FRAC_1_SQRT_2;
    let unit: [(f32, f32); 8] = if circle {
        [
            (1.0, 0.0),
            (DIAGONAL, DIAGONAL),
            (0.0, 1.0),
            (-DIAGONAL, DIAGONAL),
            (-1.0, 0.0),
            (-DIAGONAL, -DIAGONAL),
            (0.0, -1.0),
            (DIAGONAL, -DIAGONAL),
        ]
    } else {
        [
            (1.0, 1.0),
            (1.0, 0.0),
            (1.0, -1.0),
            (0.0, -1.0),
            (-1.0, -1.0),
            (-1.0, 0.0),
            (-1.0, 1.0),
            (0.0, 1.0),
        ]
    };
    unit.map(|(x, z)| Vec2::new(x, z) * half)
}

/// How far the ground falls under a footprint: the most any of the `rim` points of it (in the
/// thing's own axes, `x` across and `z` back from its front) lies below `base`, or 0 where the
/// ground is higher everywhere.
fn drop_under(terrain: &Terrain, base: Vec3, yaw: f32, rim: &[Vec2]) -> f32 {
    let (sin, cos) = sin_cos(yaw);
    rim.iter()
        .map(|p| {
            let x = base.x + p.x * cos - p.y * sin;
            let z = base.z + p.x * sin + p.y * cos;
            base.y - terrain.height(x, z)
        })
        .fold(0.0, f32::max)
}

/// How deep the foot of a prop reaches: a margin more than the ground falls under it, between the
/// bounds of [`PROP_SINK`].
fn sink_under(terrain: &Terrain, prop: &Prop) -> f32 {
    let (half, _) = size_of(prop.kind);
    let fall = drop_under(
        terrain,
        prop.position,
        prop.yaw,
        &ground_rim(prop.kind, half),
    );
    (fall + SINK_MARGIN).clamp(PROP_SINK.0, PROP_SINK.1)
}

/// What the builder of an authored prop makes, in the prop's own frame: at the origin, facing -z,
/// the gate's slab as it is built, not yet placed.
fn parts_of_prop(world: &World, casters: &[Caster], number: usize, prop: &Prop) -> Parts {
    let (half, height) = size_of(prop.kind);
    let spec = PropSpec {
        half,
        height,
        seed: number as u32,
        shadow: shadow_at(casters, &TINT, prop.plan()),
        sink: sink_under(&world.terrain, prop),
    };
    match prop.kind {
        PropKind::RavineDoorway => {
            let mut parts = ravine_doorway(&spec);
            let lining = doorway_lining(&spec, &lining_tops(&world.terrain, prop));
            parts.opaque.append(&lining.opaque);
            parts.cutout.append(&lining.cutout);
            parts
        }
        PropKind::Torch => torch(&spec, TORCH_AT),
        PropKind::StrangerRock => rock(&RockSpec {
            sink: spec.sink,
            ..rock_spec(
                world,
                casters,
                prop.position,
                prop.yaw,
                Size {
                    radius: half.x,
                    height,
                    seed: spec.seed,
                },
                true,
            )
        }),
        PropKind::Campfire => campfire(&spec),
        PropKind::Waystone => waystone(&spec),
        PropKind::StandingStone => standing_stone(&spec),
        PropKind::WeepingTree => weeping_tree(&Tree {
            radius: half.x,
            height,
            seed: spec.seed,
            shadow: spec.shadow,
            sink: spec.sink,
        }),
        PropKind::Body => body(&spec),
        PropKind::GatePillar => gate_pillar(&spec),
        PropKind::GateWing => gate_wing(&spec),
        PropKind::GateLintel => gate_lintel(&spec, GATE_LINTEL_BASE),
        PropKind::GateSlab => gate_slab(&spec),
        PropKind::GatePassage => gate_passage(&spec, PASSAGE_WALL),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::art::items::{ItemShape, item_mesh};
    use crate::art::mesh::Vertex;
    use crate::art::shapes::assert_faces_outward;
    use crate::art::textures::TextureId;
    use crate::art::trig::forward_of;
    use crate::world::colliders::OrientedBox;
    use crate::world::markers::{ItemKind, ItemSpawn, Rest};
    use crate::world::meshes::fixture::{Level, levels};
    use crate::world::props::{DOORWAY_HALF, GATE_OPENING_HALF, SLAB_HALF};
    use crate::world::terrain::{DEPTH, WIDTH};

    /// Every kind of prop the level has.
    const PROP_KINDS: [PropKind; 13] = [
        PropKind::RavineDoorway,
        PropKind::Torch,
        PropKind::StrangerRock,
        PropKind::Campfire,
        PropKind::Waystone,
        PropKind::StandingStone,
        PropKind::WeepingTree,
        PropKind::Body,
        PropKind::GatePillar,
        PropKind::GateWing,
        PropKind::GateLintel,
        PropKind::GateSlab,
        PropKind::GatePassage,
    ];

    fn of_kind(level: &Level, kind: ObjectKind) -> Vec<&Object> {
        level
            .objects
            .items
            .iter()
            .filter(|o| o.kind == kind)
            .collect()
    }

    fn props(level: &Level) -> impl Iterator<Item = (PropKind, &Object)> {
        level.objects.items.iter().filter_map(|o| match o.kind {
            ObjectKind::Prop(kind) => Some((kind, o)),
            _ => None,
        })
    }

    /// Every vertex of both meshes of an object.
    fn vertices(object: &Object) -> impl Iterator<Item = &Vertex> {
        object
            .parts
            .opaque
            .vertices
            .iter()
            .chain(&object.parts.cutout.vertices)
    }

    /// The `(across, along)` of a point from an object's position, in the object's own axes.
    fn local(object: &Object, p: Vec3) -> Vec2 {
        OrientedBox::from_yaw(plan_of(object.position), Vec2::ZERO, object.yaw).to_local(plan_of(p))
    }

    /// What makes an object fit to draw: both meshes valid with their faces outward, a solid
    /// texture in `opaque` and a cut-out in `cutout`, one set of layers to a triangle, and no more
    /// triangles than the budget of its kind.
    fn assert_sound(object: &Object, what: &str) {
        for (mesh, cut_out) in [(&object.parts.opaque, false), (&object.parts.cutout, true)] {
            assert_eq!(mesh.validate(), Ok(()), "{what}");
            assert_faces_outward(mesh);
            for v in &mesh.vertices {
                let texture = TextureId::ALL[usize::from(v.layers[0])];
                assert_eq!(texture.is_cutout(), cut_out, "{what}: {}", texture.name());
            }
            for t in mesh.indices.as_chunks::<3>().0 {
                let layers = mesh.vertices[t[0] as usize].layers;
                assert!(
                    t.iter()
                        .all(|&k| mesh.vertices[k as usize].layers == layers),
                    "{what}: a triangle mixes layers"
                );
            }
        }
        let triangles = object.parts.triangle_count();
        assert!(
            triangles <= budget(object.kind),
            "{what}: {triangles} of {}",
            budget(object.kind)
        );
    }

    /// The radius of each scatter object's base, in the order of `Objects::items`; the props, which
    /// come after, have none.
    fn radii(world: &World) -> impl Iterator<Item = Option<f32>> + '_ {
        let scatter = &world.scatter;
        scatter
            .giants
            .iter()
            .chain(&scatter.trunks)
            .chain(&scatter.rocks)
            .map(|i| Some(i.radius))
            .chain(std::iter::repeat(None))
    }

    /// Points over a footprint of half size `half`, in its own axes, as many as the test can
    /// afford where the builder looks at eight: a circle's rim and its half radius at 32 turns
    /// each; a box's outline and its half size's, at 9 points to a side; and the middle.
    fn footprint_points(half: Vec2, circle: bool) -> Vec<Vec2> {
        let mut points = vec![Vec2::ZERO];
        for scale in [1.0f32, 0.5] {
            if circle {
                for k in 0..32 {
                    let (sin, cos) = sin_cos(std::f32::consts::TAU * k as f32 / 32.0);
                    points.push(Vec2::new(cos, sin) * half * scale);
                }
            } else {
                for k in 0..=8 {
                    let along = k as f32 / 4.0 - 1.0;
                    for (x, z) in [(along, 1.0), (along, -1.0), (1.0, along), (-1.0, along)] {
                        points.push(Vec2::new(x, z) * half * scale);
                    }
                }
            }
        }
        points
    }

    /// How far the lowest vertex of an object is above the lowest ground the test finds under its
    /// footprint (`footprint_points`): 0 or less when it reaches down to the ground everywhere.
    /// `None` for the lintel, which hangs over the doorway.
    fn float_of(world: &World, object: &Object, radius: Option<f32>) -> Option<f32> {
        let (half, circle) = match (object.kind, radius) {
            (ObjectKind::Prop(PropKind::GateLintel), _) => return None,
            (ObjectKind::Prop(kind), _) => ground_footprint(kind, size_of(kind).0),
            (_, radius) => (Vec2::splat(radius.expect("a scatter radius")), true),
        };
        let (sin, cos) = sin_cos(object.yaw);
        let lowest = footprint_points(half, circle)
            .iter()
            .map(|p| {
                let x = object.position.x + p.x * cos - p.y * sin;
                let z = object.position.z + p.x * sin + p.y * cos;
                world.terrain.height(x, z)
            })
            .fold(f32::MAX, f32::min);
        Some(object.bounds().min.y - lowest)
    }

    #[test]
    fn the_level_has_every_tree_rock_and_prop_of_the_world_and_the_slab_apart() {
        for level in levels() {
            let (world, objects) = (&level.world, &level.objects);
            let count = |kind| of_kind(level, kind).len();
            assert_eq!(count(ObjectKind::Giant), world.scatter.giants.len());
            assert_eq!(count(ObjectKind::Trunk), world.scatter.trunks.len());
            assert_eq!(count(ObjectKind::Rock), world.scatter.rocks.len());
            for kind in PROP_KINDS {
                let wanted = world.props.iter().filter(|p| p.kind == kind).count();
                let held = count(ObjectKind::Prop(kind));
                if kind == PropKind::GateSlab {
                    assert_eq!((wanted, held), (1, 0), "the slab is apart");
                } else {
                    assert_eq!(held, wanted, "{kind:?}");
                }
            }
            assert_eq!(world.props.len(), 30);
            assert_eq!(objects.items.len(), world.scatter.len() + 29);
            // The things come in a fixed order: the scatter's lists, then the props'.
            let mut order = objects.items.iter();
            for list in [
                &world.scatter.giants,
                &world.scatter.trunks,
                &world.scatter.rocks,
            ] {
                for instance in list {
                    let object = order.next().expect("an object of the scatter");
                    assert_eq!(
                        (object.position, object.yaw),
                        (instance.position, instance.yaw)
                    );
                }
            }
            let authored = world.props.iter().filter(|p| p.kind != PropKind::GateSlab);
            for prop in authored {
                let object = order.next().expect("an object of the props");
                assert_eq!(object.kind, ObjectKind::Prop(prop.kind));
                assert_eq!((object.position, object.yaw), (prop.position, prop.yaw));
            }
            assert!(order.next().is_none());
            // The per-kind table agrees, with the slab last.
            let stats = objects.stats();
            assert_eq!(
                stats.iter().map(|s| s.count).sum::<usize>(),
                objects.items.len() + 1
            );
            assert_eq!(
                stats.last().map(|s| (s.kind, s.count)),
                Some((ObjectKind::Prop(PropKind::GateSlab), 1))
            );
            assert_eq!(level.meshes.kinds, stats);
        }
    }

    #[test]
    fn every_object_is_valid_faces_outward_and_is_within_its_budget() {
        let mut least = f32::MAX;
        for level in levels() {
            for object in &level.objects.items {
                assert_sound(object, &format!("{:?}", object.kind));
                for v in vertices(object) {
                    least = least.min(v.tint[0]).min(v.tint[1]).min(v.tint[2]);
                }
            }
            let slab = &level.objects.slab.mesh;
            assert_eq!(slab.validate(), Ok(()));
            assert_faces_outward(slab);
            assert!(slab.triangle_count() <= budget(ObjectKind::Prop(PropKind::GateSlab)));
            // The gate's pieces together, without the slab.
            let gate: usize = props(level)
                .filter(|(kind, _)| {
                    matches!(
                        kind,
                        PropKind::GatePillar | PropKind::GateWing | PropKind::GateLintel
                    )
                })
                .map(|(_, o)| o.parts.triangle_count())
                .sum();
            assert!(gate <= 1000, "the gate is {gate} triangles");
        }
        // The darkest is the statue's dark face, a hood's opening: dark but not black.
        assert!(least > 0.02, "a tint of {least}");
    }

    /// The numbers of `docs/technical/meshes.md`: how many things of each kind, and the triangles
    /// and vertices they add up to, as built.
    #[test]
    fn the_level_adds_up_as_the_doc_says() {
        for level in levels() {
            let stats = level.objects.stats();
            let (mut vertices, mut triangles) = (0, 0);
            eprintln!("measured: seed {}", level.world.seed);
            for s in &stats {
                eprintln!(
                    "measured:   {:?}: {} things, {} vertices, {} triangles, at most {} (budget {})",
                    s.kind,
                    s.count,
                    s.vertices,
                    s.triangles,
                    s.most_triangles,
                    budget(s.kind)
                );
                assert!(s.most_triangles <= budget(s.kind));
                vertices += s.vertices;
                triangles += s.triangles;
            }
            eprintln!("measured:   all: {vertices} vertices, {triangles} triangles");
            eprintln!(
                "measured:   chunks: {} vertices, {} triangles",
                level.meshes.vertex_count(),
                level.meshes.triangle_count()
            );
            let busiest = level.meshes.chunks.iter().map(|c| {
                (
                    c.terrain.triangle_count(),
                    c.opaque.triangle_count(),
                    c.cutout.triangle_count(),
                )
            });
            eprintln!(
                "measured:   busiest chunk: {:?} (ground, opaque, cutout), most opaque {:?}, most cutout {:?}",
                busiest.clone().max_by_key(|t| t.0 + t.1 + t.2),
                busiest.clone().map(|t| t.1).max(),
                busiest.map(|t| t.2).max()
            );
            // The chunks hold everything but the ground and the slab.
            let slab = level.objects.slab.mesh.vertices.len();
            assert_eq!(
                vertices - slab,
                level.meshes.vertex_count() - ground_vertices(level)
            );
            let slab_triangles = level.objects.slab.mesh.triangle_count();
            assert_eq!(
                triangles - slab_triangles + 384_000,
                level.meshes.triangle_count()
            );
        }
    }

    fn ground_vertices(level: &Level) -> usize {
        level
            .meshes
            .chunks
            .iter()
            .map(|c| c.terrain.vertices.len())
            .sum()
    }

    #[test]
    fn a_prop_fits_its_footprint_and_is_as_tall_as_its_kind() {
        for level in levels() {
            for (kind, object) in props(level) {
                let what = format!("{kind:?}");
                let bounds = object.bounds();
                let up = |y: f32| y - object.position.y;
                // The weeping tree's branches droop wide above 2 m; its trunk is the collider.
                // A torch's poles are sunk into the ground: what stands on it is the collider's.
                let body = |v: &&Vertex| match kind {
                    PropKind::WeepingTree => up(v.position[1]) < 2.0,
                    PropKind::Torch => up(v.position[1]) >= 0.0,
                    _ => true,
                };
                match kind.footprint() {
                    Some(Footprint::Circle(radius)) => {
                        let reach = object
                            .parts
                            .opaque
                            .vertices
                            .iter()
                            .filter(body)
                            .map(|v| local(object, v.position()).length())
                            .fold(0.0, f32::max);
                        assert!(reach <= radius + 0.01, "{what} reaches {reach} of {radius}");
                        assert!(
                            reach >= 0.7 * radius,
                            "{what} fills only {reach} of {radius}"
                        );
                    }
                    Some(Footprint::Box(half)) => {
                        let spots: Vec<Vec2> = object
                            .parts
                            .opaque
                            .vertices
                            .iter()
                            .map(|v| local(object, v.position()))
                            .collect();
                        let extent = |pick: fn(&Vec2) -> f32| {
                            let high = spots.iter().map(pick).fold(f32::MIN, f32::max);
                            let low = spots.iter().map(pick).fold(f32::MAX, f32::min);
                            (high.max(-low), high - low)
                        };
                        let (across, width) = extent(|p| p.x);
                        let (along, depth) = extent(|p| p.y);
                        assert!(across <= half.x + 0.01 && along <= half.y + 0.01, "{what}");
                        assert!(width >= 1.4 * half.x && depth >= 1.4 * half.y, "{what}");
                    }
                    None => {}
                }
                if kind == PropKind::GateLintel {
                    assert!((up(bounds.min.y) - GATE_LINTEL_BASE).abs() < 1e-4);
                    assert!((bounds.size().y - kind.height()).abs() < 1e-4);
                    let across = object
                        .parts
                        .opaque
                        .vertices
                        .iter()
                        .map(|v| local(object, v.position()).x)
                        .fold((f32::MAX, f32::MIN), |(lo, hi), x| (lo.min(x), hi.max(x)));
                    assert!(
                        (across.1 - across.0 - GATE_LINTEL_WIDTH).abs() < 0.01,
                        "{across:?}"
                    );
                } else {
                    let tall = up(bounds.max.y);
                    assert!(
                        (tall - kind.height()).abs() <= 0.1 * kind.height(),
                        "{what} is {tall} tall of {}",
                        kind.height()
                    );
                }
            }
        }
    }

    /// The gate's pieces leave the doorway between the pillars free from the ground to the lintel,
    /// and nothing else of the level is in it; the slab, apart, is as big as its collider.
    #[test]
    fn the_gates_doorway_is_clear_and_its_slab_fills_it() {
        for level in levels() {
            let lintel = props(level)
                .find(|(kind, _)| *kind == PropKind::GateLintel)
                .map(|(_, o)| o)
                .expect("a gate has a lintel");
            let marker = &level.world.markers.gate.slab;
            assert_eq!(marker.half, SLAB_HALF);
            // The doorway: between the pillars, from just over the ground to just under the beam,
            // through the gate's depth, in the gate's own axes.
            let in_doorway = |p: Vec3| -> Vec3 {
                let at = local(lintel, p);
                Vec3::new(at.x, p.y - lintel.position.y, at.y)
            };
            let (low, high) = (
                Vec3::new(-GATE_OPENING_HALF + 0.02, 0.05, -0.85),
                Vec3::new(GATE_OPENING_HALF - 0.02, GATE_LINTEL_BASE - 0.02, 0.85),
            );
            let mut crossing = Vec::new();
            for object in &level.objects.items {
                for mesh in [&object.parts.opaque, &object.parts.cutout] {
                    for t in mesh.indices.as_chunks::<3>().0 {
                        let p = t.map(|k| in_doorway(mesh.vertices[k as usize].position()));
                        let (lo, hi) = (p[0].min(p[1]).min(p[2]), p[0].max(p[1]).max(p[2]));
                        if lo.cmplt(high).all() && hi.cmpgt(low).all() {
                            crossing.push(object.kind);
                        }
                    }
                }
            }
            assert!(
                crossing.is_empty(),
                "the doorway is crossed by {crossing:?}"
            );

            // The slab: its size is its collider's, its place and yaw the marker's.
            let slab = &level.objects.slab;
            let bounds = slab.mesh.bounds().expect("a slab has a body");
            assert!(
                (bounds.size().x - 2.0 * SLAB_HALF.x).abs() < 1e-4,
                "{}",
                bounds.size()
            );
            assert!(
                bounds.size().z <= 2.0 * SLAB_HALF.y + 1e-4,
                "{}",
                bounds.size()
            );
            assert!(
                bounds.size().z >= 2.0 * SLAB_HALF.y - 0.1,
                "{}",
                bounds.size()
            );
            assert!((bounds.max.y - 4.0).abs() < 1e-4 && (bounds.min.y + 0.5).abs() < 1e-4);
            assert_eq!(plan_of(slab.position), marker.centre);
            assert_eq!(
                slab.position.y,
                level.world.terrain.height(marker.centre.x, marker.centre.y)
            );
            assert!((slab.yaw - marker.yaw()).abs() < 1e-6);
            // `model` puts the mesh where the collider is: a point at (x, _, z) of the mesh is
            // `x` to the right of the slab's front and `-z` out of it.
            let shut = slab.model(0.0);
            for v in &slab.mesh.vertices {
                let world = shut.transform_point3(v.position());
                let at = marker.to_local(plan_of(world));
                assert!((at.x - v.position[0]).abs() < 1e-4 && (at.y + v.position[2]).abs() < 1e-4);
                assert!((world.y - slab.position.y - v.position[1]).abs() < 1e-4);
            }
            // Sunk, its top is under the ground at its place.
            let sunk = slab.model(GateSlab::SUNK);
            let top = sunk.transform_point3(Vec3::new(0.0, bounds.max.y, 0.0));
            assert!(top.y < slab.position.y);
            // The same turn as the mesh's own.
            let mut turned = slab.mesh.clone();
            turned.rotate_yaw(slab.yaw);
            for (a, b) in turned.vertices.iter().zip(&slab.mesh.vertices) {
                let moved = shut.transform_point3(b.position()) - slab.position;
                assert!((moved - a.position()).length() < 1e-5);
            }
        }
    }

    /// Two faces that look the same way and lie in one plane over an area would be drawn at the
    /// same depth and flicker. The gate's pieces have none: the pillar's top block and the lintel's
    /// cornice, which share the footprint's sides and the top, are kept 2 cm apart.
    #[test]
    fn no_two_pieces_of_the_gate_have_a_face_in_one_plane_looking_the_same_way() {
        /// The most a face's corners are apart along its normal, and the least overlap, in metres.
        const SAME_PLANE: f32 = 1e-3;
        for level in levels() {
            let gate: Vec<&Object> = props(level)
                .filter(|(kind, _)| {
                    matches!(
                        kind,
                        PropKind::GatePillar | PropKind::GateWing | PropKind::GateLintel
                    )
                })
                .map(|(_, object)| object)
                .collect();
            let lintel = gate
                .iter()
                .find(|o| o.kind == ObjectKind::Prop(PropKind::GateLintel))
                .expect("a gate has a lintel");
            // Every triangle of every piece in the gate's own axes (across, up, along).
            let faces: Vec<Vec<[Vec3; 3]>> = gate
                .iter()
                .map(|piece| {
                    let mesh = &piece.parts.opaque;
                    mesh.indices
                        .as_chunks::<3>()
                        .0
                        .iter()
                        .map(|t| {
                            t.map(|k| {
                                let p = mesh.vertices[k as usize].position();
                                let at = local(lintel, p);
                                Vec3::new(at.x, p.y, at.y)
                            })
                        })
                        .collect()
                })
                .collect();
            let normal = |t: &[Vec3; 3]| (t[1] - t[0]).cross(t[2] - t[0]).normalize();
            let boxed = |t: &[Vec3; 3]| (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2]));
            for (i, one) in faces.iter().enumerate() {
                for other in &faces[i + 1..] {
                    for (a, b) in one.iter().flat_map(|a| other.iter().map(move |b| (a, b))) {
                        let (na, nb) = (normal(a), normal(b));
                        if na.dot(nb) < 0.999 || (na.dot(a[0]) - na.dot(b[0])).abs() > SAME_PLANE {
                            continue;
                        }
                        let ((lo_a, hi_a), (lo_b, hi_b)) = (boxed(a), boxed(b));
                        let overlap = hi_a.min(hi_b) - lo_a.max(lo_b);
                        // The faces are rectangles on a plane of the gate's axes: the two axes
                        // the normal is not along both overlap, or they do not.
                        let flat = na.abs().max_position();
                        let shared = (0..3)
                            .filter(|&axis| axis != flat)
                            .all(|axis| overlap[axis] > SAME_PLANE);
                        assert!(!shared, "two faces of the gate lie in one plane at {a:?}");
                    }
                }
            }
        }
    }

    /// A lamp's shadow map starts at its stand, measured along the face's axis: a torch's cup and
    /// the tips of its poles, and the campfire above the ground, are nearer than that on every
    /// axis, so they cast nothing.
    #[test]
    fn no_lamp_has_its_own_cup_or_fire_beyond_its_stand() {
        for level in levels() {
            let lights = level.world.lights.all();
            let inside = |object: &Object, keep: &dyn Fn(&Vertex) -> bool| {
                let light = lights
                    .iter()
                    .filter(|light| light.stand > 0.0)
                    .find(|light| {
                        let off = light.position - object.position;
                        off.x.abs() < 0.1 && off.z.abs() < 0.1
                    })
                    .expect("a light over it");
                let eye = light.position + Vec3::Y * (light.flame_height / 2.0);
                let mut checked = 0;
                for vertex in vertices(object).filter(|v| keep(v)) {
                    let off = (vertex.position() - eye).abs().max_element();
                    assert!(off < light.stand, "{off} m from the flame at {eye}");
                    checked += 1;
                }
                assert!(checked > 0);
            };
            for torch in of_kind(level, ObjectKind::Prop(PropKind::Torch)) {
                // The cup (iron, from 0.22 m under the flame's foot up) and the tips (the wood
                // above it); the clamp and the lower poles are farther and cast.
                let from = torch.position.y + TORCH_AT - 0.23;
                inside(torch, &|v| v.position[1] >= from);
            }
            for fire in of_kind(level, ObjectKind::Prop(PropKind::Campfire)) {
                let terrain = &level.world.terrain;
                inside(fire, &|v| {
                    v.position[1] >= terrain.height(v.position[0], v.position[2])
                });
            }
        }
    }

    /// The torch's cup tops out at the flame of the light that `lights.rs` puts over it.
    #[test]
    fn a_torch_cup_tops_out_at_the_flame_of_its_light() {
        for level in levels() {
            let torches: Vec<&Object> = of_kind(level, ObjectKind::Prop(PropKind::Torch));
            assert_eq!(torches.len(), 4);
            for torch in torches {
                let cup = vertices(torch)
                    .filter(|v| u32::from(v.layers[0]) == TextureId::RustedIron.layer())
                    .map(|v| v.position[1])
                    .fold(f32::MIN, f32::max);
                assert!((cup - torch.position.y - TORCH_AT).abs() < 1e-4, "{cup}");
                let flame = torch.position + Vec3::Y * TORCH_AT;
                assert!(
                    level
                        .world
                        .lights
                        .all()
                        .iter()
                        .any(|light| (light.position - flame).length() < 1e-4),
                    "no light over the torch at {}",
                    torch.position
                );
            }
        }
    }

    /// The most an object may lie above the lowest ground that `footprint_points` finds under it:
    /// a gap of 5 cm at the foot does not show.
    const MOST_FLOAT: f32 = 0.05;

    /// Every object of `objects` reaches down to the ground under its footprint, to within
    /// [`MOST_FLOAT`] of the lowest of the dense points of it. Gives the most any of them floats
    /// and which one it is.
    fn assert_meets_the_ground(world: &World, objects: &Objects) -> (f32, String) {
        let mut worst = (f32::MIN, String::new());
        for (object, radius) in objects.items.iter().zip(radii(world)) {
            let Some(float) = float_of(world, object, radius) else {
                continue;
            };
            let what = format!("{:?} at {}", object.kind, object.position);
            assert!(
                float <= MOST_FLOAT,
                "seed {}: {what} floats {float} above the ground",
                world.seed
            );
            if float > worst.0 {
                worst = (float, what);
            }
        }
        worst
    }

    /// Everything is inside the level, on the ground it was placed on and reaching below it at
    /// the lowest point of its footprint.
    #[test]
    fn every_object_is_inside_the_level_and_meets_the_ground_under_its_footprint() {
        for level in levels() {
            let terrain = &level.world.terrain;
            for object in &level.objects.items {
                let what = format!("{:?} at {}", object.kind, object.position);
                let bounds = object.bounds();
                assert!(bounds.min.x >= 0.0 && bounds.max.x <= WIDTH, "{what}");
                assert!(bounds.min.z >= 0.0 && bounds.max.z <= DEPTH, "{what}");
                let ground = terrain.height(object.position.x, object.position.z);
                assert!((object.position.y - ground).abs() < 1e-4, "{what}");
                let deepest = match object.kind {
                    ObjectKind::Giant | ObjectKind::Trunk => TREE_SINK.1,
                    ObjectKind::Rock => ROCK_SINK.1,
                    ObjectKind::Prop(_) => PROP_SINK.1,
                };
                assert!(
                    bounds.min.y >= ground - deepest - 0.1,
                    "{what} reaches {}",
                    bounds.min.y
                );
            }
            let (worst, what) = assert_meets_the_ground(&level.world, &level.objects);
            eprintln!(
                "measured: seed {}: the most an object floats over its footprint's ground is {worst} m ({what})",
                level.world.seed
            );
        }
    }

    /// A tree or a rock is as big as the scatter says: its height, and its foot within its
    /// collider's circle.
    #[test]
    fn a_tree_or_rock_keeps_to_the_size_the_scatter_gave_it() {
        for level in levels() {
            let scatter = &level.world.scatter;
            let lists = [
                (ObjectKind::Giant, &scatter.giants),
                (ObjectKind::Trunk, &scatter.trunks),
                (ObjectKind::Rock, &scatter.rocks),
            ];
            for (kind, instances) in lists {
                let objects = of_kind(level, kind);
                assert_eq!(objects.len(), instances.len());
                for (object, instance) in objects.iter().zip(instances) {
                    let what = format!("{kind:?} at {}", instance.position);
                    let tall = object.bounds().max.y - instance.position.y;
                    let slack = if kind == ObjectKind::Rock {
                        1e-3
                    } else {
                        0.12 * instance.height
                    };
                    assert!(
                        (tall - instance.height).abs() <= slack,
                        "{what}: {tall} of {}",
                        instance.height
                    );
                    // The foot: the whole of a rock, the first two metres of a tree.
                    let reach_up = if kind == ObjectKind::Rock {
                        f32::MAX
                    } else {
                        2.0
                    };
                    let reach_by = if kind == ObjectKind::Rock { 1e-3 } else { 0.15 };
                    let reach = object
                        .parts
                        .opaque
                        .vertices
                        .iter()
                        .filter(|v| v.position[1] - instance.position.y < reach_up)
                        .map(|v| local(object, v.position()).length())
                        .fold(0.0, f32::max);
                    assert!(
                        reach <= instance.radius + reach_by,
                        "{what} reaches {reach}"
                    );
                }
            }
        }
    }

    /// A rock's moss is the level's: more in the forest than in the ravine, by the same forest
    /// weight as the ground's textures.
    #[test]
    fn a_rock_is_mossier_in_the_forest_than_in_the_ravine() {
        let level = &levels()[0];
        let moss_layer = TextureId::MossRock.layer();
        let (mut ravine, mut forest) = (Vec::new(), Vec::new());
        for (object, instance) in of_kind(level, ObjectKind::Rock)
            .iter()
            .zip(&level.world.scatter.rocks)
        {
            let near = level
                .world
                .path
                .project(instance.position.x, instance.position.z);
            let weight = forest_at(instance.position.z, near.s, near.distance);
            let moss = lerp(MOSS.0, MOSS.1, weight);
            // Where a face looks straight up the moss is the share the rock was given.
            let top = object
                .parts
                .opaque
                .vertices
                .iter()
                .filter(|v| v.normal().y >= 0.86)
                .map(|v| {
                    assert_eq!(u32::from(v.layers[1]), moss_layer);
                    f32::from(v.weights[1]) / 255.0
                })
                .fold(0.0, f32::max);
            assert!(
                (top - moss).abs() < 0.01,
                "a rock has {top} moss for {moss}"
            );
            if weight < 0.05 {
                ravine.push(top);
            } else if weight > 0.95 {
                forest.push(top);
            }
        }
        assert!(
            ravine.len() > 5 && forest.len() > 20,
            "{} and {}",
            ravine.len(),
            forest.len()
        );
        let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
        assert!(
            mean(&ravine) < 0.5 && mean(&forest) > 0.9,
            "{} and {}",
            mean(&ravine),
            mean(&forest)
        );
    }

    /// The props do not depend on the seed but for their tint (the giants' shadows fall
    /// elsewhere); the trees do.
    #[test]
    fn the_props_are_the_same_for_every_seed_and_the_trees_are_not() {
        let [one, two] = levels();
        for ((kind, a), (_, b)) in props(one).zip(props(two)) {
            assert_eq!(a.parts.opaque.indices, b.parts.opaque.indices, "{kind:?}");
            assert_eq!(a.parts.opaque.vertices.len(), b.parts.opaque.vertices.len());
            for (p, q) in a.parts.opaque.vertices.iter().zip(&b.parts.opaque.vertices) {
                assert_eq!(p.position, q.position, "{kind:?}");
                assert_eq!(
                    (p.normal, p.uv, p.layers, p.weights),
                    (q.normal, q.uv, q.layers, q.weights)
                );
            }
        }
        let (a, b) = (
            &of_kind(one, ObjectKind::Giant)[0],
            &of_kind(two, ObjectKind::Giant)[0],
        );
        assert!(a.parts != b.parts);
    }

    /// The same checks on the other seeds of the acceptance tests (3, 7 and 42) and on two where the
    /// ground falls most under a footprint (of the seeds 3 to 60): a rock on a wall (29), with the
    /// ground 5.9 m under its edge, and a giant (51), 1.5 m: its foot has to reach down to meet it.
    #[test]
    fn the_things_of_other_seeds_are_sound_and_meet_the_ground() {
        let builds: Vec<(World, Objects)> = thread::scope(|scope| {
            [3u64, 7, 29, 42, 51]
                .map(|seed| {
                    scope.spawn(move || {
                        let world = World::build(seed);
                        let objects = Objects::build(&world, 4);
                        (world, objects)
                    })
                })
                .into_iter()
                .map(|worker| worker.join().expect("a seed builds"))
                .collect()
        });
        for (world, objects) in &builds {
            for object in &objects.items {
                let what = format!(
                    "seed {}: {:?} at {}",
                    world.seed, object.kind, object.position
                );
                assert_sound(object, &what);
                let bounds = object.bounds();
                assert!(bounds.min.x >= 0.0 && bounds.max.x <= WIDTH, "{what}");
                assert!(bounds.min.z >= 0.0 && bounds.max.z <= DEPTH, "{what}");
            }
            let (worst, what) = assert_meets_the_ground(world, objects);
            eprintln!(
                "measured: seed {}: the most an object floats over its footprint's ground is {worst} m ({what})",
                world.seed
            );
        }
    }

    /// Everything an `Objects` holds as bytes: each thing's kind, the bits of its place and yaw and
    /// both its meshes, then the slab's. (`==` would call 0.0 and -0.0 equal.)
    fn bytes(objects: &Objects) -> Vec<u8> {
        let mut all = Vec::new();
        let mut put = |floats: &[f32]| {
            for float in floats {
                all.extend_from_slice(&float.to_bits().to_le_bytes());
            }
        };
        let mut meshes = Vec::new();
        for object in &objects.items {
            put(&[
                object.position.x,
                object.position.y,
                object.position.z,
                object.yaw,
            ]);
            meshes.push(&object.parts.opaque);
            meshes.push(&object.parts.cutout);
        }
        put(&[
            objects.slab.position.x,
            objects.slab.position.y,
            objects.slab.position.z,
            objects.slab.yaw,
        ]);
        meshes.push(&objects.slab.mesh);
        for mesh in meshes {
            all.extend_from_slice(mesh.vertex_bytes());
            all.extend_from_slice(mesh.index_bytes());
        }
        all
    }

    /// The objects are the same on one thread and on several: the bytes never depend on the number.
    #[test]
    fn the_objects_do_not_depend_on_the_number_of_threads() {
        let level = &levels()[0];
        let reference = bytes(&level.objects);
        let kinds = |objects: &Objects| -> Vec<ObjectKind> {
            objects.items.iter().map(|object| object.kind).collect()
        };
        for threads in [1, 5] {
            let other = Objects::build(&level.world, threads);
            assert_eq!(kinds(&other), kinds(&level.objects), "{threads} threads");
            assert!(
                bytes(&other) == reference,
                "{threads} threads give other bytes"
            );
        }
    }

    /// Every vertex of an item's mesh where the item rests at `spawn`, in the world's frame.
    fn item_vertices(shape: ItemShape, spawn: &ItemSpawn) -> Vec<Vec3> {
        let model = shape.model(spawn.position, spawn.yaw, spawn.rest == Rest::Leaning);
        item_mesh(shape)
            .vertices
            .iter()
            .map(|v| model.transform_point3(Vec3::from(v.position)))
            .collect()
    }

    fn spawn_of(level: &Level, kind: ItemKind) -> ItemSpawn {
        *level
            .world
            .markers
            .items
            .iter()
            .find(|item| item.kind == kind)
            .expect("the level holds the item")
    }

    /// The hatchet leans on the foot of the ravine's bank: its butt is on the floor, its top rests
    /// on the ramp that the bank starts as, and no part of it is in the ground by more than a few
    /// centimetres. The terrain and the markers are the same for every seed.
    #[test]
    fn the_hatchets_top_touches_the_bank_and_nothing_of_it_sinks_in() {
        for level in levels() {
            let world = &level.world;
            let spawn = spawn_of(level, ItemKind::RustedHatchet);
            let points = item_vertices(ItemShape::Hatchet, &spawn);
            let gap = |p: &Vec3| p.y - world.terrain.height(p.x, p.z);
            let top = points
                .iter()
                .max_by(|a, b| a.y.total_cmp(&b.y))
                .expect("the hatchet has vertices");
            let (above, lowest) = (gap(top), points.iter().map(gap).fold(f32::MAX, f32::min));
            assert!(
                (-0.03..=0.05).contains(&above),
                "seed {}: the top is {above} m over the bank",
                world.seed
            );
            assert!(
                lowest > -0.03,
                "seed {}: the hatchet sinks {} m into the ground",
                world.seed,
                -lowest
            );
        }
    }

    /// The traveller's four things and the shapes that show them.
    const THINGS: [(ItemKind, ItemShape); 4] = [
        (ItemKind::GraveMaul, ItemShape::Maul),
        (ItemKind::HideCap, ItemShape::HideCap),
        (ItemKind::PaddedCoat, ItemShape::PaddedCoat),
        (ItemKind::WrappedBoots, ItemShape::WrappedBoots),
    ];

    /// The ground plan's box of a lying item: its vertices' extent in the item's own axes, along its
    /// yaw and across it, which is a lying item's footprint.
    struct LyingBox {
        origin: Vec2,
        along: Vec2,
        across: Vec2,
        low: Vec2,
        high: Vec2,
    }

    impl LyingBox {
        fn new(vertices: &[Vec3], spawn: &ItemSpawn) -> LyingBox {
            let along = forward_of(spawn.yaw);
            let mut lying = LyingBox {
                origin: plan_of(spawn.position),
                along,
                across: Vec2::new(-along.y, along.x),
                low: Vec2::splat(f32::MAX),
                high: Vec2::splat(f32::MIN),
            };
            for v in vertices {
                let at = lying.local(plan_of(*v));
                lying.low = lying.low.min(at);
                lying.high = lying.high.max(at);
            }
            lying
        }

        fn local(&self, point: Vec2) -> Vec2 {
            let from = point - self.origin;
            Vec2::new(from.dot(self.along), from.dot(self.across))
        }

        /// How far the box is from a point of the ground plan: 0 inside it.
        fn gap(&self, point: Vec2) -> f32 {
            let at = self.local(point);
            let out = (self.low - at).max(at - self.high).max(Vec2::ZERO);
            out.length()
        }
    }

    /// The fallen traveller's things lie clear of his body, whatever each one's length: the gap on
    /// the ground plan between the body's meshes and each thing's box is at least 10 cm (the design
    /// leaves 20).
    #[test]
    fn the_travellers_things_lie_clear_of_his_body() {
        for level in levels() {
            let bodies = of_kind(level, ObjectKind::Prop(PropKind::Body));
            assert_eq!(bodies.len(), 1);
            let body: Vec<Vec2> = vertices(bodies[0])
                .map(|v| plan_of(Vec3::from(v.position)))
                .collect();
            for (kind, shape) in THINGS {
                let spawn = spawn_of(level, kind);
                let thing = LyingBox::new(&item_vertices(shape, &spawn), &spawn);
                let gap = body.iter().map(|&p| thing.gap(p)).fold(f32::MAX, f32::min);
                assert!(
                    gap >= 0.1,
                    "seed {}: the {kind:?} is {gap} m from the body",
                    level.world.seed
                );
            }
        }
    }

    /// The shape that shows an item of the level.
    fn shape_of(kind: ItemKind) -> ItemShape {
        match kind {
            ItemKind::RustedHatchet => ItemShape::Hatchet,
            ItemKind::GraveMaul => ItemShape::Maul,
            ItemKind::HideCap => ItemShape::HideCap,
            ItemKind::PaddedCoat => ItemShape::PaddedCoat,
            ItemKind::WrappedBoots => ItemShape::WrappedBoots,
            ItemKind::HealingHerb => ItemShape::HealingHerb,
        }
    }

    /// How far an item may hang over the real ground or sink into it, in metres. Measured on the
    /// seven items of the level: the Grave Maul, 1.3 m long on a slope of 3 degrees, is the one
    /// that hangs and sinks most (its lowest point 2.6 cm over the ground, its low end 2.6 cm over
    /// it and its high end 2.5 cm in it); the others are within 1.7 cm (the hatchet's top in the
    /// bank) and their lowest points within 1 cm.
    const REST_TOLERANCE: f32 = 0.03;

    /// Every item lies on the real ground, so none floats or is buried where the player sees it:
    /// its lowest vertex is within [`REST_TOLERANCE`] of the ground under it, no part of it is in
    /// the ground by more than that, and neither end of its length hangs over the ground by more.
    /// The ends are the vertices within 15 cm of the two extremes along the way the item's top or
    /// front faces. The terrain and the markers are the same for every seed.
    #[test]
    fn every_lying_item_rests_on_the_real_ground_within_three_centimetres() {
        for level in levels() {
            let world = &level.world;
            assert_eq!(
                world.markers.items.len(),
                7,
                "the hatchet, two herbs, four things"
            );
            for spawn in &world.markers.items {
                let kind = spawn.kind;
                let points = item_vertices(shape_of(kind), spawn);
                let gap = |p: &Vec3| p.y - world.terrain.height(p.x, p.z);
                let seed = world.seed;

                let lowest = points
                    .iter()
                    .min_by(|a, b| a.y.total_cmp(&b.y))
                    .expect("an item has vertices");
                assert!(
                    gap(lowest).abs() <= REST_TOLERANCE,
                    "seed {seed}: the lowest point of the {kind:?} is {} m over the ground",
                    gap(lowest)
                );
                let deepest = points.iter().map(gap).fold(f32::MAX, f32::min);
                assert!(
                    deepest >= -REST_TOLERANCE,
                    "seed {seed}: part of the {kind:?} is {} m in the ground",
                    -deepest
                );

                let along = forward_of(spawn.yaw);
                let length_at = |p: &Vec3| (plan_of(*p) - plan_of(spawn.position)).dot(along);
                let (back, front) = points
                    .iter()
                    .map(length_at)
                    .fold((f32::MAX, f32::MIN), |(back, front), at| {
                        (back.min(at), front.max(at))
                    });
                for (end, from, to) in [("back", back, back + 0.15), ("front", front - 0.15, front)]
                {
                    let hang = points
                        .iter()
                        .filter(|p| (from..=to).contains(&length_at(p)))
                        .map(gap)
                        .fold(f32::MAX, f32::min);
                    assert!(
                        hang <= REST_TOLERANCE,
                        "seed {seed}: the {end} end of the {kind:?} hangs {hang} m over the ground"
                    );
                }
            }
        }
    }

    /// A point of a prop's own frame (`x` across, `y` up, `z` back from its front) in the world.
    fn world_point(object: &Object, local: Vec3) -> Vec3 {
        let (sin, cos) = sin_cos(object.yaw);
        Vec3::new(
            object.position.x + local.x * cos - local.z * sin,
            object.position.y + local.y,
            object.position.z + local.x * sin + local.z * cos,
        )
    }

    /// The doorway's lining stands in the rock it is cut into: no edge along the outer side of its
    /// two walls is higher than the ground beside it by more than 5 cm, so no masonry stands in
    /// front of the rock (the outer sides themselves are in it and are not drawn); and over the
    /// recess between the walls, in front of the facade, the ground is the level floor, so no
    /// terrain shows inside it.
    #[test]
    fn the_doorways_lining_is_in_the_rock_and_the_recess_shows_no_ground() {
        use crate::art::props::{FACADE_DEPTH, LINING_THICK};
        for level in levels() {
            let terrain = &level.world.terrain;
            let door = of_kind(level, ObjectKind::Prop(PropKind::RavineDoorway))[0];
            let (outer, hz) = (DOORWAY_HALF.x, DOORWAY_HALF.y);
            let inner = outer - LINING_THICK;
            let mut outer_edges = 0;
            for t in door.parts.opaque.indices.as_chunks::<3>().0 {
                let at = t.map(|k| {
                    let p = door.parts.opaque.vertices[k as usize].position();
                    (local(door, p), p)
                });
                for (i, j) in [(0, 1), (1, 2), (2, 0)] {
                    let on_the_outside = |k: usize| (at[k].0.x.abs() - outer).abs() < 1e-3;
                    if !(on_the_outside(i) && on_the_outside(j)) {
                        continue;
                    }
                    outer_edges += 1;
                    for step in 0..=4 {
                        let p = at[i].1.lerp(at[j].1, step as f32 / 4.0);
                        let rock = terrain.height(p.x, p.z);
                        assert!(
                            p.y <= rock + 0.05,
                            "seed {}: masonry {} m over the rock beside it at {p}",
                            level.world.seed,
                            p.y - rock
                        );
                    }
                }
            }
            assert!(outer_edges > 0, "the lining has outer edges");
            let floor = door.position.y;
            let face = hz - FACADE_DEPTH;
            for k in 0..=12 {
                for j in 0..=20 {
                    let spot = Vec3::new(
                        (inner - 0.05) * (j as f32 / 10.0 - 1.0),
                        0.0,
                        -hz + (face - 1.6 + hz) * (k as f32 / 12.0),
                    );
                    let at = world_point(door, spot);
                    let ground = terrain.height(at.x, at.z);
                    assert!(
                        (ground - floor).abs() < 0.3,
                        "seed {}: the ground is {} m off the floor in the recess at {spot}",
                        level.world.seed,
                        ground - floor
                    );
                }
            }
        }
    }

    /// The walker's treads are the doorway's steps as drawn: each step is a block that reaches the
    /// facade, and its tread is the rectangle of that block's top, at the height of a flat upward
    /// face of the mesh. The higher steps over the same rectangle give the walker its height.
    #[test]
    fn the_doorways_treads_are_the_tops_of_its_steps() {
        for level in levels() {
            let door = of_kind(level, ObjectKind::Prop(PropKind::RavineDoorway))[0];
            let steps = level.world.stairs.steps();
            assert_eq!(
                steps.len(),
                crate::art::props::STEPS,
                "a tread for each step"
            );
            for (k, step) in steps.iter().enumerate() {
                let drawn = door
                    .parts
                    .opaque
                    .indices
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .any(|t| {
                        t.iter().all(|&i| {
                            let p = door.parts.opaque.vertices[i as usize].position();
                            let at = step.area.to_local(Vec2::new(p.x, p.z));
                            (p.y - step.top).abs() < 1e-3
                                && at.x.abs() <= step.area.half.x + 1e-3
                                && at.y.abs() <= step.area.half.y + 1e-3
                        })
                    });
                assert!(
                    drawn,
                    "seed {}: no face of the mesh is the top of tread {k} at {}",
                    level.world.seed, step.top
                );
                // And the drawn top reaches every corner of the tread: nothing of it hovers.
                let flat: Vec<[Vec2; 3]> = door
                    .parts
                    .opaque
                    .indices
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .filter_map(|t| {
                        let p = t.map(|i| door.parts.opaque.vertices[i as usize].position());
                        p.iter()
                            .all(|v| (v.y - step.top).abs() < 1e-3)
                            .then(|| p.map(|v| Vec2::new(v.x, v.z)))
                    })
                    .collect();
                for (sx, sy) in [(-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)] {
                    let inset = step.area.half - Vec2::splat(0.01);
                    let corner = step.area.centre
                        + step.area.forward * (sy * inset.y)
                        + Vec2::new(-step.area.forward.y, step.area.forward.x) * (-sx * inset.x);
                    let covered = flat.iter().any(|t| {
                        let side = |a: Vec2, b: Vec2| (b - a).perp_dot(corner - a);
                        let signs = [side(t[0], t[1]), side(t[1], t[2]), side(t[2], t[0])];
                        signs.iter().all(|&d| d >= -1e-4) || signs.iter().all(|&d| d <= 1e-4)
                    });
                    assert!(
                        covered,
                        "seed {}: tread {k} hovers at a corner",
                        level.world.seed
                    );
                }
            }
        }
    }

    /// Whether the segment from `from` to `to` crosses the triangle `t` (either side).
    fn crosses(from: Vec3, to: Vec3, t: [Vec3; 3]) -> bool {
        let (d, e1, e2) = (to - from, t[1] - t[0], t[2] - t[0]);
        let p = d.cross(e2);
        let det = e1.dot(p);
        if det.abs() < 1e-9 {
            return false;
        }
        let s = from - t[0];
        let u = s.dot(p) / det;
        let q = s.cross(e1);
        let v = d.dot(q) / det;
        let at = e2.dot(q) / det;
        u >= 0.0 && v >= 0.0 && u + v <= 1.0 && (0.0..=1.0).contains(&at)
    }

    /// From the eye of the `ravine-start` view the doorway's door and both of its flames are in
    /// sight: no ground and no mesh of the level lies between the eye and each.
    #[test]
    fn the_door_and_both_flames_of_the_doorway_are_in_sight_from_the_opening_view() {
        use crate::art::props::{DOOR_SETBACK, FACADE_DEPTH};
        for level in levels() {
            let world = &level.world;
            let view = crate::world::views::named(world, "ravine-start").expect("the opening view");
            let door = of_kind(level, ObjectKind::Prop(PropKind::RavineDoorway))[0];
            let torches = of_kind(level, ObjectKind::Prop(PropKind::Torch));
            let mut targets = vec![(
                "the door",
                world_point(
                    door,
                    Vec3::new(0.0, 2.2, DOORWAY_HALF.y - FACADE_DEPTH + DOOR_SETBACK - 0.1),
                ),
            )];
            for (name, torch) in [("a flame", torches[0]), ("the other flame", torches[1])] {
                targets.push((name, torch.position + Vec3::Y * (TORCH_AT + 0.15)));
            }
            for (what, to) in targets {
                let from = view.eye;
                let length = (to - from).length();
                for step in 0..=(length / 0.1) as usize {
                    let p = from + (to - from) * (step as f32 * 0.1 / length);
                    assert!(
                        p.y > world.terrain.height(p.x, p.z),
                        "seed {}: the ground is between the eye and {what} at {p}",
                        world.seed
                    );
                }
                for object in &level.objects.items {
                    let b = object.bounds();
                    let (lo, hi) = (from.min(to), from.max(to));
                    if b.max.cmplt(lo).any() || b.min.cmpgt(hi).any() {
                        continue;
                    }
                    for mesh in [&object.parts.opaque, &object.parts.cutout] {
                        for t in mesh.indices.as_chunks::<3>().0 {
                            let corners = t.map(|k| mesh.vertices[k as usize].position());
                            assert!(
                                !crosses(from, to, corners),
                                "seed {}: a {:?} is between the eye and {what}",
                                world.seed,
                                object.kind
                            );
                        }
                    }
                }
            }
        }
    }
}
