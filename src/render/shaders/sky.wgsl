// The sky: one triangle over the whole picture, drawn first, coloured from each pixel's view ray.
// Starts with `common.wgsl`. At and below the horizon it is exactly the fog's colour, so a far
// hill that the fog has swallowed has no edge against it; above, it eases to the zenith's colour
// (`haze`) with the clouds on top (`clouds`).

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

@fragment
fn fs_sky(in: SkyVarying) -> @location(0) vec4<f32> {
    let ray = normalize(in.ray);
    return vec4<f32>(haze(ray.y) + clouds(ray), 1.0);
}
