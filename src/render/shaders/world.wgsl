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

// The mix of the ground's textures and its height at each sample of the terrain's grid, `CELL`
// metres apart (`src/render/ground_map.rs`): the weights of ground layers 0 to 3 in the map's first
// layer, those of 4 and 5 and then the height in its second.
@group(2) @binding(0) var ground_map: texture_2d_array<f32>;
@group(2) @binding(1) var ground_map_sampler: sampler;

struct GroundVarying {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) tint: vec3<f32>,
    @location(3) normal: vec3<f32>,
}

@vertex
fn vs_ground(v: VertexInput) -> GroundVarying {
    var out: GroundVarying;
    out.clip = globals.view_proj * vec4<f32>(v.position, 1.0);
    out.world = v.position;
    out.uv = v.uv;
    out.tint = v.tint;
    out.normal = v.normal;
    return out;
}

// How many metres lie between two samples of the terrain's grid: `world::terrain::CELL`, which a
// test compares.
const CELL: f32 = 1.0;

// How far the wander moves the edge between two textures, in metres at most along each
// axis, and how long its larger bumps are.
const WANDER: f32 = 0.5;
const WANDER_METRES: f32 = 1.4;

// What keeps the move to the smooth ground (`ground_weights`) near 0 where the ground is level: it
// counts from slopes of about its square root, 0.2, up.
const SLOPE_EASE: f32 = 0.05;

// Scrambles the bits of `x`, as `art::noise::scramble` does.
fn scramble(x: u32) -> u32 {
    var h = x ^ (x >> 16u);
    h *= 0x7feb352du;
    h ^= h >> 15u;
    h *= 0x846ca68bu;
    return h ^ (h >> 16u);
}

// Two unrelated numbers from -1 to 1 that belong to the lattice point `cell`.
fn lattice(cell: vec2<i32>) -> vec2<f32> {
    let at = bitcast<vec2<u32>>(cell);
    return unpack2x16snorm(scramble(scramble(at.x * 0x9e3779b1u) ^ (at.y * 0x85ebca77u)));
}

// Two smooth noises from -1 to 1 whose bumps are one unit long.
fn bumps(at: vec2<f32>) -> vec2<f32> {
    let base = floor(at);
    let t = at - base;
    let ease = t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let cell = vec2<i32>(base);
    let near = mix(lattice(cell), lattice(cell + vec2<i32>(1, 0)), ease.x);
    let far = mix(lattice(cell + vec2<i32>(0, 1)), lattice(cell + vec2<i32>(1, 1)), ease.x);
    return mix(near, far, ease.y);
}

fn ground_map_at(uv: vec2<f32>, layer: i32) -> vec4<f32> {
    return textureSampleLevel(ground_map, ground_map_sampler, uv, layer, 0.0);
}

// Where four linear reads of the map take the sixteen texels of a cubic B-spline, and the share of
// each: the corners of the box from `a` to `b`, in the order (a, a), (b, a), (a, b), (b, b).
struct Spline {
    a: vec2<f32>,
    b: vec2<f32>,
    share: vec4<f32>,
}

fn spline_at(plan: vec2<f32>) -> Spline {
    let at = plan / CELL;
    let base = floor(at);
    let t = at - base;
    let u = 1.0 - t;
    // The spline's weights of the texels before, at, and two after `base`; what is left is the
    // weight of the one after. `first` is the first two together, `second` the last two.
    let w0 = u * u * u / 6.0;
    let w1 = (4.0 - 6.0 * t * t + 3.0 * t * t * t) / 6.0;
    let w3 = t * t * t / 6.0;
    let first = w0 + w1;
    let second = 1.0 - first;
    // A texel's middle is half a texel in.
    let size = vec2<f32>(textureDimensions(ground_map));
    var out: Spline;
    out.a = (base - 0.5 + w1 / first) / size;
    out.b = (base + 1.5 + w3 / second) / size;
    out.share = vec4<f32>(first.x * first.y, second.x * first.y, first.x * second.y, second.x * second.y);
    return out;
}

// Layer `layer` of the map through the spline: smooth, with no step in its slope either.
fn smooth_map(spline: Spline, layer: i32) -> vec4<f32> {
    return spline.share.x * ground_map_at(spline.a, layer)
        + spline.share.y * ground_map_at(vec2<f32>(spline.b.x, spline.a.y), layer)
        + spline.share.z * ground_map_at(vec2<f32>(spline.a.x, spline.b.y), layer)
        + spline.share.w * ground_map_at(spline.b, layer);
}

// How much of each of the six ground layers shows at a point.
struct GroundWeights {
    // Layers 0 to 3.
    low: vec4<f32>,
    // Layers 4 and 5.
    high: vec2<f32>,
}

// The weights at `world`, a point of the ground whose normal is `normal`.
//
// Interpolated over the triangles, they would show them: at the foot of a bank one texture gives way
// to another within a metre, and the cells' diagonals stand out as a row of teeth. A smooth mix over
// the plan is not enough, since the triangles there are steep and level by turns, and an edge that
// is smooth from above climbs the steep ones. So the mix is read where the smooth ground, the
// spline through the heights, is as high as this point: one step along the slope from here. Then a
// noise moves the point that is read, so that the edge wanders and does not follow the grid.
fn ground_weights(world: vec3<f32>, normal: vec3<f32>) -> GroundWeights {
    let above = world.y - smooth_map(spline_at(world.xz), 1).z;
    let slope = -normal.xz / max(normal.y, 0.1);
    let plan = world.xz + slope * (above / (dot(slope, slope) + SLOPE_EASE));
    let lattice_at = plan / WANDER_METRES;
    let wander = 0.65 * bumps(lattice_at) + 0.35 * bumps(lattice_at * 2.7 + 19.5);
    let spline = spline_at(plan + WANDER * wander);
    var out: GroundWeights;
    out.low = smooth_map(spline, 0);
    out.high = smooth_map(spline, 1).xy;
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
    let weights = ground_weights(in.world, in.normal);
    // All six samples are taken whatever their weights: a sample needs uniform control flow.
    let albedo = weights.low.x * walled_texel(0u, in)
        + weights.low.y * ground_texel(1u, in.uv)
        + weights.low.z * ground_texel(2u, in.uv)
        + weights.low.w * walled_texel(3u, in)
        + weights.high.x * ground_texel(4u, in.uv)
        + weights.high.y * ground_texel(5u, in.uv);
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
    // The fog samples the clouds, so this too comes before the discard: after it, some backends
    // give a sample no derivatives.
    let colour = shade(texel.rgb, in.tint, in.world, in.normal);
    if texel.a < CUTOUT_ALPHA {
        discard;
    }
    return vec4<f32>(colour, 1.0);
}
