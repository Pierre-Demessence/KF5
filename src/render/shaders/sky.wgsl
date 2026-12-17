// The sky: one triangle over the whole picture, drawn first, coloured from each pixel's view ray.
// Starts with `common.wgsl`. At and below the horizon it is exactly the fog's colour, so a far
// hill that the fog has swallowed has no edge against it; above, it eases to the zenith's colour
// with clouds on top.

// The texture-array layers of the two cloud textures (`TextureId::StormClouds` and `PaleClouds`);
// a test compares them with the ids.
const STORM_LAYER: u32 = 17u;
const PALE_LAYER: u32 = 18u;

// The height of a ray, from 0 at the horizon to 1 straight up, at which the sky has reached its
// zenith colour. A third of the way up (20 degrees) keeps the colour near the horizon close to
// the fog's, as in the references, where the sky is pale only low down.
const SKY_EASE: f32 = 0.35;

// The clouds are a plane overhead that the ray is projected on; this many repeats of the cloud
// texture lie in one unit of the ray's run over its height, so a lower number draws bigger
// clouds. About a tile across the picture's width looking straight ahead at 65 degrees.
const CLOUD_TILES: f32 = 0.9;

// How far the clouds drift, in repeats of the texture a second along the plane's two axes: slowly
// enough to be a sky and fast enough to see in a few seconds of play.
const CLOUD_DRIFT: vec2<f32> = vec2<f32>(0.004, 0.0015);

// How much of a cloud texture's difference from its own average colour is added to the zenith's
// colour: 1 shows the clouds as painted, so that the sky's average stays the zenith's colour.
const CLOUD_CONTRAST: f32 = 1.0;

// The ray heights between which the clouds fade in from nothing at the horizon: they shrink to
// the horizon in the distance, and without a fade their stretched texture would shimmer there.
const CLOUD_FADE_FROM: f32 = 0.02;
const CLOUD_FADE_TO: f32 = 0.30;

// The lowest height the ray is projected at, so that the plane does not run off to infinity at
// the horizon.
const CLOUD_PLANE_FLOOR: f32 = 0.05;

struct SkyVarying {
    @builtin(position) clip: vec4<f32>,
    @location(0) ray: vec3<f32>,
}

@vertex
fn vs_sky(@builtin(vertex_index) index: u32) -> SkyVarying {
    // The corners (-1, -1), (3, -1) and (-1, 3) of a triangle that covers the picture.
    let corner = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u)) * 2.0 - 1.0;
    var out: SkyVarying;
    out.clip = vec4<f32>(corner, 1.0, 1.0);
    // The ray is linear in the picture, so the rasteriser's interpolation is exact.
    out.ray = globals.sky_basis * vec3<f32>(corner, 1.0);
    return out;
}

// A cloud texture's colour at `uv` less the average colour of the whole texture, which is the
// smallest mip level.
fn cloud_detail(layer: u32, uv: vec2<f32>) -> vec3<f32> {
    let smallest = f32(textureNumLevels(textures)) - 1.0;
    let average = textureSampleLevel(textures, texture_sampler, vec2<f32>(0.5), layer, smallest).rgb;
    return textureSample(textures, texture_sampler, uv, layer).rgb - average;
}

@fragment
fn fs_sky(in: SkyVarying) -> @location(0) vec4<f32> {
    let ray = normalize(in.ray);
    let plane = ray.xz / max(ray.y, CLOUD_PLANE_FLOOR) * CLOUD_TILES + CLOUD_DRIFT * globals.time;
    // Both cloud textures are sampled whatever the mix: a sample needs uniform control flow.
    let storm = cloud_detail(STORM_LAYER, plane);
    let pale = cloud_detail(PALE_LAYER, plane);
    let clouds = mix(storm, pale, globals.cloud_mix) * CLOUD_CONTRAST
        * smoothstep(CLOUD_FADE_FROM, CLOUD_FADE_TO, ray.y);
    let high = globals.sky_zenith + clouds;
    // 0 at and below the horizon, exactly: there the colour is the fog's and nothing else.
    let rise = smoothstep(0.0, SKY_EASE, ray.y);
    return vec4<f32>(globals.fog_colour * (1.0 - rise) + high * rise, 1.0);
}
