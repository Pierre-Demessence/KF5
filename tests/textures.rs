//! Starts the real binary with `--textures`: the sheet of every texture, written without a window
//! or a GPU, so these tests run on any machine, a desktop session or not.

mod common;

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use common::{BINARY, missing_backend, read_png, run, stderr, stdout};
use kf5::art::sprites::SpriteId;
use kf5::art::textures::{SHEET_HEIGHT, SHEET_WIDTH, TextureId, sheet};

/// A path in the folder cargo gives the tests, named for this test and this run so no two tests
/// or runs meet; any file left from a run that stopped halfway is removed first.
fn scratch(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR"));
    std::fs::create_dir_all(folder).expect("the test folder");
    let path = folder.join(format!("kf5-textures-{}-{name}", std::process::id()));
    let _ = std::fs::remove_file(&path);
    path
}

/// Runs `--textures` into a new file and returns what it printed and the file's path.
fn paint_sheet(name: &str) -> (Output, PathBuf) {
    let path = scratch(name);
    let output = run(&[OsStr::new("--textures"), path.as_os_str()]);
    (output, path)
}

#[test]
fn the_sheet_is_a_png_of_the_sheet_and_every_texture_is_named_in_layer_order() {
    let (output, path) = paint_sheet("names.png");
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));

    let (size, rgba) = read_png(&path);
    assert_eq!(size, (SHEET_WIDTH, SHEET_HEIGHT));
    // Not `assert_eq!`: a difference would print megabytes.
    assert!(rgba == sheet().rgba, "the file is not the library's sheet");
    std::fs::remove_file(&path).expect("the sheet was written");

    let mut want: Vec<String> = TextureId::ALL
        .iter()
        .map(|id| format!("{} {}", id.layer(), id.name()))
        .collect();
    want.extend(
        SpriteId::ALL
            .iter()
            .map(|id| format!("sprite {}", id.name())),
    );
    let got: Vec<String> = stdout(&output).lines().map(str::to_owned).collect();
    assert_eq!(got, want);
    assert_eq!(got[0], "0 ravine cliff rock");
    assert_eq!(got[7], "7 weeping leaf strands");
    assert_eq!(got[18], "18 pale clouds");
    assert_eq!(got[19], "sprite mote");
}

#[test]
fn two_runs_write_the_same_bytes_and_print_the_same_lines() {
    let (first, first_path) = paint_sheet("first.png");
    let (second, second_path) = paint_sheet("second.png");
    assert_eq!(first.status.code(), Some(0), "{}", stderr(&first));
    assert_eq!(second.status.code(), Some(0), "{}", stderr(&second));
    let first_bytes = std::fs::read(&first_path).expect("the first sheet");
    let second_bytes = std::fs::read(&second_path).expect("the second sheet");
    std::fs::remove_file(&first_path).expect("the first sheet was written");
    std::fs::remove_file(&second_path).expect("the second sheet was written");
    assert!(first_bytes.starts_with(b"\x89PNG"));
    assert!(first_bytes == second_bytes, "the files differ");
    assert_eq!(stdout(&first), stdout(&second));
}

#[test]
fn the_sheet_needs_no_gpu() {
    // A graphics backend the machine does not have leaves the program no adapter to open (the
    // smoke tests show `--screenshot` failing on it), and `--textures` must not notice.
    let (normal, normal_path) = paint_sheet("with-a-gpu.png");
    let path = scratch("without-a-gpu.png");
    let output = Command::new(BINARY)
        .env("WGPU_BACKEND", missing_backend())
        .arg("--textures")
        .arg(&path)
        .output()
        .expect("the binary starts");
    assert_eq!(normal.status.code(), Some(0), "{}", stderr(&normal));
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let normal_bytes = std::fs::read(&normal_path).expect("the normal sheet");
    let bytes = std::fs::read(&path).expect("the sheet without a GPU");
    std::fs::remove_file(&normal_path).expect("the normal sheet was written");
    std::fs::remove_file(&path).expect("the sheet without a GPU was written");
    assert!(bytes == normal_bytes, "the files differ");
    assert_eq!(stdout(&output), stdout(&normal));
}

#[test]
fn a_missing_file_name_exits_2_with_the_usage_and_prints_nothing() {
    for args in [&["--textures"][..], &["--textures", ""]] {
        let output = run(args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        let text = stderr(&output);
        assert!(
            text.contains("error: --textures needs a file name"),
            "{args:?}: {text}"
        );
        assert!(text.contains("Usage: kf5 [options]"), "{args:?}: {text}");
        assert!(text.contains("--textures F"), "{args:?}: {text}");
        assert_eq!(stdout(&output), "", "{args:?}");
    }
}

#[test]
fn a_path_that_cannot_be_written_exits_1_with_its_message() {
    // The folder does not exist, so the file cannot be created.
    let path = scratch("missing-folder").join("sheet.png");
    let output = run(&[OsStr::new("--textures"), path.as_os_str()]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let text = stderr(&output);
    assert!(text.contains("error: cannot create "), "{text}");
    assert!(text.contains("sheet.png"), "{text}");
    assert!(!path.exists());
    assert_eq!(
        stdout(&output),
        "",
        "nothing is named when nothing was written"
    );
}

#[test]
fn the_textures_do_not_go_with_a_screenshot() {
    let sheet_path = scratch("never-sheet.png");
    let shot_path = scratch("never-shot.png");
    for args in [
        [
            OsStr::new("--textures"),
            sheet_path.as_os_str(),
            OsStr::new("--screenshot"),
            shot_path.as_os_str(),
        ],
        [
            OsStr::new("--screenshot"),
            shot_path.as_os_str(),
            OsStr::new("--textures"),
            sheet_path.as_os_str(),
        ],
    ] {
        let output = run(&args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        let text = stderr(&output);
        assert!(
            text.contains("error: --textures cannot be combined with --screenshot"),
            "{text}"
        );
        assert!(text.contains("Usage: kf5 [options]"), "{text}");
        assert!(
            !sheet_path.exists() && !shot_path.exists(),
            "nothing is drawn"
        );
    }
}
