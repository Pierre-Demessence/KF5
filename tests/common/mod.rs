//! Helpers the integration tests share.

use std::fs::{File, OpenOptions};
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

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
