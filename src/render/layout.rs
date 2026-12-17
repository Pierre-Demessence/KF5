//! Test helper: the layout WGSL gives a uniform struct, to compare with its `#[repr(C)]` mirror.

/// How WGSL lays a struct out: its size, its alignment and where each field starts.
#[derive(Debug, PartialEq, Eq)]
pub struct StructLayout {
    pub size: usize,
    pub align: usize,
    /// The name and the byte offset of each field, in the order of the source.
    pub fields: Vec<(String, usize)>,
}

/// Alignment and size of a WGSL type: a scalar, a vector, a matrix, an `array<T, N>` or a struct
/// defined in `source`, which are the types the shaders' uniform structs use.
fn type_layout(source: &str, ty: &str) -> (usize, usize) {
    let ty = ty.trim();
    if let Some(inner) = ty
        .strip_prefix("array<")
        .and_then(|rest| rest.strip_suffix('>'))
    {
        let (element, count) = inner.rsplit_once(',').expect("an array is `array<T, N>`");
        let (align, size) = type_layout(source, element);
        let count: usize = count.trim().parse().expect("an array has a length");
        let stride = size.next_multiple_of(align);
        assert!(
            stride % 16 == 0,
            "the stride of `{ty}` is {stride}: an array in a uniform needs a multiple of 16"
        );
        return (align, count * stride);
    }
    match ty {
        "f32" | "u32" | "i32" => (4, 4),
        "vec2<f32>" | "vec2<u32>" => (8, 8),
        "vec3<f32>" | "vec3<u32>" => (16, 12),
        "vec4<f32>" | "vec4<u32>" => (16, 16),
        "mat3x3<f32>" => (16, 48),
        "mat4x4<f32>" => (16, 64),
        name => {
            let layout = wgsl_struct_layout(source, name);
            (layout.align, layout.size)
        }
    }
}

/// The fields of a struct's body, split at the commas that are not inside `<...>`.
fn split_fields(body: &str) -> Vec<&str> {
    let mut fields = Vec::new();
    let (mut depth, mut start) = (0usize, 0usize);
    for (at, c) in body.char_indices() {
        match c {
            '<' => depth += 1,
            '>' => depth -= 1,
            ',' if depth == 0 => {
                fields.push(&body[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }
    fields.push(&body[start..]);
    fields
        .into_iter()
        .map(str::trim)
        .filter(|field| !field.is_empty())
        .collect()
}

/// The layout of `struct <name>` in `source`, by WGSL's rules: a field starts at the next multiple
/// of its alignment, and the struct ends at a multiple of its largest alignment.
pub fn wgsl_struct_layout(source: &str, name: &str) -> StructLayout {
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
    let mut fields = Vec::new();
    for field in split_fields(&body) {
        let (field_name, ty) = field.split_once(':').expect("a field is `name: type`");
        let (align, size) = type_layout(source, ty);
        offset = offset.next_multiple_of(align);
        fields.push((field_name.trim().to_string(), offset));
        offset += size;
        struct_align = struct_align.max(align);
    }
    StructLayout {
        size: offset.next_multiple_of(struct_align),
        align: struct_align,
        fields,
    }
}

/// The size of `struct <name>` in `source`.
pub fn wgsl_struct_size(source: &str, name: &str) -> usize {
    wgsl_struct_layout(source, name).size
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

    #[test]
    fn a_mat3x3_takes_three_columns_of_16_bytes() {
        let source = "struct D { m: mat3x3<f32>, t: f32 }";
        let layout = wgsl_struct_layout(source, "D");
        assert_eq!(layout.fields, [("m".to_string(), 0), ("t".to_string(), 48)]);
        assert_eq!(layout.size, 64);
    }

    #[test]
    fn an_array_has_the_stride_of_its_element_and_the_commas_inside_it_do_not_split_fields() {
        let source = "struct L { p: vec3<f32>, r: f32, c: vec3<f32>, s: f32 }\n\
                      struct E { first: f32, scales: array<vec4<f32>, 2>, lights: array<L, 8>, }";
        let layout = wgsl_struct_layout(source, "E");
        assert_eq!(
            layout.fields,
            [
                ("first".to_string(), 0),
                ("scales".to_string(), 16),
                ("lights".to_string(), 48)
            ]
        );
        assert_eq!(layout.size, 48 + 8 * 32);
        assert_eq!(layout.align, 16);
    }

    #[test]
    #[should_panic(expected = "multiple of 16")]
    fn an_array_of_scalars_is_refused_in_a_uniform() {
        wgsl_struct_size("struct F { a: array<f32, 4> }", "F");
    }

    #[test]
    fn a_nested_struct_starts_at_its_alignment() {
        let source = "struct In { a: f32, b: vec2<f32> }\nstruct Out { x: f32, inner: In }";
        let layout = wgsl_struct_layout(source, "Out");
        assert_eq!(layout.fields[1], ("inner".to_string(), 8));
        assert_eq!(layout.size, 24);
    }
}
