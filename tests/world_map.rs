//! Draws the level from above into `target/shots/world-map.png`, so that its shape, its walkable
//! corridor, its places and its scatter can be looked at before any of it is drawn in 3D. One pixel
//! is one cell of the walk grid (0.5 m), so the picture is 960 x 800. The legend is in
//! `docs/technical/world.md`. No GPU is needed.

use std::path::Path;

use glam::Vec2;
use kf5::headless::write_png;
use kf5::world::World;
use kf5::world::colliders::GateState;
use kf5::world::markers::ItemKind;
use kf5::world::props::Footprint;
use kf5::world::walk::{CELL, COLUMNS, ROWS};

const WIDTH: usize = COLUMNS;
const HEIGHT: usize = ROWS;

type Rgb = [u8; 3];

const STRANGER: Rgb = [255, 235, 40];
const ITEM: Rgb = [40, 230, 240];
const HERB: Rgb = [90, 235, 80];
const MONSTER: Rgb = [235, 40, 40];
const WAYSTONE: Rgb = [70, 120, 255];
const GATE: Rgb = [235, 60, 235];
const LIGHT: Rgb = [255, 140, 20];
const TRUNK: Rgb = [20, 90, 40];
const GIANT: Rgb = [10, 60, 30];
const ROCK: Rgb = [150, 150, 150];
const PROP: Rgb = [215, 190, 235];
const CENTRELINE: Rgb = [255, 255, 255];
const ARROW: Rgb = [255, 255, 255];

/// A place along the path, as a distance along it and an offset to its right.
type Spot = (f32, f32);

/// The starting place of one of the four named views: where the camera stands and what it looks
/// at. The map draws an arrow for each, so that a place can be judged before anything is drawn in
/// 3D; the views of the renderer are the ones that count.
struct View {
    name: &'static str,
    from: Spot,
    at: Spot,
}

const VIEWS: [View; 4] = [
    View {
        name: "ravine-start",
        from: (2.0, 0.0),
        at: (25.0, -7.0),
    },
    View {
        name: "ravine-monster",
        from: (38.0, -1.0),
        at: (50.0, 5.0),
    },
    View {
        name: "forest-clearing",
        from: (146.0, 0.0),
        at: (160.0, 2.0),
    },
    View {
        name: "forest-gate",
        from: (312.0, 0.0),
        at: (330.0, 0.0),
    },
];

/// The camera's place of a view and the direction it looks, on the ground.
fn view_ray(world: &World, view: &View) -> (Vec2, Vec2) {
    let from = world.path.at(view.from.0).offset(view.from.1);
    let at = world.path.at(view.at.0).offset(view.at.1);
    (from, (at - from).normalize())
}

/// How long an arrow of a view is, in metres.
const ARROW_LENGTH: f32 = 14.0;

/// The legend: one square of each colour at the top left, in the order of `docs/technical/world.md`.
const LEGEND: [Rgb; 12] = [
    STRANGER, ITEM, HERB, MONSTER, WAYSTONE, GATE, LIGHT, TRUNK, GIANT, ROCK, PROP, CENTRELINE,
];

/// The rows the legend takes, from the top: the map proper lies below them.
const LEGEND_ROWS: usize = 16;

struct Map {
    rgba: Vec<u8>,
}

impl Map {
    fn new() -> Map {
        Map {
            rgba: vec![255; WIDTH * HEIGHT * 4],
        }
    }

    fn set(&mut self, x: i32, y: i32, colour: Rgb) {
        if (0..WIDTH as i32).contains(&x) && (0..HEIGHT as i32).contains(&y) {
            let at = (y as usize * WIDTH + x as usize) * 4;
            self.rgba[at..at + 3].copy_from_slice(&colour);
        }
    }

    fn get(&self, x: usize, y: usize) -> Rgb {
        let at = (y * WIDTH + x) * 4;
        [self.rgba[at], self.rgba[at + 1], self.rgba[at + 2]]
    }

    /// A filled disc at a point of the level (in metres), of the radius in metres but at least
    /// `least` pixels.
    fn disc(&mut self, centre: Vec2, radius: f32, least: f32, colour: Rgb) {
        let radius = (radius / CELL).max(least);
        let (cx, cy) = (centre.x / CELL, centre.y / CELL);
        for y in (cy - radius).floor() as i32..=(cy + radius).ceil() as i32 {
            for x in (cx - radius).floor() as i32..=(cx + radius).ceil() as i32 {
                let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
                if dx * dx + dy * dy <= radius * radius {
                    self.set(x, y, colour);
                }
            }
        }
    }

    /// A line between two points of the level, one pixel thick (or `thick` pixels).
    fn line(&mut self, a: Vec2, b: Vec2, thick: i32, colour: Rgb) {
        let (a, b) = (a / CELL, b / CELL);
        let steps = ((b - a).length() * 2.0).ceil().max(1.0) as usize;
        for k in 0..=steps {
            let p = a.lerp(b, k as f32 / steps as f32);
            for dy in 0..thick {
                for dx in 0..thick {
                    self.set(
                        p.x as i32 + dx - thick / 2,
                        p.y as i32 + dy - thick / 2,
                        colour,
                    );
                }
            }
        }
    }

    /// An arrow from `from` toward `to`, with its head at `to`.
    fn arrow(&mut self, from: Vec2, to: Vec2, colour: Rgb) {
        let ahead = (to - from).normalize();
        let across = Vec2::new(-ahead.y, ahead.x);
        self.line(from, to, 3, [0, 0, 0]);
        self.line(from, to, 1, colour);
        for side in [-1.0, 1.0] {
            let tail = to - ahead * 3.0 + across * (side * 1.5);
            self.line(to, tail, 3, [0, 0, 0]);
            self.line(to, tail, 1, colour);
        }
    }

    /// A rectangle's outline from the level's corners, dashed.
    fn dashed_rectangle(&mut self, low: Vec2, high: Vec2, colour: Rgb) {
        let mut put = |a: Vec2, b: Vec2| {
            let length = (b - a).length() / CELL;
            for k in 0..length as usize {
                if (k / 4) % 2 == 0 {
                    let p = (a + (b - a) * (k as f32 / length)) / CELL;
                    self.set(p.x as i32, p.y as i32, colour);
                }
            }
        };
        put(low, Vec2::new(high.x, low.y));
        put(Vec2::new(high.x, low.y), high);
        put(high, Vec2::new(low.x, high.y));
        put(Vec2::new(low.x, high.y), low);
    }
}

fn plan(v: glam::Vec3) -> Vec2 {
    Vec2::new(v.x, v.z)
}

fn draw(world: &World) -> Map {
    let mut map = Map::new();
    let grid = world.walk_grid(GateState::Open);
    let start = plan(world.markers.start.position);
    let reach = grid.reachable_from(start);
    let light = glam::Vec3::new(-0.5, 0.7, -0.5).normalize();

    // The ground: shaded by its slope and toned by its height; dark where a walker cannot stand
    // and green where the start's walker can go.
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let c = Vec2::new((x as f32 + 0.5) * CELL, (y as f32 + 0.5) * CELL);
            let shade =
                (0.45 + 0.55 * world.terrain.normal(c.x, c.y).dot(light).max(0.0)).clamp(0.0, 1.0);
            let tone = (0.35
                + 0.65 * ((world.terrain.height(c.x, c.y) + 5.0) / 40.0).clamp(0.0, 1.0))
                * shade;
            let mut rgb = [tone * 200.0, tone * 195.0, tone * 180.0];
            if !grid.is_walkable(c) {
                rgb = rgb.map(|v| v * 0.4);
            } else if reach.reaches(c) {
                rgb = [
                    rgb[0] * 0.45 + 25.0,
                    rgb[1] * 0.5 + 95.0,
                    rgb[2] * 0.45 + 25.0,
                ];
            }
            map.set(x as i32, y as i32, rgb.map(|v| v as u8));
        }
    }

    // The margins the fog needs: 60 m (the ravine's fog end) and 90 m (the forest's) from each edge.
    let (width, depth) = (WIDTH as f32 * CELL, HEIGHT as f32 * CELL);
    map.dashed_rectangle(
        Vec2::splat(60.0),
        Vec2::new(width - 60.0, depth - 60.0),
        [90, 200, 220],
    );
    map.dashed_rectangle(
        Vec2::splat(90.0),
        Vec2::new(width - 90.0, depth - 90.0),
        [230, 170, 80],
    );

    // The scatter, then the props over it.
    for giant in &world.scatter.giants {
        map.disc(plan(giant.position), giant.radius, 1.5, GIANT);
    }
    for trunk in &world.scatter.trunks {
        map.disc(plan(trunk.position), trunk.radius, 1.0, TRUNK);
    }
    for rock in &world.scatter.rocks {
        map.disc(plan(rock.position), rock.radius, 1.0, ROCK);
    }
    for prop in &world.props {
        match prop.kind.footprint() {
            Some(Footprint::Circle(radius)) => map.disc(prop.plan(), radius, 1.5, PROP),
            Some(Footprint::Box(half)) => {
                let shape =
                    kf5::world::colliders::OrientedBox::new(prop.plan(), half, prop.forward());
                let (low, high) = shape.bounds();
                for y in (low.y / CELL) as i32..=(high.y / CELL) as i32 {
                    for x in (low.x / CELL) as i32..=(high.x / CELL) as i32 {
                        let c = Vec2::new((x as f32 + 0.5) * CELL, (y as f32 + 0.5) * CELL);
                        if shape.contains(c) {
                            map.set(x, y, PROP);
                        }
                    }
                }
            }
            None => {}
        }
    }

    // The centreline, with a tick every 50 m (a longer one every 100).
    for pair in world.path.points().windows(2) {
        map.line(pair[0], pair[1], 1, CENTRELINE);
    }
    for s in (0..=330).step_by(50) {
        let at = world.path.at(s as f32);
        let long = if s % 100 == 0 { 5.0 } else { 3.0 };
        map.line(at.offset(-long), at.offset(long), 1, CENTRELINE);
    }

    // The lights and the markers.
    for light in world.lights.all() {
        map.disc(
            Vec2::new(light.position.x, light.position.z),
            0.0,
            2.0,
            LIGHT,
        );
    }
    for monster in &world.markers.monsters {
        for pair in monster.patrol.windows(2) {
            map.line(plan(pair[0]), plan(pair[1]), 1, MONSTER);
        }
        if let (Some(last), Some(first)) = (monster.patrol.last(), monster.patrol.first()) {
            map.line(plan(*last), plan(*first), 1, MONSTER);
        }
        map.disc(plan(monster.post), monster.kind.radius(), 3.0, MONSTER);
    }
    for item in &world.markers.items {
        let colour = if item.kind == ItemKind::HealingHerb {
            HERB
        } else {
            ITEM
        };
        map.disc(plan(item.position), 0.0, 2.5, colour);
    }
    for stone in &world.markers.waystones {
        map.disc(plan(stone.statue), 0.0, 3.5, WAYSTONE);
        map.disc(plan(stone.respawn.position), 0.0, 2.0, WAYSTONE);
    }
    let gate = &world.markers.gate;
    map.disc(plan(gate.doorway), 0.0, 4.0, GATE);
    let (low, high) = gate.trigger.bounds();
    map.dashed_rectangle(low, high, GATE);
    map.disc(plan(world.markers.stranger.position), 0.0, 4.0, STRANGER);

    // The starting places of the four named views.
    for view in &VIEWS {
        let (from, ahead) = view_ray(world, view);
        map.arrow(from, from + ahead * ARROW_LENGTH, ARROW);
    }

    for (k, colour) in LEGEND.iter().enumerate() {
        for y in 6..14 {
            for x in 6 + k as i32 * 12..14 + k as i32 * 12 {
                map.set(x, y, *colour);
            }
        }
    }
    map
}

#[test]
fn the_world_map_is_drawn_to_target_shots() {
    let world = World::build(1);
    let map = draw(&world);

    // The picture shows what it should: the stranger's yellow at his place, each legend colour
    // somewhere on the map, and the centreline across the middle of the walkable ground.
    let at = |p: Vec2| map.get((p.x / CELL) as usize, (p.y / CELL) as usize);
    assert_eq!(at(plan(world.markers.stranger.position)), STRANGER);
    assert_eq!(at(plan(world.markers.gate.doorway)), GATE);
    for colour in LEGEND {
        let found = (LEGEND_ROWS..HEIGHT).any(|y| (0..WIDTH).any(|x| map.get(x, y) == colour));
        assert!(found, "no pixel of {colour:?} on the map itself");
    }
    assert_eq!(at(world.path.at(165.0).position), CENTRELINE);
    for view in &VIEWS {
        let (from, ahead) = view_ray(&world, view);
        assert_eq!(
            at(from),
            ARROW,
            "the arrow of {} starts at the camera",
            view.name
        );
        assert_eq!(
            at(from + ahead * ARROW_LENGTH),
            ARROW,
            "and ends at its head"
        );
    }

    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/shots");
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("world-map.png");
    write_png(&file, WIDTH as u32, HEIGHT as u32, &map.rgba).unwrap();
    assert!(
        std::fs::metadata(&file).unwrap().len() > 10_000,
        "a real picture, not a blank one"
    );
}
