//! The test scene: a lit block on a plane in distance fog, drawn into the picture with a depth
//! buffer, in the window and in `--screenshot`. It is a stand-in that the world replaces (M1.4), so
//! it has its own tiny vertex type and guesses nothing of the world's.

use std::mem::size_of;
use std::num::NonZeroU64;

use glam::{Quat, Vec3};
use wgpu::util::DeviceExt;

use super::Gpu;
use super::camera::Camera;
use super::targets::{COLOUR_FORMAT, DEPTH_FORMAT, Picture};

/// The fog's colour, which is also the colour of an empty picture (the sky), in display values:
/// `#4f5658`, the forest's fog in `docs/design/references/target-look.md`.
pub const FOG_COLOUR: [f32; 3] = [79.0 / 255.0, 86.0 / 255.0, 88.0 / 255.0];
/// Where the fog starts and where it is complete, in metres from the eye.
pub const FOG_START: f32 = 10.0;
pub const FOG_END: f32 = 90.0;

/// The plane reaches this far from the origin each way: past the end of the fog from every place
/// the camera goes, so its edge is never seen.
const GROUND_HALF: f32 = 150.0;
const GROUND_COLOUR: [f32; 3] = [0.20, 0.19, 0.14];

/// The block on the origin: its width (x), height (y) and depth (z) in metres, its turn about the
/// vertical, so that two of its faces catch the sun differently, and its colour.
const BLOCK_SIZE: Vec3 = Vec3::new(2.6, 1.3, 2.0);
const BLOCK_YAW_DEGREES: f32 = 25.0;
const BLOCK_COLOUR: [f32; 3] = [0.78, 0.74, 0.66];

/// The camera circles the block at this distance, at this height, starting at this angle from
/// the south and turning this many radians a second; it looks at the block's middle.
const ORBIT_RADIUS: f32 = 5.6;
const ORBIT_HEIGHT: f32 = 1.7;
const ORBIT_START: f32 = -0.45;
const ORBIT_SPEED: f32 = 0.1;

/// The camera of the scene `seconds` into the play clock: `--screenshot` takes it at 0.
pub fn camera_at(seconds: f32) -> Camera {
    let angle = ORBIT_START + ORBIT_SPEED * seconds;
    let eye = Vec3::new(
        ORBIT_RADIUS * angle.sin(),
        ORBIT_HEIGHT,
        ORBIT_RADIUS * angle.cos(),
    );
    let to_block = Vec3::new(0.0, BLOCK_SIZE.y / 2.0, 0.0) - eye;
    Camera {
        eye,
        yaw: to_block.x.atan2(-to_block.z),
        pitch: to_block.y.atan2(to_block.x.hypot(to_block.z)),
    }
}

/// A corner of the scene: where it is, which way its face looks and its colour.
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct Vertex {
    position: [f32; 3],
    normal: [f32; 3],
    colour: [f32; 3],
}

/// The scene as triangles.
struct Mesh {
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
}

impl Mesh {
    /// A flat face: the quad from `origin` along `u` and `v`. It looks the way `u` x `v` points
    /// and is wound counter-clockwise seen from there.
    fn face(&mut self, origin: Vec3, u: Vec3, v: Vec3, colour: [f32; 3]) {
        let normal = u.cross(v).normalize().to_array();
        let first = self.vertices.len() as u32;
        for corner in [origin, origin + u, origin + u + v, origin + v] {
            self.vertices.push(Vertex {
                position: corner.to_array(),
                normal,
                colour,
            });
        }
        self.indices
            .extend([first, first + 1, first + 2, first, first + 2, first + 3]);
    }
}

/// The plane and the block on it. The block has a top and four sides; its bottom is never seen.
fn build() -> Mesh {
    let mut mesh = Mesh {
        vertices: Vec::new(),
        indices: Vec::new(),
    };
    let half = GROUND_HALF;
    mesh.face(
        Vec3::new(-half, 0.0, -half),
        Vec3::new(0.0, 0.0, 2.0 * half),
        Vec3::new(2.0 * half, 0.0, 0.0),
        GROUND_COLOUR,
    );

    let turn = Quat::from_rotation_y(BLOCK_YAW_DEGREES.to_radians());
    let (hx, hz) = (BLOCK_SIZE.x / 2.0, BLOCK_SIZE.z / 2.0);
    let (width, height, depth) = (BLOCK_SIZE.x, BLOCK_SIZE.y, BLOCK_SIZE.z);
    let faces = [
        // Top, south, north, east and west.
        (
            Vec3::new(-hx, height, -hz),
            Vec3::new(0.0, 0.0, depth),
            Vec3::new(width, 0.0, 0.0),
        ),
        (
            Vec3::new(-hx, 0.0, hz),
            Vec3::new(width, 0.0, 0.0),
            Vec3::new(0.0, height, 0.0),
        ),
        (
            Vec3::new(-hx, 0.0, -hz),
            Vec3::new(0.0, height, 0.0),
            Vec3::new(width, 0.0, 0.0),
        ),
        (
            Vec3::new(hx, 0.0, -hz),
            Vec3::new(0.0, height, 0.0),
            Vec3::new(0.0, 0.0, depth),
        ),
        (
            Vec3::new(-hx, 0.0, -hz),
            Vec3::new(0.0, 0.0, depth),
            Vec3::new(0.0, height, 0.0),
        ),
    ];
    for (origin, u, v) in faces {
        mesh.face(turn * origin, turn * u, turn * v, BLOCK_COLOUR);
    }
    mesh
}

/// What the shader reads once per frame. `#[repr(C)]` and mirrored by `struct Scene` in
/// `shaders/test_scene.wgsl`; `the_scene_matches_the_shader_struct` compares the two.
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct Scene {
    /// World to clip space, column by column.
    view_proj: [[f32; 4]; 4],
    eye: [f32; 3],
    fog_start: f32,
    fog_colour: [f32; 3],
    fog_end: f32,
}

/// The pass that draws the test scene into the picture.
pub struct TestScene {
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    uniform: wgpu::Buffer,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    index_count: u32,
}

const SHADER: &str = include_str!("shaders/test_scene.wgsl");

impl TestScene {
    pub fn new(gpu: &Gpu) -> Self {
        let device = &gpu.device;
        let mesh = build();
        let vertices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("test scene vertices"),
            contents: bytemuck::cast_slice(&mesh.vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let indices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("test scene indices"),
            contents: bytemuck::cast_slice(&mesh.indices),
            usage: wgpu::BufferUsages::INDEX,
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("test scene uniform"),
            size: size_of::<Scene>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("test scene layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    // The shader's struct must fit the buffer: wgpu checks it here.
                    min_binding_size: NonZeroU64::new(size_of::<Scene>() as u64),
                },
                count: None,
            }],
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("test scene bind group"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("test scene"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("test scene pipeline layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let attributes = wgpu::vertex_attr_array![
            0 => Float32x3,
            1 => Float32x3,
            2 => Float32x3,
        ];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("test scene"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<Vertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &attributes,
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(COLOUR_FORMAT.into())],
            }),
            primitive: wgpu::PrimitiveState {
                // Every face is wound counter-clockwise seen from the side it looks at.
                cull_mode: Some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        Self {
            pipeline,
            bind_group,
            uniform,
            vertices,
            indices,
            index_count: mesh.indices.len() as u32,
        }
    }

    /// Clears `picture` to the fog colour and its depth to the far end, then draws the scene as
    /// seen by `camera` in a window of this `aspect` ratio.
    pub fn record(
        &self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        picture: &Picture,
        camera: &Camera,
        aspect: f32,
    ) {
        let scene = Scene {
            view_proj: camera.view_proj(aspect).to_cols_array_2d(),
            eye: camera.eye.to_array(),
            fog_start: FOG_START,
            fog_colour: FOG_COLOUR,
            fog_end: FOG_END,
        };
        gpu.queue
            .write_buffer(&self.uniform, 0, bytemuck::bytes_of(&scene));

        let [r, g, b] = FOG_COLOUR.map(f64::from);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("test scene"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &picture.colour,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a: 1.0 }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &picture.depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind_group, &[]);
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..self.index_count, 0, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::TAU;

    use super::super::camera::FAR;
    use super::super::layout::wgsl_struct_size;
    use super::*;

    fn position(mesh: &Mesh, index: u32) -> Vec3 {
        Vec3::from_array(mesh.vertices[index as usize].position)
    }

    #[test]
    fn the_scene_matches_the_shader_struct() {
        assert_eq!(size_of::<Scene>(), wgsl_struct_size(SHADER, "Scene"));
        assert_eq!(size_of::<Scene>(), 96);
        assert_eq!(std::mem::offset_of!(Scene, eye), 64);
        assert_eq!(std::mem::offset_of!(Scene, fog_start), 76);
        assert_eq!(std::mem::offset_of!(Scene, fog_colour), 80);
        assert_eq!(std::mem::offset_of!(Scene, fog_end), 92);
    }

    #[test]
    fn the_vertex_has_no_padding_and_the_shader_reads_it_in_the_order_it_is_uploaded() {
        assert_eq!(size_of::<Vertex>(), 9 * 4);
        for line in [
            "@location(0) position: vec3<f32>",
            "@location(1) normal: vec3<f32>",
            "@location(2) colour: vec3<f32>",
        ] {
            assert!(SHADER.contains(line), "{line}");
        }
    }

    #[test]
    fn the_scene_is_a_plane_and_the_five_faces_of_a_block() {
        let mesh = build();
        assert_eq!(mesh.vertices.len(), 6 * 4);
        assert_eq!(mesh.indices.len(), 6 * 6);
        assert!(
            mesh.indices
                .iter()
                .all(|i| (*i as usize) < mesh.vertices.len())
        );
    }

    #[test]
    fn every_triangle_is_wound_counter_clockwise_seen_from_the_way_it_looks() {
        let mesh = build();
        for triangle in mesh.indices.as_chunks::<3>().0 {
            let [a, b, c] = [0, 1, 2].map(|n| position(&mesh, triangle[n]));
            let normal = Vec3::from_array(mesh.vertices[triangle[0] as usize].normal);
            assert!((normal.length() - 1.0).abs() < 1e-5, "{normal}");
            assert!((b - a).cross(c - a).dot(normal) > 0.0, "{triangle:?}");
        }
    }

    #[test]
    fn the_block_stands_on_the_plane_and_reaches_its_height() {
        let mesh = build();
        let block = &mesh.vertices[4..];
        let low = block.iter().map(|v| v.position[1]).fold(f32::MAX, f32::min);
        let high = block.iter().map(|v| v.position[1]).fold(f32::MIN, f32::max);
        assert!(
            low.abs() < 1e-5 && (high - BLOCK_SIZE.y).abs() < 1e-5,
            "{low} {high}"
        );
        assert!(mesh.vertices[..4].iter().all(|v| v.position[1] == 0.0));
        assert!(
            mesh.vertices[..4]
                .iter()
                .all(|v| v.normal == [0.0, 1.0, 0.0])
        );
    }

    #[test]
    fn the_block_is_turned_so_that_no_face_looks_along_an_axis() {
        let mesh = build();
        // The south face comes third, after the plane and the top (four vertices each).
        let south = Vec3::from_array(mesh.vertices[8].normal);
        assert!(south.x.abs() > 0.1 && south.z.abs() > 0.1, "{south}");
    }

    #[test]
    fn the_plane_reaches_past_the_fog_and_inside_the_far_plane_from_every_place_the_camera_goes() {
        const {
            assert!(
                GROUND_HALF - ORBIT_RADIUS >= FOG_END,
                "no edge is seen in fog-free air"
            );
        }
        assert!(GROUND_HALF * 2.0_f32.sqrt() + ORBIT_RADIUS < FAR);
    }

    #[test]
    fn the_camera_circles_the_block_at_a_fixed_distance_and_height() {
        for seconds in [0.0, 1.0, 10.0, 100.0, 1000.0] {
            let camera = camera_at(seconds);
            assert!((camera.eye.x.hypot(camera.eye.z) - ORBIT_RADIUS).abs() < 1e-3);
            assert_eq!(camera.eye.y, ORBIT_HEIGHT);
        }
        assert_eq!(camera_at(0.0), camera_at(0.0));
        assert_ne!(camera_at(0.0), camera_at(1.0));
    }

    #[test]
    fn the_camera_keeps_the_middle_of_the_block_in_the_middle_of_the_picture() {
        let middle = Vec3::new(0.0, BLOCK_SIZE.y / 2.0, 0.0).extend(1.0);
        for step in 0..12 {
            let camera = camera_at(step as f32 * TAU / 12.0 / ORBIT_SPEED);
            let clip = camera.view_proj(16.0 / 9.0) * middle;
            assert!(clip.w > 0.0);
            assert!(
                (clip.x / clip.w).abs() < 1e-4 && (clip.y / clip.w).abs() < 1e-4,
                "{step}"
            );
        }
    }

    #[test]
    fn the_starting_camera_stands_south_west_of_the_block_looking_slightly_down() {
        let camera = camera_at(0.0);
        assert!(camera.eye.x < 0.0 && camera.eye.z > 0.0);
        assert!(camera.pitch < 0.0 && camera.pitch > -0.3);
        assert!(camera.direction().x > 0.0 && camera.direction().z < 0.0);
    }
}
