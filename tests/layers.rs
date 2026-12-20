//! The layers of the code (`AGENTS.md`, Invariants). Both checks scan the text of the source,
//! comments included: a name in a comment is the first step toward a use.
//!
//! - `src/world/` and `src/game/` know nothing of the graphics library or of the window library.
//!   They take input and fixed steps and give data and events, so they can be tested with neither
//!   a GPU nor a window.
//! - `src/art/`, `src/font/` and all of `src/world/` are pure: no library, no clock and no float
//!   operation that two math libraries round differently, so a seed gives the same bytes on every
//!   machine and a text the same pixels. `art` and `font` also never import `world`: they are
//!   handed plain data. Their tests compare with the true values
//!   (`sin`, `atan2`), so the scan of a file stops at its test module.

use std::path::{Path, PathBuf};

/// The names no file of the layers may hold, in any letter case.
const FORBIDDEN: [&str; 2] = ["wgpu", "winit"];

/// The folders of the layers, from the project's root. A folder that does not exist yet is
/// skipped, so the check holds for `src/game/` from the day it is made.
const LAYERS: [&str; 2] = ["src/world", "src/game"];

/// The folder of the art, from the project's root: everything in it is pure.
const ART: &str = "src/art";

/// The folder of the font, the pixel font and the stroke font: pure, as the art is, so a text is
/// drawn the same on every machine.
const FONT: &str = "src/font";

/// The folder of the level: everything in it is pure as well, since a seed gives the same level on
/// every machine.
const WORLD: &str = "src/world";

/// The files of the level that only the tests build (`#[cfg(test)] mod acceptance;`): they compare
/// with the true values, as the test modules do, so the scan leaves them out.
const TEST_ONLY: [&str; 1] = ["acceptance.rs"];

/// What `art` and `font` may not name, since they are handed plain data: the level. `world::` catches an import
/// inside braces (`use crate::{art, world::path}`).
const LEVEL: [&str; 3] = ["crate::world", "super::super::world", "world::"];

/// What the pure code may not read: a clock.
const CLOCKS: [&str; 3] = ["std::time", "Instant::now", "SystemTime"];

/// The float operations that math libraries round differently in their last bits, which the pure
/// code never calls, as a method (`x.sin()`) or by path (`f32::sin(x)`). What it uses instead is
/// exactly rounded (`+ - * /`, `sqrt`, `floor`, `abs`, `round`, comparisons) or `art::trig`. A name
/// without a bracket stands for its family: `atan` is `atan` and `atan2`, `log` is `log`, `log2`
/// and `log10`.
const INEXACT: &[&str] = &[
    "sin(", "cos(", "tan(", "asin(", "acos(", "atan", "sinh(", "cosh(", "tanh(", "asinh(",
    "acosh(", "atanh(", "powf(", "powi(", "exp(", "exp2(", "exp_m1(", "ln(", "ln_1p(", "log",
    "hypot(", "mul_add(", "cbrt(",
];

/// Adds to `found` each line of each file under `dir` that holds a forbidden name, as
/// `path:line: name`.
fn collect(dir: &Path, found: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, found);
            continue;
        }
        // A file that is not text cannot name a library.
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        for (number, line) in text.lines().enumerate() {
            let line = line.to_ascii_lowercase();
            for name in FORBIDDEN {
                if line.contains(name) {
                    found.push(format!("{}:{}: {name}", path.display(), number + 1));
                }
            }
        }
    }
}

/// Adds to `files` each `.rs` file under `dir`.
fn rust_files(dir: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, files);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            files.push(path);
        }
    }
}

/// The text of a file before its tests: up to the first `#[cfg(test)]` that starts a line and is
/// followed by a module. A `#[cfg(test)]` on one item (a helper, a method) does not end the code,
/// since more of it can follow.
fn code_of(text: &str) -> &str {
    let mut lines = text.split_inclusive('\n').peekable();
    let mut offset = 0;
    while let Some(line) = lines.next() {
        if line.trim_end() == "#[cfg(test)]"
            && let Some(next) = lines.peek()
        {
            let next = next.trim_start();
            let item = next
                .strip_prefix("pub(crate) ")
                .or_else(|| next.strip_prefix("pub "))
                .unwrap_or(next);
            if item.starts_with("mod ") {
                return &text[..offset];
            }
        }
        offset += line.len();
    }
    text
}

/// The first call of an inexact operation that `line` holds, as its text.
fn inexact_call(line: &str) -> Option<String> {
    INEXACT
        .iter()
        .flat_map(|name| [format!(".{name}"), format!("::{name}")])
        // `art::trig::sin_cos` is the pure code's own; the method of the standard library is not.
        .chain([".sin_cos(".to_string()])
        .find(|call| line.contains(call))
}

/// Where the code of a file (`text` up to its tests) breaks a rule of the pure layer, as
/// `name:line: what`, at most once for each kind of fault on a line. `art` is whether the file is
/// of the art, which may not import the level either.
fn pure_faults(name: &str, text: &str, art: bool) -> Vec<String> {
    let first_in = |names: &[&str], line: &str| {
        names
            .iter()
            .find(|candidate| line.contains(**candidate))
            .map(|candidate| (*candidate).to_string())
    };
    let mut found = Vec::new();
    for (number, line) in code_of(text).lines().enumerate() {
        let faults = [
            first_in(&FORBIDDEN, &line.to_ascii_lowercase()),
            if art { first_in(&LEVEL, line) } else { None },
            first_in(&CLOCKS, line),
            inexact_call(line),
        ];
        for fault in faults.into_iter().flatten() {
            found.push(format!("{name}:{}: {fault}", number + 1));
        }
    }
    found
}

/// The faults of the file at `path`.
fn faults_of(path: &Path, art: bool) -> Vec<String> {
    let text = std::fs::read_to_string(path)
        .unwrap_or_else(|error| panic!("{} cannot be read: {error}", path.display()));
    pure_faults(&path.display().to_string(), &text, art)
}

#[test]
fn the_world_and_the_game_name_neither_the_graphics_nor_the_window_library() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut found = Vec::new();
    for layer in LAYERS {
        collect(&root.join(layer), &mut found);
    }
    assert!(
        found.is_empty(),
        "a layer names a library it must not know: {found:#?}"
    );
    assert!(
        root.join("src/world/mod.rs").is_file(),
        "the scan looks at the folder that holds the level"
    );
}

#[test]
fn the_scan_recognises_a_file_that_names_one() {
    let dir = std::env::temp_dir().join(format!("kf5-layers-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("deep")).unwrap();
    std::fs::write(
        dir.join("deep").join("a.rs"),
        "// draws with WGPU\nfn a() {}\n",
    )
    .unwrap();
    std::fs::write(dir.join("b.rs"), "use winit::event::Event;\n").unwrap();
    std::fs::write(dir.join("clean.rs"), "fn level() {}\n").unwrap();
    let mut found = Vec::new();
    collect(&dir, &mut found);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(
        found.iter().any(|f| f.ends_with("a.rs:1: wgpu")),
        "{found:?}"
    );
    assert!(
        found.iter().any(|f| f.ends_with("b.rs:1: winit")),
        "{found:?}"
    );
}

#[test]
fn the_art_the_font_and_the_world_use_no_library_clock_or_inexact_operation() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut art = Vec::new();
    rust_files(&root.join(ART), &mut art);
    assert!(
        root.join("src/art/mesh.rs").is_file() && root.join("src/art/trig.rs").is_file(),
        "the scan looks at the folder that holds the art"
    );
    assert!(art.len() >= 12, "{} files of the art", art.len());
    let mut found = Vec::new();
    for path in &art {
        found.extend(faults_of(path, true));
    }
    let mut font = Vec::new();
    rust_files(&root.join(FONT), &mut font);
    assert!(
        root.join("src/font/mod.rs").is_file() && root.join("src/font/strokes.rs").is_file(),
        "the scan looks at the folder that holds the font"
    );
    for path in &font {
        found.extend(faults_of(path, true));
    }
    let mut world = Vec::new();
    rust_files(&root.join(WORLD), &mut world);
    assert!(
        root.join("src/world/walk.rs").is_file() && world.len() >= 10,
        "{} files of the level",
        world.len()
    );
    for path in &world {
        if path
            .file_name()
            .is_some_and(|name| TEST_ONLY.iter().any(|only| name == *only))
        {
            continue;
        }
        found.extend(faults_of(path, false));
    }
    assert!(
        found.is_empty(),
        "pure code breaks a rule of its layer: {found:#?}"
    );
}

#[test]
fn the_pure_scan_finds_one_fault_of_each_kind_and_nothing_in_exact_code() {
    // A line of each kind, with the text the report gives for it.
    let faults = [
        ("use crate::world::path::Path;", "crate::world"),
        ("use super::super::world::terrain;", "super::super::world"),
        ("use crate::{art::mesh::Mesh, world::World};", "world::"),
        ("use wgpu::Device;", "wgpu"),
        ("// the window of WINIT", "winit"),
        ("let start = std::time::Instant::now();", "std::time"),
        ("let start = Instant::now();", "Instant::now"),
        ("let y = x.sin();", ".sin("),
        ("let y = f32::cos(x);", "::cos("),
        ("let a = y.atan2(x);", ".atan"),
        ("let a = x.powi(3);", ".powi("),
        ("let a = x.powf(2.5);", ".powf("),
        ("let a = x.exp();", ".exp("),
        ("let a = x.ln();", ".ln("),
        ("let a = x.log10();", ".log"),
        ("let a = x.hypot(y);", ".hypot("),
        ("let a = x.mul_add(y, z);", ".mul_add("),
        ("let a = x.cbrt();", ".cbrt("),
        ("let (s, c) = x.sin_cos();", ".sin_cos("),
    ];
    for (code, what) in faults {
        let found = pure_faults("plant.rs", &format!("fn f() {{}}\n{code}\n"), true);
        assert_eq!(found, [format!("plant.rs:2: {what}")], "{code}");
    }

    // The exactly rounded operations, and the art's own trigonometry, are the code's to use.
    let exact = "fn f(x: f32) -> f32 {\n    \
        let n = x.sqrt().floor().abs().round().clamp(0.0, 1.0).min(2.0);\n    \
        let (s, c) = sin_cos(x);\n    \
        let (t, u) = art::trig::sin_cos(x);\n    \
        n + s * c + t * u + x.to_radians() + maybe.expect(\"a number\")\n}\n";
    assert_eq!(pure_faults("exact.rs", exact, true), Vec::<String>::new());

    // The level imports itself.
    assert!(pure_faults("meshes.rs", "use crate::world::path;\n", false).is_empty());
    assert_eq!(
        pure_faults("meshes.rs", "use wgpu::Device;\n", false).len(),
        1
    );
}

#[test]
fn the_pure_scan_stops_at_the_test_module_and_at_nothing_else() {
    // Tests last: what they say is not the code's.
    let tests = "fn code() {}\n#[cfg(test)]\nmod tests {\n    fn t() { 1.0f32.sin(); }\n}\n";
    assert!(pure_faults("a.rs", tests, true).is_empty());
    let fixture =
        "fn code() {}\n#[cfg(test)]\npub(crate) mod fixture {\n    use std::time::Instant;\n}\n";
    assert!(pure_faults("a.rs", fixture, true).is_empty());

    // A `#[cfg(test)]` on one item leaves the code after it in the scan.
    let helper =
        "#[cfg(test)]\nfn helper() {}\nfn code() { 2.0f32.cos(); }\n#[cfg(test)]\nmod tests {}\n";
    assert_eq!(pure_faults("b.rs", helper, true), ["b.rs:3: .cos("]);
    let method = "impl A {\n    #[cfg(test)]\n    fn kept(&self) {}\n    fn code(&self) { 3.0f32.tan(); }\n}\n";
    assert_eq!(pure_faults("c.rs", method, true), ["c.rs:4: .tan("]);

    // The code before the tests is scanned to its last line, with or without a final newline.
    let last = "fn code() {}\nfn more() { 4.0f32.exp(); }";
    assert_eq!(pure_faults("d.rs", last, true), ["d.rs:2: .exp("]);
}
