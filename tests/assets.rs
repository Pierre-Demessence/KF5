//! The game ships no image, model or font file: every texture and shape comes from code
//! (`docs/decisions.md` D2). Its sounds are found files, and a sound file is refused too until
//! M1.11b adds the first.

use std::path::Path;

/// The extensions of the files an asset pipeline holds, in this order: images and textures (the
/// formats of editors included), models and scenes, fonts, and sounds and music (the tracker
/// formats included).
const FORBIDDEN: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "bmp", "tga", "webp", "ico", "svg", "dds", "ktx", "ktx2", "hdr",
    "tif", "tiff", "exr", "psd", "pcx", "xcf", "jp2", "avif", "heic", "obj", "gltf", "glb", "fbx",
    "dae", "stl", "ply", "3ds", "blend", "usd", "usdz", "ttf", "otf", "woff", "woff2", "fnt",
    "eot", "wav", "ogg", "mp3", "flac", "mid", "opus", "m4a", "aac", "aiff", "wma", "mod", "xm",
    "it", "s3m",
];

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
        let extension = path
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        if FORBIDDEN.contains(&extension.as_str()) {
            found.push(path.display().to_string());
        }
    }
}

#[test]
fn no_asset_files_exist_under_src_or_assets() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut found = Vec::new();
    for folder in ["src", "assets"] {
        collect(&root.join(folder), &mut found);
    }
    assert!(found.is_empty(), "asset files found: {found:?}");
}

#[test]
fn the_scan_recognises_an_asset_file() {
    let dir = std::env::temp_dir().join(format!("kf5-assets-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("deep")).unwrap();
    std::fs::write(dir.join("deep").join("Wall.PNG"), b"").unwrap();
    std::fs::write(dir.join("code.rs"), b"").unwrap();
    let mut found = Vec::new();
    collect(&dir, &mut found);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(found.len(), 1, "{found:?}");
}
