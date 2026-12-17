//! Draws the terrain's mesh from above into `target/shots/`, so that what each vertex is made of
//! and how it is lit can be looked at before the ground is drawn in 3D. One pixel is half a metre:
//! each picture is 960 x 800 below a strip of legend. `terrain-layers.png` colours every vertex by
//! its heaviest texture over hill shading, `terrain-blend.png` mixes the colours of its up to three
//! textures by their weights, and `terrain-tint.png` shows the baked light as brightness. The
//! legends are in `docs/technical/meshes.md`. No GPU is needed.

use std::path::Path;

use glam::Vec3;
use kf5::art::mesh::Vertex;
use kf5::art::textures::TextureId;
use kf5::headless::write_png;
use kf5::world::World;
use kf5::world::meshes::LevelMeshes;
use kf5::world::terrain::{CELLS_X, CELLS_Z, COLUMNS, ROWS};

/// Pixels per metre.
const PX: usize = 2;
const WIDTH: usize = CELLS_X * PX;
/// The rows of the legend strip above the map.
const STRIP: usize = 16;
const HEIGHT: usize = CELLS_Z * PX + STRIP;

type Rgb = [u8; 3];

/// The colour of each ground texture, in layer order. They were chosen with the user's
/// colour-difference check, at full brightness and at 55% (the darkest hill shading): every pair
/// scores above 13.
const LAYER_COLOURS: [(TextureId, Rgb); 6] = [
    (TextureId::RavineCliffRock, [0x2a, 0x3f, 0x8f]),
    (TextureId::RavineGround, [0x7f, 0xb2, 0xe5]),
    (TextureId::RedDirt, [0xd9, 0x36, 0x36]),
    (TextureId::MossRock, [0xa3, 0xe6, 0x35]),
    (TextureId::ForestFloor, [0x1b, 0x7a, 0x43]),
    (TextureId::PathDirt, [0xf4, 0xea, 0xd0]),
];

/// The tint the ramp of the legend starts and ends at, as the terrain's range holds it.
const TINT_RAMP: (f32, f32) = (0.25, 1.2);
/// How bright a tint of 1 is drawn, so that the lightest tint still shows.
const TINT_SCALE: f32 = 0.8;

fn layer_colour(layer: u8) -> Rgb {
    LAYER_COLOURS
        .iter()
        .find(|(texture, _)| texture.layer() == u32::from(layer))
        .unwrap_or_else(|| panic!("layer {layer} is not a ground texture"))
        .1
}

/// The terrain's vertices by sample, row by row from the north-west corner.
fn vertex_grid(meshes: &LevelMeshes) -> Vec<Vertex> {
    let mut grid = vec![None; COLUMNS * ROWS];
    for chunk in &meshes.chunks {
        for vertex in &chunk.terrain.vertices {
            let (ix, iz) = (vertex.position[0] as usize, vertex.position[2] as usize);
            grid[iz * COLUMNS + ix] = Some(*vertex);
        }
    }
    grid.into_iter()
        .map(|vertex| vertex.expect("every sample of the terrain has a vertex"))
        .collect()
}

struct Picture {
    rgba: Vec<u8>,
}

impl Picture {
    fn new() -> Picture {
        Picture {
            rgba: vec![24; WIDTH * HEIGHT * 4],
        }
    }

    fn set(&mut self, x: i32, y: i32, colour: Rgb) {
        if (0..WIDTH as i32).contains(&x) && (0..HEIGHT as i32).contains(&y) {
            let at = (y as usize * WIDTH + x as usize) * 4;
            self.rgba[at..at + 3].copy_from_slice(&colour);
            self.rgba[at + 3] = 255;
        }
    }

    fn get(&self, x: usize, y: usize) -> Rgb {
        let at = (y * WIDTH + x) * 4;
        [self.rgba[at], self.rgba[at + 1], self.rgba[at + 2]]
    }

    /// The pixel that holds a point of the level, in metres.
    fn pixel_of(x: f32, z: f32) -> (i32, i32) {
        (
            (x * PX as f32) as i32,
            (z * PX as f32) as i32 + STRIP as i32,
        )
    }

    /// Paints the map: each pixel takes the colour of the vertex nearest to it.
    fn map(&mut self, grid: &[Vertex], colour: impl Fn(&Vertex) -> Rgb) {
        for y in 0..CELLS_Z * PX {
            for x in 0..WIDTH {
                let (mx, mz) = ((x as f32 + 0.5) / PX as f32, (y as f32 + 0.5) / PX as f32);
                let (ix, iz) = (mx.round() as usize, mz.round() as usize);
                self.set(
                    x as i32,
                    (y + STRIP) as i32,
                    colour(&grid[iz.min(ROWS - 1) * COLUMNS + ix.min(COLUMNS - 1)]),
                );
            }
        }
    }

    /// The path's centreline, dotted, so that the picture can be read against `world-map.png`.
    fn centreline(&mut self, world: &World) {
        for s in 0..=660 {
            if s % 3 == 0 {
                let at = world.path.at(s as f32 * 0.5).position;
                let (x, y) = Picture::pixel_of(at.x, at.y);
                self.set(x, y, [0, 0, 0]);
            }
        }
    }

    /// A filled rectangle, for the legend and the trunks.
    fn fill(&mut self, x: i32, y: i32, width: i32, height: i32, colour: Rgb) {
        for dy in 0..height {
            for dx in 0..width {
                self.set(x + dx, y + dy, colour);
            }
        }
    }

    /// The legend of the two pictures of textures: a swatch of each colour, in layer order.
    fn texture_legend(&mut self) {
        for (k, (_, colour)) in LAYER_COLOURS.iter().enumerate() {
            self.fill(6 + k as i32 * 14, 3, 10, 10, *colour);
        }
    }
}

/// The hill shading of the world map: a light from the north-west, never fully dark.
fn hill_shade(vertex: &Vertex) -> f32 {
    let light = Vec3::new(-0.5, 0.7, -0.5).normalize();
    0.45 + 0.55 * vertex.normal().dot(light).max(0.0)
}

fn shaded(colour: [f32; 3], vertex: &Vertex) -> Rgb {
    let shade = hill_shade(vertex);
    colour.map(|c| (c * shade).clamp(0.0, 255.0) as u8)
}

fn as_floats(colour: Rgb) -> [f32; 3] {
    colour.map(f32::from)
}

/// Each vertex in the colour of its heaviest texture.
fn layers_picture(grid: &[Vertex], world: &World) -> Picture {
    let mut picture = Picture::new();
    picture.map(grid, |v| shaded(as_floats(layer_colour(v.layers[0])), v));
    picture.centreline(world);
    picture.texture_legend();
    picture
}

/// Each vertex in the mix of the colours of its textures, by weight.
fn blend_picture(grid: &[Vertex], world: &World) -> Picture {
    let mut picture = Picture::new();
    picture.map(grid, |v| {
        let mut mix = [0.0f32; 3];
        for slot in 0..3 {
            let share = f32::from(v.weights[slot]) / 255.0;
            let colour = as_floats(layer_colour(v.layers[slot]));
            for (m, c) in mix.iter_mut().zip(colour) {
                *m += share * c;
            }
        }
        shaded(mix, v)
    });
    picture.centreline(world);
    picture.texture_legend();
    picture
}

/// Each vertex as bright as its tint, in its colour, with the giant trunks in black.
fn tint_picture(grid: &[Vertex], world: &World) -> Picture {
    let mut picture = Picture::new();
    picture.map(grid, |v| {
        v.tint
            .map(|t| (t * TINT_SCALE * 255.0).clamp(0.0, 255.0) as u8)
    });
    picture.centreline(world);
    for giant in &world.scatter.giants {
        let (x, y) = Picture::pixel_of(giant.position.x, giant.position.z);
        picture.fill(x - 1, y - 1, 3, 3, [0, 0, 0]);
    }
    // The legend: the range of the tint as a ramp of grey, with a white tick at 1.
    for k in 0..96 {
        let tint = TINT_RAMP.0 + (TINT_RAMP.1 - TINT_RAMP.0) * k as f32 / 95.0;
        let grey = (tint * TINT_SCALE * 255.0).clamp(0.0, 255.0) as u8;
        picture.fill(6 + k, 3, 1, 9, [grey; 3]);
    }
    let one = ((1.0 - TINT_RAMP.0) / (TINT_RAMP.1 - TINT_RAMP.0) * 95.0) as i32;
    picture.fill(6 + one, 12, 1, 3, [255, 255, 255]);
    picture
}

fn write(picture: &Picture, name: &str) {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/shots");
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join(name);
    write_png(&file, WIDTH as u32, HEIGHT as u32, &picture.rgba).unwrap();
    assert!(
        std::fs::metadata(&file).unwrap().len() > 10_000,
        "{name} is a real picture, not a blank one"
    );
}

#[test]
fn the_terrain_is_drawn_from_above_to_target_shots() {
    let world = World::build(1);
    let meshes = LevelMeshes::build(&world);
    let grid = vertex_grid(&meshes);

    let layers = layers_picture(&grid, &world);
    // Every ground texture is the heaviest somewhere on the map itself.
    for (texture, _) in LAYER_COLOURS {
        let found = grid
            .iter()
            .any(|v| u32::from(v.layers[0]) == texture.layer());
        assert!(found, "{} is nowhere the heaviest texture", texture.name());
    }
    // The legend's swatches are the colours of the map.
    for (k, (_, colour)) in LAYER_COLOURS.iter().enumerate() {
        assert_eq!(layers.get(6 + k * 14 + 4, 3 + 4), *colour);
    }
    write(&layers, "terrain-layers.png");
    write(&blend_picture(&grid, &world), "terrain-blend.png");

    let tint = tint_picture(&grid, &world);
    let lightest = grid.iter().map(|v| v.tint[0]).fold(f32::MIN, f32::max);
    let darkest = grid.iter().map(|v| v.tint[0]).fold(f32::MAX, f32::min);
    assert!(
        lightest - darkest > 0.3,
        "the tint varies over the level: {darkest} to {lightest}"
    );
    write(&tint, "terrain-tint.png");
}
