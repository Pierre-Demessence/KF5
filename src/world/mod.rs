//! The level as data: the ground, the path along it, the air of each place, the solid things, the
//! props and spawn markers, the lights, and the seed's scatter. Nothing here draws, plays or reads
//! the clock; `docs/technical/world.md` explains the whole.
//!
//! [`World::build`] makes the level for a seed. Only the scatter depends on the seed: the path, the
//! terrain, the props and the markers are the same for every one.

pub mod atmosphere;
pub mod colliders;
pub mod layout;
pub mod lights;
pub mod markers;
pub mod meshes;
pub mod objects;
pub mod path;
pub mod props;
pub mod scatter;
pub mod stairs;
pub mod terrain;
pub mod views;
pub mod walk;

#[cfg(test)]
mod acceptance;

use std::thread;

use glam::{Vec2, Vec3};

use self::atmosphere::{Atmosphere, atmosphere_at_s};
use self::colliders::{Circle, Colliders, GateState, OrientedBox};
use self::layout::Walkable;
use self::lights::Lights;
use self::markers::Markers;
use self::path::Path;
use self::props::{Footprint, Prop, PropKind};
use self::scatter::Scatter;
use self::stairs::Stairs;
use self::terrain::Terrain;
use self::walk::WalkGrid;

/// How many threads a builder of the level uses when it is not told: as many as the machine has,
/// 16 at most. The one rule for the terrain's rows and the meshes (`terrain.rs`, `meshes.rs`).
pub(crate) fn default_threads() -> usize {
    thread::available_parallelism()
        .map_or(4, |n| n.get())
        .min(16)
}

/// A colour written as `0xrrggbb`, in display values from 0 to 1.
const fn rgb(hex: u32) -> Vec3 {
    Vec3::new(
        ((hex >> 16) & 255) as f32 / 255.0,
        ((hex >> 8) & 255) as f32 / 255.0,
        (hex & 255) as f32 / 255.0,
    )
}

/// The rows of the table under the `## section` heading of `docs/design/look.md`, each as its cells
/// with the spaces and the backticks gone; the header and the rule under it are left out. The
/// tests of the numbers that the document and the code both hold read it.
#[cfg(test)]
fn look_rows(section: &str) -> Vec<Vec<String>> {
    let doc = include_str!("../../docs/design/look.md");
    let part = doc
        .split("\n## ")
        .find(|part| part.starts_with(section))
        .unwrap_or_else(|| panic!("a {section} section in look.md"));
    part.lines()
        .filter(|line| line.starts_with('|'))
        .skip(2)
        .map(|line| {
            line.trim_matches('|')
                .split('|')
                .map(|cell| cell.trim().trim_matches('`').to_owned())
                .collect()
        })
        .collect()
}

/// A colour of the look document, written `#rrggbb`.
#[cfg(test)]
fn look_colour(cell: &str) -> Vec3 {
    let hex = cell.strip_prefix('#').expect("a colour starts with #");
    rgb(u32::from_str_radix(hex, 16).expect("six hex digits"))
}

/// The whole level.
#[derive(Clone, Debug, PartialEq)]
pub struct World {
    /// The seed the scatter was made from.
    pub seed: u64,
    /// The centreline from the wake-up to the gate.
    pub path: Path,
    /// The shape of the walkable ground: a signed distance that the terrain is cut from, and that
    /// the mesh's texture mix can read.
    pub walkable: Walkable,
    pub terrain: Terrain,
    /// The authored props, in order along the path.
    pub props: Vec<Prop>,
    pub markers: Markers,
    pub scatter: Scatter,
    /// Every solid thing: the props' footprints and the scatter, and the gate's slab.
    pub colliders: Colliders,
    /// The treads that rise above the terrain.
    pub stairs: Stairs,
    pub lights: Lights,
}

impl World {
    /// Builds the level of `seed`.
    pub fn build(seed: u64) -> World {
        let path = Path::build();
        let walkable = Walkable::new(&path);
        let terrain = Terrain::build(&path, &walkable);
        let props = props::build(&path, &terrain, &walkable);
        let markers = markers::build(&path, &terrain, &walkable, &props);
        let scatter = Scatter::build(seed, &path, &terrain, &walkable, &props, &markers);
        let (colliders, stairs) = solids_of(&props, &terrain, &scatter, markers.gate.slab);
        let lights = Lights::build(&props);
        World {
            seed,
            path,
            walkable,
            terrain,
            props,
            markers,
            scatter,
            colliders,
            stairs,
            lights,
        }
    }

    /// The air around a viewer at `(x, z)`: the zone of the nearest point of the path, blended
    /// over the pass (see `atmosphere.rs`).
    pub fn atmosphere_at(&self, x: f32, z: f32) -> Atmosphere {
        atmosphere_at_s(self.path.project(x, z).s)
    }

    /// The walk grid of the level with the gate in the given state.
    pub fn walk_grid(&self, gate: GateState) -> WalkGrid {
        WalkGrid::new(&self.terrain, &self.colliders, gate)
    }

    /// The shortest walk from the start to the gate's doorway, in metres, on the walk grid with the
    /// gate open: `None` when there is none.
    pub fn route_to_gate(&self) -> Option<f32> {
        let reach = self.walk_grid(GateState::Open).reachable_from(Vec2::new(
            self.markers.start.position.x,
            self.markers.start.position.z,
        ));
        let doorway = &self.markers.gate.doorway;
        reach.distance_to(Vec2::new(doorway.x, doorway.z))
    }
}

/// The solid things of the level and its treads: each prop that has a footprint, the scatter, and
/// the gate's slab apart, which is solid only while the gate is shut. The ravine doorway is the
/// walls of its notch and its facade, with the steps up to it as treads, not one box.
fn solids_of(
    props: &[Prop],
    terrain: &Terrain,
    scatter: &Scatter,
    slab: OrientedBox,
) -> (Colliders, Stairs) {
    let mut circles: Vec<Circle> = scatter.colliders().collect();
    let mut boxes = Vec::new();
    let mut steps = Vec::new();
    for prop in props {
        if prop.kind == PropKind::RavineDoorway {
            let doorway = props::doorway_solids(terrain, prop);
            boxes.extend(doorway.walls);
            boxes.push(doorway.facade);
            steps.extend(doorway.steps);
            continue;
        }
        match prop.kind.footprint() {
            Some(Footprint::Circle(radius)) => circles.push(Circle {
                centre: prop.plan(),
                radius,
            }),
            Some(Footprint::Box(half)) if prop.kind != PropKind::GateSlab => {
                boxes.push(OrientedBox::new(prop.plan(), half, prop.forward()));
            }
            _ => {}
        }
    }
    (Colliders::new(circles, boxes, slab), Stairs::new(steps))
}
