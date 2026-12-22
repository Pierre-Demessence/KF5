// The world pass: the ground, the solid objects and the alpha-tested ones. Starts with
// `common.wgsl` (the uniform, the texture array, the fog and the lights).
//
// A vertex is `art::mesh::Vertex`: position, uv (in tile units, one unit being one repeat of a
// 256 x 256 texture), baked tint, the layers of up to three textures and their weights. The
// vertex's normal says which way the surface faces the lamps, and the ground also samples a wall
// from the side with it; the tint carries the sky's shading.

// The alpha below which a cut-out texel is thrown away. The mip chain scales a cut-out's alpha so
// that its shape keeps the share of texels at one half or more (`art::mips`), so one half is the
// test that chain assumes.
const CUTOUT_ALPHA: f32 = 0.5;

// Where an object stands. A chunk's meshes are in the world's frame already and draw with the
// identity; the gate's slab, which moves, has its own.
struct Model {
    matrix: mat4x4<f32>,
}

@group(1) @binding(0) var<uniform> model: Model;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) tint: vec3<f32>,
    @location(3) layers: vec4<u32>,
    @location(4) weights: vec4<f32>,
    @location(5) normal: vec3<f32>,
}

// ---- The ground ----------------------------------------------------------------------------

// The three vertices of a ground triangle hold different layers, which cannot be interpolated, so
// each vertex turns its layers and weights into weights over the six ground layers (a layer may
// repeat among the slots) and those are interpolated: `weights_low` for layers 0 to 2 and
// `weights_high` for 3 to 5.
struct GroundVarying {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) tint: vec3<f32>,
    @location(3) weights_low: vec3<f32>,
    @location(4) weights_high: vec3<f32>,
    @location(5) normal: vec3<f32>,
}

@vertex
fn vs_ground(v: VertexInput) -> GroundVarying {
    var low = vec3<f32>(0.0);
    var high = vec3<f32>(0.0);
    // The fourth slot never has a weight.
    for (var slot = 0u; slot < 3u; slot++) {
        let layer = vec3<u32>(v.layers[slot]);
        let weight = vec3<f32>(v.weights[slot]);
        low += select(vec3<f32>(0.0), weight, layer == vec3<u32>(0u, 1u, 2u));
        high += select(vec3<f32>(0.0), weight, layer == vec3<u32>(3u, 4u, 5u));
    }
    var out: GroundVarying;
    out.clip = globals.view_proj * vec4<f32>(v.position, 1.0);
    out.world = v.position;
    out.uv = v.uv;
    out.tint = v.tint;
    out.weights_low = low;
    out.weights_high = high;
    out.normal = v.normal;
    return out;
}

// How many metres one unit of the ground's uv is: `art::terrain::UV_METRES`, which a test compares.
const UV_METRES: f32 = 8.0;

fn ground_scale(layer: u32) -> f32 {
    return globals.ground_scales[layer / 4u][layer % 4u];
}

// The texture of ground layer `layer` at the ground's uv, scaled to its own tile size.
fn ground_texel(layer: u32, uv: vec2<f32>) -> vec3<f32> {
    return textureSample(textures, texture_sampler, uv * ground_scale(layer), layer).rgb;
}

// The texture of a layer that also covers walls (the two rocks): the flat ground's uv stretches
// over a steep face into streaks, so the texture is also laid on the planes a wall can lie in,
// facing east or west and north or south, and the three are blended by how much the surface faces
// each way. The blend is sharpened (the normal's components to the fourth power) so that a wall
// shows its own plane and only a slope near 45 degrees shows two.
fn walled_texel(layer: u32, in: GroundVarying) -> vec3<f32> {
    let scale = ground_scale(layer);
    let facing = abs(in.normal);
    let squared = facing * facing;
    let sharp = squared * squared;
    let weight = sharp / (sharp.x + sharp.y + sharp.z);
    let level = textureSample(textures, texture_sampler, in.uv * scale, layer).rgb;
    // A texture's rows run down, so its top is up the wall, as on the objects (`planar` in
    // `art::shapes`): the light painted into a rock then comes from above.
    let wall = vec3<f32>(in.world.x, -in.world.y, in.world.z);
    let across_x = textureSample(textures, texture_sampler, wall.zy / UV_METRES * scale, layer).rgb;
    let across_z = textureSample(textures, texture_sampler, wall.xy / UV_METRES * scale, layer).rgb;
    return weight.y * level + weight.x * across_x + weight.z * across_z;
}

@fragment
fn fs_ground(in: GroundVarying) -> @location(0) vec4<f32> {
    // All six samples are taken whatever their weights: a sample needs uniform control flow.
    let albedo = in.weights_low.x * walled_texel(0u, in)
        + in.weights_low.y * ground_texel(1u, in.uv)
        + in.weights_low.z * ground_texel(2u, in.uv)
        + in.weights_high.x * walled_texel(3u, in)
        + in.weights_high.y * ground_texel(4u, in.uv)
        + in.weights_high.z * ground_texel(5u, in.uv);
    return vec4<f32>(shade(albedo, in.tint, in.world, in.normal), 1.0);
}

// ---- Objects and cut-outs ------------------------------------------------------------------

// Every triangle of an object has the same layers on its three vertices, so they pass through
// flat and only the weights are interpolated: a trunk is one layer at the full weight, a rock two
// layers whose weights vary.
struct ObjectVarying {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) tint: vec3<f32>,
    @location(3) weights: vec3<f32>,
    @location(4) @interpolate(flat) layers: vec3<u32>,
    @location(5) normal: vec3<f32>,
}

@vertex
fn vs_object(v: VertexInput) -> ObjectVarying {
    let world = (model.matrix * vec4<f32>(v.position, 1.0)).xyz;
    var out: ObjectVarying;
    out.clip = globals.view_proj * vec4<f32>(world, 1.0);
    out.world = world;
    out.uv = v.uv;
    out.tint = v.tint;
    out.weights = v.weights.xyz;
    out.layers = v.layers.xyz;
    // The normal turns with the model. A model's axes stay square to each other but may be
    // stretched (the sleeves of the arm are, along it), and dividing by each axis's length squared
    // keeps the normal square to the stretched surface.
    let axes = mat3x3<f32>(model.matrix[0].xyz, model.matrix[1].xyz, model.matrix[2].xyz);
    let stretch = vec3<f32>(dot(axes[0], axes[0]), dot(axes[1], axes[1]), dot(axes[2], axes[2]));
    out.normal = axes * (v.normal / stretch);
    return out;
}

// The colour and the alpha of the object's texture here: its three layers by their weights.
fn object_texel(in: ObjectVarying) -> vec4<f32> {
    return in.weights.x * textureSample(textures, texture_sampler, in.uv, in.layers.x)
        + in.weights.y * textureSample(textures, texture_sampler, in.uv, in.layers.y)
        + in.weights.z * textureSample(textures, texture_sampler, in.uv, in.layers.z);
}

@fragment
fn fs_object(in: ObjectVarying) -> @location(0) vec4<f32> {
    let texel = object_texel(in);
    return vec4<f32>(shade(texel.rgb, in.tint, in.world, in.normal), 1.0);
}

// A cut-out: the same, with the texels under `CUTOUT_ALPHA` thrown away after every sample was
// taken. It needs no blending and no sorting, since a texel is there or not.
@fragment
fn fs_cutout(in: ObjectVarying) -> @location(0) vec4<f32> {
    let texel = object_texel(in);
    if texel.a < CUTOUT_ALPHA {
        discard;
    }
    return vec4<f32>(shade(texel.rgb, in.tint, in.world, in.normal), 1.0);
}
