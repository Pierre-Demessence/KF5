// The sprites: motes, halos, tongues of fire and sparks, small soft quads drawn after the world.
// Starts with `common.wgsl` (the uniform and the fog). One instance is one sprite, worked out on
// the CPU each frame (`src/render/sprites.rs`): where its centre is and how far its edge is from
// it, a tint that its texture's colour is multiplied by, and an opacity that its alpha is
// multiplied by. A sprite is blended, not alpha-tested: motes by their alpha, the rest added.

@group(1) @binding(0) var sprite_texture: texture_2d<f32>;
@group(1) @binding(1) var sprite_sampler: sampler;

struct SpriteInput {
    @builtin(vertex_index) corner: u32,
    // The centre and, in the fourth value, the distance from the centre to an edge, in metres.
    @location(0) centre_half: vec4<f32>,
    // The tint and, in the fourth value, the opacity.
    @location(1) tint_opacity: vec4<f32>,
}

struct SpriteVarying {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) tint: vec3<f32>,
    @location(2) opacity: f32,
}

// The quad is a strip of two triangles: its corners are (-1, -1), (1, -1), (-1, 1) and (1, 1).
fn corner_of(index: u32) -> vec2<f32> {
    return vec2<f32>(f32(index & 1u), f32(index >> 1u)) * 2.0 - 1.0;
}

// A quad at the instance's centre whose sides run along `right` and `up`.
fn sprite_vertex(in: SpriteInput, right: vec3<f32>, up: vec3<f32>) -> SpriteVarying {
    let corner = corner_of(in.corner);
    let centre = in.centre_half.xyz;
    let world = centre + (right * corner.x + up * corner.y) * in.centre_half.w;
    var out: SpriteVarying;
    out.clip = globals.view_proj * vec4<f32>(world, 1.0);
    // A texture's rows count down, so the top corner is row 0.
    out.uv = vec2<f32>(corner.x * 0.5 + 0.5, 0.5 - corner.y * 0.5);
    out.tint = in.tint_opacity.rgb;
    // The fog swallows a sprite as it does the world behind it: at the fog's end nothing is left.
    out.opacity = in.tint_opacity.a * (1.0 - fog_amount(distance(centre, globals.eye)));
    return out;
}

// Faces the camera: the quad's sides are the camera's own right and up, so it is a disc seen
// straight on whichever way the camera turns. For round things: motes and sparks.
@vertex
fn vs_facing(in: SpriteInput) -> SpriteVarying {
    let right = normalize(globals.sky_basis[0]);
    let up = normalize(globals.sky_basis[1]);
    return sprite_vertex(in, right, up);
}

// Faces the camera around the vertical only: the quad stands upright whatever the camera's pitch,
// so a flame's tip points up as a flame's does.
@vertex
fn vs_upright(in: SpriteInput) -> SpriteVarying {
    let to_eye = globals.eye - in.centre_half.xyz;
    let run = max(length(to_eye.xz), 0.0001);
    let right = vec3<f32>(to_eye.z, 0.0, -to_eye.x) / run;
    return sprite_vertex(in, right, vec3<f32>(0.0, 1.0, 0.0));
}

@fragment
fn fs_sprite(in: SpriteVarying) -> @location(0) vec4<f32> {
    let texel = textureSample(sprite_texture, sprite_sampler, in.uv);
    return vec4<f32>(texel.rgb * in.tint, texel.a * in.opacity);
}
