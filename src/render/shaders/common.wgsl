// What every shader of the picture shares: the frame's uniform, the texture array and the lamps'
// shadow maps with their samplers (group 0), the fog and the point lights.
// `src/render/globals.rs` mirrors `Light` and
// `Globals` byte for byte, and a test compares the two field by field.
//
// Colour is display values from 0 to 1 and nothing here converts to or from sRGB (D3): the
// textures, the picture and the PNGs are all `Rgba8Unorm`.

struct Light {
    position: vec3<f32>,
    // The distance, in metres, beyond which the light lights nothing.
    reach: f32,
    // Its colour times its strength at this moment, the flicker included.
    colour: vec3<f32>,
    // How much the way a surface faces counts, from 0 (the light glows on every side of what is
    // near it) to 1 (it lights only what is turned toward it).
    facing: f32,
    // How far above its position the light's shadow map is taken from: half its flame.
    rise: f32,
    // The map's near plane: nothing nearer to the flame casts.
    stand: f32,
    // The number of the light's cube in `shadow_maps`, -1 for a light with no shadows.
    map: i32,
}

struct Globals {
    // World to clip space.
    view_proj: mat4x4<f32>,
    // Turns (x, y, 1), a point of the picture with x and y from -1 to 1 and y up, into the
    // direction of its ray: the camera's right and up scaled by the size of the view, and the
    // way it looks.
    sky_basis: mat3x3<f32>,
    eye: vec3<f32>,
    // Seconds of the play clock.
    time: f32,
    fog_colour: vec3<f32>,
    fog_start: f32,
    sky_zenith: vec3<f32>,
    fog_end: f32,
    ambient: vec3<f32>,
    cloud_mix: f32,
    // See `Atmosphere::sky_ease` and `Atmosphere::cloud_contrast`.
    sky_ease: f32,
    cloud_contrast: f32,
    // How far the point whose shadows are looked up is moved from a surface toward the eye: 0 for
    // the world; up to 1, the eye itself, for what is held, which is drawn over the walls and may
    // lie inside one.
    shadow_at_eye: f32,
    // How many times each ground layer (0 to 5) repeats in one unit of the ground's uv: 8 m over
    // the layer's tile size in metres, worked out from `art::terrain::tile_metres`.
    ground_scales: array<vec4<f32>, 2>,
    lights: array<Light, 8>,
}

@group(0) @binding(0) var<uniform> globals: Globals;
@group(0) @binding(1) var textures: texture_2d_array<f32>;
@group(0) @binding(2) var texture_sampler: sampler;
// A cube of depths for each flame, as far as its light gets each way (`src/render/shadows.rs`).
@group(0) @binding(3) var shadow_maps: texture_depth_cube_array;
@group(0) @binding(4) var shadow_sampler: sampler_comparison;

const LIGHT_SLOTS: u32 = 8u;

// How far past edge-on a surface may turn from a light and still get some of it, as the cosine of
// the angle: a flame is not a point, so the light eases out past edge-on instead of ending in a
// line.
const LIGHT_WRAP: f32 = 0.15;

// How far a ray that rises by `ray_y` has eased from the fog's colour to the zenith's: exactly 0 at
// and below the horizon, 1 from `sky_ease` up. The sky and the fog both read it, through `haze`.
fn sky_rise(ray_y: f32) -> f32 {
    return smoothstep(0.0, globals.sky_ease, ray_y);
}

// The colour of the sky along a ray that rises by `ray_y`, without its clouds: exactly the fog's
// colour at and below the horizon, easing to the zenith's colour above. The sky draws it with the
// clouds on top, and the fog fades a far surface into it, so that a trunk beyond the fog's end
// has no edge against the sky behind it, whether the sky is there the fog's colour or higher up.
fn haze(ray_y: f32) -> vec3<f32> {
    let rise = sky_rise(ray_y);
    return globals.fog_colour * (1.0 - rise) + globals.sky_zenith * rise;
}

// How much of the fog's colour a surface `distance` metres from the eye shows: nothing up to the
// fog's start, all of it from its end on, a smoothstep between so that no step shows (D3). It is
// the distance from the eye, the straight line, and not the depth along the view axis, which is
// shorter toward the sides of the picture: the level's margin from the terrain's edge assumes it
// (`world::atmosphere`). Written out, not `smoothstep`, so that it is exactly 1 at the end.
fn fog_amount(distance: f32) -> f32 {
    let t = clamp((distance - globals.fog_start) / (globals.fog_end - globals.fog_start), 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

// `lit` seen through the fog from the eye. At fog 1 this is `haze * 1 + lit * 0`, which is the
// sky's colour in that direction to the last bit, and the fog's colour itself at and below the
// horizon; `mix` need not be exact, so it is not used.
fn fogged(lit: vec3<f32>, world: vec3<f32>) -> vec3<f32> {
    let to_world = world - globals.eye;
    let far = length(to_world);
    let fog = fog_amount(far);
    return lit * (1.0 - fog) + haze(to_world.y / max(far, 0.0001)) * fog;
}

// The radius of a shadow's soft edge, in metres for each metre from the lamp.
const SHADOW_SOFT: f32 = 0.03;
// How far a point is lifted off its surface before a map is read, so that the surface does not
// shade itself in dots: so much, and so much more for each metre from the lamp.
const SHADOW_LIFT: f32 = 0.03;
const SHADOW_LIFT_PER_METRE: f32 = 0.01;
const SHADOW_READS: u32 = 16u;
// Sixteen points spread evenly over a disc of radius 1: a spiral by the golden angle. The same for
// every pixel, so that a shadow's edge has no noise (D3).
const SHADOW_DISC = array<vec2<f32>, 16>(
    vec2<f32>(0.1768, 0.0000),
    vec2<f32>(-0.2258, 0.2068),
    vec2<f32>(0.0346, -0.3938),
    vec2<f32>(0.2846, 0.3712),
    vec2<f32>(-0.5222, -0.0924),
    vec2<f32>(0.4947, -0.3147),
    vec2<f32>(-0.1655, 0.6155),
    vec2<f32>(-0.3156, -0.6076),
    vec2<f32>(0.6846, 0.2500),
    vec2<f32>(-0.7123, 0.2940),
    vec2<f32>(0.3434, -0.7337),
    vec2<f32>(0.2537, 0.8089),
    vec2<f32>(-0.7647, -0.4432),
    vec2<f32>(0.8971, -0.1972),
    vec2<f32>(-0.5475, 0.7788),
    vec2<f32>(-0.1265, -0.9761),
);

// The share of `light` that reaches the surface at `world` that looks along `normal`: 1 where its
// flame sees all round the point, 0 where something stands between, and in between at the edge of a
// shadow. The reads lie on a disc in the surface's own plane, wider farther from the lamp, each
// compared at its own distance: across the light's direction instead, a floor lit at a low angle
// would shade itself.
fn lamp_share(light: Light, world: vec3<f32>, normal: vec3<f32>) -> f32 {
    let eye = light.position + vec3<f32>(0.0, light.rise, 0.0);
    let far = light.reach + light.rise;
    let depth_scale = far / (far - light.stand);
    let point = mix(world, globals.eye, globals.shadow_at_eye);
    let distance = length(point - eye);
    let lifted = point + normal * (SHADOW_LIFT + SHADOW_LIFT_PER_METRE * distance);
    let axis = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(normal.y) > 0.9);
    let side = normalize(cross(normal, axis));
    let up = cross(normal, side);
    var seen = 0.0;
    for (var read = 0u; read < SHADOW_READS; read++) {
        let off = SHADOW_DISC[read] * (SHADOW_SOFT * distance);
        let way = lifted + side * off.x + up * off.y - eye;
        // The depth the face of the cube that looks along `way` would have stored there.
        let along = max(max(abs(way.x), abs(way.y)), abs(way.z));
        let depth = depth_scale * (1.0 - light.stand / along);
        seen += textureSampleCompareLevel(shadow_maps, shadow_sampler, way, light.map, depth);
    }
    return seen / f32(SHADOW_READS);
}

// The light of the nearest point lights on the surface at `world` that looks along `normal` (a unit
// vector): each adds its colour times (1 - d / reach)^2, up to its reach and nothing beyond, times
// how much the surface is turned toward it, as far as the light's `facing` says that counts, and
// only the share that its shadow map lets through.
fn point_lights(world: vec3<f32>, normal: vec3<f32>) -> vec3<f32> {
    var total = vec3<f32>(0.0);
    for (var slot = 0u; slot < LIGHT_SLOTS; slot++) {
        let light = globals.lights[slot];
        let to_light = light.position - world;
        let far = length(to_light);
        let falloff = max(1.0 - far / light.reach, 0.0);
        let cosine = dot(normal, to_light) / max(far, 0.0001);
        let turned = max((cosine + LIGHT_WRAP) / (1.0 + LIGHT_WRAP), 0.0);
        let weight = falloff * falloff * (1.0 - light.facing + light.facing * turned);
        // A lamp that gives nothing here, out of reach above all, has no map read.
        var share = 1.0;
        if weight > 0.0 && light.map >= 0 {
            share = lamp_share(light, world, normal);
        }
        total += light.colour * (weight * share);
    }
    return total;
}

// The colour of a surface of this texture colour and baked tint at `world` that looks along
// `normal` (as interpolated, of any length): the texture times the ambient light of the place
// (times the tint) plus the point lights, seen through the fog.
fn shade(albedo: vec3<f32>, tint: vec3<f32>, world: vec3<f32>, normal: vec3<f32>) -> vec3<f32> {
    let light = globals.ambient * tint + point_lights(world, normalize(normal));
    return fogged(albedo * light, world);
}
