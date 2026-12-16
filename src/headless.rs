//! The commands that write a file and open no window: `--screenshot`, the same renderer as the
//! window drawing into an image written as a PNG, and `--textures`, the sheet of every texture. The
//! same arguments always give the same file.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use anyhow::{Context, Result};

use crate::art::sprites::SpriteId;
use crate::art::textures::{TextureId, sheet};
use crate::render::test_scene::camera_at;
use crate::render::{Frame, Gpu, render_image};

/// Draws the view into an image of `size` (width, height) pixels, with a picture of `lines` lines,
/// and writes it to `path` as a PNG.
pub fn screenshot(path: &Path, size: (u32, u32), lines: u32) -> Result<()> {
    let gpu = Gpu::headless()?;
    let frame = Frame::new(camera_at(0.0), lines);
    let pixels = render_image(&gpu, &frame, size, None)?;
    write_png(path, size.0, size.1, &pixels)?;
    log::info!("saved {} ({}x{})", path.display(), size.0, size.1);
    Ok(())
}

/// Paints every texture and writes the sheet of them (`art::textures::sheet`) to `path` as a PNG;
/// it needs no GPU. Once the file is written it names each texture on `out`, one line each: the
/// layer and the name for a texture, in layer order, then `sprite` and the name for each sprite.
pub fn textures(path: &Path, out: &mut impl Write) -> Result<()> {
    let sheet = sheet();
    write_png(path, sheet.width, sheet.height, &sheet.rgba)?;
    for id in TextureId::ALL {
        writeln!(out, "{} {}", id.layer(), id.name())?;
    }
    for id in SpriteId::ALL {
        writeln!(out, "sprite {}", id.name())?;
    }
    log::info!(
        "saved {} ({}x{})",
        path.display(),
        sheet.width,
        sheet.height
    );
    Ok(())
}

/// Writes tightly packed `Rgba8` rows, top row first, to `path` as a PNG.
pub fn write_png(path: &Path, width: u32, height: u32, rgba: &[u8]) -> Result<()> {
    let file = File::create(path).with_context(|| format!("cannot create {}", path.display()))?;
    let mut encoder = png::Encoder::new(BufWriter::new(file), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(rgba)?;
    writer
        .finish()
        .with_context(|| format!("cannot write {}", path.display()))
}
