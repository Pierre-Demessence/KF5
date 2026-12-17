// Enlarges an image into the target with linear filtering, at any scale, mixes a tint into its
// colour (the flash of a hurt or of a waystone's touch) and multiplies it by the fade and the dim.

@group(0) @binding(0) var image: texture_2d<f32>;
@group(0) @binding(1) var image_sampler: sampler;

// Mirrors `Grade` in `present.rs` (a test compares the sizes).
struct Grade {
    // 1 shows the image, 0 turns it black.
    fade: f32,
    // A brightness multiplier: 1 changes nothing.
    dim: f32,
    // How much of `tint` replaces the image's colour, from 0 to 1.
    tint_amount: f32,
    // Starts `tint` on the 16-byte line a vec3 takes in a uniform.
    padding: f32,
    tint: vec3<f32>,
    // Fills the struct to 32 bytes.
    padding_end: f32,
}
@group(0) @binding(2) var<uniform> grade: Grade;

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    // 0 to 1 across the target, top left first, so the image fills it whatever its size.
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> VertexOut {
    // One triangle that covers the whole target.
    let x = f32((index << 1u) & 2u);
    let y = f32(index & 2u);
    var out: VertexOut;
    out.position = vec4<f32>(x * 2.0 - 1.0, y * 2.0 - 1.0, 0.0, 1.0);
    out.uv = vec2<f32>(x, 1.0 - y);
    return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let texel = textureSample(image, image_sampler, in.uv);
    let tinted = texel.rgb * (1.0 - grade.tint_amount) + grade.tint * grade.tint_amount;
    return vec4<f32>(tinted * (grade.fade * grade.dim), texel.a);
}
