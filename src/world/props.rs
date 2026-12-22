//! The authored props: the things the level is dressed with that are not the seed's scatter. Each
//! has a kind, a place on the ground and a yaw; its footprint, the shape of its collider, is set by
//! its kind and documented here, because the mesh of a prop must match it.
//!
//! **Yaw** is the direction a prop faces (its front): 0 faces north (-z) and a quarter turn
//! clockwise faces east. **Footprint axes**: a box's `half.x` runs across the prop (to the right
//! of its front) and `half.y` along it (out of its front); a circle is centred on the prop's
//! position. The position's height is the ground's at the footprint's centre: a mesh stands on it
//! and reaches down below it where the ground is uneven.

use glam::{Vec2, Vec3};

use super::colliders::OrientedBox;
use super::layout::{
    GATE_S, GROVE_S, RING, SLOT_HALF_WIDTH, STRANGER_S, Side, TRAVELLER, WAYSTONE_1, WAYSTONE_2,
    WEEPING_TREE, Walkable,
};
use super::path::{Path, right_of};
use super::stairs::Step;
use super::terrain::Terrain;
use crate::art::props::{
    FACADE_DEPTH, LINING_SLICES, LINING_THICK, STEP_RISE, STEP_RUN, STEPS, STEPS_HALF,
};
use crate::art::stranger;
use crate::art::trig::{forward_of, sin_cos, yaw_of};

/// What a prop is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PropKind {
    /// The shut stone doorway cut into the foot of the ravine's west cliff: steps up to a frame and
    /// a door at the back of a notch, between two walls of masonry. The walls and the facade are
    /// solid and the steps are walked up to the shut door. It faces the ravine's middle, turned
    /// toward the wake-up.
    RavineDoorway,
    /// A torch on crossed poles; its flame lights the places around it. Its poles are solid, as a circle at their feet.
    Torch,
    /// The rock the stranger sits on, against the east cliff.
    StrangerRock,
    /// The stranger's small campfire.
    Campfire,
    /// A waystone: a stone statue the player touches. It faces the path.
    Waystone,
    /// One standing stone of the guardian's ring. It faces the ring's middle.
    StandingStone,
    /// The weeping tree's trunk (a collider); the hanging leaves are not solid.
    WeepingTree,
    /// The fallen traveller's body, lying on the ground. No collider.
    Body,
    /// A pillar of the gate. The gate faces the player arriving along the path.
    GatePillar,
    /// A wall of the gate's facade, joining a pillar to the courtyard's side.
    GateWing,
    /// The beam over the gate's doorway, between the pillars. No collider.
    GateLintel,
    /// The slab that shuts the doorway while the guardian lives; it sinks into the ground when the
    /// gate opens. Solid only while the gate is shut.
    GateSlab,
    /// The dark way behind the doorway, which shows once the slab has sunk. No collider: the
    /// slot's walls bound the way and stepping in ends the game.
    GatePassage,
}

/// The shape of a collider, in the prop's own axes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Footprint {
    /// A disc of this radius.
    Circle(f32),
    /// A box of this half size (`x` across, `y` along the front).
    Box(Vec2),
}

impl PropKind {
    /// The shape of the prop's collider, or `None` when it has none.
    pub fn footprint(self) -> Option<Footprint> {
        match self {
            PropKind::RavineDoorway => Some(Footprint::Box(DOORWAY_HALF)),
            PropKind::StrangerRock => Some(Footprint::Circle(1.1)),
            PropKind::Campfire => Some(Footprint::Circle(0.5)),
            PropKind::Waystone => Some(Footprint::Circle(0.75)),
            PropKind::StandingStone => Some(Footprint::Circle(0.9)),
            PropKind::WeepingTree => Some(Footprint::Circle(1.0)),
            PropKind::GatePillar => Some(Footprint::Box(PILLAR_HALF)),
            PropKind::GateWing => Some(Footprint::Box(WING_HALF)),
            PropKind::GateSlab => Some(Footprint::Box(SLAB_HALF)),
            PropKind::Torch => Some(Footprint::Circle(TORCH_RADIUS)),
            PropKind::Body | PropKind::GateLintel | PropKind::GatePassage => None,
        }
    }

    /// How tall the prop is, in metres, from the ground to its top. The lintel's is its own
    /// thickness; it hangs `GATE_LINTEL_BASE` above the ground.
    pub fn height(self) -> f32 {
        match self {
            PropKind::RavineDoorway => 5.0,
            PropKind::Torch => 1.9,
            PropKind::StrangerRock => stranger::SEAT_HEIGHT,
            PropKind::Campfire => 0.45,
            PropKind::Waystone => 3.2,
            PropKind::StandingStone => 4.6,
            PropKind::WeepingTree => 15.0,
            PropKind::Body => 0.4,
            PropKind::GatePillar => 5.6,
            PropKind::GateWing => 4.2,
            PropKind::GateLintel => 1.2,
            PropKind::GateSlab => 4.0,
            PropKind::GatePassage => GATE_LINTEL_BASE,
        }
    }
}

/// A prop placed in the level.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Prop {
    pub kind: PropKind,
    /// Where it stands, with the ground's height as `y`.
    pub position: Vec3,
    /// The direction its front faces: see the module's text.
    pub yaw: f32,
}

impl Prop {
    /// The position on the ground plan.
    pub fn plan(&self) -> Vec2 {
        Vec2::new(self.position.x, self.position.z)
    }

    /// The unit direction of the prop's front on the ground plan.
    pub fn forward(&self) -> Vec2 {
        forward_of(self.yaw)
    }
}

/// The radius of a torch's collider: the circle its two poles stand in at their feet.
pub const TORCH_RADIUS: f32 = 0.3;

/// The half size of the ravine doorway's box: 9.2 m across, the two lining walls with the notch
/// between them, and 5.9 m deep, from the notch's mouth to the facade's back in the rock. It is
/// the footprint the scatter keeps clear and the mesh fits; what is solid in it is
/// [`doorway_solids`], the walls and the facade, so that the way in and the steps are walkable.
pub const DOORWAY_HALF: Vec2 = Vec2::new(4.6, 2.95);
/// How far into the cliff from its foot, along the doorway's axis, the notch's mouth is: the
/// foot's line is oblique to the axis, and the mouth is beyond its farthest point inside the
/// lining, so that the lining's outer faces stand in rock all along.
const DOORWAY_MOUTH: f32 = 1.8;
/// Where the doorway's torches stand: this far inside the mouth and this far to each side of the
/// axis, between the mouth and the steps.
const DOORWAY_TORCH_IN: f32 = 1.4;
const DOORWAY_TORCH_SIDE: f32 = 1.95;

/// The shortest wall of the doorway's lining that is built, in metres: where the rock beside it
/// is lower, there is no wall.
pub const LINING_LEAST: f32 = 0.3;

/// How high each slice of the doorway's two lining walls is built (`art::props::doorway_lining`):
/// as high as the lowest the rock is along the slice's outer face, but for the prop's own height,
/// so that the masonry is never in front of the rock it is cut into; 0 where that is under
/// [`LINING_LEAST`], and no wall is built there.
pub fn lining_tops(terrain: &Terrain, prop: &Prop) -> [[f32; LINING_SLICES]; 2] {
    let (sin, cos) = sin_cos(prop.yaw);
    let (outer, half_length) = (DOORWAY_HALF.x, DOORWAY_HALF.y);
    let width = 2.0 * half_length / LINING_SLICES as f32;
    let mut tops = [[0.0; LINING_SLICES]; 2];
    for (wall, side) in [-1.0f32, 1.0].into_iter().enumerate() {
        for (slice, top) in tops[wall].iter_mut().enumerate() {
            let lowest = (0..=4)
                .map(|k| {
                    let x = side * outer;
                    let z = -half_length + width * (slice as f32 + k as f32 / 4.0);
                    let at = Vec2::new(
                        prop.position.x + x * cos - z * sin,
                        prop.position.z + x * sin + z * cos,
                    );
                    terrain.height(at.x, at.y) - prop.position.y
                })
                .fold(f32::MAX, f32::min);
            let height = lowest.min(prop.kind.height());
            *top = if height < LINING_LEAST { 0.0 } else { height };
        }
    }
    tops
}

/// What is solid, and what is a tread, in the ravine doorway.
#[derive(Clone, Debug, PartialEq)]
pub struct DoorwaySolids {
    /// The runs of the lining's two walls that are built.
    pub walls: Vec<OrientedBox>,
    /// The facade, from its face back into the rock: it stops the walker at the shut door.
    pub facade: OrientedBox,
    /// The four steps up to the facade. Each is the top of a block that reaches the facade, so a
    /// tread runs from its foot to the facade and the higher ones cover the back of the lower.
    pub steps: Vec<Step>,
}

/// The solids and the treads of the doorway at `prop`, in the world: the walls of the lining as
/// boxes, one for each run of slices that stand, the facade as a box, and the steps as treads on
/// the prop's own ground. They are the doorway's mesh (`art::props`), which a test holds them to.
pub fn doorway_solids(terrain: &Terrain, prop: &Prop) -> DoorwaySolids {
    let forward = prop.forward();
    // A point `x` to the right of the prop's middle and `z` back from its front, as the meshes
    // are built (the front is -z).
    let at = |x: f32, z: f32| prop.plan() + right_of(forward) * x - forward * z;
    let (outer, half_length) = (DOORWAY_HALF.x, DOORWAY_HALF.y);
    let tops = lining_tops(terrain, prop);
    let width = 2.0 * half_length / LINING_SLICES as f32;
    let mut walls = Vec::new();
    for (wall, side) in [-1.0f32, 1.0].into_iter().enumerate() {
        let mut slice = 0;
        while slice < LINING_SLICES {
            if tops[wall][slice] <= 0.0 {
                slice += 1;
                continue;
            }
            let first = slice;
            while slice < LINING_SLICES && tops[wall][slice] > 0.0 {
                slice += 1;
            }
            let (z0, z1) = (
                -half_length + width * first as f32,
                -half_length + width * slice as f32,
            );
            walls.push(OrientedBox::new(
                at(side * (outer - 0.5 * LINING_THICK), 0.5 * (z0 + z1)),
                Vec2::new(0.5 * LINING_THICK, 0.5 * (z1 - z0)),
                forward,
            ));
        }
    }
    let face = half_length - FACADE_DEPTH;
    let facade = OrientedBox::new(
        at(0.0, 0.5 * (face + half_length)),
        Vec2::new(outer - LINING_THICK, 0.5 * (half_length - face)),
        forward,
    );
    let steps = (0..STEPS)
        .map(|k| {
            let foot = face - (STEPS - k) as f32 * STEP_RUN;
            Step {
                area: OrientedBox::new(
                    at(0.0, 0.5 * (foot + face)),
                    Vec2::new(STEPS_HALF, 0.5 * (face - foot)),
                    forward,
                ),
                top: prop.position.y + STEP_RISE * (k + 1) as f32,
            }
        })
        .collect();
    DoorwaySolids {
        walls,
        facade,
        steps,
    }
}

/// The gate's doorway is `2 * GATE_OPENING_HALF` wide between its pillars.
pub const GATE_OPENING_HALF: f32 = 1.6;
/// A pillar: 1.4 m across, 1.8 m deep, its inner face on the opening.
pub const PILLAR_HALF: Vec2 = Vec2::new(0.7, 0.9);
/// The passage behind the doorway runs from the pillars' backs this far into the gate's slot, and
/// is as wide as the slot outside, its walls leaving the doorway's opening clear inside.
const PASSAGE_FROM: f32 = PILLAR_HALF.y;
const PASSAGE_TO: f32 = 6.0;
pub const PASSAGE_HALF: Vec2 = Vec2::new(SLOT_HALF_WIDTH, 0.5 * (PASSAGE_TO - PASSAGE_FROM));
pub const PASSAGE_WALL: f32 = SLOT_HALF_WIDTH - GATE_OPENING_HALF;
/// A wing: 7.2 m long and 1.2 m deep, from the pillar's outer face to the cliff of the courtyard.
pub const WING_HALF: Vec2 = Vec2::new(3.6, 0.6);
/// The slab fills the opening and a little of each pillar's inner face, 0.6 m thick.
pub const SLAB_HALF: Vec2 = Vec2::new(GATE_OPENING_HALF + 0.05, 0.3);
/// The lintel's width and how high above the ground its underside is.
pub const GATE_LINTEL_WIDTH: f32 = 2.0 * (GATE_OPENING_HALF + 2.0 * PILLAR_HALF.x);
pub const GATE_LINTEL_BASE: f32 = 4.4;
/// How far the pillars' middles are from the doorway's, and the wings'.
pub const PILLAR_OFFSET: f32 = GATE_OPENING_HALF + PILLAR_HALF.x;
pub const WING_OFFSET: f32 = GATE_OPENING_HALF + 2.0 * PILLAR_HALF.x + WING_HALF.x;
/// Where the gate's torches stand: this far before the doorway's line, toward the courtyard, and
/// this far to each side of it.
const GATE_TORCH_BACK: f32 = 2.3;
const GATE_TORCH_SIDE: f32 = 3.8;

/// The radius the ring's standing stones stand on, and how many there are. Half a step turned off
/// the path's line, so that the stones leave a gap on the path at each end of the ring.
pub const RING_RADIUS: f32 = 20.5;
pub const RING_STONES: usize = 12;

/// The cosine and sine of the angles of the stones from the ring's forward, `15 + 30 k` degrees:
/// a table, so that no angle is computed.
const RING_ANGLES: [(f32, f32); RING_STONES] = {
    const A: f32 = 0.965_925_8;
    const B: f32 = 0.258_819_04;
    const C: f32 = std::f32::consts::FRAC_1_SQRT_2;
    [
        (A, B),
        (C, C),
        (B, A),
        (-B, A),
        (-C, C),
        (-A, B),
        (-A, -B),
        (-C, -C),
        (-B, -A),
        (B, -A),
        (C, -C),
        (A, -B),
    ]
};

/// Where the props of the level stand, in order along the path.
pub fn build(path: &Path, terrain: &Terrain, walkable: &Walkable) -> Vec<Prop> {
    let mut props = Vec::new();
    let mut put = |kind: PropKind, at: Vec2, facing: Vec2| {
        props.push(Prop {
            kind,
            position: terrain.ground(at.x, at.y),
            yaw: yaw_of(facing),
        });
    };

    // The stranger's rock against the east cliff, turned as he sits: toward his campfire, which is
    // before him along the cliff, on the side the player comes from.
    let along = |s: f32, from_wall: f32| {
        path.at(s)
            .offset(walkable.edge(path, s, Side::Right) - from_wall)
    };
    let rock = along(STRANGER_S, 1.0);
    let fire = along(STRANGER_S - 2.1, 1.8);
    put(PropKind::StrangerRock, rock, (fire - rock).normalize());
    put(PropKind::Campfire, fire, -path.at(STRANGER_S - 2.1).right());

    // The stone doorway at the back of the notch in the west cliff, with a torch each side of the
    // way in, inside the notch.
    let notch = walkable.doorway();
    let facing = -notch.forward;
    put(
        PropKind::RavineDoorway,
        notch.to_world(DOORWAY_MOUTH + DOORWAY_HALF.y, 0.0),
        facing,
    );
    for side in [-1.0, 1.0] {
        put(
            PropKind::Torch,
            notch.to_world(DOORWAY_MOUTH + DOORWAY_TORCH_IN, side * DOORWAY_TORCH_SIDE),
            facing,
        );
    }

    // The first waystone at the cleft's exit and the weeping tree in the grove.
    put_beside_path(
        &mut put,
        path,
        WAYSTONE_1.s,
        WAYSTONE_1.lateral,
        PropKind::Waystone,
    );
    put_beside_path(
        &mut put,
        path,
        GROVE_S,
        WEEPING_TREE.lateral,
        PropKind::WeepingTree,
    );

    // The fallen traveller, lying along the path.
    let traveller = path.at(TRAVELLER.s);
    put(
        PropKind::Body,
        traveller.offset(TRAVELLER.lateral),
        traveller.forward,
    );

    // The second waystone in the entry gap of the ring, and the ring: stones round its middle.
    put_beside_path(
        &mut put,
        path,
        WAYSTONE_2.s,
        WAYSTONE_2.lateral,
        PropKind::Waystone,
    );
    let ring = path.at(RING.s);
    let frame = ring.frame();
    for (cos, sin) in RING_ANGLES {
        let at = frame.to_world(RING_RADIUS * cos, RING_RADIUS * sin);
        put(PropKind::StandingStone, at, frame.origin - at);
    }

    // The gate: pillars, wings, lintel and slab across the doorway, and a torch in front of each
    // pillar. Everything faces back along the path, toward the player arriving.
    let gate = path.at(GATE_S).frame();
    let facing = -gate.forward;
    for side in [-1.0, 1.0] {
        put(
            PropKind::GatePillar,
            gate.to_world(0.0, side * PILLAR_OFFSET),
            facing,
        );
        put(
            PropKind::GateWing,
            gate.to_world(0.0, side * WING_OFFSET),
            facing,
        );
    }
    put(PropKind::GateLintel, gate.to_world(0.0, 0.0), facing);
    put(PropKind::GateSlab, gate.to_world(0.0, 0.0), facing);
    let middle = 0.5 * (PASSAGE_FROM + PASSAGE_TO);
    put(PropKind::GatePassage, gate.to_world(middle, 0.0), facing);
    for side in [-1.0, 1.0] {
        put(
            PropKind::Torch,
            gate.to_world(-GATE_TORCH_BACK, side * GATE_TORCH_SIDE),
            facing,
        );
    }
    props
}

/// Puts a prop `lateral` metres to the right of the path at `s`, facing the path.
fn put_beside_path(
    put: &mut impl FnMut(PropKind, Vec2, Vec2),
    path: &Path,
    s: f32,
    lateral: f32,
    kind: PropKind,
) {
    let at = path.at(s);
    let toward_path = if lateral >= 0.0 {
        -at.right()
    } else {
        at.right()
    };
    put(kind, at.offset(lateral), toward_path);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{layout, path, terrain};

    fn props() -> Vec<Prop> {
        let path = path::built();
        build(path, terrain::built(), &Walkable::new(path))
    }

    fn of_kind(props: &[Prop], kind: PropKind) -> Vec<Prop> {
        props.iter().copied().filter(|p| p.kind == kind).collect()
    }

    #[test]
    fn no_ground_pokes_through_the_gate_passage_floor() {
        let passage = of_kind(&props(), PropKind::GatePassage)[0];
        let into = -crate::art::trig::forward_of(passage.yaw);
        let across = Vec2::new(-into.y, into.x);
        let inner = PASSAGE_HALF.x - PASSAGE_WALL;
        let floor = passage.position.y + crate::art::props::PASSAGE_FLOOR;
        for i in -20..=20 {
            for j in -20..=20 {
                let at = passage.plan()
                    + across * (inner * i as f32 / 20.0)
                    + into * (PASSAGE_HALF.y * j as f32 / 20.0);
                let ground = terrain::built().height(at.x, at.y);
                assert!(
                    ground < floor - 0.02,
                    "the ground at {at} is at {ground}, the floor at {floor}"
                );
            }
        }
    }

    #[test]
    fn the_level_has_the_props_of_the_plan() {
        let props = props();
        let count = |kind| of_kind(&props, kind).len();
        assert_eq!(count(PropKind::RavineDoorway), 1);
        assert_eq!(
            count(PropKind::Torch),
            4,
            "two at the doorway, two at the gate"
        );
        assert_eq!(count(PropKind::StrangerRock), 1);
        assert_eq!(count(PropKind::Campfire), 1);
        assert_eq!(count(PropKind::Waystone), 2);
        assert_eq!(count(PropKind::StandingStone), RING_STONES);
        assert_eq!(count(PropKind::WeepingTree), 1);
        assert_eq!(count(PropKind::Body), 1);
        assert_eq!(count(PropKind::GatePillar), 2);
        assert_eq!(count(PropKind::GateWing), 2);
        assert_eq!(count(PropKind::GateLintel), 1);
        assert_eq!(count(PropKind::GateSlab), 1);
        assert_eq!(count(PropKind::GatePassage), 1);
    }

    #[test]
    fn a_prop_stands_on_the_ground() {
        let terrain = terrain::built();
        for prop in props() {
            let ground = terrain.height(prop.position.x, prop.position.z);
            assert_eq!(prop.position.y, ground, "{:?}", prop.kind);
        }
    }

    #[test]
    fn the_doorway_is_on_the_west_cliff_and_faces_the_ravine_turned_toward_the_wake_up() {
        let path = path::built();
        let door = of_kind(&props(), PropKind::RavineDoorway)[0];
        let centre = path.at(layout::DOORWAY_S);
        let projection = path.project(door.position.x, door.position.z);
        assert!((projection.s - layout::DOORWAY_S).abs() < 2.0);
        assert!(
            projection.lateral < -4.0,
            "on the left of a path running north: {}",
            projection.lateral
        );
        assert!(door.position.x < centre.position.x, "west of the path");
        let out_of_the_cliff = door.forward().dot(centre.right());
        assert!(
            (out_of_the_cliff - 0.9397).abs() < 0.01,
            "it faces the ravine, 20 degrees off square: {out_of_the_cliff}"
        );
        assert!(
            door.forward().dot(centre.forward) < -0.3,
            "turned toward the wake-up, to the south"
        );
    }

    /// The two torches of the doorway stand inside the notch, behind its mouth, one each side of
    /// the way in to the steps.
    #[test]
    fn the_doorways_torches_stand_inside_the_notch_one_each_side_of_the_door() {
        let props = props();
        let door = of_kind(&props, PropKind::RavineDoorway)[0];
        let torches = of_kind(&props, PropKind::Torch);
        let mut sides = Vec::new();
        for torch in &torches[..2] {
            let from_door = torch.plan() - door.plan();
            let (along, across) = (
                from_door.dot(door.forward()),
                from_door.dot(crate::world::path::right_of(door.forward())),
            );
            assert!(
                along < DOORWAY_HALF.y - 1.0 && along > -DOORWAY_HALF.y,
                "inside the notch, behind the mouth: {along} m from the middle, the mouth at {}",
                DOORWAY_HALF.y
            );
            assert!(
                across.abs() < DOORWAY_HALF.x - 2.0,
                "between the lining's inner faces: {across}"
            );
            sides.push(across.signum());
        }
        assert_eq!(sides.len(), 2);
        assert!(sides[0] != sides[1], "one each side of the door");
    }

    /// The box, the lining's inner faces and the notch's rectangle agree: the lining's inner faces
    /// are 1 m inside the rectangle's sides, and the box ends 1 m past its back, in the rock.
    #[test]
    fn the_doorways_box_fits_the_notchs_rectangle() {
        let inner = DOORWAY_HALF.x - crate::art::props::LINING_THICK;
        assert!((inner - (layout::NOTCH_HALF - 1.0)).abs() < 1e-6);
        let back = DOORWAY_MOUTH + 2.0 * DOORWAY_HALF.y;
        assert!((back - (layout::NOTCH_TO + 1.0)).abs() < 1e-6);
        const { assert!(DOORWAY_MOUTH > 1.67) }; // past the cliff's foot at the lining's outer face
    }

    /// The doorway's solids keep the way in open: no wall or facade box holds the notch's axis in
    /// front of the facade, the facade's face is where the steps end, and the steps rise one tread
    /// at a time from the floor.
    #[test]
    fn the_doorways_solids_leave_the_way_in_and_the_steps_open() {
        let level = props();
        let terrain = terrain::built();
        let door = of_kind(&level, PropKind::RavineDoorway)[0];
        let solids = doorway_solids(terrain, &door);
        assert!(!solids.walls.is_empty(), "the lining stands somewhere");
        let axis = door.forward();
        let face = (solids.facade.centre - door.plan()).dot(axis) + solids.facade.half.y;
        for k in 0..=40 {
            let along = DOORWAY_HALF.y + 1.0 - k as f32 * 0.25;
            let at = door.plan() + axis * along;
            if along < face {
                continue;
            }
            for wall in &solids.walls {
                assert!(!wall.contains(at), "a wall on the axis at {along} m");
            }
            assert!(
                !solids.facade.contains(at),
                "the facade on the axis at {along} m"
            );
        }
        assert_eq!(solids.steps.len(), crate::art::props::STEPS);
        for (k, step) in solids.steps.iter().enumerate() {
            let rise = step.top - door.position.y;
            assert!((rise - crate::art::props::STEP_RISE * (k + 1) as f32).abs() < 1e-5);
            let end = step.area.centre - step.area.forward * step.area.half.y;
            assert!(
                (end - door.plan()).dot(axis).abs() < DOORWAY_HALF.y,
                "the tread is inside the footprint"
            );
        }
    }

    #[test]
    fn the_stranger_sits_against_the_east_cliff_at_15_metres() {
        let path = path::built();
        let rock = of_kind(&props(), PropKind::StrangerRock)[0];
        let projection = path.project(rock.position.x, rock.position.z);
        assert!((projection.s - 15.0).abs() < 1.0);
        assert!(
            projection.lateral > 5.0,
            "on the right of a path running north"
        );
        let fire = of_kind(&props(), PropKind::Campfire)[0];
        let apart = (fire.plan() - rock.plan()).length();
        assert!(
            apart > 1.1 + 0.5 + 0.5 && apart < 4.0,
            "the fire stands before the rock: {apart}"
        );
        let to_fire = (fire.plan() - rock.plan()).normalize();
        assert!(forward_of(rock.yaw).dot(to_fire) > 0.9999, "turned to it");
    }

    #[test]
    fn the_ring_is_twelve_stones_round_a_middle_on_the_path_with_a_gap_at_each_end() {
        let path = path::built();
        let props = props();
        let stones = of_kind(&props, PropKind::StandingStone);
        let ring = layout::RING.position(path);
        for stone in &stones {
            let r = (stone.plan() - ring).length();
            assert!((r - RING_RADIUS).abs() < 0.01, "{r}");
            let projection = path.project(stone.position.x, stone.position.z);
            assert!(
                projection.distance > 3.0 + 0.9,
                "no stone on the path: {}",
                projection.distance
            );
            let faces_middle = (ring - stone.plan()).normalize().dot(stone.forward());
            assert!(faces_middle > 0.999, "faces the ring's middle");
        }
        // The stones are evenly spaced.
        let mut gaps: Vec<f32> = (0..stones.len())
            .map(|k| (stones[k].plan() - stones[(k + 1) % stones.len()].plan()).length())
            .collect();
        gaps.sort_by(f32::total_cmp);
        assert!(gaps[gaps.len() - 1] - gaps[0] < 0.01, "{gaps:?}");
    }

    #[test]
    fn the_gate_is_a_facade_across_the_end_of_the_path_facing_the_player() {
        let path = path::built();
        let props = props();
        let end = path.at(GATE_S);
        for kind in [
            PropKind::GatePillar,
            PropKind::GateWing,
            PropKind::GateLintel,
            PropKind::GateSlab,
        ] {
            for prop in of_kind(&props, kind) {
                assert!(
                    prop.forward().dot(end.forward) < -0.999,
                    "{kind:?} faces back along the path"
                );
                let (u, _) = end.frame().to_local(prop.plan());
                assert!(u.abs() < 1e-4, "{kind:?} stands on the doorway's line");
            }
        }
        let slab = of_kind(&props, PropKind::GateSlab)[0];
        assert!(
            (slab.plan() - end.position).length() < 1e-4,
            "the slab is in the doorway"
        );
        // The wings and the pillars leave exactly the opening between them.
        let (inner, outer) = (PILLAR_OFFSET - PILLAR_HALF.x, PILLAR_OFFSET + PILLAR_HALF.x);
        assert!((inner - GATE_OPENING_HALF).abs() < 1e-6);
        assert!(
            (WING_OFFSET - WING_HALF.x - outer).abs() < 1e-6,
            "a wing starts where a pillar ends"
        );
    }

    #[test]
    fn every_kind_has_a_height_and_the_right_footprint() {
        assert_eq!(
            PropKind::Torch.footprint(),
            Some(Footprint::Circle(TORCH_RADIUS))
        );
        assert_eq!(
            PropKind::Waystone.footprint(),
            Some(Footprint::Circle(0.75))
        );
        assert_eq!(
            PropKind::GateSlab.footprint(),
            Some(Footprint::Box(SLAB_HALF))
        );
        for kind in [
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
        ] {
            assert!(kind.height() > 0.0);
        }
    }
}
