// The test scene: a lit block on a plane, in distance fog. One sun and an ambient term light it,
// the colour is written as display values with no sRGB step, and the fog blends toward the colour
// the empty picture is cleared to.

// Mirrors `Scene` in `test_scene.rs` (a test compares the sizes and the offsets).
struct Scene {
    view_proj: mat4x4<f32>,
    // The eye in world metres.
    eye: vec3<f32>,
    // The distance where the fog starts, in metres.
    fog_start: f32,
    fog_colour: vec3<f32>,
    // The distance where the fog is complete, in metres.
    fog_end: f32,
}

@group(0) @binding(0) var<uniform> scene: Scene;

// The direction to the sun (normalised where it is used), its colour and the light that reaches
// every face.
const SUN_DIRECTION: vec3<f32> = vec3<f32>(-0.2, 0.7, 0.68);
const SUN_COLOUR: vec3<f32> = vec3<f32>(0.85, 0.8, 0.7);
const AMBIENT: vec3<f32> = vec3<f32>(0.3, 0.32, 0.36);

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) colour: vec3<f32>,
}

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) colour: vec3<f32>,
}

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
    var out: VertexOut;
    out.clip = scene.view_proj * vec4<f32>(in.position, 1.0);
    out.world = in.position;
    out.normal = in.normal;
    out.colour = in.colour;
    return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let sun = max(dot(normalize(in.normal), normalize(SUN_DIRECTION)), 0.0);
    let light = AMBIENT + SUN_COLOUR * sun;
    // Wide soft stains of light and dark across the surfaces, a stand-in for the tint the world
    // will bake into its vertices.
    let stain = 0.5 + 0.5 * sin(in.world.x * 0.21 + sin(in.world.z * 0.13) * 1.7) * sin(in.world.z * 0.17 + 1.3);
    let lit = in.colour * light * (0.85 + 0.3 * stain);
    let fog = clamp(
        (distance(in.world, scene.eye) - scene.fog_start) / (scene.fog_end - scene.fog_start),
        0.0,
        1.0,
    );
    return vec4<f32>(mix(lit, scene.fog_colour, fog), 1.0);
}
