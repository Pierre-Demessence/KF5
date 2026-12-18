//! The commands that write a file and open no window: `--screenshot`, the same renderer as the
//! window drawing into an image written as a PNG, and `--textures`, the sheet of every texture. The
//! same arguments always give the same file.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use anyhow::{Context, Result, anyhow};

use crate::art::sprites::SpriteId;
use crate::art::textures::{TextureId, sheet};
use crate::game::combat::Weapon;
use crate::pixels::OVERLAY_LINES;
use crate::render::{Frame, Gpu, OverlayImage, PictureSize, Scene, render_image};
use crate::script;
use crate::ui::hud::{Hud, HudState};
use crate::ui::overlay::OverlayState;
use crate::world::views::{self, View};

/// What `--screenshot` draws: which view of which seed's level, at what moment of the play clock,
/// into how big a picture.
#[derive(Clone, Debug, PartialEq)]
pub struct Shot {
    /// The picture's size in pixels (width, height).
    pub size: (u32, u32),
    /// The lines of the 3D picture, which is enlarged to `size`.
    pub lines: u32,
    /// The seed of the level's scatter of trees, rocks and motes.
    pub seed: u64,
    /// The name of the view, one of [`views::NAMES`].
    pub view: String,
    /// The play clock's seconds, which the lights flicker, the clouds drift and the motes and sparks
    /// move by.
    pub time: f32,
    /// Where the camera looks instead of the view's own way, in degrees clockwise from north.
    pub yaw: Option<f32>,
    /// Whether the overlay is drawn over the picture, as it is in the window: the HUD at full
    /// health with a full red bar and, where the moment shows one (`item-get`), the item's name.
    pub hud: bool,
    /// The weapon in hand, `--weapon`: drawn at rest in any view, and the one the swing of
    /// `ravine-fight` holds (the hatchet when none is given). `item-get` holds none: the item of
    /// its cue is in the view in the weapon's place.
    pub weapon: Option<Weapon>,
}

impl Shot {
    /// The default view of the level of `seed` at time 0, looking the way the view does, with no
    /// HUD.
    pub fn new(size: (u32, u32), lines: u32, seed: u64) -> Shot {
        Shot {
            size,
            lines,
            seed,
            view: views::DEFAULT.to_owned(),
            time: 0.0,
            yaw: None,
            hud: false,
            weapon: None,
        }
    }

    /// The overlay for the picture's shape: what the window would draw over the same picture when
    /// the player is unhurt and the red bar is full, the HUD and, where the moment shows one, the
    /// item's name (`crate::script::item_name`); or `None` for a shot without the HUD.
    pub fn overlay(&self, scene: &Scene) -> Result<Option<OverlayImage>> {
        if !self.hud {
            return Ok(None);
        }
        let view = self.view(scene)?;
        let state = OverlayState {
            hud: HudState::new(1.0, 1.0, 0.0, 0.0, 0.0),
            item_name: script::item_name(&scene.world, &view),
        };
        let hud = Hud::new(PictureSize::new(self.size, OVERLAY_LINES));
        Ok(Some(state.image(&hud)))
    }

    /// The frame of the view the shot names: the camera, the time and what moves in it (a moment of
    /// the game for `ravine-monster`, `ravine-fight` and `item-get`, `crate::script`), from the
    /// level the view stands in.
    pub fn frame(&self, scene: &Scene) -> Result<Frame> {
        let view = self.view(scene)?;
        Ok(script::frame(
            &scene.world,
            &view,
            self.lines,
            self.time,
            self.weapon,
        ))
    }

    /// The view the shot names, looking the way the shot says.
    fn view(&self, scene: &Scene) -> Result<View> {
        let mut view = views::named(&scene.world, &self.view).ok_or_else(|| {
            anyhow!(
                "no view called '{}': the views are {}",
                self.view,
                views::NAMES.join(", ")
            )
        })?;
        if let Some(degrees) = self.yaw {
            view.yaw = degrees.to_radians();
        }
        Ok(view)
    }
}

/// Draws the view `shot` names and writes it to `path` as a PNG.
pub fn screenshot(path: &Path, shot: &Shot) -> Result<()> {
    // The device first: a machine with no GPU says so at once, before the level is built.
    let gpu = Gpu::headless()?;
    let scene = Scene::build(shot.seed);
    let frame = shot.frame(&scene)?;
    let overlay = shot.overlay(&scene)?;
    let pixels = render_image(&gpu, &scene, &frame, shot.size, overlay.as_ref())?;
    write_png(path, shot.size.0, shot.size.1, &pixels)?;
    log::info!(
        "saved {} ({}x{}, {}{})",
        path.display(),
        shot.size.0,
        shot.size.1,
        shot.view,
        if shot.hud { ", with the HUD" } else { "" }
    );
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
