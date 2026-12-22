//! Helpers the integration tests share. Each test file uses some of them.
#![allow(dead_code)]

use std::ffi::OsStr;
use std::fs::{File, OpenOptions};
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::{Mutex, MutexGuard, OnceLock};

use kf5::headless::write_png;
use kf5::render::{Gpu, Scene};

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

/// A picture read back from the GPU or a file: 8-bit RGBA, row by row, top row first.
pub struct Image {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

impl Image {
    pub fn new((width, height): (u32, u32), rgba: Vec<u8>) -> Self {
        assert_eq!(rgba.len(), width as usize * height as usize * 4);
        Self {
            width: width as usize,
            height: height as usize,
            rgba,
        }
    }

    /// Every pixel, row by row, top row first.
    pub fn pixels(&self) -> &[[u8; 4]] {
        self.rgba.as_chunks::<4>().0
    }

    pub fn pixel(&self, x: usize, y: usize) -> [u8; 4] {
        self.pixels()[y * self.width + x]
    }

    /// 0.2126 R + 0.7152 G + 0.0722 B, from 0 to 255.
    pub fn luminance(&self, x: usize, y: usize) -> f32 {
        let [r, g, b, _] = self.pixel(x, y);
        0.2126 * f32::from(r) + 0.7152 * f32::from(g) + 0.0722 * f32::from(b)
    }

    pub fn distinct_colours(&self) -> usize {
        self.pixels()
            .iter()
            .collect::<std::collections::HashSet<_>>()
            .len()
    }
}

/// The device every test of a binary draws with, opened once; `None` when the machine has no
/// adapter.
pub fn shared_gpu() -> Option<&'static Gpu> {
    static GPU: OnceLock<Option<Gpu>> = OnceLock::new();
    GPU.get_or_init(|| match Gpu::headless() {
        Ok(gpu) => Some(gpu),
        Err(error) if error.to_string() == "no GPU adapter found" => None,
        Err(error) => panic!("the GPU did not open: {error:#}"),
    })
    .as_ref()
}

/// Runs `test` with the GPU while holding the lock, or says that it was skipped.
pub fn with_gpu(test: impl FnOnce(&Gpu)) {
    let _lock = gpu_lock();
    match shared_gpu() {
        Some(gpu) => test(gpu),
        None => eprintln!("skipped: no GPU adapter"),
    }
}

/// The level of seed 1, its meshes and the textures, made once for every test of a binary: it
/// takes a second or so and no test changes it.
pub fn shared_scene() -> &'static Scene {
    static SCENE: OnceLock<Scene> = OnceLock::new();
    SCENE.get_or_init(|| Scene::build(1))
}

/// Where a check writes the picture it draws: under `target/shots/`, which git ignores.
pub fn shot_path(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/shots");
    std::fs::create_dir_all(&folder).expect("the folder of the pictures");
    folder.join(name)
}

/// Reads an 8-bit RGBA PNG file, the format `--screenshot` writes.
pub fn read_image(path: &Path) -> Image {
    let (size, rgba) = read_png(path);
    Image::new(size, rgba)
}

/// Writes `image` as `name` under `target/shots/`.
pub fn save(name: &str, image: &Image) {
    write_png(
        &shot_path(name),
        image.width as u32,
        image.height as u32,
        &image.rgba,
    )
    .expect("the picture is written");
}

/// `cells`, all of one size, in rows of `columns` with a pale line of 4 pixels between them.
pub fn sheet(cells: &[Image], columns: usize) -> Image {
    const GAP: usize = 4;
    let (cell_width, cell_height) = (cells[0].width, cells[0].height);
    let rows = cells.len().div_ceil(columns);
    let width = columns * cell_width + (columns - 1) * GAP;
    let height = rows * cell_height + (rows - 1) * GAP;
    let mut rgba = [90, 90, 96, 255].repeat(width * height);
    for (index, cell) in cells.iter().enumerate() {
        let (left, top) = (
            (index % columns) * (cell_width + GAP),
            (index / columns) * (cell_height + GAP),
        );
        for y in 0..cell_height {
            let to = ((top + y) * width + left) * 4;
            let from = y * cell_width * 4;
            rgba[to..to + cell_width * 4].copy_from_slice(&cell.rgba[from..from + cell_width * 4]);
        }
    }
    Image::new((width as u32, height as u32), rgba)
}

/// One layer of one mip level of `texture`, which is `COPY_SRC`, read back from the GPU: a square
/// of `side` texels of four bytes each, tightly packed.
pub fn read_layer(
    gpu: &Gpu,
    texture: &wgpu::Texture,
    layer: u32,
    level: u32,
    aspect: wgpu::TextureAspect,
    side: u32,
) -> Vec<u8> {
    let row = side * 4;
    let padded = row.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("texture readback"),
        size: u64::from(padded) * u64::from(side),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("texture copy"),
        });
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: level,
            origin: wgpu::Origin3d {
                x: 0,
                y: 0,
                z: layer,
            },
            aspect,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded),
                rows_per_image: Some(side),
            },
        },
        wgpu::Extent3d {
            width: side,
            height: side,
            depth_or_array_layers: 1,
        },
    );
    gpu.queue.submit([encoder.finish()]);
    let (sender, receiver) = std::sync::mpsc::channel();
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
    gpu.device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("the copy finishes");
    receiver
        .recv()
        .expect("the callback runs")
        .expect("the buffer maps");
    let mapped = buffer.slice(..).get_mapped_range().expect("a mapped range");
    let mut bytes = Vec::with_capacity((row * side) as usize);
    for rows in mapped.chunks_exact(padded as usize) {
        bytes.extend_from_slice(&rows[..row as usize]);
    }
    bytes
}
