//! Helpers the integration tests share. Each test file uses some of them.
#![allow(dead_code)]

use std::ffi::OsStr;
use std::fs::{File, OpenOptions};
use std::io::BufReader;
use std::path::Path;
use std::process::{Command, Output};
use std::sync::{Mutex, MutexGuard};

/// The program the tests start.
pub const BINARY: &str = env!("CARGO_BIN_EXE_kf5");

/// Starts the program with `args` and waits for it to exit.
pub fn run<S: AsRef<OsStr>>(args: &[S]) -> Output {
    Command::new(BINARY)
        .args(args)
        .output()
        .expect("the binary starts")
}

pub fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

pub fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// A graphics backend the machine does not have: none has Metal on Windows, and none has Direct3D
/// 12 anywhere else.
pub fn missing_backend() -> &'static str {
    if cfg!(windows) { "metal" } else { "dx12" }
}

/// Reads an 8-bit RGBA PNG file, the format `--screenshot` and `--textures` write: its size and
/// its pixels.
pub fn read_png(path: &Path) -> ((u32, u32), Vec<u8>) {
    let decoder = png::Decoder::new(BufReader::new(File::open(path).expect("the file exists")));
    let mut reader = decoder.read_info().expect("a PNG");
    let mut rgba = vec![0; reader.output_buffer_size().expect("a known size")];
    let info = reader.next_frame(&mut rgba).expect("a frame");
    assert_eq!(info.color_type, png::ColorType::Rgba);
    assert_eq!(info.bit_depth, png::BitDepth::Eight);
    rgba.truncate(info.buffer_size());
    ((info.width, info.height), rgba)
}

/// Orders the threads of one test binary; the file lock orders the binaries.
static THREADS: Mutex<()> = Mutex::new(());

/// Held while a test uses a GPU device or opens a window; released when dropped.
pub struct GpuLock {
    _threads: MutexGuard<'static, ()>,
    file: File,
}

impl Drop for GpuLock {
    fn drop(&mut self) {
        // Closing the file would release the lock too; this says it.
        let _ = self.file.unlock();
    }
}

/// Waits until no other test holds the GPU, whether it runs in another thread of this binary or
/// in another test binary (or another `cargo test`), then holds it. Every test that opens a GPU
/// device or a window takes it, so a window that is slow to start is never slowed further by a
/// device opening beside it.
pub fn gpu_lock() -> GpuLock {
    let threads = THREADS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR"));
    std::fs::create_dir_all(folder).expect("the folder of the lock file");
    let path = folder.join("gpu-tests.lock");
    let file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(&path)
        .unwrap_or_else(|error| panic!("cannot open {}: {error}", path.display()));
    file.lock()
        .unwrap_or_else(|error| panic!("cannot lock {}: {error}", path.display()));
    GpuLock {
        _threads: threads,
        file,
    }
}
