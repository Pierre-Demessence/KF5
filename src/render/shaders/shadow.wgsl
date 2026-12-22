// The pass that draws a lamp's shadow maps: depth only, from the middle of the flame, one face of
// a cube at a time (`src/render/shadows.rs`). It reads nothing of a vertex but its position.

// World to clip space of one face.
@group(0) @binding(0) var<uniform> face: mat4x4<f32>;

@vertex
fn vs_shadow(@location(0) position: vec3<f32>) -> @builtin(position) vec4<f32> {
    return face * vec4<f32>(position, 1.0);
}
