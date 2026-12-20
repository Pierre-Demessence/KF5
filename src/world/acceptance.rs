//! The acceptance checks of the level (AC3, AC6 and AC20 of `docs/plans/prototype.md`), run on the
//! worlds of five seeds. Each world is built once and shared by every test, like the textures of
//! `art::textures::painted`.

use std::sync::OnceLock;

use glam::{Vec2, Vec3};

use super::World;
use super::atmosphere::{FOREST, RAVINE, atmosphere_at_s, fog_blend};
use super::colliders::{Circle, GateState, OrientedBox};
use super::layout::{GATE_S, RING, WORM_1_S, Walkable};
use super::markers::{ITEM_RADIUS, MonsterKind, Placement};
use super::path::{LEN, nearest_on_segment};
use super::props::{Footprint, PropKind, RING_RADIUS};
use super::scatter::{BETWEEN, FROM_BOULDER_WORM, FROM_PATH, FROM_THINGS, FROM_WALKS, Instance};
use super::terrain::{DEPTH, WIDTH};
use super::views::EYE_HEIGHT;
use super::walk::PLAYER_RADIUS;

/// The seeds the checks run on.
const SEEDS: [u64; 5] = [1, 2, 3, 7, 42];

/// How far the action key reaches, in metres (`docs/design/gameplay.md`, Controls).
const ACTION_REACH: f32 = 2.0;

/// The worlds of [`SEEDS`], built together once.
fn worlds() -> &'static [World] {
    static WORLDS: OnceLock<Vec<World>> = OnceLock::new();
    WORLDS.get_or_init(|| {
        std::thread::scope(|scope| {
            let builds: Vec<_> = SEEDS
                .iter()
                .map(|&seed| scope.spawn(move || World::build(seed)))
                .collect();
            builds
                .into_iter()
                .map(|build| build.join().expect("a world builds"))
                .collect()
        })
    })
}

fn plan(v: Vec3) -> Vec2 {
    Vec2::new(v.x, v.z)
}

fn start_of(world: &World) -> Vec2 {
    plan(world.markers.start.position)
}

// ---------------------------------------------------------------------------------------- AC3

/// A fingerprint of the bits of floats: FNV-1a over the `to_bits` of each, so that two worlds that
/// `==` calls equal (0.0 and -0.0 are) but whose bytes differ get different fingerprints, as AC3,
/// which compares bytes, needs.
struct Bits(u64);

impl Bits {
    fn new() -> Bits {
        Bits(0xcbf2_9ce4_8422_2325)
    }

    fn word(&mut self, word: u32) {
        for byte in word.to_le_bytes() {
            self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }

    fn float(&mut self, v: f32) {
        self.word(v.to_bits());
    }

    fn vec2(&mut self, v: Vec2) {
        self.float(v.x);
        self.float(v.y);
    }

    fn vec3(&mut self, v: Vec3) {
        self.float(v.x);
        self.float(v.y);
        self.float(v.z);
    }

    fn circle(&mut self, circle: &Circle) {
        self.vec2(circle.centre);
        self.float(circle.radius);
    }

    fn oriented_box(&mut self, shape: &OrientedBox) {
        self.vec2(shape.centre);
        self.vec2(shape.half);
        self.vec2(shape.forward);
    }

    fn instances(&mut self, instances: &[Instance]) {
        self.word(instances.len() as u32);
        for instance in instances {
            self.vec3(instance.position);
            self.float(instance.radius);
            self.float(instance.height);
            self.float(instance.yaw);
            self.word(instance.seed);
        }
    }

    fn placement(&mut self, placement: &Placement) {
        self.vec3(placement.position);
        self.float(placement.yaw);
    }
}

/// The fingerprint of each part of a world, named.
fn fingerprint(world: &World) -> Vec<(&'static str, u64)> {
    let mut path = Bits::new();
    for &point in world.path.points() {
        path.vec2(point);
    }
    for k in 0..=660 {
        let at = world.path.at(k as f32 * 0.5);
        path.vec2(at.position);
        path.vec2(at.forward);
        path.float(at.yaw);
    }

    // The walkable shape has no fields to read: its distance on a lattice of 5 m shows it.
    let mut walkable = Bits::new();
    for iz in 0..=80 {
        for ix in 0..=96 {
            let p = Vec2::new(ix as f32 * 5.0, iz as f32 * 5.0);
            walkable.float(world.walkable.sd_at(&world.path, p));
        }
    }

    let mut terrain = Bits::new();
    for &height in world.terrain.heights() {
        terrain.float(height);
    }

    let mut props = Bits::new();
    for prop in &world.props {
        props.word(prop.kind as u32);
        props.vec3(prop.position);
        props.float(prop.yaw);
    }

    let mut markers = Bits::new();
    let m = &world.markers;
    markers.placement(&m.start);
    markers.placement(&m.stranger);
    for item in &m.items {
        markers.word(item.kind as u32);
        markers.vec3(item.position);
        markers.float(item.yaw);
        markers.word(item.rest as u32);
    }
    for monster in &m.monsters {
        markers.word(monster.kind as u32);
        markers.vec3(monster.post);
        markers.float(monster.yaw);
        for &p in &monster.patrol {
            markers.vec3(p);
        }
    }
    for stone in &m.waystones {
        markers.vec3(stone.statue);
        markers.placement(&stone.respawn);
    }
    markers.vec3(m.gate.doorway);
    markers.vec2(m.gate.into);
    markers.float(m.gate.yaw);
    markers.oriented_box(&m.gate.slab);
    markers.oriented_box(&m.gate.trigger);
    markers.vec3(m.gate.approach);

    let mut scatter = Bits::new();
    scatter.instances(&world.scatter.giants);
    scatter.instances(&world.scatter.trunks);
    scatter.instances(&world.scatter.rocks);

    let mut colliders = Bits::new();
    for circle in world.colliders.circles() {
        colliders.circle(circle);
    }
    for shape in world.colliders.boxes() {
        colliders.oriented_box(shape);
    }
    colliders.oriented_box(world.colliders.slab());

    let mut lights = Bits::new();
    for light in world.lights.all() {
        lights.vec3(light.position);
        lights.vec3(light.colour);
        lights.float(light.reach);
        lights.float(light.flicker);
    }

    vec![
        ("path", path.0),
        ("walkable", walkable.0),
        ("terrain", terrain.0),
        ("props", props.0),
        ("markers", markers.0),
        ("scatter", scatter.0),
        ("colliders", colliders.0),
        ("lights", lights.0),
    ]
}

#[test]
fn a_seed_builds_the_same_world_twice() {
    let again = World::build(SEEDS[3]);
    assert!(
        again == worlds()[3],
        "seed {} built two different worlds",
        SEEDS[3]
    );
    // `==` calls 0.0 and -0.0 equal; the bytes are what AC3 compares, so compare the bits too.
    let (first, second) = (fingerprint(&worlds()[3]), fingerprint(&again));
    assert_eq!(first, second, "seed {}: the bits differ", SEEDS[3]);
}

#[test]
fn the_authored_parts_are_the_same_for_every_seed() {
    let first = &worlds()[0];
    for world in &worlds()[1..] {
        assert!(world.path == first.path, "seed {}: the path", world.seed);
        assert!(
            world.walkable == first.walkable,
            "seed {}: the walkable shape",
            world.seed
        );
        assert!(
            world.terrain == first.terrain,
            "seed {}: the terrain",
            world.seed
        );
        assert!(world.props == first.props, "seed {}: the props", world.seed);
        assert!(
            world.markers == first.markers,
            "seed {}: the markers",
            world.seed
        );
        assert!(
            world.lights == first.lights,
            "seed {}: the lights",
            world.seed
        );
        assert!(world.colliders.slab() == first.colliders.slab());
        assert!(world.colliders.boxes() == first.colliders.boxes());
    }
}

#[test]
fn a_different_seed_changes_the_scatter() {
    for (k, a) in worlds().iter().enumerate() {
        assert!(!a.scatter.is_empty());
        for b in &worlds()[k + 1..] {
            assert!(
                a.scatter != b.scatter,
                "seeds {} and {} scatter alike",
                a.seed,
                b.seed
            );
            assert!(
                a.scatter.trunks != b.scatter.trunks,
                "seeds {} and {}: trunks",
                a.seed,
                b.seed
            );
            assert!(
                a.scatter.giants != b.scatter.giants,
                "seeds {} and {}: giants",
                a.seed,
                b.seed
            );
            assert!(
                a.scatter.rocks != b.scatter.rocks,
                "seeds {} and {}: rocks",
                a.seed,
                b.seed
            );
            assert!(a.colliders != b.colliders);
            assert!(a != b);
        }
    }
}

#[test]
fn the_scatter_is_a_forest_a_ravine_of_boulders_and_some_giants() {
    for world in worlds() {
        let scatter = &world.scatter;
        eprintln!(
            "measured: seed {}: {} giants, {} trunks, {} rocks",
            world.seed,
            scatter.giants.len(),
            scatter.trunks.len(),
            scatter.rocks.len()
        );
        assert!(
            (40..=250).contains(&scatter.giants.len()),
            "seed {}: {} giants",
            world.seed,
            scatter.giants.len()
        );
        assert!(
            (300..=2000).contains(&scatter.trunks.len()),
            "seed {}: {} trunks",
            world.seed,
            scatter.trunks.len()
        );
        assert!(
            (50..=500).contains(&scatter.rocks.len()),
            "seed {}: {} rocks",
            world.seed,
            scatter.rocks.len()
        );
        let ravine_rocks = scatter
            .rocks
            .iter()
            .filter(|rock| rock.position.z > 235.0)
            .count();
        assert!(
            ravine_rocks >= 15,
            "seed {}: only {ravine_rocks} rocks in the ravine",
            world.seed
        );
        for instance in scatter
            .giants
            .iter()
            .chain(&scatter.trunks)
            .chain(&scatter.rocks)
        {
            assert!(instance.radius > 0.0 && instance.height > 0.0);
            assert!((0.0..std::f32::consts::TAU).contains(&instance.yaw));
            assert_eq!(
                instance.position.y,
                world
                    .terrain
                    .height(instance.position.x, instance.position.z)
            );
        }
        // A giant is wider and taller than a trunk.
        let thinnest = scatter
            .giants
            .iter()
            .map(|g| g.radius)
            .fold(f32::MAX, f32::min);
        let stoutest = scatter.trunks.iter().map(|t| t.radius).fold(0.0, f32::max);
        assert!(thinnest > stoutest);
    }
}

/// The forest is a few huge trunks among slim ones in groves: some giants stand at the foot of the
/// banks beside the lane, where the player passes them; no tree's foot hangs over the top of a bank;
/// and nothing stands in the ring of standing stones (the groves are scatter.rs's own test).
#[test]
fn the_forest_has_huge_trunks_at_its_banks_and_none_in_the_ring() {
    let d = std::f32::consts::FRAC_1_SQRT_2;
    let compass = [
        (1.0, 0.0),
        (d, d),
        (0.0, 1.0),
        (-d, d),
        (-1.0, 0.0),
        (-d, -d),
        (0.0, -1.0),
        (d, -d),
    ];
    for world in worlds() {
        let scatter = &world.scatter;
        let plan = |i: &Instance| Vec2::new(i.position.x, i.position.z);
        for tree in scatter.giants.iter().chain(&scatter.trunks) {
            let foot = plan(tree);
            for (x, z) in compass {
                let edge = foot + Vec2::new(x, z) * tree.radius;
                let fall = tree.position.y - world.terrain.height(edge.x, edge.y);
                assert!(
                    fall <= 0.45 * tree.radius + 1e-4,
                    "seed {}: the ground falls {fall} m under the edge of a tree at {foot}",
                    world.seed
                );
            }
        }
        let at_the_banks = scatter
            .giants
            .iter()
            .filter(|giant| (-2.0..=0.2).contains(&world.walkable.sd_at(&world.path, plan(giant))))
            .count();
        eprintln!(
            "measured: seed {}: {at_the_banks} giants at the banks",
            world.seed
        );
        assert!(
            at_the_banks >= 4,
            "seed {}: {at_the_banks} giants at the foot of the banks",
            world.seed
        );
        let ring = RING.position(&world.path);
        for thing in scatter.colliders() {
            assert!(
                (thing.centre - ring).length() >= RING_RADIUS + thing.radius - 1e-3,
                "seed {}: a thing at {} stands in the ring",
                world.seed,
                thing.centre
            );
        }
    }
}
// ---------------------------------------------------------------------------------------- AC6

#[test]
fn the_fog_is_complete_at_its_end_and_the_horizon_is_its_colour_wherever_the_viewer_stands() {
    let world = &worlds()[0];
    for k in 0..=66 {
        let s = k as f32 * 5.0;
        let at = world.path.at(s).position;
        let air = world.atmosphere_at(at.x, at.y);
        assert_eq!(air, atmosphere_at_s(s), "{s}");
        assert_eq!(air.horizon_colour(), air.fog_colour, "{s}");
        assert_eq!(
            fog_blend(air.fog_end, &air),
            1.0,
            "exactly 1 at the end, at {s}"
        );
        assert_eq!(
            fog_blend(air.fog_end * 1.5, &air),
            1.0,
            "and beyond, at {s}"
        );
        assert_eq!(
            fog_blend(air.fog_start, &air),
            0.0,
            "nothing before the start, at {s}"
        );
    }
    assert_eq!(
        world.atmosphere_at(255.0, 325.0),
        RAVINE,
        "the wake-up is in the ravine"
    );
    let gate = world.markers.gate.doorway;
    assert_eq!(
        world.atmosphere_at(gate.x, gate.z),
        FOREST,
        "the gate is in the forest"
    );
}

#[test]
fn the_terrain_reaches_beyond_the_fog_from_every_place_a_walker_can_go() {
    for world in worlds() {
        let reach = world
            .walk_grid(GateState::Open)
            .reachable_from(start_of(world));
        let mut least = f32::MAX;
        for (cell, _) in reach.cells() {
            let margin = cell.x.min(WIDTH - cell.x).min(cell.y).min(DEPTH - cell.y);
            if margin >= FOREST.fog_end {
                continue;
            }
            // Only the cells near an edge are tested, and only they need the dear part.
            let fog_end = world.atmosphere_at(cell.x, cell.y).fog_end;
            least = least.min(margin - fog_end);
            assert!(
                margin >= fog_end,
                "seed {}: at {cell} the edge is {margin} m away and the fog ends at {fog_end} m",
                world.seed
            );
        }
        assert!(
            least > 3.0,
            "seed {}: the closest the fog comes to an edge is {least} m short",
            world.seed
        );
    }
}

// --------------------------------------------------------------------------------------- AC20

#[test]
fn the_path_is_330_metres_and_the_shortest_walk_to_the_gate_is_300_to_360() {
    for world in worlds() {
        assert_eq!(world.path.len(), LEN);
        assert!((300.0..=360.0).contains(&world.path.len()));
        let route = world.route_to_gate().expect("the gate can be reached");
        println!(
            "seed {}: the centreline is {} m, the shortest walk to the doorway {route} m",
            world.seed,
            world.path.len()
        );
        assert!(
            (300.0..=360.0).contains(&route),
            "seed {}: {route} m",
            world.seed
        );
        // A walk can cut a corner but never be much shorter than the line.
        assert!(
            route > world.path.len() * 0.9,
            "seed {}: {route}",
            world.seed
        );
    }
}

/// The places the story needs, as points: the start, the stranger's rock, each item, each
/// monster's post and loop, each waystone's respawn point, the ring's middle and the gate's
/// approach, which the player must reach with the gate shut.
fn places(world: &World) -> Vec<(&'static str, Vec2)> {
    let markers = &world.markers;
    let mut places = vec![
        ("the start", plan(markers.start.position)),
        ("the guardian's clearing", RING.position(&world.path)),
        ("the gate's approach", plan(markers.gate.approach)),
    ];
    for item in &markers.items {
        places.push(("an item", plan(item.position)));
    }
    for monster in &markers.monsters {
        places.push(("a monster's post", plan(monster.post)));
        for &p in &monster.patrol {
            places.push(("a point of a loop", plan(p)));
        }
    }
    for stone in &markers.waystones {
        places.push(("a respawn point", plan(stone.respawn.position)));
    }
    places
}

#[test]
fn every_place_the_story_needs_is_reachable_from_the_start_with_the_gate_shut() {
    for world in worlds() {
        let reach = world
            .walk_grid(GateState::Shut)
            .reachable_from(start_of(world));
        for (name, p) in places(world) {
            assert!(
                reach.reaches(p),
                "seed {}: {name} at {p} cannot be reached",
                world.seed
            );
        }
        // The action key works within 2.0 m (`docs/design/gameplay.md`): a statue is touched from
        // beside it, and the stranger is talked to from beside his rock.
        for stone in &world.markers.waystones {
            assert!(
                reach
                    .distance_near(plan(stone.statue), ACTION_REACH)
                    .is_some(),
                "seed {}: no way to touch the waystone at {}",
                world.seed,
                stone.statue
            );
        }
        let stranger = plan(world.markers.stranger.position);
        assert!(
            reach.distance_near(stranger, ACTION_REACH).is_some(),
            "seed {}: the stranger",
            world.seed
        );
    }
}

#[test]
fn nothing_stands_inside_a_collider() {
    for world in worlds() {
        let colliders = &world.colliders;
        let inside = |p: Vec2, radius: f32| colliders.overlaps(p, radius, GateState::Shut);
        assert!(
            !inside(start_of(world), PLAYER_RADIUS),
            "seed {}: the start",
            world.seed
        );
        for item in &world.markers.items {
            assert!(
                !inside(plan(item.position), ITEM_RADIUS),
                "seed {}: {item:?}",
                world.seed
            );
        }
        for monster in &world.markers.monsters {
            let r = monster.kind.radius();
            assert!(
                !inside(plan(monster.post), r),
                "seed {}: {monster:?}",
                world.seed
            );
            for &p in &monster.patrol {
                assert!(
                    !inside(plan(p), r),
                    "seed {}: a point of {monster:?}'s loop",
                    world.seed
                );
            }
        }
        for stone in &world.markers.waystones {
            assert!(
                !inside(plan(stone.respawn.position), PLAYER_RADIUS),
                "seed {}: a respawn point",
                world.seed
            );
        }
        assert!(
            !inside(plan(world.markers.gate.approach), PLAYER_RADIUS),
            "seed {}: the approach",
            world.seed
        );

        // The stranger is the one exception: he sits on his rock, so his place is inside the
        // rock's circle and no other.
        let stranger = plan(world.markers.stranger.position);
        let rock = world
            .props
            .iter()
            .find(|p| p.kind == PropKind::StrangerRock)
            .expect("the stranger's rock");
        let containing: Vec<_> = colliders
            .circles()
            .iter()
            .filter(|c| c.distance(stranger) < 0.0)
            .collect();
        assert_eq!(
            containing.len(),
            1,
            "seed {}: the stranger is on one rock",
            world.seed
        );
        assert_eq!(containing[0].centre, rock.plan());
        assert!(colliders.boxes().iter().all(|b| !b.contains(stranger)));
    }
}

#[test]
fn the_gate_is_shut_by_its_slab_until_the_guardian_is_dead() {
    for world in worlds() {
        let gate = &world.markers.gate;
        let (doorway, trigger) = (plan(gate.doorway), gate.trigger.centre);
        assert!(
            world
                .colliders
                .overlaps(doorway, PLAYER_RADIUS, GateState::Shut),
            "the slab fills the doorway"
        );
        assert!(
            !world
                .colliders
                .overlaps(doorway, PLAYER_RADIUS, GateState::Open),
            "and it is gone when open"
        );

        let shut = world
            .walk_grid(GateState::Shut)
            .reachable_from(start_of(world));
        assert!(
            shut.reaches(plan(gate.approach)),
            "seed {}: the courtyard",
            world.seed
        );
        assert!(
            !shut.reaches(trigger),
            "seed {}: the trigger is behind the shut slab",
            world.seed
        );
        assert!(!shut.reaches(doorway));

        let open = world
            .walk_grid(GateState::Open)
            .reachable_from(start_of(world));
        assert!(
            open.reaches(trigger),
            "seed {}: the open gate leads to the trigger",
            world.seed
        );
        assert!(open.reaches(doorway));
        let to_trigger = open.distance_to(trigger).unwrap();
        let to_doorway = open.distance_to(doorway).unwrap();
        assert!(to_trigger > to_doorway && to_trigger < to_doorway + 5.0);
    }
}

/// A walker's move in one fixed step at the run speed (5 m/s over 1/60 s), in metres.
const RUN_STEP: f32 = 5.0 / 60.0;

/// The gate's pillars and wings as the props place them: the boxes that the colliders must hold.
fn gate_facade(world: &World) -> Vec<OrientedBox> {
    world
        .props
        .iter()
        .filter_map(|prop| match (prop.kind, prop.kind.footprint()) {
            (PropKind::GatePillar | PropKind::GateWing, Some(Footprint::Box(half))) => {
                Some(OrientedBox::new(prop.plan(), half, prop.forward()))
            }
            _ => None,
        })
        .collect()
}

/// Runs a walker of the player's radius from `from` toward `to` in the fixed steps of the game, each
/// followed by `Colliders::push_out`, for 400 steps (33 m) or until it leaves the courtyard (the
/// cliff beside it is the terrain's, not the colliders'). Every place it stands on is checked
/// against the colliders, and against the gate's own pieces and, shut, its slab, and the places it
/// stood on are returned in the gate's frame as `(u, v)`.
fn run_at_the_gate(world: &World, from: Vec2, to: Vec2, state: GateState) -> Vec<(f32, f32)> {
    let gate = world.walkable.gate();
    let facade = gate_facade(world);
    let heading = (to - from).normalize();
    let mut at = from;
    let mut stood = Vec::new();
    for _ in 0..400 {
        at = world
            .colliders
            .push_out(at + heading * RUN_STEP, PLAYER_RADIUS, state);
        let (u, v) = gate.to_local(at);
        if v.abs() > 8.4 {
            break;
        }
        assert!(
            !world.colliders.overlaps(at, PLAYER_RADIUS, state),
            "{state:?}: inside a solid at ({u}, {v}) running from {from} to {to}"
        );
        assert!(
            facade.iter().all(|b| !b.overlaps(at, PLAYER_RADIUS)),
            "{state:?}: inside the gate's facade at ({u}, {v})"
        );
        assert!(
            state == GateState::Open || !world.colliders.slab().overlaps(at, PLAYER_RADIUS),
            "inside the slab at ({u}, {v})"
        );
        stood.push((u, v));
    }
    stood
}

#[test]
fn a_walker_pressed_into_the_gate_never_enters_it_and_the_open_gate_lets_it_through() {
    let world = &worlds()[0];
    let gate = world.walkable.gate();
    assert_eq!(gate_facade(world).len(), 4, "two pillars and two wings");
    // From across the courtyard, 6 m before the doorway's line, at the doorway's middle, at the
    // corners of the pillars and of the slab, at the joints of the wings and at the wings.
    let starts = [-8.0f32, -5.0, -2.3, -1.0, 0.0, 1.0, 2.3, 5.0, 8.0];
    let mut targets = vec![(0.0f32, 0.0f32)];
    for side in [-1.0f32, 1.0] {
        targets.extend([
            (-0.9, side * 1.6),
            (-0.9, side * 3.0),
            (-0.6, side * 3.0),
            (-0.3, side * 1.65),
            (-0.6, side * 6.6),
        ]);
    }
    for state in [GateState::Shut, GateState::Open] {
        for &v in &starts {
            let from = gate.to_world(-6.0, v);
            for &(u, w) in &targets {
                let stood = run_at_the_gate(world, from, gate.to_world(u, w), state);
                assert!(!stood.is_empty());
                let furthest = stood.iter().map(|&(u, _)| u).fold(f32::MIN, f32::max);
                if state == GateState::Shut {
                    // The slab's front face is 0.3 m before the doorway's line: a walker rests
                    // against it with its centre 0.35 m before that.
                    assert!(
                        furthest < -0.3 - PLAYER_RADIUS + 1e-3,
                        "shut: a walker from v = {v} to ({u}, {w}) got to u = {furthest}"
                    );
                }
            }
        }
    }
    // Open: a run straight at the doorway passes it, where it clears the pillars, and one aimed at
    // the doorway's middle from either side of the courtyard does too. A run straight at a pillar
    // or at a wing is stopped by it.
    let opening = 1.6 - PLAYER_RADIUS;
    for v in [-opening, -0.6, 0.0, 0.6, opening] {
        let stood = run_at_the_gate(
            world,
            gate.to_world(-6.0, v),
            gate.to_world(0.0, v),
            GateState::Open,
        );
        assert!(
            stood.iter().any(|&(u, _)| u > 3.0),
            "open: a walker straight at v = {v} does not pass"
        );
    }
    for v in [-5.0f32, -2.0, 2.0, 5.0] {
        let stood = run_at_the_gate(
            world,
            gate.to_world(-6.0, v),
            gate.to_world(0.0, 0.0),
            GateState::Open,
        );
        assert!(
            stood.iter().any(|&(u, _)| u > 3.0),
            "open: a walker aimed at the doorway from v = {v} does not pass"
        );
    }
    for v in [-6.6f32, -2.3, 2.3, 6.6] {
        let stood = run_at_the_gate(
            world,
            gate.to_world(-6.0, v),
            gate.to_world(0.0, v),
            GateState::Open,
        );
        assert!(
            stood.iter().all(|&(u, _)| u < -0.5),
            "open: a walker straight at the pillar or wing at v = {v} gets in"
        );
    }
}

#[test]
fn a_walker_cannot_climb_a_wall_by_zigzagging_up_it() {
    use super::layout::Side;
    use super::walk::move_allowed;
    // The terrain and the path are the same for every seed.
    let world = &worlds()[0];
    for s in [60.0f32, 150.0, 200.0, 250.0, 300.0] {
        for side in [Side::Left, Side::Right] {
            let at = world.path.at(s);
            let edge = world.walkable.edge(&world.path, s, side);
            // Half a metre inside the edge, always taking the allowed move of 72 directions that
            // gains the most height, until none gains any.
            let mut p = at.offset((edge - 0.5) * side.sign());
            for _ in 0..3000 {
                let here = world.terrain.height(p.x, p.y);
                let best = (0..72)
                    .map(|k| {
                        let angle = k as f32 * std::f32::consts::TAU / 72.0;
                        p + Vec2::new(angle.cos(), angle.sin()) * RUN_STEP
                    })
                    .filter(|&q| move_allowed(&world.terrain, p, q))
                    .map(|q| (world.terrain.height(q.x, q.y) - here, q))
                    .max_by(|a, b| a.0.total_cmp(&b.0));
                match best {
                    Some((gain, q)) if gain > 1e-4 => p = q,
                    _ => break,
                }
            }
            let off = world.walkable.sd_at(&world.path, p);
            assert!(
                off < 2.0,
                "s = {s}, {side:?}: the climber is {off} m off the walkable ground, {} m up",
                world.terrain.height(p.x, p.y) - world.terrain.height(at.position.x, at.position.y)
            );
        }
    }
}

/// The distance along the path of the nearest point of the path to `p`.
fn along(world: &World, p: Vec2) -> f32 {
    world.path.project(p.x, p.y).s
}

#[test]
fn every_authored_place_is_within_3_metres_of_its_distance_in_the_table_of_the_design() {
    let world = &worlds()[0];
    let prop = |kind: PropKind| {
        let found: Vec<Vec2> = world
            .props
            .iter()
            .filter(|p| p.kind == kind)
            .map(|p| p.plan())
            .collect();
        assert!(!found.is_empty());
        found.iter().sum::<Vec2>() / found.len() as f32
    };
    let markers = &world.markers;
    let monster = |k: usize| {
        let m = &markers.monsters[k];
        if m.patrol.is_empty() {
            plan(m.post)
        } else {
            m.patrol.iter().map(|&p| plan(p)).sum::<Vec2>() / m.patrol.len() as f32
        }
    };
    let table = [
        ("the stranger", plan(markers.stranger.position), 15.0),
        ("the stone doorway", prop(PropKind::RavineDoorway), 25.0),
        ("the first mawworm", monster(0), 50.0),
        ("the second mawworm", monster(1), 85.0),
        (
            "the first waystone",
            plan(markers.waystones[0].statue),
            125.0,
        ),
        ("the weeping tree", prop(PropKind::WeepingTree), 160.0),
        ("the first husk", monster(2), 190.0),
        ("the second husk's loop", monster(3), 230.0),
        ("the traveller", prop(PropKind::Body), 250.0),
        (
            "the second waystone",
            plan(markers.waystones[1].statue),
            280.0,
        ),
        ("the ring of stones", prop(PropKind::StandingStone), 300.0),
        ("the gate", plan(markers.gate.doorway), 330.0),
    ];
    for (name, at, wanted) in table {
        let s = along(world, at);
        assert!(
            (s - wanted).abs() <= 3.0,
            "{name} is at {s} m, the table says {wanted} m"
        );
    }
    assert_eq!(GATE_S, 330.0);
}

#[test]
fn the_first_mawworm_in_its_alcove_is_visible_from_14_metres() {
    for world in worlds() {
        let worm = &world.markers.monsters[0];
        assert_eq!(worm.kind, MonsterKind::Mawworm);
        let from = world.path.at(WORM_1_S - 14.0).position;
        let eye = Vec3::new(
            from.x,
            world.terrain.height(from.x, from.y) + EYE_HEIGHT,
            from.y,
        );
        // The sleeping worm is a low mound, 0.4 m high.
        let mound = worm.post + Vec3::Y * 0.4;
        let steps = ((mound - eye).length() / 0.25).ceil() as usize;
        let things: Vec<&Instance> = world
            .scatter
            .giants
            .iter()
            .chain(&world.scatter.trunks)
            .chain(&world.scatter.rocks)
            .collect();
        for k in 0..=steps {
            let point = eye + (mound - eye) * (k as f32 / steps as f32);
            let ground = world.terrain.height(point.x, point.z);
            assert!(
                point.y >= ground,
                "seed {}: the ground at {point} hides the worm ({ground} m)",
                world.seed
            );
            for thing in &things {
                let across = (plan(point) - plan(thing.position)).length();
                if across < thing.radius {
                    assert!(
                        point.y > thing.position.y + thing.height,
                        "seed {}: the thing at {} hides the worm",
                        world.seed,
                        thing.position
                    );
                }
            }
        }
    }
}

/// The second mawworm's circle: the one marker the rocks come nearer to than `FROM_THINGS`.
fn boulder_worm(world: &World) -> Circle {
    let worm = &world.markers.monsters[1];
    assert_eq!(worm.kind, MonsterKind::Mawworm);
    Circle {
        centre: plan(worm.post),
        radius: worm.kind.radius(),
    }
}

#[test]
fn the_scatter_keeps_its_clearances_for_every_seed() {
    for world in worlds() {
        let all_marks = world.markers.points();
        let walks: Vec<(Vec2, Vec2)> = all_marks
            .iter()
            .map(|&m| (m, world.path.project(m.x, m.y).nearest))
            .collect();
        let worm = boulder_worm(world);
        let marks: Vec<Vec2> = all_marks
            .into_iter()
            .filter(|&m| m != worm.centre)
            .collect();
        let things: Vec<_> = world
            .scatter
            .giants
            .iter()
            .chain(&world.scatter.trunks)
            .chain(&world.scatter.rocks)
            .collect();
        for thing in &things {
            let (p, r) = (plan(thing.position), thing.radius);
            let from_path = world.path.project(p.x, p.y).distance - r;
            assert!(
                from_path >= FROM_PATH - 1e-3,
                "seed {}: a thing at {p} is {from_path} m from the path",
                world.seed
            );
            for prop in &world.props {
                let gap = match prop.kind.footprint() {
                    Some(Footprint::Circle(radius)) => (p - prop.plan()).length() - radius - r,
                    Some(Footprint::Box(half)) => {
                        OrientedBox::new(prop.plan(), half, prop.forward()).distance(p) - r
                    }
                    None => (p - prop.plan()).length() - r,
                };
                assert!(
                    gap >= FROM_THINGS - 1e-3,
                    "seed {}: {:?} has a thing {gap} m from it",
                    world.seed,
                    prop.kind
                );
            }
            for &m in &marks {
                assert!(
                    (p - m).length() - r >= FROM_THINGS - 1e-3,
                    "seed {}: a thing at {p} crowds a marker at {m}",
                    world.seed
                );
            }
            assert!(
                worm.distance(p) - r >= FROM_BOULDER_WORM - 1e-3,
                "seed {}: a thing at {p} crowds the second mawworm",
                world.seed
            );
            for &(a, b) in &walks {
                let gap = (p - nearest_on_segment(p, a, b).0).length() - r;
                assert!(
                    gap >= FROM_WALKS - 1e-3,
                    "seed {}: a thing at {p} is {gap} m from a walk to the path",
                    world.seed
                );
            }
        }
        // No two overlap, and a walker can pass between any two.
        for (k, a) in things.iter().enumerate() {
            for b in &things[k + 1..] {
                let gap = (plan(a.position) - plan(b.position)).length() - a.radius - b.radius;
                assert!(
                    gap >= BETWEEN - 1e-3,
                    "seed {}: two things {gap} m apart at {}",
                    world.seed,
                    a.position
                );
            }
        }
    }
}

#[test]
fn the_second_mawworm_lies_among_boulders() {
    for world in worlds() {
        let worm = boulder_worm(world);
        let mut distances: Vec<f32> = world
            .scatter
            .rocks
            .iter()
            .map(|rock| (plan(rock.position) - worm.centre).length())
            .filter(|&d| d <= 8.0)
            .collect();
        distances.sort_by(f32::total_cmp);
        assert!(
            distances.len() >= 3,
            "seed {}: {} rocks within 8 m of the second mawworm: {distances:?}",
            world.seed,
            distances.len()
        );
    }
}

#[test]
fn the_walkable_ground_is_a_corridor_for_every_seed() {
    // Every cell a walker can reach lies on the walkable ground or at the foot of its banks: the
    // steep banks keep the walker from leaking out onto the land around.
    for world in worlds() {
        let walkable = Walkable::new(&world.path);
        let reach = world
            .walk_grid(GateState::Open)
            .reachable_from(start_of(world));
        for (cell, _) in reach.cells().step_by(7) {
            let sd = walkable.sd_at(&world.path, cell);
            assert!(
                sd < 2.0,
                "seed {}: a walker reaches {cell}, {sd} m off the walkable ground",
                world.seed
            );
        }
    }
}

#[test]
fn the_monsters_have_their_circles() {
    assert_eq!(MonsterKind::Mawworm.radius(), 0.6);
    assert_eq!(MonsterKind::Husk.radius(), 0.4);
    assert_eq!(MonsterKind::HollowWarden.radius(), 0.7);
}
