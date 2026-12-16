//! Test helper: the size WGSL gives a uniform struct, to compare with its `#[repr(C)]` mirror.

/// Alignment and size of a WGSL type, for the few the shaders' structs use.
fn wgsl_layout(ty: &str) -> (usize, usize) {
    match ty {
        "f32" | "u32" | "i32" => (4, 4),
        "vec2<f32>" | "vec2<u32>" => (8, 8),
        "vec3<f32>" | "vec3<u32>" => (16, 12),
        "vec4<f32>" | "vec4<u32>" => (16, 16),
        "mat4x4<f32>" => (16, 64),
        other => panic!("the layout test does not know the type {other}"),
    }
}

/// The size of `struct <name>` in `source`, by WGSL's layout rules (a field starts at the next
/// multiple of its alignment, and the struct ends at a multiple of its largest alignment).
pub fn wgsl_struct_size(source: &str, name: &str) -> usize {
    let start = source
        .find(&format!("struct {name} {{"))
        .unwrap_or_else(|| panic!("no struct {name}"));
    let body = &source[start..];
    let body = &body[body.find('{').unwrap() + 1..body.find('}').unwrap()];
    let body: String = body
        .lines()
        .map(|line| line.split("//").next().unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n");
    let (mut offset, mut struct_align) = (0usize, 1usize);
    for field in body.split(',').map(str::trim).filter(|f| !f.is_empty()) {
        let (_, ty) = field.split_once(':').expect("a field is `name: type`");
        let (align, size) = wgsl_layout(ty.trim());
        offset = offset.next_multiple_of(align) + size;
        struct_align = struct_align.max(align);
    }
    offset.next_multiple_of(struct_align)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_vec3_followed_by_a_scalar_shares_its_16_bytes() {
        let source = "struct A { eye: vec3<f32>, range: f32, }";
        assert_eq!(wgsl_struct_size(source, "A"), 16);
    }

    #[test]
    fn a_struct_ends_at_a_multiple_of_its_largest_alignment() {
        let source =
            "struct B {\n  // a comment, with a comma\n  m: mat4x4<f32>,\n  e: vec3<f32>,\n}";
        assert_eq!(wgsl_struct_size(source, "B"), 80);
    }

    #[test]
    fn a_vec2_after_two_scalars_makes_16_bytes() {
        let source = "struct C { a: f32, b: f32, pad: vec2<f32> }";
        assert_eq!(wgsl_struct_size(source, "C"), 16);
    }
}
