//! The commands that write a file and open no window: `--screenshot`, the same renderer as the
//! window drawing into an image written as a PNG, and `--textures`, the sheet of every texture. The
//! same arguments always give the same file.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use anyhow::{Context, Result, anyhow};

use crate::actors::{equipment_frame, title_frame, title_view};
use crate::app::PAUSE_DIM;
use crate::art::sprites::SpriteId;
use crate::art::textures::{TextureId, sheet};
use crate::game::combat::Weapon;
use crate::game::items::{Loadout, Slot};
use crate::game::tuning::CUE_TURN_RATE;
use crate::menu::Row;
use crate::pixels::OVERLAY_LINES;
use crate::render::{Camera, Frame, Gpu, OverlayImage, PictureSize, Scene, render_image};
use crate::script;
use crate::ui::ending::EndingState;
use crate::ui::equipment::{Choice, EquipmentState};
use crate::ui::hud::{Hud, HudState};
use crate::ui::menu::MenuState;
use crate::ui::overlay::OverlayState;
use crate::ui::title::TitleState;
use crate::world::markers::ItemKind;
use crate::world::views::{self, View};

/// A screen `--screenshot` draws in place of a view, `--menu`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Menu {
    /// The equipment screen on `slot`, on the item the slot wears.
    Equipment { slot: Slot },
    /// The pause menu over the dimmed default view, with the HUD, on its first row, V-Sync on.
    Pause,
    /// The title over the dimmed forest.
    Title,
    /// The closing screen, its lines shown, over the black the ending fades to.
    Ending,
}

impl Menu {
    /// The names `--menu` takes.
    pub const NAMES: [&'static str; 4] = ["equipment", "pause", "title", "ending"];

    /// The menu `name` names, with `slot` for the equipment screen (the weapon's when none is
    /// given), or `None` for a name that is not one of [`Menu::NAMES`].
    pub fn named(name: &str, slot: Option<Slot>) -> Option<Menu> {
        match name {
            "equipment" => Some(Menu::Equipment {
                slot: slot.unwrap_or(Slot::Weapon),
            }),
            "pause" => Some(Menu::Pause),
            "title" => Some(Menu::Title),
            "ending" => Some(Menu::Ending),
            _ => None,
        }
    }
}

/// What `--screenshot` draws: which view of which seed's level, at what moment of the play clock,
/// into how big a picture; or a screen in place of the view.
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
    /// health with a full red bar and, where the moment shows one, the item's name (`item-get`) or
    /// what the stranger says (`stranger`).
    pub hud: bool,
    /// The weapon in hand, `--weapon`: drawn at rest in any view, and the one the swing of
    /// `ravine-fight` holds (the hatchet when none is given). `item-get` holds none: the item of
    /// its cue is in the view in the weapon's place. With a menu, the weapon worn (the hatchet when
    /// none is given).
    pub weapon: Option<Weapon>,
    /// The screen drawn in place of the view, which then reads neither `view`, `yaw` nor `hud`:
    /// its picture is the screen's preview and its overlay the screen, and `time` is the seconds
    /// the screen has been open (the play clock's seconds behind the pause menu and the title).
    pub menu: Option<Menu>,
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
            menu: None,
        }
    }

    /// The overlay for the picture's shape: what the window would draw over the same picture when
    /// the player is unhurt and the red bar is full, the HUD and, where the moment shows one, the
    /// item's name (`crate::script::item_name`) or what the stranger says
    /// (`crate::script::conversation`); or `None` for a shot without the HUD. A menu's
    /// overlay is the screen.
    pub fn overlay(&self, scene: &Scene) -> Result<Option<OverlayImage>> {
        if let Some(menu) = self.menu {
            return Ok(Some(self.menu_picture(menu, scene)?.1));
        }
        if !self.hud {
            return Ok(None);
        }
        let view = self.view(scene)?;
        let state = OverlayState {
            hud: HudState::new(1.0, 1.0, 0.0, 0.0, 0.0),
            item_name: script::item_name(&scene.world, &view),
            conversation: script::conversation(&scene.world, &view),
            ..OverlayState::default()
        };
        let hud = Hud::new(PictureSize::new(self.size, OVERLAY_LINES));
        Ok(Some(state.image(&hud)))
    }

    /// The frame of the view the shot names: the camera, the time and what moves in it (a moment of
    /// the game for the views `crate::script` plays), from the
    /// level the view stands in; or a menu's preview.
    pub fn frame(&self, scene: &Scene) -> Result<Frame> {
        if let Some(menu) = self.menu {
            return Ok(self.menu_picture(menu, scene)?.0);
        }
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

    /// The frame and the overlay of `menu`: the equipment screen on the shot's loadout
    /// ([`shot_loadout`]), the pause menu over the default view, the title, or the closing screen.
    fn menu_picture(&self, menu: Menu, scene: &Scene) -> Result<(Frame, OverlayImage)> {
        let overlay = PictureSize::new(self.size, OVERLAY_LINES);
        let image = |state: OverlayState| state.image(&Hud::new(overlay));
        Ok(match menu {
            Menu::Equipment { slot } => {
                let loadout = shot_loadout(self.weapon);
                let choice = Choice::at(slot, &loadout);
                equipment(&loadout, choice, self.size, self.lines, self.time)
            }
            Menu::Pause => {
                let view = views::named(&scene.world, views::DEFAULT)
                    .ok_or_else(|| anyhow!("the default view is missing"))?;
                let frame = Frame {
                    dim: PAUSE_DIM,
                    ..script::frame(&scene.world, &view, self.lines, self.time, self.weapon)
                };
                let state = OverlayState {
                    hud: HudState::new(1.0, 1.0, 0.0, 0.0, 0.0),
                    menu: Some(MenuState {
                        chosen: Row::Resume,
                        vsync: true,
                        hover: None,
                    }),
                    ..OverlayState::default()
                };
                (frame, image(state))
            }
            Menu::Title => {
                let frame = title_frame(&title_view(&scene.world), self.lines, self.time);
                let state = OverlayState {
                    title: Some(TitleState::default()),
                    ..OverlayState::default()
                };
                (frame, image(state))
            }
            Menu::Ending => {
                let view = views::named(&scene.world, views::DEFAULT)
                    .ok_or_else(|| anyhow!("the default view is missing"))?;
                // The picture is black, as the ending leaves it.
                let frame = Frame {
                    fade: 0.0,
                    ..Frame::new(Camera::from(view), self.lines)
                };
                let state = OverlayState {
                    ending: Some(EndingState {
                        lines: true,
                        hover: false,
                    }),
                    ..OverlayState::default()
                };
                (frame, image(state))
            }
        })
    }
}

/// The loadout `--menu equipment` shows: all six items taken, the cap, the coat and the boots
/// worn, and `weapon` worn (the hatchet when none is given), so the weapon slot has two items to
/// choose from and the mannequin is dressed.
pub fn shot_loadout(weapon: Option<Weapon>) -> Loadout {
    use ItemKind::{GraveMaul, HealingHerb, HideCap, PaddedCoat, RustedHatchet, WrappedBoots};
    Loadout::new(
        &[
            RustedHatchet,
            GraveMaul,
            HideCap,
            PaddedCoat,
            WrappedBoots,
            HealingHerb,
        ],
        &[HideCap, PaddedCoat, WrappedBoots],
    )
    .with_weapon(Some(weapon.unwrap_or(Weapon::Hatchet)))
}

/// The frame and the overlay of the equipment screen on `choice` of `loadout` for a picture of
/// `size` with `lines` lines, the screen open for `time` seconds: the item has turned
/// `CUE_TURN_RATE * time`. What the window draws (`Play::picture`, `Play::overlay_state`).
pub fn equipment(
    loadout: &Loadout,
    choice: Choice,
    size: (u32, u32),
    lines: u32,
    time: f32,
) -> (Frame, OverlayImage) {
    let overlay = PictureSize::new(size, OVERLAY_LINES);
    let state = EquipmentState::new(choice, loadout);
    let frame = equipment_frame(loadout, &state, overlay, lines, CUE_TURN_RATE * time);
    let screen = OverlayState {
        equipment: Some(state),
        ..OverlayState::default()
    };
    (frame, screen.image(&Hud::new(overlay)))
}

/// Draws the view `shot` names and writes it to `path` as a PNG.
pub fn screenshot(path: &Path, shot: &Shot) -> Result<()> {
    // The device first: a machine with no GPU says so at once, before the level is built.
    let gpu = Gpu::headless()?;
    let scene = Scene::build(shot.seed);
    // A menu's frame and overlay come from one state, made once: the screen's paint is the slow part.
    let (frame, overlay) = match shot.menu {
        Some(menu) => {
            let (frame, overlay) = shot.menu_picture(menu, &scene)?;
            (frame, Some(overlay))
        }
        None => (shot.frame(&scene)?, shot.overlay(&scene)?),
    };
    let pixels = render_image(&gpu, &scene, &frame, shot.size, overlay.as_ref())?;
    write_png(path, shot.size.0, shot.size.1, &pixels)?;
    let what = match shot.menu {
        Some(Menu::Equipment { slot }) => format!("the equipment screen on {slot:?}"),
        Some(Menu::Pause) => "the pause menu".to_owned(),
        Some(Menu::Title) => "the title".to_owned(),
        Some(Menu::Ending) => "the closing screen".to_owned(),
        None if shot.hud => format!("{}, with the HUD", shot.view),
        None => shot.view.clone(),
    };
    log::info!(
        "saved {} ({}x{}, {what})",
        path.display(),
        shot.size.0,
        shot.size.1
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::art::items::ItemShape;
    use crate::ui::equipment::layout;

    #[test]
    fn the_equipment_shot_hands_the_renderer_the_windows_of_the_screens_layout() {
        for size in [(1280, 720), (1920, 800), (960, 720), (2560, 1080)] {
            let loadout = shot_loadout(Some(Weapon::Maul));
            let (frame, overlay) = equipment(&loadout, Choice::open(&loadout), size, 540, 2.0);
            let canvas = PictureSize::new(size, OVERLAY_LINES);
            assert_eq!(overlay.size, canvas);
            let layout = layout(canvas);
            let preview = frame.preview.expect("a preview");
            assert_eq!(preview.item_window, layout.item_window(canvas), "{size:?}");
            assert_eq!(
                preview.figure_window,
                layout.figure_window(canvas),
                "{size:?}"
            );
            let item = preview.item.expect("the maul is shown");
            assert_eq!(item.shape, ItemShape::Maul);
            assert_eq!(
                item.turn,
                CUE_TURN_RATE * 2.0,
                "the turn of two seconds open"
            );
            assert_eq!(preview.gear.weapon, Some(ItemShape::Maul));
            assert_eq!(preview.gear.head, Some(ItemShape::HideCap));
            assert_eq!((frame.fade, frame.dim), (1.0, 1.0));
        }
    }

    #[test]
    fn the_shots_loadout_takes_everything_and_wears_the_cap_the_coat_the_boots_and_the_weapon() {
        let loadout = shot_loadout(None);
        for kind in [
            ItemKind::RustedHatchet,
            ItemKind::GraveMaul,
            ItemKind::HideCap,
            ItemKind::PaddedCoat,
            ItemKind::WrappedBoots,
            ItemKind::HealingHerb,
        ] {
            assert!(loadout.pack().contains(kind), "{kind:?}");
        }
        let worn = loadout.worn();
        assert_eq!(worn.weapon(), Some(Weapon::Hatchet));
        assert_eq!(worn.item(Slot::Head), Some(ItemKind::HideCap));
        assert_eq!(worn.item(Slot::Body), Some(ItemKind::PaddedCoat));
        assert_eq!(worn.item(Slot::Legs), Some(ItemKind::WrappedBoots));
        assert_eq!(
            shot_loadout(Some(Weapon::Maul)).worn().weapon(),
            Some(Weapon::Maul)
        );
        // An empty slot is shown with no item and the bare figure's part.
        let bare = Loadout::default();
        let (frame, _) = equipment(&bare, Choice::open(&bare), (1280, 720), 540, 0.0);
        let preview = frame.preview.expect("a preview");
        assert_eq!(preview.item, None);
        assert_eq!(preview.gear, crate::art::humanoid::Gear::NONE);
    }
}
