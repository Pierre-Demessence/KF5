// Enlarges an image into the target with linear filtering, at any scale, and multiplies its colour
// by the fade and the dim.

@group(0) @binding(0) var image: texture_2d<f32>;
@group(0) @binding(1) var image_sampler: sampler;

// Mirrors `Grade` in `present.rs` (a test compares the sizes).
struct Grade {
    // 1 shows the image, 0 turns it black.
    fade: f32,
    // A brightness multiplier: 1 changes nothing.
    dim: f32,
    // Fills the struct to the 16 bytes of a uniform.
    padding: vec2<f32>,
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
    return vec4<f32>(texel.rgb * (grade.fade * grade.dim), texel.a);
}
