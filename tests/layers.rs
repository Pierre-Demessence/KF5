//! The layers of the code (`AGENTS.md`, Invariants): `src/world/` and `src/game/` know nothing of
//! the graphics library or of the window library. They take input and fixed steps and give data
//! and events, so they can be tested with neither a GPU nor a window. The check is a scan of their
//! text for the two names, comments included: a name in a comment is the first step toward a use.

use std::path::Path;

/// The names no file of the layers may hold, in any letter case.
const FORBIDDEN: [&str; 2] = ["wgpu", "winit"];

/// The folders of the layers, from the project's root. A folder that does not exist yet is
/// skipped, so the check holds for `src/game/` from the day it is made.
const LAYERS: [&str; 2] = ["src/world", "src/game"];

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
