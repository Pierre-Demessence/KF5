//! Every string the game shows. They live in one file so that one list, [`ALL`], holds them all and
//! the tests walk it: every character of every string has a glyph in `src/font/strokes.rs`, and a line wraps
//! at its box's width without cutting a word (`docs/plans/prototype.md` AC23). A string added to
//! the `texts!` list below is in [`ALL`] at once, so adding one is a line. Pure.

use super::items::Slot;
use crate::world::markers::ItemKind;

/// Declares the strings: each `NAME = "text";` becomes a constant of that name, and [`ALL`] lists
/// them all.
macro_rules! texts {
    ($($(#[$doc:meta])* $name:ident = $text:expr;)+) => {
        $($(#[$doc])* pub const $name: &str = $text;)+

        /// Every string of this file, for the tests that walk them.
        pub const ALL: &[&str] = &[$($name),+];
    };
}

texts! {
    // The items' names (`docs/design/gameplay.md`, Items and equipment).
    RUSTED_HATCHET = "Rusted Hatchet";
    GRAVE_MAUL = "Grave Maul";
    HIDE_CAP = "Hide Cap";
    PADDED_COAT = "Padded Coat";
    WRAPPED_BOOTS = "Wrapped Boots";
    HEALING_HERB = "Healing Herb";
    // The four slots' names.
    SLOT_WEAPON = "Weapon";
    SLOT_HEAD = "Head";
    SLOT_BODY = "Body";
    SLOT_LEGS = "Legs";
    // The equipment screen (`src/ui/equipment.rs`): the action key's cap and what it does to the
    // shown item, the mark on the worn one, what an empty slot shows, and the load.
    KEY_ACT = "E";
    WEAR = "Wear";
    TAKE_OFF = "Take off";
    WORN = "Worn";
    NOTHING = "Nothing";
    LOAD = "Load";
    TOO_HEAVY = "Too heavy to run";
    // The title (`src/ui/title.rs`): the game's name, a placeholder, and its one prompt.
    GAME_NAME = "HOLLOW GATE";
    PRESS_ENTER = "PRESS ENTER";
    // The pause menu (`src/ui/menu.rs`): its heading, its rows and the two states of V-Sync.
    PAUSED = "Paused";
    RESUME = "Resume";
    VSYNC = "V-Sync";
    QUIT = "Quit";
    ON = "On";
    OFF = "Off";
}

/// The name of `kind`: the one the pickup cue shows under the item, and the equipment screen.
pub const fn item_name(kind: ItemKind) -> &'static str {
    match kind {
        ItemKind::RustedHatchet => RUSTED_HATCHET,
        ItemKind::GraveMaul => GRAVE_MAUL,
        ItemKind::HideCap => HIDE_CAP,
        ItemKind::PaddedCoat => PADDED_COAT,
        ItemKind::WrappedBoots => WRAPPED_BOOTS,
        ItemKind::HealingHerb => HEALING_HERB,
    }
}

/// The name of `slot`.
pub const fn slot_name(slot: Slot) -> &'static str {
    match slot {
        Slot::Weapon => SLOT_WEAPON,
        Slot::Head => SLOT_HEAD,
        Slot::Body => SLOT_BODY,
        Slot::Legs => SLOT_LEGS,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KINDS: [ItemKind; 6] = [
        ItemKind::RustedHatchet,
        ItemKind::GraveMaul,
        ItemKind::HideCap,
        ItemKind::PaddedCoat,
        ItemKind::WrappedBoots,
        ItemKind::HealingHerb,
    ];
    const SLOTS: [Slot; 4] = [Slot::Weapon, Slot::Head, Slot::Body, Slot::Legs];

    #[test]
    fn the_six_items_have_the_names_of_the_items_table() {
        let names: Vec<&str> = KINDS.iter().map(|&kind| item_name(kind)).collect();
        assert_eq!(
            names,
            [
                "Rusted Hatchet",
                "Grave Maul",
                "Hide Cap",
                "Padded Coat",
                "Wrapped Boots",
                "Healing Herb"
            ]
        );
    }

    #[test]
    fn the_four_slots_have_their_names() {
        let names: Vec<&str> = SLOTS.iter().map(|&slot| slot_name(slot)).collect();
        assert_eq!(names, ["Weapon", "Head", "Body", "Legs"]);
    }

    #[test]
    fn every_name_is_listed_and_no_string_is_empty_or_listed_twice() {
        for name in KINDS
            .iter()
            .map(|&kind| item_name(kind))
            .chain(SLOTS.iter().map(|&slot| slot_name(slot)))
        {
            assert!(ALL.contains(&name), "{name}");
        }
        for (i, text) in ALL.iter().enumerate() {
            assert!(!text.is_empty());
            assert!(!ALL[i + 1..].contains(text), "{text:?} is listed twice");
        }
        // The names, the equipment screen's seven words, the title's two and the pause menu's six.
        let screens = [
            KEY_ACT,
            WEAR,
            TAKE_OFF,
            WORN,
            NOTHING,
            LOAD,
            TOO_HEAVY,
            GAME_NAME,
            PRESS_ENTER,
            PAUSED,
            RESUME,
            VSYNC,
            QUIT,
            ON,
            OFF,
        ];
        for text in screens {
            assert!(ALL.contains(&text), "{text}");
        }
        assert_eq!(ALL.len(), KINDS.len() + SLOTS.len() + screens.len());
    }

    #[test]
    fn every_string_is_a_single_line_with_no_edge_space() {
        // The wrap breaks at spaces and the drawing has no newline: a string holds neither a
        // line break nor a space at its ends.
        for text in ALL {
            assert!(!text.contains('\n') && !text.contains('\t'), "{text:?}");
            assert_eq!(text.trim(), *text, "{text:?}");
            assert!(!text.contains("  "), "{text:?} has two spaces in a row");
        }
    }
}
