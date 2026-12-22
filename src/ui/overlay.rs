//! Everything the overlay shows at once: the HUD, and over it what a moment of the game adds, which
//! is the prompt and the hint, the item cue's name or what the stranger says, and the pause menu; or
//! the equipment screen, the title or the closing screen, in place of all of it. [`OverlayState`]
//! says what is shown and [`OverlayState::image`] draws it; the window keeps the image and makes
//! it again only when the state changes (`src/app.rs`). Pure.

use super::conversation;
use super::cue;
use super::ending::{self, EndingState};
use super::equipment::{self, EquipmentState};
use super::hud::{Hud, HudState};
use super::menu::{self, MenuState};
use super::notices;
use super::title::{self, TitleState};
use crate::game::dialogue::DialogueView;
use crate::game::story::{Hint, Prompt};
use crate::pixels::Canvas;
use crate::render::OverlayImage;

/// What the overlay shows. Two states that compare equal draw the same pixels, so the window makes
/// the image again, and uploads it, only when the state changed.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OverlayState {
    /// The HUD's parts.
    pub hud: HudState,
    /// The name of the item the pickup cue holds, from the end of the item's float to the end of the
    /// cue (`CueView::name`): drawn under the item, centred.
    pub item_name: Option<&'static str>,
    /// What the action key does at the thing before the player: drawn low in the view.
    pub prompt: Option<Prompt>,
    /// The hint that shows, under the prompt.
    pub hint: Option<Hint>,
    /// What the stranger is saying, as much of it as has typed in: drawn at the foot of the view.
    pub conversation: Option<DialogueView>,
    /// The equipment screen while it is open: drawn over the whole overlay in place of the HUD and
    /// the name, with its two windows left transparent for the preview's models.
    pub equipment: Option<EquipmentState>,
    /// The title while it shows: drawn alone over the picture of the forest, with no HUD.
    pub title: Option<TitleState>,
    /// The closing screen once the player has stepped through the gate: drawn in place of the HUD,
    /// and not while the pause menu is open.
    pub ending: Option<EndingState>,
    /// The pause menu while it is open: drawn over the HUD.
    pub menu: Option<MenuState>,
}

impl OverlayState {
    /// The overlay image of the size `hud` was made for: the equipment screen when it is open, the
    /// title when it shows, the closing screen or the pause menu alone once the game is over, or the
    /// HUD and over it what the state adds. A state that adds
    /// nothing is the HUD's own image (`Hud::overlay`), byte for byte, since that is the image it
    /// returns.
    pub fn image(&self, hud: &Hud) -> OverlayImage {
        if let Some(screen) = &self.equipment {
            let mut canvas = Canvas::new(hud.size());
            equipment::draw(&mut canvas, screen);
            return canvas.finish();
        }
        if let Some(screen) = &self.title {
            let mut canvas = Canvas::new(hud.size());
            title::draw(&mut canvas, screen);
            return canvas.finish();
        }
        if let Some(screen) = &self.ending {
            let mut canvas = Canvas::new(hud.size());
            // The menu takes the screen's place: its panel would cut the sentences.
            match &self.menu {
                Some(open) => menu::draw(&mut canvas, open),
                None => ending::draw(&mut canvas, screen),
            }
            return canvas.finish();
        }
        let hud_alone = OverlayState {
            hud: self.hud,
            ..OverlayState::default()
        };
        if *self == hud_alone {
            return hud.overlay(&self.hud);
        }
        let mut canvas = Canvas::new(hud.size());
        hud.draw(&mut canvas, &self.hud);
        if let Some(name) = self.item_name {
            cue::draw(&mut canvas, name);
        }
        if let Some(prompt) = self.prompt {
            notices::draw_prompt(&mut canvas, prompt);
        }
        if let Some(hint) = self.hint {
            notices::draw_hint(&mut canvas, hint);
        }
        if let Some(said) = &self.conversation {
            conversation::draw(&mut canvas, said);
        }
        if let Some(open) = &self.menu {
            menu::draw(&mut canvas, open);
        }
        canvas.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::PictureSize;

    const SMALL: PictureSize = PictureSize {
        width: 320,
        height: 180,
    };

    fn state(item_name: Option<&'static str>) -> OverlayState {
        OverlayState {
            hud: HudState::new(0.75, 0.5, 0.0, 0.0, 0.0),
            item_name,
            ..OverlayState::default()
        }
    }

    fn screen() -> EquipmentState {
        use crate::game::items::Loadout;
        use crate::ui::equipment::Choice;
        use crate::world::markers::ItemKind;
        let loadout = Loadout::new(&[ItemKind::GraveMaul], &[ItemKind::RustedHatchet]);
        EquipmentState::new(Choice::open(&loadout), &loadout)
    }

    #[test]
    fn the_equipment_screen_is_drawn_in_place_of_the_hud_and_the_name() {
        let hud = Hud::new(SMALL);
        let open = OverlayState {
            equipment: Some(screen()),
            ..state(Some("Hide Cap"))
        };
        let mut canvas = Canvas::new(SMALL);
        equipment::draw(&mut canvas, &screen());
        assert!(open.image(&hud) == canvas.finish());
        let other_hud = OverlayState {
            hud: HudState::default(),
            ..open
        };
        assert!(
            open.image(&hud) == other_hud.image(&hud),
            "the HUD is not drawn"
        );
        assert_ne!(open, state(Some("Hide Cap")));
    }

    fn open_menu() -> MenuState {
        MenuState {
            chosen: crate::menu::Row::Vsync,
            vsync: false,
            hover: Some(crate::menu::Row::Quit),
        }
    }

    #[test]
    fn the_pause_menu_is_drawn_over_the_hud_and_the_name() {
        let hud = Hud::new(SMALL);
        let open = OverlayState {
            menu: Some(open_menu()),
            ..state(Some("Hide Cap"))
        };
        let mut canvas = Canvas::new(SMALL);
        hud.draw(&mut canvas, &open.hud);
        cue::draw(&mut canvas, "Hide Cap");
        menu::draw(&mut canvas, &open_menu());
        assert!(open.image(&hud) == canvas.finish());
        let plain = state(None).image(&hud);
        assert!(open.image(&hud) != plain);
        // The HUD, at the top left, shows round the menu in the middle.
        let corner = hud.layout().whole;
        let (x, y) = (corner.x + corner.w / 2, corner.y + corner.h / 2);
        let at = (y as usize * SMALL.width as usize + x as usize) * 4;
        assert_eq!(open.image(&hud).rgba[at..at + 4], plain.rgba[at..at + 4]);
        assert_ne!(open, state(Some("Hide Cap")));
    }

    #[test]
    fn what_the_stranger_says_is_drawn_over_the_hud_and_under_the_pause_menu() {
        let hud = Hud::new(SMALL);
        let said = DialogueView {
            line: "You carry nothing.",
            letters: 9,
        };
        let talking = OverlayState {
            conversation: Some(said),
            ..state(None)
        };
        let mut canvas = Canvas::new(SMALL);
        hud.draw(&mut canvas, &talking.hud);
        conversation::draw(&mut canvas, &said);
        assert!(talking.image(&hud) == canvas.finish());
        let paused = OverlayState {
            menu: Some(open_menu()),
            ..talking
        };
        let mut canvas = Canvas::new(SMALL);
        hud.draw(&mut canvas, &talking.hud);
        conversation::draw(&mut canvas, &said);
        menu::draw(&mut canvas, &open_menu());
        assert!(paused.image(&hud) == canvas.finish());
        let next = DialogueView {
            letters: 10,
            ..said
        };
        assert_ne!(
            talking,
            OverlayState {
                conversation: Some(next),
                ..talking
            },
            "each letter is another state"
        );
    }

    #[test]
    fn the_prompt_and_the_hint_are_drawn_over_the_hud_each_on_its_own_or_together() {
        let hud = Hud::new(SMALL);
        for (prompt, hint) in [
            (Some(Prompt::Take), None),
            (None, Some(Hint::Pack)),
            (Some(Prompt::Talk), Some(Hint::Walk)),
        ] {
            let shown = OverlayState {
                prompt,
                hint,
                ..state(None)
            };
            let mut canvas = Canvas::new(SMALL);
            hud.draw(&mut canvas, &shown.hud);
            if let Some(prompt) = prompt {
                notices::draw_prompt(&mut canvas, prompt);
            }
            if let Some(hint) = hint {
                notices::draw_hint(&mut canvas, hint);
            }
            assert!(shown.image(&hud) == canvas.finish());
            assert_ne!(shown, state(None));
        }
    }

    #[test]
    fn the_title_is_drawn_alone_and_in_place_of_the_hud() {
        let hud = Hud::new(SMALL);
        let showing = OverlayState {
            title: Some(TitleState { hover: true }),
            ..state(Some("Hide Cap"))
        };
        let mut canvas = Canvas::new(SMALL);
        title::draw(&mut canvas, &TitleState { hover: true });
        assert!(showing.image(&hud) == canvas.finish());
        let other_hud = OverlayState {
            hud: HudState::default(),
            ..showing
        };
        assert!(showing.image(&hud) == other_hud.image(&hud), "no HUD");
        let lit = OverlayState {
            title: Some(TitleState { hover: false }),
            ..showing
        };
        assert_ne!(showing, lit, "the lit prompt is another state");
        assert!(showing.image(&hud) != lit.image(&hud));
    }

    #[test]
    fn the_closing_screen_is_drawn_in_place_of_the_hud_and_gives_way_to_the_pause_menu() {
        let hud = Hud::new(SMALL);
        let screen = EndingState {
            lines: true,
            hover: false,
        };
        let ended = OverlayState {
            ending: Some(screen),
            ..state(Some("Hide Cap"))
        };
        let mut canvas = Canvas::new(SMALL);
        ending::draw(&mut canvas, &screen);
        assert!(ended.image(&hud) == canvas.finish(), "no HUD and no name");
        let paused = OverlayState {
            menu: Some(open_menu()),
            ..ended
        };
        // The panel is narrower than the sentences: they would stick out of it, cut.
        let mut canvas = Canvas::new(SMALL);
        menu::draw(&mut canvas, &open_menu());
        assert!(paused.image(&hud) == canvas.finish(), "the menu alone");
        assert_ne!(ended, paused);
    }

    #[test]
    fn the_equipment_screen_comes_before_the_title_and_the_menu() {
        let hud = Hud::new(SMALL);
        let both = OverlayState {
            equipment: Some(screen()),
            title: Some(TitleState::default()),
            menu: Some(open_menu()),
            ..state(None)
        };
        let alone = OverlayState {
            equipment: Some(screen()),
            ..OverlayState::default()
        };
        assert!(both.image(&hud) == alone.image(&hud));
    }

    #[test]
    fn with_no_name_the_overlay_is_the_huds_image_byte_for_byte() {
        let hud = Hud::new(SMALL);
        let shown = state(None);
        assert!(shown.image(&hud) == hud.overlay(&shown.hud));
        let drained = OverlayState::default();
        assert!(drained.image(&hud) == hud.overlay(&HudState::default()));
    }

    #[test]
    fn a_name_is_drawn_over_the_hud_and_changes_nothing_else() {
        let hud = Hud::new(SMALL);
        let plain = state(None).image(&hud);
        let named = state(Some("Rusted Hatchet")).image(&hud);
        assert_eq!(plain.size, named.size);
        let name = cue::bounds("Rusted Hatchet", SMALL).expect("a box");
        let mut changed = 0;
        for y in 0..SMALL.height as i32 {
            for x in 0..SMALL.width as i32 {
                let at = (y as usize * SMALL.width as usize + x as usize) * 4;
                if plain.rgba[at..at + 4] != named.rgba[at..at + 4] {
                    changed += 1;
                    assert!(
                        (name.x - 3..name.x + name.w + 6).contains(&x)
                            && (name.y - 3..name.y + name.h + 6).contains(&y),
                        "({x}, {y}) changed outside the name's box {name:?}"
                    );
                }
            }
        }
        assert!(changed > 100, "{changed} pixels changed");
        let hud_box = hud.layout().whole;
        assert!(
            name.y > hud_box.y + hud_box.h,
            "the name lies under the HUD, which is at the top left"
        );
    }

    #[test]
    fn two_states_are_equal_when_they_show_the_same() {
        assert_eq!(state(Some("Hide Cap")), state(Some("Hide Cap")));
        assert_ne!(state(Some("Hide Cap")), state(None));
        assert_ne!(state(Some("Hide Cap")), state(Some("Grave Maul")));
    }
}
