//! Draws the trees, rocks and props of the level into `target/shots/` from the meshes the game will
//! draw, so that their shapes, textures and tints can be looked at before the renderer exists. A
//! small software rasteriser does it: orthographic, z-buffered, alpha-tested and drawn at twice the
//! size, each triangle coloured by its real textures times its baked tint times one light from the
//! camera's upper left; what lies under the ground is left out. `meshes-props.png` has a cell for
//! each prop in a three-quarter view (a yellow bar is one metre or less, as the legend says) and
//! the gate whole, from the front and in three-quarter view; `meshes-trees.png` has a trunk, a
//! weeping tree, a giant and a rock at one scale beside a 1.7 m bar, and close-ups below;
//! `meshes-items.png` has the six items lying where `ItemShape::model` puts them, in three-quarter
//! view and from above, the two weapons leaning on the foot of a bank, and the cap, the boots and the
//! herb from the front; `meshes-mannequin.png` has the grey mannequin bare from the front, the side
//! and the back, dressed with each weapon, then each piece of gear alone and the fist close up, on
//! dark ground; `meshes-stranger.png` has the stranger on his rock from four sides, his face close
//! up and his head turned; `meshes-husk.png` and `meshes-warden.png` have the two walkers through
//! their acts, their walk and the Warden's sweep, against the grey of the forest's fog, then their
//! heads close up, at one scale the walkers beside a person, and rows of a walker bringing its
//! weapon up. The legends are in
//! `docs/technical/meshes.md`. No GPU is needed.

use std::path::Path;

use glam::{Vec2, Vec3};
use kf5::art::creatures::{Act, Jolt, Rig};
use kf5::art::humanoid::{Gear, Humanoid};
use kf5::art::items::{ItemShape, WeaponKind, item_mesh, weapon_mesh};
use kf5::art::mesh::{Materials, Mesh, Vertex};
use kf5::art::stranger::{Gaze, Stranger};
use kf5::art::textures::{Texture, TextureId, generate_all};
use kf5::art::walkers::{HUSK_CYCLE, WARDEN_CYCLE, Walk, Walker, WalkerKind};
use kf5::headless::write_png;
use kf5::world::World;
use kf5::world::objects::{Object, ObjectKind, Objects};
use kf5::world::props::PropKind;

/// Samples per pixel along each axis: the picture is drawn this much bigger and averaged down.
const SS: usize = 2;
const BACKGROUND: [u8; 3] = [34, 40, 46];
const BAR: [u8; 3] = [255, 214, 64];
/// Where the camera sits, in the object's own frame (its front is -z): 35 degrees to the right of
/// the front and 22 degrees up, or straight in front and 8 degrees up.
const THREE_QUARTER: Vec3 = Vec3::new(0.5318, 0.3746, -0.7595);
const FRONT: Vec3 = Vec3::new(0.0, 0.1392, -0.9903);

struct Camera {
    right: Vec3,
    up: Vec3,
    ahead: Vec3,
    /// Samples per metre, and where the origin lands, in samples.
    scale: f32,
    origin: Vec2,
}

impl Camera {
    /// A camera at `to_camera` from the origin, looking at it, `scale` samples per metre, the
    /// origin landing at `origin`.
    fn new(to_camera: Vec3, scale: f32, origin: Vec2) -> Camera {
        let ahead = (-to_camera).normalize();
        let right = ahead.cross(Vec3::Y).normalize();
        Camera {
            right,
            up: right.cross(ahead),
            ahead,
            scale,
            origin,
        }
    }

    /// The sample of a point and its depth (greater is farther).
    fn project(&self, p: Vec3) -> (f32, f32, f32) {
        (
            self.origin.x + self.scale * p.dot(self.right),
            self.origin.y - self.scale * p.dot(self.up),
            p.dot(self.ahead),
        )
    }

    /// A camera whose picture holds the `meshes` between heights `heights` in `size` pixels, with
    /// a margin of a tenth each side, centred. A triangle that crosses a height counts up to there.
    fn fit(to_camera: Vec3, meshes: &[&Mesh], size: (usize, usize), heights: (f32, f32)) -> Camera {
        let probe = Camera::new(to_camera, 1.0, Vec2::ZERO);
        let (mut low, mut high) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
        let mut take = |p: Vec3| {
            let spot = Vec2::new(p.dot(probe.right), p.dot(probe.up));
            low = low.min(spot);
            high = high.max(spot);
        };
        for mesh in meshes {
            for t in mesh.indices.as_chunks::<3>().0 {
                let p = t.map(|k| mesh.vertices[k as usize].position());
                for k in 0..3 {
                    let (a, b) = (p[k], p[(k + 1) % 3]);
                    if (heights.0..=heights.1).contains(&a.y) {
                        take(a);
                    }
                    for plane in [heights.0, heights.1] {
                        if (a.y - plane) * (b.y - plane) < 0.0 {
                            take(a.lerp(b, (plane - a.y) / (b.y - a.y)));
                        }
                    }
                }
            }
        }
        let span = high - low;
        let samples = Vec2::new((size.0 * SS) as f32, (size.1 * SS) as f32);
        let scale = (0.8 * samples.x / span.x).min(0.8 * samples.y / span.y);
        let middle = 0.5 * (low + high);
        Camera::new(
            to_camera,
            scale,
            0.5 * samples - Vec2::new(middle.x, -middle.y) * scale,
        )
    }
}

/// A picture of `width` x `height` pixels drawn at `SS` times the size, with its depth.
struct Raster {
    width: usize,
    height: usize,
    colour: Vec<[u8; 3]>,
    depth: Vec<f32>,
}

impl Raster {
    fn new(width: usize, height: usize) -> Raster {
        let samples = width * height * SS * SS;
        Raster {
            width: width * SS,
            height: height * SS,
            colour: vec![BACKGROUND; samples],
            depth: vec![f32::MAX; samples],
        }
    }

    /// The picture at its own size, rows from the top: each pixel is the mean of its samples.
    fn resolve(&self) -> Vec<u8> {
        let (width, height) = (self.width / SS, self.height / SS);
        let mut rgba = Vec::with_capacity(width * height * 4);
        for y in 0..height {
            for x in 0..width {
                let mut sum = [0u32; 3];
                for (dy, dx) in (0..SS).flat_map(|dy| (0..SS).map(move |dx| (dy, dx))) {
                    let sample = self.colour[(y * SS + dy) * self.width + x * SS + dx];
                    for (s, c) in sum.iter_mut().zip(sample) {
                        *s += u32::from(c);
                    }
                }
                let n = (SS * SS) as u32;
                rgba.extend(sum.map(|s| (s / n) as u8));
                rgba.push(255);
            }
        }
        rgba
    }

    fn put(&mut self, x: i32, y: i32, colour: [u8; 3]) {
        if (0..self.width as i32).contains(&x) && (0..self.height as i32).contains(&y) {
            self.colour[y as usize * self.width + x as usize] = colour;
        }
    }

    /// A vertical bar `metres` tall standing at `foot`, with a cap on its top.
    fn bar(&mut self, camera: &Camera, foot: Vec3, metres: f32) {
        let (x, y, _) = camera.project(foot);
        let (_, top, _) = camera.project(foot + Vec3::Y * metres);
        let wide = SS as i32;
        for row in top as i32..=y as i32 {
            for dx in -wide..=wide {
                self.put(x as i32 + dx, row, BAR);
            }
        }
        for dx in -6 * wide..=6 * wide {
            self.put(x as i32 + dx, top as i32, BAR);
            self.put(x as i32 + dx, top as i32 - 1, BAR);
        }
    }

    /// A horizontal bar of `length` samples from the sample `(x, y)`, with a tick at each end: the
    /// bar of a view from above, where a vertical one would shrink to a stub.
    fn flat_bar(&mut self, x: f32, y: f32, length: f32) {
        let (x, y, length) = (x as i32, y as i32, length as i32);
        let wide = SS as i32;
        for dx in 0..=length {
            for dy in -wide..=wide {
                self.put(x + dx, y + dy, BAR);
            }
        }
        for dy in -6 * wide..=6 * wide {
            for end in [x, x + length] {
                self.put(end, y + dy, BAR);
                self.put(end - 1, y + dy, BAR);
            }
        }
    }

    /// Draws the triangles of `mesh` that face the camera, with the light of the module's text, and
    /// gives how many samples they cover. A cut-out's texels under half opaque are left out, and
    /// so is everything under the ground.
    fn draw(&mut self, camera: &Camera, mesh: &Mesh, textures: &[Texture]) -> usize {
        let light = (-camera.ahead * 0.55 + camera.up * 0.65 - camera.right * 0.5).normalize();
        let mut covered = 0;
        for t in mesh.indices.as_chunks::<3>().0 {
            let v = t.map(|k| &mesh.vertices[k as usize]);
            let p = v.map(|v| v.position());
            if (p[1] - p[0]).cross(p[2] - p[0]).dot(camera.ahead) >= 0.0 {
                continue;
            }
            let s = p.map(|p| camera.project(p));
            let area =
                (s[1].0 - s[0].0) * (s[2].1 - s[0].1) - (s[2].0 - s[0].0) * (s[1].1 - s[0].1);
            if area.abs() < 1e-6 {
                continue;
            }
            let from =
                |pick: fn(&(f32, f32, f32)) -> f32| s.iter().map(pick).fold(f32::MAX, f32::min);
            let to =
                |pick: fn(&(f32, f32, f32)) -> f32| s.iter().map(pick).fold(f32::MIN, f32::max);
            let (low_x, low_y) = (
                from(|s| s.0).floor().max(0.0) as usize,
                from(|s| s.1).floor().max(0.0) as usize,
            );
            let high_x = (to(|s| s.0).ceil().max(0.0) as usize).min(self.width - 1);
            let high_y = (to(|s| s.1).ceil().max(0.0) as usize).min(self.height - 1);
            let cut_out = TextureId::ALL[usize::from(v[0].layers[0])].is_cutout();
            for y in low_y..=high_y {
                for x in low_x..=high_x {
                    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                    let edge = |a: usize, b: usize| {
                        (s[b].0 - s[a].0) * (py - s[a].1) - (px - s[a].0) * (s[b].1 - s[a].1)
                    };
                    let w = [edge(1, 2) / area, edge(2, 0) / area, edge(0, 1) / area];
                    if w.iter().any(|&w| w < 0.0) {
                        continue;
                    }
                    let mix = |f: &dyn Fn(usize) -> f32| w[0] * f(0) + w[1] * f(1) + w[2] * f(2);
                    let depth = mix(&|k| s[k].2);
                    if depth >= self.depth[y * self.width + x] || mix(&|k| p[k].y) < -0.02 {
                        continue;
                    }
                    let uv = Vec2::new(mix(&|k| v[k].uv[0]), mix(&|k| v[k].uv[1]));
                    let mut colour = [0.0f32; 3];
                    let mut visible = true;
                    for slot in 0..4 {
                        let weight = mix(&|k| f32::from(v[k].weights[slot])) / 255.0;
                        if weight <= 0.0 {
                            continue;
                        }
                        let found = texel(&textures[usize::from(v[0].layers[slot])], uv);
                        if slot == 0 && cut_out && found[3] < 128 {
                            visible = false;
                            break;
                        }
                        for (c, t) in colour.iter_mut().zip(found) {
                            *c += weight * f32::from(t);
                        }
                    }
                    if !visible {
                        continue;
                    }
                    let tint = [0, 1, 2].map(|c| mix(&|k| v[k].tint[c]));
                    let normal = Vec3::new(
                        mix(&|k| v[k].normal[0]),
                        mix(&|k| v[k].normal[1]),
                        mix(&|k| v[k].normal[2]),
                    );
                    let lit = 0.7 + 0.5 * normal.normalize_or_zero().dot(light).max(0.0);
                    self.depth[y * self.width + x] = depth;
                    self.colour[y * self.width + x] =
                        [0, 1, 2].map(|c| (colour[c] * tint[c] * lit).clamp(0.0, 255.0) as u8);
                    covered += 1;
                }
            }
        }
        covered
    }
}

/// The texel of `uv` (in tile units, repeating).
fn texel(texture: &Texture, uv: Vec2) -> [u8; 4] {
    let (u, v) = (uv.x - uv.x.floor(), uv.y - uv.y.floor());
    texture.pixel(
        ((u * texture.width as f32) as u32).min(texture.width - 1),
        ((v * texture.height as f32) as u32).min(texture.height - 1),
    )
}

/// A flat piece of ground at height 0 with the corners `(across, along)` at `-half` and `half`
/// from the origin, along the horizontal directions `u` and `w`, for the objects to stand on.
fn ground(u: Vec3, w: Vec3, half: Vec2) -> Mesh {
    let mut mesh = Mesh::default();
    let at = |a: f32, b: f32| u * (a * half.x) + w * (b * half.y);
    let mut corners = [at(-1.0, -1.0), at(-1.0, 1.0), at(1.0, 1.0), at(1.0, -1.0)];
    if (corners[1] - corners[0]).cross(corners[2] - corners[0]).y < 0.0 {
        corners.swap(1, 3);
    }
    for corner in corners {
        mesh.push_vertex(Vertex::new(
            corner,
            Vec3::Y,
            Vec2::new(corner.x, corner.z) / 8.0,
            Vec3::splat(0.8),
            Materials::single(TextureId::ForestFloor),
        ));
    }
    mesh.push_triangle(0, 1, 2);
    mesh.push_triangle(0, 2, 3);
    mesh
}

/// What an object is made of in its own frame: its meshes moved so that its place is the origin and
/// its front faces -z.
fn in_own_frame(object: &Object) -> [Mesh; 2] {
    [&object.parts.opaque, &object.parts.cutout].map(|mesh| {
        let mut own = mesh.clone();
        own.translate(-object.position);
        own.rotate_yaw(-object.yaw);
        own
    })
}

/// What to draw in a cell and how.
struct Cell<'a> {
    meshes: Vec<&'a Mesh>,
    /// What is drawn and fitted with the meshes but not counted, such as the bank the leaning
    /// weapons rest on: it covers a cell whether or not the meshes are in it.
    scenery: Vec<&'a Mesh>,
    size: (usize, usize),
    /// Only what lies between these heights is fitted to the cell.
    heights: (f32, f32),
    /// The length of the yellow bar in the corner, in metres.
    bar: f32,
    view: Vec3,
}

impl<'a> Cell<'a> {
    /// A cell that fits the whole of `meshes`.
    fn whole(meshes: Vec<&'a Mesh>, size: (usize, usize), bar: f32, view: Vec3) -> Cell<'a> {
        Cell {
            meshes,
            scenery: Vec::new(),
            size,
            heights: (0.0, 100.0),
            bar,
            view,
        }
    }

    /// The cell's picture and how many samples the meshes cover (the scenery's are not counted).
    fn draw(&self, textures: &[Texture]) -> (Vec<u8>, usize) {
        let everything: Vec<&Mesh> = self.scenery.iter().chain(&self.meshes).copied().collect();
        let camera = Camera::fit(self.view, &everything, self.size, self.heights);
        let mut raster = Raster::new(self.size.0, self.size.1);
        // The ground is wide enough to fill the cell, whichever way it is turned.
        let reach = (self.size.0.max(self.size.1) * SS) as f32 / camera.scale;
        let (u, w) = (Vec3::X, Vec3::Z);
        raster.draw(&camera, &ground(u, w, Vec2::splat(reach)), textures);
        // The scenery goes first, so that a mesh counts only where it is in front of it.
        for mesh in &self.scenery {
            raster.draw(&camera, mesh, textures);
        }
        let covered = self
            .meshes
            .iter()
            .map(|m| raster.draw(&camera, m, textures))
            .sum();
        // The bar is in the left corner, 4 % of the cell's width in from the edge, whatever the
        // fit made of the origin: standing on the ground when the view sees the vertical at over
        // half its length, and lying along the bottom of the cell when it looks down, where a
        // standing bar is a stub.
        let corner = 0.04 * (self.size.0 * SS) as f32;
        if camera.up.dot(Vec3::Y) > 0.5 {
            let foot = camera.right * ((corner - camera.origin.x) / camera.scale);
            raster.bar(&camera, foot, self.bar);
        } else {
            let bottom = 0.95 * (self.size.1 * SS) as f32;
            raster.flat_bar(corner, bottom, self.bar * camera.scale);
        }
        (raster.resolve(), covered)
    }
}

struct Sheet {
    width: usize,
    height: usize,
    rgba: Vec<u8>,
}

impl Sheet {
    fn new(width: usize, height: usize) -> Sheet {
        let background = [BACKGROUND[0], BACKGROUND[1], BACKGROUND[2], 255];
        Sheet {
            width,
            height,
            rgba: background.repeat(width * height),
        }
    }

    fn put(&mut self, picture: &[u8], size: (usize, usize), at: (usize, usize)) {
        for y in 0..size.1 {
            let from = y * size.0 * 4;
            let to = ((at.1 + y) * self.width + at.0) * 4;
            self.rgba[to..to + size.0 * 4].copy_from_slice(&picture[from..from + size.0 * 4]);
        }
    }

    fn write(&self, name: &str) {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/shots");
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join(name);
        write_png(&file, self.width as u32, self.height as u32, &self.rgba).unwrap();
        assert!(
            std::fs::metadata(&file).unwrap().len() > 20_000,
            "{name} is a real picture"
        );
    }
}

/// The first object of `kind`, or the one in the middle of the kind by height when `typical`.
fn pick(objects: &Objects, kind: ObjectKind, typical: bool) -> &Object {
    let mut all: Vec<&Object> = objects.items.iter().filter(|o| o.kind == kind).collect();
    assert!(!all.is_empty(), "the level has a {kind:?}");
    if typical {
        all.sort_by(|a, b| a.bounds().max.y.total_cmp(&b.bounds().max.y));
        all[all.len() / 2]
    } else {
        all[0]
    }
}

#[test]
fn the_props_are_drawn_one_to_a_cell_to_target_shots() {
    const CELL: usize = 320;
    let textures = generate_all();
    let world = World::build(1);
    let objects = Objects::build(&world, 4);
    let prop = |kind| in_own_frame(pick(&objects, ObjectKind::Prop(kind), false));

    // The gate whole: its pieces and its slab, in the gate's own frame.
    let lintel = pick(&objects, ObjectKind::Prop(PropKind::GateLintel), false);
    let mut gate: Vec<Mesh> = Vec::new();
    for kind in [
        PropKind::GatePillar,
        PropKind::GateWing,
        PropKind::GateLintel,
    ] {
        for object in objects
            .items
            .iter()
            .filter(|o| o.kind == ObjectKind::Prop(kind))
        {
            for mut mesh in [object.parts.opaque.clone(), object.parts.cutout.clone()] {
                mesh.translate(-lintel.position);
                mesh.rotate_yaw(-lintel.yaw);
                gate.push(mesh);
            }
        }
    }
    gate.push(objects.slab.mesh.clone());

    // The cells, row by row: the prop, how long its bar is, and the view.
    let singles = [
        (PropKind::RavineDoorway, 1.0),
        (PropKind::Torch, 1.0),
        (PropKind::StrangerRock, 1.0),
        (PropKind::Campfire, 0.5),
        (PropKind::Waystone, 1.0),
        (PropKind::StandingStone, 1.0),
        (PropKind::Body, 0.5),
        (PropKind::GatePillar, 1.0),
        (PropKind::GateWing, 1.0),
        (PropKind::GateLintel, 1.0),
    ];
    let mut sheet = Sheet::new(4 * CELL, 4 * CELL);
    let mut drawn: Vec<(String, usize)> = Vec::new();
    let mut place = |name: String, cell: Cell, at: (usize, usize)| {
        let (picture, covered) = cell.draw(&textures);
        sheet.put(&picture, cell.size, (at.0 * CELL, at.1 * CELL));
        drawn.push((name, covered));
    };
    for (k, (kind, bar)) in singles.into_iter().enumerate() {
        let meshes = prop(kind);
        let cell = Cell {
            meshes: vec![&meshes[0], &meshes[1]],
            scenery: Vec::new(),
            size: (CELL, CELL),
            heights: (0.0, 100.0),
            bar,
            view: THREE_QUARTER,
        };
        place(format!("{kind:?}"), cell, (k % 4, k / 4));
    }
    let square = (CELL, CELL);
    let slab = Cell::whole(vec![&objects.slab.mesh], square, 1.0, THREE_QUARTER);
    place("GateSlab".into(), slab, (2, 2));
    let doorway = prop(PropKind::RavineDoorway);
    let front = Cell::whole(vec![&doorway[0]], square, 1.0, FRONT);
    place("the doorway from the front".into(), front, (3, 2));
    let whole: Vec<&Mesh> = gate.iter().collect();
    let wide = (2 * CELL, CELL);
    let from_front = Cell::whole(whole.clone(), wide, 1.0, FRONT);
    place("the gate from the front".into(), from_front, (0, 3));
    let turned = Cell::whole(whole, wide, 1.0, THREE_QUARTER);
    place("the gate in three-quarter view".into(), turned, (2, 3));
    for (name, covered) in &drawn {
        assert!(*covered > 1500, "{name} covers only {covered} samples");
    }
    sheet.write("meshes-props.png");
}

#[test]
fn the_trees_and_a_rock_are_drawn_at_one_scale_and_close_up_to_target_shots() {
    const SCALE: f32 = 12.0;
    let textures = generate_all();
    let world = World::build(1);
    let objects = Objects::build(&world, 4);
    let giant = in_own_frame(pick(&objects, ObjectKind::Giant, true));
    let trunk = in_own_frame(pick(&objects, ObjectKind::Trunk, true));
    let weeping = in_own_frame(pick(
        &objects,
        ObjectKind::Prop(PropKind::WeepingTree),
        false,
    ));
    let rock = in_own_frame(pick(&objects, ObjectKind::Rock, true));

    // The row at one scale: each object moved along the picture's horizontal, then a 1.7 m bar.
    let (width, row, small) = (1280, 512, 256);
    let samples = SCALE * SS as f32;
    let camera = Camera::new(
        THREE_QUARTER,
        samples,
        Vec2::new(
            width as f32 * 0.5 * SS as f32,
            (row - 28) as f32 * SS as f32,
        ),
    );
    let along = camera.right;
    let mut raster = Raster::new(width, row);
    let depth = Vec3::new(camera.ahead.x, 0.0, camera.ahead.z).normalize();
    raster.draw(
        &camera,
        &ground(along, depth, Vec2::new(60.0, 8.0)),
        &textures,
    );
    let places = [
        (&giant, -34.0),
        (&weeping, -12.0),
        (&trunk, 8.0),
        (&rock, 24.0),
    ];
    let mut covered = Vec::new();
    for (meshes, x) in places {
        let mut moved = [meshes[0].clone(), meshes[1].clone()];
        for mesh in &mut moved {
            mesh.translate(along * x);
        }
        covered.push(
            moved
                .iter()
                .map(|m| raster.draw(&camera, m, &textures))
                .sum::<usize>(),
        );
    }
    raster.bar(&camera, along * 30.0, 1.7);
    assert!(covered.iter().all(|&c| c > 600), "{covered:?}");
    let mut sheet = Sheet::new(width, row + small);
    sheet.put(&raster.resolve(), (width, row), (0, 0));

    // The close-ups: the foot and the crown of a trunk, the foot of a giant, the weeping tree whole
    // and a rock, each with a bar of a metre or the 1.7 m of a person.
    let top = |meshes: &[Mesh; 2]| {
        meshes[0]
            .bounds()
            .unwrap()
            .max
            .y
            .max(meshes[1].bounds().unwrap().max.y)
    };
    let views: [(&[Mesh; 2], (f32, f32), f32); 5] = [
        (&trunk, (0.0, 5.0), 1.7),
        (&trunk, (top(&trunk) - 4.5, 100.0), 1.0),
        (&giant, (0.0, 10.0), 1.7),
        (&weeping, (0.0, 100.0), 1.7),
        (&rock, (0.0, 100.0), 1.0),
    ];
    for (k, (meshes, heights, bar)) in views.into_iter().enumerate() {
        let cell = Cell {
            meshes: vec![&meshes[0], &meshes[1]],
            scenery: Vec::new(),
            size: (small, small),
            heights,
            bar,
            view: THREE_QUARTER,
        };
        let (picture, covered) = cell.draw(&textures);
        assert!(covered > 600, "close-up {k} covers only {covered} samples");
        sheet.put(&picture, (small, small), (k * small, row));
    }
    sheet.write("meshes-trees.png");
}

/// A mesh with each vertex moved by `matrix`, a turn and a move: its normals are turned.
fn moved(mesh: &Mesh, matrix: glam::Mat4) -> Mesh {
    let mut out = mesh.clone();
    for v in &mut out.vertices {
        v.position = matrix.transform_point3(v.position()).to_array();
        v.normal = matrix.transform_vector3(v.normal()).normalize().to_array();
    }
    out
}

/// A rig's parts in a pose, as meshes in the creature's frame.
fn posed(rig: &Rig, act: Act, progress: f32, time: f32) -> Vec<Mesh> {
    let pose = rig.pose(act, progress, time);
    rig.parts
        .iter()
        .zip(&pose)
        .map(|(part, matrix)| moved(&part.mesh, *matrix))
        .collect()
}

/// `meshes` seen from `view` at `scale` samples per metre with `focus` at the middle of a picture
/// of `size`, on a bit of ground when `ground` is set, with a bar of `bar` metres (none for 0), and
/// how many samples the meshes cover.
fn draw_view(
    textures: &[Texture],
    meshes: &[Mesh],
    view: Vec3,
    scale: f32,
    focus: Vec3,
    size: (usize, usize),
    (ground, bar): (bool, f32),
) -> (Vec<u8>, usize) {
    let floor = ground.then(|| {
        let reach = (size.0.max(size.1) * SS) as f32 / scale + focus.length();
        self::ground(Vec3::X, Vec3::Z, Vec2::splat(reach))
    });
    draw_on(
        textures,
        meshes,
        view,
        scale,
        focus,
        size,
        (floor.as_ref(), bar),
    )
}

/// What `draw_view` draws, on the `floor` the caller made when there is one: the floor goes first,
/// like a `Cell`'s scenery, so what it covers is not counted.
fn draw_on(
    textures: &[Texture],
    meshes: &[Mesh],
    view: Vec3,
    scale: f32,
    focus: Vec3,
    size: (usize, usize),
    (floor, bar): (Option<&Mesh>, f32),
) -> (Vec<u8>, usize) {
    let probe = Camera::new(view, scale, Vec2::ZERO);
    let samples = Vec2::new((size.0 * SS) as f32, (size.1 * SS) as f32);
    let spot = Vec2::new(focus.dot(probe.right), focus.dot(probe.up));
    let camera = Camera::new(
        view,
        scale,
        0.5 * samples - Vec2::new(spot.x, -spot.y) * scale,
    );
    let mut raster = Raster::new(size.0, size.1);
    if let Some(floor) = floor {
        raster.draw(&camera, floor, textures);
    }
    let covered = meshes
        .iter()
        .map(|m| raster.draw(&camera, m, textures))
        .sum();
    if bar > 0.0 {
        let foot = camera.right * (-0.46 * samples.x / scale) + Vec3::Y * 0.0;
        raster.bar(&camera, foot, bar);
    }
    (raster.resolve(), covered)
}

/// How steeply the foot of the ravine's bank rises where the hatchet leans on it, in radians
/// (35.4 degrees: `world::objects` holds the hatchet to the real terrain there).
const BANK_SLOPE: f32 = 35.4 * std::f32::consts::PI / 180.0;

/// A bit of the foot of a bank for a leaning weapon to lean on: it rises at `BANK_SLOPE` toward +z
/// (the walker's side, which looks toward +z, faces -z and up) from the ground at `z` to a height of
/// `high`, `wide` across.
fn bank(z: f32, wide: f32, high: f32) -> Mesh {
    let (sin, cos) = BANK_SLOPE.sin_cos();
    let mut mesh = Mesh::default();
    for (x, y) in [(wide, 0.0), (-wide, 0.0), (-wide, high), (wide, high)] {
        mesh.push_vertex(Vertex::new(
            Vec3::new(x * 0.5, y, z + y * cos / sin),
            Vec3::new(0.0, cos, -sin),
            Vec2::new(x, -y / sin) / 0.8,
            Vec3::splat(0.8),
            Materials::single(TextureId::RavineCliffRock),
        ));
    }
    mesh.push_triangle(0, 1, 2);
    mesh.push_triangle(0, 2, 3);
    mesh
}

/// The bank that `mesh`, a weapon leaning toward +z, rests on: it starts on the ground just where
/// the bank touches the weapon's deepest point and rises a little above the weapon's top.
fn bank_for(mesh: &Mesh, wide: f32) -> Mesh {
    let (sin, cos) = BANK_SLOPE.sin_cos();
    let points = || mesh.vertices.iter().map(|v| v.position());
    let start = points()
        .map(|p| p.z - p.y * cos / sin)
        .fold(f32::MIN, f32::max);
    let top = points().map(|p| p.y).fold(f32::MIN, f32::max);
    bank(start, wide, top + 0.08)
}

#[test]
fn the_items_are_drawn_lying_and_leaning_to_target_shots() {
    const CELL: usize = 320;
    let textures = generate_all();
    let mut sheet = Sheet::new(6 * CELL, 3 * CELL);
    let mut drawn: Vec<(String, usize)> = Vec::new();
    // The item and the scenery it is drawn against (counted: the item alone), the scale bar's
    // length in metres, the view and the cell.
    let mut place = |name: String,
                     meshes: Vec<&Mesh>,
                     scenery: Vec<&Mesh>,
                     bar: f32,
                     view: Vec3,
                     at: (usize, usize)| {
        let cell = Cell {
            scenery,
            ..Cell::whole(meshes, (CELL, CELL), bar, view)
        };
        let (picture, covered) = cell.draw(&textures);
        sheet.put(&picture, cell.size, (at.0 * CELL, at.1 * CELL));
        drawn.push((name, covered));
    };

    // Each item lying where `model` puts it at the origin with a yaw of 0, its top or its front
    // toward -z: seen in three-quarter view, then from above (the bar lying on the ground), with a
    // bar a tenth to half a metre long.
    let above = Vec3::new(0.12, 0.96, -0.24);
    let bars = [0.25, 0.5, 0.1, 0.25, 0.1, 0.1];
    let lying: Vec<Mesh> = ItemShape::ALL
        .map(|shape| moved(&item_mesh(shape), shape.model(Vec3::ZERO, 0.0, false)))
        .into();
    for (k, shape) in ItemShape::ALL.into_iter().enumerate() {
        place(
            format!("{shape:?} lying"),
            vec![&lying[k]],
            Vec::new(),
            bars[k],
            THREE_QUARTER,
            (k, 0),
        );
        place(
            format!("{shape:?} from above"),
            vec![&lying[k]],
            Vec::new(),
            bars[k],
            above,
            (k, 1),
        );
    }

    // The weapons leaning on the foot of a bank, their tops toward +z (yaw half a turn) and the
    // walker's side toward -z: the hatchet in three-quarter view and from the side, where the bank's
    // slope is seen in profile, the maul in three-quarter view; then the cap, the boots and the herb
    // from the front, at the height of the ground.
    let lean = |shape: ItemShape| {
        moved(
            &item_mesh(shape),
            shape.model(Vec3::ZERO, std::f32::consts::PI, true),
        )
    };
    let (hatchet, maul) = (lean(ItemShape::Hatchet), lean(ItemShape::Maul));
    let hatchet_bank = bank_for(&hatchet, 0.7);
    let maul_bank = bank_for(&maul, 1.2);
    let side = Vec3::new(-1.0, 0.12, 0.0);
    place(
        "Hatchet leaning".into(),
        vec![&hatchet],
        vec![&hatchet_bank],
        0.25,
        THREE_QUARTER,
        (0, 2),
    );
    place(
        "Hatchet leaning from the side".into(),
        vec![&hatchet],
        vec![&hatchet_bank],
        0.25,
        side,
        (1, 2),
    );
    place(
        "Maul leaning".into(),
        vec![&maul],
        vec![&maul_bank],
        0.5,
        THREE_QUARTER,
        (2, 2),
    );
    for (k, shape) in [
        ItemShape::HideCap,
        ItemShape::WrappedBoots,
        ItemShape::HealingHerb,
    ]
    .into_iter()
    .enumerate()
    {
        let index = ItemShape::ALL.iter().position(|&s| s == shape).unwrap();
        place(
            format!("{shape:?} from the front"),
            vec![&lying[index]],
            Vec::new(),
            0.1,
            FRONT,
            (3 + k, 2),
        );
    }
    for (name, covered) in &drawn {
        assert!(*covered > 6000, "{name} covers only {covered} samples");
    }
    sheet.write("meshes-items.png");
}

#[test]
fn the_mawworm_and_the_weapons_are_drawn_to_target_shots() {
    const CELL: usize = 300;
    let textures = generate_all();
    let rig = Rig::mawworm();
    let mut sheet = Sheet::new(6 * CELL, 3 * CELL + 60);
    let mut drawn: Vec<(String, usize)> = Vec::new();

    // The worm asleep, idle, winding up, mid-strike, recovering and dying, at one scale, in
    // three-quarter view and then from the side; the burrow is the origin and it faces -z.
    let poses = [
        ("asleep", Act::Sleep, 0.0),
        ("idle", Act::Idle, 0.0),
        ("windup", Act::Windup, 0.9),
        ("strike", Act::Strike, 0.55),
        ("recover", Act::Recover, 0.3),
        ("die", Act::Die, 0.5),
    ];
    let side = Vec3::new(1.0, 0.12, 0.0);
    for (row, view) in [(0, THREE_QUARTER), (1, side)] {
        for (k, (name, act, progress)) in poses.into_iter().enumerate() {
            let meshes = posed(&rig, act, progress, 1.0);
            let focus = Vec3::new(0.0, 1.2, -0.6);
            let (picture, covered) = draw_view(
                &textures,
                &meshes,
                view,
                58.0 * SS as f32,
                focus,
                (CELL, CELL),
                (true, 1.7),
            );
            sheet.put(&picture, (CELL, CELL), (k * CELL, row * CELL));
            drawn.push((format!("{name} {row}"), covered));
        }
    }

    // The weapons upright in profile and in three-quarter view, and the head of the worm close up.
    let lift = Vec3::new(0.0, 0.3, 0.0);
    let profile = Vec3::new(0.2, 0.15, 0.95);
    let turned = Vec3::new(0.8, 0.3, 0.6);
    for (k, (kind, view)) in [
        (WeaponKind::Hatchet, profile),
        (WeaponKind::Hatchet, turned),
        (WeaponKind::Maul, profile),
        (WeaponKind::Maul, turned),
    ]
    .into_iter()
    .enumerate()
    {
        let mesh = moved(&weapon_mesh(kind), glam::Mat4::from_translation(lift));
        let focus = lift + Vec3::new(0.05, if kind == WeaponKind::Maul { 0.45 } else { 0.2 }, 0.0);
        let scale = if kind == WeaponKind::Maul {
            190.0
        } else {
            300.0
        };
        let (picture, covered) = draw_view(
            &textures,
            &[mesh],
            view,
            scale * SS as f32,
            focus,
            (CELL, CELL),
            (false, 0.0),
        );
        sheet.put(&picture, (CELL, CELL), (k * CELL, 2 * CELL));
        drawn.push((format!("{kind:?} {k}"), covered));
    }
    let idle = posed(&rig, Act::Idle, 0.0, 1.0);
    // The middle of the maw: 0.5 m above the head's joint, which is 6 segments of 0.46 m up the
    // rest pose, on the last part, carried by the idle pose.
    let mouth = rig.pose(Act::Idle, 0.0, 1.0)[rig.parts.len() - 1].transform_point3(Vec3::new(
        0.0,
        6.0 * 0.46 + 0.5,
        0.0,
    ));
    let (picture, covered) = draw_view(
        &textures,
        &idle,
        Vec3::new(0.25, 0.5, -0.85),
        260.0 * SS as f32 / 2.0,
        mouth,
        (2 * CELL, CELL),
        (false, 0.0),
    );
    sheet.put(&picture, (2 * CELL, CELL), (4 * CELL, 2 * CELL));
    drawn.push(("the maw".into(), covered));
    // The worm asleep, close up: a mound of earth.
    let asleep = posed(&rig, Act::Sleep, 0.0, 0.0);
    let (picture, covered) = draw_view(
        &textures,
        &asleep,
        THREE_QUARTER,
        140.0 * SS as f32,
        Vec3::new(0.0, 0.1, 0.0),
        (CELL, 60),
        (true, 0.0),
    );
    sheet.put(&picture, (CELL, 60), (0, 3 * CELL));
    drawn.push(("the mound".into(), covered));

    for (name, covered) in &drawn {
        assert!(*covered > 800, "{name} covers only {covered} samples");
    }
    sheet.write("meshes-creatures.png");
}

/// The meshes a figure shows wearing `gear`: its parts, then the pieces that are worn.
fn figure(humanoid: &Humanoid, gear: &Gear) -> Vec<Mesh> {
    humanoid
        .parts
        .iter()
        .map(|part| part.mesh.clone())
        .chain(humanoid.worn(gear).map(|piece| piece.mesh.clone()))
        .collect()
}

/// A square of dark ground at height 0, `half` metres to each side of the origin, for a figure to
/// stand on: the forest floor's texture, much darker than the other sheets', so that a grey
/// figure reads against it.
fn dark_ground(half: f32) -> Mesh {
    let mut mesh = ground(Vec3::X, Vec3::Z, Vec2::splat(half));
    for vertex in &mut mesh.vertices {
        vertex.tint = [0.22; 3];
    }
    mesh
}

#[test]
fn the_mannequin_is_drawn_bare_and_dressed_to_target_shots() {
    const CELL: (usize, usize) = (330, 520);
    let textures = generate_all();
    let humanoid = Humanoid::mannequin();
    let mut sheet = Sheet::new(8 * CELL.0, 2 * CELL.1);
    let mut drawn: Vec<(String, usize)> = Vec::new();
    let front = FRONT;
    let side = Vec3::new(1.0, 0.1392, 0.0);
    let back = Vec3::new(0.0, 0.1392, 0.9903);
    // The ground is scenery: it covers every cell, so only the figure's samples are counted. Seen
    // 8 degrees up it runs a long way behind the figure, hence the size.
    let floor = dark_ground(40.0);
    // One cell: what a figure wearing `gear` looks like from `view`, at `pixels` per metre with
    // `focus` in the middle.
    let mut place =
        |name: &str, gear: &Gear, view: Vec3, (pixels, focus): (f32, Vec3), at: (usize, usize)| {
            let (picture, covered) = draw_on(
                &textures,
                &figure(&humanoid, gear),
                view,
                pixels * SS as f32,
                focus,
                CELL,
                (Some(&floor), 0.0),
            );
            sheet.put(&picture, CELL, (at.0 * CELL.0, at.1 * CELL.1));
            drawn.push((name.to_string(), covered));
        };
    let whole = (255.0, Vec3::new(0.0, 0.85, 0.0));
    // The maul's head reaches 0.68 m in front of the figure, past the 0.65 m that half a cell holds
    // at this scale, so the cell is centred a little forward (toward -z, to the picture's right).
    let maul_side = (255.0, Vec3::new(0.0, 0.85, -0.15));
    let wearing = |weapon| Gear {
        weapon: Some(weapon),
        head: Some(ItemShape::HideCap),
        body: Some(ItemShape::PaddedCoat),
        legs: Some(ItemShape::WrappedBoots),
    };
    let (hatchet, maul) = (wearing(ItemShape::Hatchet), wearing(ItemShape::Maul));
    place("bare front", &Gear::NONE, front, whole, (0, 0));
    place("bare side", &Gear::NONE, side, whole, (1, 0));
    place("bare back", &Gear::NONE, back, whole, (2, 0));
    place("hatchet front", &hatchet, front, whole, (3, 0));
    place("hatchet side", &hatchet, side, whole, (4, 0));
    place("maul front", &maul, front, whole, (5, 0));
    place("maul side", &maul, side, maul_side, (6, 0));
    place("dressed back", &hatchet, back, whole, (7, 0));

    let only = |item, slot: fn(&mut Gear, ItemShape)| {
        let mut gear = Gear::NONE;
        slot(&mut gear, item);
        gear
    };
    let cap = only(ItemShape::HideCap, |g, i| g.head = Some(i));
    let coat = only(ItemShape::PaddedCoat, |g, i| g.body = Some(i));
    let boots = only(ItemShape::WrappedBoots, |g, i| g.legs = Some(i));
    let hatchet_alone = only(ItemShape::Hatchet, |g, i| g.weapon = Some(i));
    let maul_alone = only(ItemShape::Maul, |g, i| g.weapon = Some(i));
    place(
        "cap only",
        &cap,
        THREE_QUARTER,
        (800.0, Vec3::new(0.0, 1.62, 0.0)),
        (0, 1),
    );
    place(
        "coat only",
        &coat,
        THREE_QUARTER,
        (330.0, Vec3::new(0.0, 1.05, 0.0)),
        (1, 1),
    );
    place(
        "boots only",
        &boots,
        THREE_QUARTER,
        (420.0, Vec3::new(0.0, 0.3, 0.0)),
        (2, 1),
    );
    place(
        "hatchet only",
        &hatchet_alone,
        front,
        (330.0, Vec3::new(0.2, 1.1, 0.0)),
        (3, 1),
    );
    place(
        "maul only",
        &maul_alone,
        front,
        (255.0, Vec3::new(0.2, 1.0, 0.0)),
        (4, 1),
    );
    let hand = (900.0, Vec3::new(0.24, 0.80, -0.14));
    place(
        "hand with hatchet",
        &hatchet_alone,
        THREE_QUARTER,
        hand,
        (5, 1),
    );
    place("hand with maul", &maul_alone, side, hand, (6, 1));
    place(
        "coat from behind",
        &coat,
        back,
        (330.0, Vec3::new(0.0, 1.05, 0.0)),
        (7, 1),
    );
    for (name, covered) in &drawn {
        assert!(*covered > 2000, "{name} covers only {covered} samples");
    }
    sheet.write("meshes-mannequin.png");
}

#[test]
fn the_stranger_is_drawn_on_his_rock_to_target_shots() {
    const CELL: (usize, usize) = (480, 520);
    let textures = generate_all();
    let world = World::build(1);
    let objects = Objects::build(&world, 4);
    let rock = objects
        .items
        .iter()
        .find(|object| object.kind == ObjectKind::Prop(PropKind::StrangerRock))
        .expect("the level has the stranger's rock");
    let [rock, _] = in_own_frame(rock);
    let mut scenery = dark_ground(40.0);
    scenery.append(&rock);
    let stranger = Stranger::new();
    let seated = |gaze: Gaze| -> Vec<Mesh> {
        let pose = stranger.pose(gaze, 0.0);
        let parts = stranger.parts.iter().zip(&pose);
        parts
            .map(|(part, matrix)| moved(&part.mesh, *matrix))
            .collect()
    };
    let ahead = seated(Gaze::AHEAD);
    let aside = seated(Gaze {
        turn: 1.0,
        tilt: 0.1,
    });
    let down = seated(Gaze {
        turn: -0.6,
        tilt: -0.4,
    });
    let side = Vec3::new(1.0, 0.1392, 0.0);
    let left = Vec3::new(-0.5318, 0.2, -0.7595);
    let whole = (330.0, Vec3::new(0.0, 0.68, -0.5));
    let face = (1050.0, Vec3::new(0.0, 1.27, -0.8));
    let mut sheet = Sheet::new(4 * CELL.0, 2 * CELL.1);
    let cells = [
        ("front", &ahead, FRONT, whole),
        ("three-quarter", &ahead, THREE_QUARTER, whole),
        ("side", &ahead, side, whole),
        ("back", &ahead, Vec3::new(0.3, 0.3, 0.9), whole),
        ("face", &ahead, FRONT, face),
        ("face three-quarter", &ahead, left, face),
        ("looking aside", &aside, FRONT, whole),
        ("looking down", &down, left, whole),
    ];
    for (k, (name, meshes, view, (pixels, focus))) in cells.into_iter().enumerate() {
        let (picture, covered) = draw_on(
            &textures,
            meshes,
            view,
            pixels * SS as f32,
            focus,
            CELL,
            (Some(&scenery), 0.0),
        );
        sheet.put(&picture, CELL, (k % 4 * CELL.0, k / 4 * CELL.1));
        assert!(covered > 20_000, "{name} covers only {covered} samples");
    }
    sheet.write("meshes-stranger.png");
}

/// The forest's fog, which the walkers are seen against.
const FOG: [u8; 3] = [79, 86, 88];

/// What a walker is doing in a cell: the act, how far through it, how far it has walked as a share
/// of its cycle (none when it stands) and whether the attack is the sweep.
type Moment = (Act, f32, Option<f32>, bool);

const UNAWARE: Moment = (Act::Sleep, 0.0, None, false);
const IDLE: Moment = (Act::Idle, 0.0, None, false);
const SIDE: Vec3 = Vec3::new(1.0, 0.12, 0.0);
const BEHIND: Vec3 = Vec3::new(-0.3, 0.2, 0.93);
const ABOVE: Vec3 = Vec3::new(0.0, 0.99, 0.14);
/// How far through `Rise` a walker is in each cell of the rows that show it.
const RISING: [f32; 5] = [0.0, 0.25, 0.5, 0.75, 1.0];

fn walker_meshes(walker: &Walker, (act, progress, walked, sweep): Moment) -> Vec<Mesh> {
    let cycle = match walker.kind {
        WalkerKind::Husk => HUSK_CYCLE,
        WalkerKind::Warden => WARDEN_CYCLE,
    };
    let walk = walked.map_or(Walk::NONE, |share| Walk {
        stride: share * cycle,
        gait: 1.0,
    });
    let pose = walker.pose(act, progress, 1.0, walk, sweep, Jolt::NONE);
    let parts = walker.parts.iter().zip(&pose);
    parts
        .map(|(part, matrix)| moved(&part.mesh, *matrix))
        .collect()
}

/// A cell of a walker sheet: what is drawn, from where, at how many pixels per metre with the
/// height that is at the middle of the picture, and the length of the bar (none for 0).
struct Shot {
    meshes: Vec<Mesh>,
    view: Vec3,
    pixels: f32,
    up: f32,
    bar: f32,
}

/// The shot's meshes standing on dark ground before the fog, the picture centred over the middle
/// of what they cover, and how many samples they cover.
fn in_the_fog(textures: &[Texture], shot: &Shot, size: (usize, usize)) -> (Vec<u8>, usize) {
    let (mut low, mut high) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for v in shot.meshes.iter().flat_map(|m| &m.vertices) {
        if v.position().y >= 0.0 {
            low = low.min(v.position());
            high = high.max(v.position());
        }
    }
    let middle = 0.5 * (low + high);
    let focus = Vec3::new(middle.x, shot.up, middle.z);
    let scale = shot.pixels * SS as f32;
    let probe = Camera::new(shot.view, scale, Vec2::ZERO);
    let samples = Vec2::new((size.0 * SS) as f32, (size.1 * SS) as f32);
    let spot = Vec2::new(focus.dot(probe.right), focus.dot(probe.up));
    let camera = Camera::new(
        shot.view,
        scale,
        0.5 * samples - Vec2::new(spot.x, -spot.y) * scale,
    );
    let mut raster = Raster::new(size.0, size.1);
    raster.colour.fill(FOG);
    raster.draw(&camera, &dark_ground(3.5), textures);
    let covered = shot
        .meshes
        .iter()
        .map(|m| raster.draw(&camera, m, textures))
        .sum();
    if shot.bar > 0.0 {
        let foot = camera.right * ((0.06 * samples.x - camera.origin.x) / scale);
        raster.bar(&camera, foot, shot.bar);
    }
    (raster.resolve(), covered)
}

/// A sheet of five cells of `size` a row, filled in order.
fn walker_sheet(name: &str, size: (usize, usize), shots: &[Shot]) {
    const COLUMNS: usize = 5;
    let textures = generate_all();
    let mut sheet = Sheet::new(COLUMNS * size.0, shots.len().div_ceil(COLUMNS) * size.1);
    for (k, shot) in shots.iter().enumerate() {
        let (picture, covered) = in_the_fog(&textures, shot, size);
        sheet.put(&picture, size, (k % COLUMNS * size.0, k / COLUMNS * size.1));
        assert!(
            covered > 800,
            "{name}, cell {k} covers only {covered} samples"
        );
    }
    sheet.write(name);
}

/// `meshes` moved `x` metres to the side.
fn aside(meshes: Vec<Mesh>, x: f32) -> impl Iterator<Item = Mesh> {
    let along = glam::Mat4::from_translation(Vec3::new(x, 0.0, 0.0));
    meshes.into_iter().map(move |m| moved(&m, along))
}

#[test]
fn the_husk_is_drawn_through_its_acts_to_target_shots() {
    let husk = Walker::husk();
    let at = |moment: Moment, view: Vec3| Shot {
        meshes: walker_meshes(&husk, moment),
        view,
        pixels: 170.0,
        up: 0.95,
        bar: 0.0,
    };
    let step = |share| (Act::Idle, 0.0, Some(share), false);
    let windup = (Act::Windup, 1.0, None, false);
    let impact = (Act::Strike, 1.0, None, false);
    let head = |view: Vec3| Shot {
        pixels: 800.0,
        up: 1.42,
        ..at(UNAWARE, view)
    };
    let mut beside = walker_meshes(&husk, IDLE);
    beside.extend(aside(figure(&Humanoid::mannequin(), &Gear::NONE), -1.0));
    let mut shots = vec![
        at(UNAWARE, THREE_QUARTER),
        at(IDLE, THREE_QUARTER),
        at(step(0.0), THREE_QUARTER),
        at(step(0.31), THREE_QUARTER),
        at(windup, THREE_QUARTER),
        at(impact, THREE_QUARTER),
        at((Act::Recover, 0.75, None, false), THREE_QUARTER),
        at((Act::Flinch, 0.2, None, false), THREE_QUARTER),
        at((Act::Die, 0.4, None, false), THREE_QUARTER),
        at((Act::Die, 0.65, None, false), THREE_QUARTER),
        at(UNAWARE, SIDE),
        at(IDLE, SIDE),
        at(step(0.0), SIDE),
        at(windup, SIDE),
        at(impact, SIDE),
        at(IDLE, FRONT),
        at(IDLE, BEHIND),
        head(FRONT),
        head(THREE_QUARTER),
        Shot {
            meshes: beside,
            bar: 1.7,
            ..at(IDLE, FRONT)
        },
    ];
    for view in [THREE_QUARTER, FRONT] {
        shots.extend(RISING.map(|p| at((Act::Rise, p, None, false), view)));
    }
    walker_sheet("meshes-husk.png", (380, 400), &shots);
}

#[test]
fn the_warden_is_drawn_through_its_acts_to_target_shots() {
    let warden = Walker::warden();
    let at = |moment: Moment, view: Vec3| Shot {
        meshes: walker_meshes(&warden, moment),
        view,
        pixels: 96.0,
        up: 1.55,
        bar: 0.0,
    };
    let step = |share| (Act::Idle, 0.0, Some(share), false);
    let windup = (Act::Windup, 1.0, None, false);
    let impact = (Act::Strike, 1.0, None, false);
    let sweep = |act, progress| (act, progress, None, true);
    let head = |view: Vec3| Shot {
        pixels: 520.0,
        up: 2.1,
        ..at(UNAWARE, view)
    };
    let mut beside = walker_meshes(&warden, UNAWARE);
    beside.extend(aside(walker_meshes(&Walker::husk(), UNAWARE), -1.4));
    beside.extend(aside(figure(&Humanoid::mannequin(), &Gear::NONE), -2.3));
    let mut shots = vec![
        at(UNAWARE, THREE_QUARTER),
        at(IDLE, THREE_QUARTER),
        at(step(0.0), THREE_QUARTER),
        at(step(0.31), THREE_QUARTER),
        at(windup, THREE_QUARTER),
        at(impact, THREE_QUARTER),
        at(sweep(Act::Windup, 1.0), THREE_QUARTER),
        at(sweep(Act::Strike, 0.5), THREE_QUARTER),
        at(sweep(Act::Strike, 1.0), THREE_QUARTER),
        at((Act::Die, 0.65, None, false), THREE_QUARTER),
        at(UNAWARE, SIDE),
        at(IDLE, SIDE),
        at(step(0.0), SIDE),
        at(windup, SIDE),
        at(impact, SIDE),
        at(sweep(Act::Windup, 1.0), ABOVE),
        at(sweep(Act::Strike, 0.5), ABOVE),
        at(sweep(Act::Strike, 1.0), ABOVE),
        at(sweep(Act::Strike, 0.5), FRONT),
        at((Act::Die, 0.4, None, false), THREE_QUARTER),
        at(IDLE, FRONT),
        at(IDLE, BEHIND),
        head(FRONT),
        head(THREE_QUARTER),
        Shot {
            meshes: beside,
            bar: 1.7,
            ..at(IDLE, FRONT)
        },
    ];
    for view in [THREE_QUARTER, FRONT, ABOVE] {
        shots.extend(RISING.map(|p| at((Act::Rise, p, None, false), view)));
    }
    walker_sheet("meshes-warden.png", (440, 420), &shots);
}
