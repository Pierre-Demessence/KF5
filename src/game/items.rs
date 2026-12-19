//! The items, the pack, what is worn and the item cue (`docs/design/gameplay.md`, Items and
//! equipment and Taking an item). Pure.
//!
//! **An item** is a [`ItemKind`] of the level's markers, and [`stats`] is its row of the Items
//! table: its slot, its weight, what it stops of each kind of damage, the weapon it puts in hand and
//! what it heals. The herb has no slot: it is eaten.
//!
//! **The pack** ([`Pack`]) holds what has been taken: each thing once, the herbs by count. **What is
//! worn** ([`Worn`]) is one item for each of the four [`Slot`]s, and a worn item stays in the pack.
//! A [`Loadout`] is both, and the one place that changes them: [`Loadout::wear`] refuses an item
//! that is not in the pack and one that does not go in the slot, and swaps what the slot held (the
//! old piece stays in the pack). The load is the sum of the worn weights, the worn defence is the
//! sum per kind, and the weapon in hand is the one the weapon slot holds. [`Loadout::eat`] eats a
//! herb: it heals and is used up only below the most health.
//!
//! **The item cue** ([`Cue`]) is what the action key starts at an item lying within reach: the item
//! floats from where it lies into view, turns, then flies into the player's stomach and goes into
//! the pack as it arrives; the action key sends it on its flight early once the cue has lasted a
//! while (the times are in [`super::tuning`]). The world stands still meanwhile (`Game::update`
//! runs nothing else but the flashes and the fade, which are the screen's and run out as in any
//! step). [`CueView`] gives the window the item, where it lay, how far it has floated, turned and
//! flown, and its name while it is held in view.

use super::combat::{Defence, TIME_SLACK, Weapon};
use super::texts;
use super::tuning::{
    CUE_EARLY_END, CUE_FLOAT_TIME, CUE_STOW_TIME, CUE_TIME, CUE_TURN_RATE, HEALTH_MAX, HERB_HEAL,
    STEP,
};
use crate::world::markers::{ItemKind, ItemSpawn};

/// Where an item is worn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Weapon,
    Head,
    Body,
    Legs,
}

impl Slot {
    /// The four, in the order the equipment screen lists them.
    pub const ALL: [Slot; 4] = [Slot::Weapon, Slot::Head, Slot::Body, Slot::Legs];

    /// The slot's place in [`Slot::ALL`].
    pub const fn index(self) -> usize {
        match self {
            Slot::Weapon => 0,
            Slot::Head => 1,
            Slot::Body => 2,
            Slot::Legs => 3,
        }
    }
}

/// An item's row of the Items table.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ItemStats {
    /// Where it is worn; `None` for the herb, which is eaten.
    pub slot: Option<Slot>,
    /// What it adds to the load, in the unit of [`super::tuning::LOAD_CAPACITY`].
    pub weight: f32,
    /// What it stops of each kind of damage, as a share from 0 to 1 (nothing for what is not
    /// armour).
    pub defence: Defence,
    /// The weapon it puts in hand when worn.
    pub weapon: Option<Weapon>,
    /// The health it gives when eaten (0 for what is not eaten).
    pub heal: f32,
}

const HATCHET: ItemStats = ItemStats {
    slot: Some(Slot::Weapon),
    weight: 2.4,
    defence: Defence::NONE,
    weapon: Some(Weapon::Hatchet),
    heal: 0.0,
};

const MAUL: ItemStats = ItemStats {
    slot: Some(Slot::Weapon),
    weight: 9.0,
    defence: Defence::NONE,
    weapon: Some(Weapon::Maul),
    heal: 0.0,
};

const CAP: ItemStats = ItemStats {
    slot: Some(Slot::Head),
    weight: 0.9,
    defence: Defence {
        slash: 0.06,
        hit: 0.04,
        stab: 0.05,
    },
    weapon: None,
    heal: 0.0,
};

const COAT: ItemStats = ItemStats {
    slot: Some(Slot::Body),
    weight: 3.2,
    defence: Defence {
        slash: 0.12,
        hit: 0.10,
        stab: 0.08,
    },
    weapon: None,
    heal: 0.0,
};

const BOOTS: ItemStats = ItemStats {
    slot: Some(Slot::Legs),
    weight: 1.6,
    defence: Defence {
        slash: 0.04,
        hit: 0.05,
        stab: 0.03,
    },
    weapon: None,
    heal: 0.0,
};

const HERB: ItemStats = ItemStats {
    slot: None,
    weight: 0.0,
    defence: Defence::NONE,
    weapon: None,
    heal: HERB_HEAL,
};

/// The row of `kind`.
pub const fn stats(kind: ItemKind) -> &'static ItemStats {
    match kind {
        ItemKind::RustedHatchet => &HATCHET,
        ItemKind::GraveMaul => &MAUL,
        ItemKind::HideCap => &CAP,
        ItemKind::PaddedCoat => &COAT,
        ItemKind::WrappedBoots => &BOOTS,
        ItemKind::HealingHerb => &HERB,
    }
}

/// The item that puts `weapon` in hand.
const fn item_of(weapon: Weapon) -> ItemKind {
    match weapon {
        Weapon::Hatchet => ItemKind::RustedHatchet,
        Weapon::Maul => ItemKind::GraveMaul,
    }
}

/// Why an item was not worn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WearError {
    /// The item has not been taken.
    NotInPack,
    /// The item does not go in that slot (the herb goes in none).
    WrongSlot,
}

/// What has been taken: each thing once, the herbs by count.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pack {
    /// Everything taken but the herbs, in the order it was taken.
    things: Vec<ItemKind>,
    herbs: u32,
}

impl Pack {
    /// Puts `kind` in the pack. A herb adds to the count; a thing the pack holds already is not
    /// added a second time.
    fn add(&mut self, kind: ItemKind) {
        if stats(kind).slot.is_none() {
            self.herbs += 1;
        } else if !self.things.contains(&kind) {
            self.things.push(kind);
        }
    }

    /// Whether the pack holds `kind` (a herb: at least one).
    pub fn contains(&self, kind: ItemKind) -> bool {
        if stats(kind).slot.is_none() {
            self.herbs > 0
        } else {
            self.things.contains(&kind)
        }
    }

    /// The things of the pack that go in `slot`, in the order they were taken: what the equipment
    /// screen lets the player choose from for that slot.
    pub fn things_for(&self, slot: Slot) -> impl Iterator<Item = ItemKind> + '_ {
        self.things
            .iter()
            .copied()
            .filter(move |&kind| stats(kind).slot == Some(slot))
    }

    /// Whether `kind` is a thing (not a herb) that the pack holds: such an item cannot be taken a
    /// second time.
    pub(super) fn holds_thing(&self, kind: ItemKind) -> bool {
        stats(kind).slot.is_some() && self.things.contains(&kind)
    }
}

/// What is worn: one item for each slot, or none.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Worn {
    slots: [Option<ItemKind>; 4],
}

impl Worn {
    /// What the slot holds.
    pub fn item(&self, slot: Slot) -> Option<ItemKind> {
        self.slots[slot.index()]
    }

    /// The weapon in hand: the one the weapon slot's item gives.
    pub fn weapon(&self) -> Option<Weapon> {
        self.item(Slot::Weapon).and_then(|kind| stats(kind).weapon)
    }

    /// The sum of the worn weights.
    pub fn load(&self) -> f32 {
        self.slots
            .iter()
            .flatten()
            .map(|&kind| stats(kind).weight)
            .sum()
    }

    /// What the worn pieces stop of each kind of damage: the sum of theirs, kind by kind.
    pub fn defence(&self) -> Defence {
        let mut total = Defence::NONE;
        for &kind in self.slots.iter().flatten() {
            let piece = &stats(kind).defence;
            total.slash += piece.slash;
            total.hit += piece.hit;
            total.stab += piece.stab;
        }
        total
    }
}

/// What the player has taken and what is worn of it. Only [`Loadout`] changes either, so every
/// worn item is in the pack and in its own slot.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Loadout {
    pack: Pack,
    worn: Worn,
}

impl Loadout {
    /// A loadout whose pack holds every item of `taken` and of `worn` and which wears those of
    /// `worn`, each in its own slot (the last of two for one slot is worn; an item with no slot is
    /// only taken). Nothing at all is `Loadout::default()`.
    pub fn new(taken: &[ItemKind], worn: &[ItemKind]) -> Loadout {
        let mut loadout = Loadout::default();
        for &kind in taken.iter().chain(worn) {
            loadout.pack.add(kind);
        }
        for &kind in worn {
            if let Some(slot) = stats(kind).slot {
                loadout.worn.slots[slot.index()] = Some(kind);
            }
        }
        loadout
    }

    /// The same, with `weapon` (if any) taken and worn in place of the weapon worn now, which
    /// stays in the pack.
    pub fn with_weapon(mut self, weapon: Option<Weapon>) -> Loadout {
        if let Some(weapon) = weapon {
            let kind = item_of(weapon);
            self.pack.add(kind);
            self.worn.slots[Slot::Weapon.index()] = Some(kind);
        }
        self
    }

    /// What has been taken.
    pub fn pack(&self) -> &Pack {
        &self.pack
    }

    /// What is worn.
    pub fn worn(&self) -> &Worn {
        &self.worn
    }

    /// Puts `kind`, which has been taken, in the pack.
    pub(super) fn take(&mut self, kind: ItemKind) {
        self.pack.add(kind);
    }

    /// Wears `kind` in `slot`; what the slot held is worn no more and stays in the pack. An item
    /// that is not in the pack, or does not go in `slot`, is refused and nothing changes.
    pub fn wear(&mut self, slot: Slot, kind: ItemKind) -> Result<(), WearError> {
        if !self.pack.contains(kind) {
            return Err(WearError::NotInPack);
        }
        if stats(kind).slot != Some(slot) {
            return Err(WearError::WrongSlot);
        }
        self.worn.slots[slot.index()] = Some(kind);
        Ok(())
    }

    /// Takes off what `slot` holds, which stays in the pack, and gives it (`None` when the slot
    /// was empty).
    pub fn take_off(&mut self, slot: Slot) -> Option<ItemKind> {
        self.worn.slots[slot.index()].take()
    }

    /// Eats a herb at `health` and gives the health after it, or `None` when nothing is eaten and
    /// the herb is kept: the pack has no herb, or the health is the most already. The health never
    /// goes above [`HEALTH_MAX`].
    pub fn eat(&mut self, health: f32) -> Option<f32> {
        if self.pack.herbs == 0 || health >= HEALTH_MAX {
            return None;
        }
        self.pack.herbs -= 1;
        Some((health + stats(ItemKind::HealingHerb).heal).min(HEALTH_MAX))
    }
}

/// An item of the level and whether it still lies where the level put it: an item in the item cue
/// or in the pack does not.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct LevelItem {
    pub(super) spawn: ItemSpawn,
    pub(super) lies: bool,
}

/// The item cue in progress.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Cue {
    /// The item's place among the level's items.
    pub(super) item: usize,
    /// Seconds into the cue, as of the last step.
    pub(super) elapsed: f32,
    /// Seconds into the item's flight to the player's stomach, as of the last step: `None` while
    /// the item is held.
    pub(super) stow: Option<f32>,
}

impl Cue {
    /// A cue that begins now.
    pub(super) fn new(item: usize) -> Cue {
        Cue {
            item,
            elapsed: 0.0,
            stow: None,
        }
    }

    /// Goes on by one step, and says whether the cue is over: the item has flown into the player.
    /// The flight begins when the held part's time is up, or when `act` (the action key going
    /// down in this step) ends it, which it does once the cue has lasted [`CUE_EARLY_END`]; a key
    /// pressed during the flight is not heard.
    pub(super) fn step(&mut self, act: bool) -> bool {
        self.elapsed += STEP;
        if let Some(stow) = &mut self.stow {
            *stow += STEP;
            return *stow >= CUE_STOW_TIME - TIME_SLACK;
        }
        if (act && self.elapsed >= CUE_EARLY_END - TIME_SLACK)
            || self.elapsed >= CUE_TIME - TIME_SLACK
        {
            self.stow = Some(0.0);
        }
        false
    }
}

/// The item cue as the window draws it: the item turns toward the view and the numbers of
/// [`CueView::progress`] say how far.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CueView {
    /// The item and where it lay: it floats from there into view.
    pub item: ItemSpawn,
    /// Seconds into the cue, as of the last step.
    pub elapsed: f32,
    /// Seconds into the item's flight from where it is held into the player's stomach, as of the
    /// last step; `None` while it is held.
    pub stow: Option<f32>,
}

/// How far the item of a cue has gone, at a moment between two steps.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CueProgress {
    /// How far the item has floated from where it lay into view, from 0 to 1 (a share of
    /// [`CUE_FLOAT_TIME`], not eased).
    pub float: f32,
    /// How far the item has turned, in radians, from 0: it turns at [`CUE_TURN_RATE`] once it has
    /// floated into view.
    pub turn: f32,
    /// How far the item has flown from where it is held into the player's stomach, from 0 to 1
    /// (a share of [`CUE_STOW_TIME`], not eased): 0 while it is held. The turn goes on through the
    /// flight.
    pub stow: f32,
}

impl CueView {
    /// How far the cue has gone `alpha` of the way, from 0 to 1, from the step before the last to
    /// the last, as `Game::pose` draws it. The cue's `alpha` always counts: the game stands still
    /// during a cue, but the item goes on floating, turning and flying between the steps.
    pub fn progress(&self, alpha: f32) -> CueProgress {
        let back = (1.0 - alpha.clamp(0.0, 1.0)) * STEP;
        let time = (self.elapsed - back).max(0.0);
        CueProgress {
            float: (time / CUE_FLOAT_TIME).min(1.0),
            turn: CUE_TURN_RATE * (time - CUE_FLOAT_TIME).max(0.0),
            stow: self.stow.map_or(0.0, |stow| {
                ((stow - back).max(0.0) / CUE_STOW_TIME).min(1.0)
            }),
        }
    }

    /// The item's name, from the step in which it has floated into view ([`CUE_FLOAT_TIME`]) to
    /// the step in which it leaves for the player, which the window shows under the item. Before
    /// that the item is still on its way and has no name.
    pub fn name(&self) -> Option<&'static str> {
        (self.stow.is_none() && self.elapsed >= CUE_FLOAT_TIME - TIME_SLACK)
            .then(|| texts::item_name(self.item.kind))
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::PI;

    use glam::{Vec2, Vec3};

    use super::ItemKind::{
        GraveMaul, HealingHerb, HideCap, PaddedCoat, RustedHatchet, WrappedBoots,
    };
    use super::*;
    use crate::art::trig::{forward_of, yaw_of};
    use crate::game::combat::SwingPhase;
    use crate::game::fixture::first;
    use crate::game::monsters::MonsterPhase;
    use crate::game::test_support::{
        act, attack, hold_attack, idle, keys, put_monster_at, put_player, set_phase, stepped,
    };
    use crate::game::tuning::{ACT_HALF_ARC_DEGREES, ACT_REACH, DYING_TIME, RUN_LOAD_LIMIT};
    use crate::game::{Event, Game, Input, MonsterView, Pose, Start, SwingView};
    use crate::input::Action;

    const SLOTS: [Slot; 4] = [Slot::Weapon, Slot::Head, Slot::Body, Slot::Legs];
    const KINDS: [ItemKind; 6] = [
        RustedHatchet,
        GraveMaul,
        HideCap,
        PaddedCoat,
        WrappedBoots,
        HealingHerb,
    ];

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-5
    }

    fn plan(at: Vec3) -> Vec2 {
        Vec2::new(at.x, at.z)
    }

    /// The input of a step in which `actions` go down.
    fn pressing(actions: &[Action]) -> Input {
        let mut input = keys(actions);
        input.pressed = input.held;
        input
    }

    // ---- The table, the pack, what is worn (AC17)

    #[test]
    fn the_table_has_the_numbers_of_the_items_table_of_gameplay_md() {
        // (item, slot, weight, defence against slash, hit and stab, heal)
        let rows = [
            (RustedHatchet, Some(Slot::Weapon), 2.4, [0.0, 0.0, 0.0], 0.0),
            (GraveMaul, Some(Slot::Weapon), 9.0, [0.0, 0.0, 0.0], 0.0),
            (HideCap, Some(Slot::Head), 0.9, [0.06, 0.04, 0.05], 0.0),
            (PaddedCoat, Some(Slot::Body), 3.2, [0.12, 0.10, 0.08], 0.0),
            (WrappedBoots, Some(Slot::Legs), 1.6, [0.04, 0.05, 0.03], 0.0),
            (HealingHerb, None, 0.0, [0.0, 0.0, 0.0], 20.0),
        ];
        for (kind, slot, weight, defence, heal) in rows {
            let row = stats(kind);
            assert_eq!(row.slot, slot, "{kind:?}");
            assert_eq!(row.weight, weight, "{kind:?}");
            let worn = [row.defence.slash, row.defence.hit, row.defence.stab];
            assert_eq!(worn, defence, "{kind:?}");
            assert_eq!(row.heal, heal, "{kind:?}");
        }
        assert_eq!(stats(RustedHatchet).weapon, Some(Weapon::Hatchet));
        assert_eq!(stats(GraveMaul).weapon, Some(Weapon::Maul));
        for kind in KINDS {
            let weapon = stats(kind).weapon.is_some();
            assert_eq!(weapon, stats(kind).slot == Some(Slot::Weapon), "{kind:?}");
        }
        for weapon in Weapon::ALL {
            assert_eq!(stats(item_of(weapon)).weapon, Some(weapon));
        }
    }

    #[test]
    fn the_pack_holds_each_thing_once_and_counts_the_herbs() {
        let mut pack = Pack::default();
        for kind in [HideCap, HealingHerb, HideCap, HealingHerb, GraveMaul] {
            pack.add(kind);
        }
        assert_eq!(pack.things, [HideCap, GraveMaul]);
        assert_eq!(pack.herbs, 2);
        for (kind, held) in [(HideCap, true), (HealingHerb, true), (PaddedCoat, false)] {
            assert_eq!(pack.contains(kind), held, "{kind:?}");
        }
        assert!(pack.holds_thing(HideCap), "a thing is held once");
        assert!(
            !pack.holds_thing(HealingHerb),
            "a herb is counted, not held"
        );
        assert!(!Pack::default().contains(HealingHerb));
    }

    #[test]
    fn the_things_for_a_slot_are_those_that_go_in_it_in_the_order_they_were_taken() {
        let mut pack = Pack::default();
        for kind in [
            HideCap,
            GraveMaul,
            HealingHerb,
            WrappedBoots,
            RustedHatchet,
            GraveMaul,
        ] {
            pack.add(kind);
        }
        let of = |slot: Slot| pack.things_for(slot).collect::<Vec<_>>();
        assert_eq!(of(Slot::Weapon), [GraveMaul, RustedHatchet], "taking order");
        assert_eq!(of(Slot::Head), [HideCap]);
        assert_eq!(of(Slot::Legs), [WrappedBoots]);
        assert!(of(Slot::Body).is_empty(), "nothing for the body");
        assert!(Pack::default().things_for(Slot::Weapon).next().is_none());
        // A herb goes in no slot, so no slot lists it.
        for slot in SLOTS {
            assert!(!of(slot).contains(&HealingHerb), "{slot:?}");
        }
        assert_eq!(Slot::ALL, SLOTS);
        for (index, slot) in Slot::ALL.into_iter().enumerate() {
            assert_eq!(slot.index(), index, "{slot:?}");
        }
    }

    #[test]
    fn a_loadout_takes_what_it_wears_and_wears_each_item_in_its_own_slot() {
        let loadout = Loadout::new(
            &[HealingHerb, HealingHerb, RustedHatchet],
            &[GraveMaul, HideCap],
        );
        assert_eq!(loadout.pack().things, [RustedHatchet, GraveMaul, HideCap]);
        assert_eq!(loadout.pack().herbs, 2);
        let worn = loadout.worn();
        let wanted = [Some(GraveMaul), Some(HideCap), None, None];
        for (slot, item) in SLOTS.into_iter().zip(wanted) {
            assert_eq!(worn.item(slot), item, "{slot:?}");
        }
        assert_eq!(worn.weapon(), Some(Weapon::Maul));
        assert_eq!(Loadout::default().worn().weapon(), None);
        assert_eq!(*Loadout::default().worn(), Worn::default());
    }

    #[test]
    fn wearing_needs_the_item_in_the_pack_and_the_right_slot() {
        let mut loadout = Loadout::new(&[HealingHerb, HideCap], &[]);
        assert_eq!(
            loadout.wear(Slot::Weapon, RustedHatchet),
            Err(WearError::NotInPack),
            "not taken"
        );
        assert_eq!(
            loadout.wear(Slot::Body, HideCap),
            Err(WearError::WrongSlot),
            "a cap goes on the head"
        );
        assert_eq!(
            loadout.wear(Slot::Head, HealingHerb),
            Err(WearError::WrongSlot),
            "a herb is eaten, not worn"
        );
        assert_eq!(
            *loadout.worn(),
            Worn::default(),
            "a refusal changes nothing"
        );
        assert_eq!(loadout.wear(Slot::Head, HideCap), Ok(()));
        assert_eq!(loadout.worn().item(Slot::Head), Some(HideCap));
    }

    #[test]
    fn wearing_into_a_slot_that_holds_a_piece_swaps_and_the_old_one_stays_in_the_pack() {
        let mut loadout = Loadout::new(&[GraveMaul], &[RustedHatchet]);
        assert_eq!(loadout.worn().weapon(), Some(Weapon::Hatchet));
        assert_eq!(loadout.wear(Slot::Weapon, GraveMaul), Ok(()));
        assert_eq!(loadout.worn().weapon(), Some(Weapon::Maul));
        assert!(loadout.pack().contains(RustedHatchet), "still in the pack");
        assert_eq!(loadout.wear(Slot::Weapon, RustedHatchet), Ok(()));
        assert_eq!(loadout.worn().weapon(), Some(Weapon::Hatchet));
        assert_eq!(
            loadout.wear(Slot::Weapon, RustedHatchet),
            Ok(()),
            "the piece already worn goes on again"
        );
    }

    #[test]
    fn taking_off_empties_the_slot_and_the_item_stays_in_the_pack() {
        let mut loadout = Loadout::new(&[], &[HideCap, RustedHatchet]);
        assert_eq!(loadout.take_off(Slot::Head), Some(HideCap));
        assert_eq!(loadout.worn().item(Slot::Head), None);
        assert!(loadout.pack().contains(HideCap));
        assert_eq!(
            loadout.take_off(Slot::Head),
            None,
            "nothing is left to take off"
        );
        assert_eq!(loadout.take_off(Slot::Legs), None);
        assert_eq!(
            loadout.worn().weapon(),
            Some(Weapon::Hatchet),
            "the rest is worn"
        );
    }

    #[test]
    fn the_load_is_the_sum_of_the_worn_weights_and_what_is_carried_adds_nothing() {
        assert_eq!(Loadout::default().worn().load(), 0.0);
        let all = Loadout::new(
            &[HealingHerb],
            &[GraveMaul, HideCap, PaddedCoat, WrappedBoots],
        );
        assert!(close(all.worn().load(), 9.0 + 0.9 + 3.2 + 1.6));
        let carried = Loadout::new(&[GraveMaul, PaddedCoat, HealingHerb], &[RustedHatchet]);
        assert_eq!(carried.worn().load(), 2.4, "the pack is not worn");
        let mut loadout = all;
        loadout.take_off(Slot::Weapon);
        assert!(close(loadout.worn().load(), 0.9 + 3.2 + 1.6));
        loadout
            .wear(Slot::Weapon, GraveMaul)
            .expect("the maul is in the pack");
        assert!(close(loadout.worn().load(), 9.0 + 0.9 + 3.2 + 1.6));
    }

    #[test]
    fn the_worn_defence_is_the_sum_per_kind_of_the_worn_pieces() {
        assert_eq!(Loadout::default().worn().defence(), Defence::NONE);
        let pieces = Loadout::new(&[], &[HideCap, PaddedCoat, WrappedBoots]);
        let defence = pieces.worn().defence();
        assert!(close(defence.slash, 0.06 + 0.12 + 0.04), "{defence:?}");
        assert!(close(defence.hit, 0.04 + 0.10 + 0.05), "{defence:?}");
        assert!(close(defence.stab, 0.05 + 0.08 + 0.03), "{defence:?}");
        let capped = Loadout::new(&[PaddedCoat, WrappedBoots], &[HideCap, GraveMaul]);
        let defence = capped.worn().defence();
        assert!(
            close(defence.slash, 0.06) && close(defence.hit, 0.04) && close(defence.stab, 0.05),
            "only what is worn counts, and a weapon stops nothing: {defence:?}"
        );
    }

    #[test]
    fn a_herb_heals_twenty_and_is_used_up_only_below_the_most_health() {
        let mut loadout = Loadout::new(&[HealingHerb, HealingHerb, HealingHerb], &[]);
        assert_eq!(loadout.eat(30.0), Some(50.0));
        assert_eq!(loadout.pack().herbs, 2);
        assert_eq!(
            loadout.eat(70.0),
            Some(HEALTH_MAX),
            "the health never goes above the most, and the herb is used up"
        );
        assert_eq!(loadout.pack().herbs, 1);
        assert_eq!(
            loadout.eat(HEALTH_MAX),
            None,
            "at the most, nothing is eaten"
        );
        assert_eq!(loadout.pack().herbs, 1, "and the herb is kept");
        assert_eq!(loadout.eat(HEALTH_MAX - 0.5), Some(HEALTH_MAX));
        assert_eq!(loadout.pack().herbs, 0);
        assert_eq!(loadout.eat(10.0), None, "no herb, nothing to eat");
    }

    #[test]
    fn a_weapon_given_is_taken_and_worn_in_place_of_the_one_worn_which_stays_in_the_pack() {
        let loadout = Loadout::new(&[], &[RustedHatchet, HideCap]);
        let maul = loadout.clone().with_weapon(Some(Weapon::Maul));
        assert_eq!(maul.worn().weapon(), Some(Weapon::Maul));
        assert_eq!(
            maul.worn().item(Slot::Head),
            Some(HideCap),
            "the rest is as it was"
        );
        assert!(maul.pack().contains(RustedHatchet) && maul.pack().contains(GraveMaul));
        assert_eq!(
            maul.clone().with_weapon(Some(Weapon::Maul)),
            maul,
            "twice is once"
        );
        assert_eq!(
            loadout.clone().with_weapon(None),
            loadout,
            "no weapon, no change"
        );
        let from_nothing = Loadout::default().with_weapon(Some(Weapon::Hatchet));
        assert_eq!(from_nothing, Loadout::new(&[], &[RustedHatchet]));
    }

    #[test]
    fn each_start_gives_its_checking_loadout_and_a_weapon_asked_goes_in_hand() {
        for start in [Start::Ravine, Start::Stranger] {
            assert_eq!(start.loadout(None), Loadout::default(), "{start:?}");
        }
        let forest = Start::Forest.loadout(None);
        assert_eq!(
            forest,
            Loadout::new(&[HealingHerb, HealingHerb], &[RustedHatchet, HideCap])
        );
        assert_eq!(forest.worn().weapon(), Some(Weapon::Hatchet));
        assert_eq!(forest.pack().herbs, 2);
        let gate = Start::Gate.loadout(None);
        assert_eq!(gate.worn().weapon(), Some(Weapon::Maul));
        for (slot, item) in [
            (Slot::Head, HideCap),
            (Slot::Body, PaddedCoat),
            (Slot::Legs, WrappedBoots),
        ] {
            assert_eq!(gate.worn().item(slot), Some(item));
        }
        assert!(
            gate.pack().contains(RustedHatchet),
            "the hatchet is carried, not worn"
        );
        assert_eq!(gate.pack().herbs, 3);
        assert!(
            gate.worn().load() > RUN_LOAD_LIMIT,
            "the gate's loadout is too heavy to run with: {}",
            gate.worn().load()
        );
        // `--weapon` takes that weapon and wears it; the start's own stays in the pack.
        let maul_in_the_forest = Start::Forest.loadout(Some(Weapon::Maul));
        assert_eq!(maul_in_the_forest.worn().weapon(), Some(Weapon::Maul));
        assert!(maul_in_the_forest.pack().contains(RustedHatchet));
        assert_eq!(maul_in_the_forest.worn().item(Slot::Head), Some(HideCap));
        let hatchet_at_the_gate = Start::Gate.loadout(Some(Weapon::Hatchet));
        assert_eq!(hatchet_at_the_gate.worn().weapon(), Some(Weapon::Hatchet));
        assert!(hatchet_at_the_gate.pack().contains(GraveMaul));
        assert_eq!(
            Start::Ravine.loadout(Some(Weapon::Hatchet)),
            Loadout::new(&[], &[RustedHatchet])
        );
    }

    #[test]
    fn running_is_refused_above_the_load_limit_with_real_items_worn() {
        let world = first();
        let run = || keys(&[Action::Forward, Action::Run]);
        // The limit is 10.8: the maul with the cap is 9.9, with the cap and the boots 11.5.
        let cases: [(&[ItemKind], bool); 6] = [
            (&[], true),
            (&[GraveMaul], true),
            (&[GraveMaul, HideCap], true),
            (&[GraveMaul, HideCap, WrappedBoots], false),
            (&[GraveMaul, PaddedCoat], false),
            (&[RustedHatchet, HideCap, PaddedCoat, WrappedBoots], true),
        ];
        for (worn, runs) in cases {
            let mut game = Game::new(world, Start::Ravine, Loadout::new(&[], worn));
            stepped(&mut game, world, run());
            assert_eq!(game.player.running(), runs, "{worn:?}");
        }
        // A piece taken off brings the load down: the run is allowed again.
        let mut game = Game::new(
            world,
            Start::Ravine,
            Loadout::new(&[], &[GraveMaul, PaddedCoat]),
        );
        stepped(&mut game, world, run());
        assert!(!game.player.running());
        assert_eq!(game.take_off(Slot::Body), Some(PaddedCoat));
        stepped(&mut game, world, run());
        assert!(game.player.running());
        let mut gate = Game::new(world, Start::Gate, Start::Gate.loadout(None));
        stepped(&mut gate, world, run());
        assert!(!gate.player.running(), "the gate's loadout may not run");
    }

    #[test]
    fn what_a_loadout_holds_does_not_lie_in_the_world_but_the_herbs_do() {
        let world = first();
        let lying = |start: Start, weapon: Option<Weapon>| -> Vec<ItemKind> {
            Game::new(world, start, start.loadout(weapon))
                .items_in_world()
                .iter()
                .map(|item| item.kind)
                .collect()
        };
        assert_eq!(
            lying(Start::Ravine, None),
            [
                RustedHatchet,
                HealingHerb,
                HealingHerb,
                GraveMaul,
                HideCap,
                PaddedCoat,
                WrappedBoots
            ],
            "every item lies, in the order of the level's items"
        );
        assert_eq!(
            lying(Start::Forest, None),
            [
                HealingHerb,
                HealingHerb,
                GraveMaul,
                PaddedCoat,
                WrappedBoots
            ]
        );
        assert_eq!(lying(Start::Gate, None), [HealingHerb, HealingHerb]);
        assert_eq!(
            lying(Start::Ravine, Some(Weapon::Maul)),
            [
                RustedHatchet,
                HealingHerb,
                HealingHerb,
                HideCap,
                PaddedCoat,
                WrappedBoots
            ]
        );
    }

    // ---- The pickup and its cue (AC18)

    /// Stands the player `metres` from item `index` of the level, on the side its top points away
    /// from and looking at it, turned `off` radians to the right of the straight look.
    fn stand_by(game: &mut Game, index: usize, metres: f32, off: f32) {
        let world = first();
        let spawn = world.markers.items[index];
        let away = -forward_of(spawn.yaw);
        let at = plan(spawn.position) + away * metres;
        let y = world.terrain.height(at.x, at.y);
        put_player(game, world, Vec3::new(at.x, y, at.y), yaw_of(-away) + off);
    }

    /// A game with `loadout` whose player stands 1.2 m from item `index` and has pressed the
    /// action key, so that the item's cue has just begun.
    fn cue_of(loadout: Loadout, index: usize) -> Game {
        let world = first();
        let mut game = Game::new(world, Start::Ravine, loadout);
        stand_by(&mut game, index, 1.2, 0.0);
        let events = stepped(&mut game, world, act());
        let item = world.markers.items[index].kind;
        assert_eq!(events, [Event::ItemCueStarted { item }]);
        game
    }

    /// Steps `steps` idle steps, none of which may give an event.
    fn wait(game: &mut Game, steps: usize) {
        let world = first();
        for step in 1..=steps {
            let events = stepped(game, world, idle());
            assert!(events.is_empty(), "step {step}: {events:?}");
        }
    }

    #[test]
    fn the_action_key_at_an_item_in_reach_starts_its_cue_alone_and_the_item_stops_lying() {
        let world = first();
        let mut game = Game::new(world, Start::Ravine, Loadout::default());
        assert_eq!(game.items_in_world(), world.markers.items);
        assert!(game.item_cue().is_none());
        stand_by(&mut game, 0, 1.2, 0.0);
        let events = stepped(&mut game, world, act());
        assert_eq!(
            events,
            [Event::ItemCueStarted {
                item: RustedHatchet
            }]
        );
        let cue = game.item_cue().expect("a cue goes on");
        assert_eq!((cue.item, cue.elapsed), (world.markers.items[0], 0.0));
        assert_eq!(
            game.items_in_world(),
            world.markers.items[1..].to_vec(),
            "the item in the cue no longer lies in the world"
        );
        assert!(
            !game.loadout.pack().contains(RustedHatchet),
            "and is not in the pack yet"
        );
        // The attack and eat keys pressed in the same step do nothing: the maul is in hand, a herb
        // is in the pack and the health is low, so each would act in any other step.
        let loadout = Loadout::new(&[HealingHerb], &[GraveMaul]);
        let mut game = Game::new(world, Start::Ravine, loadout);
        game.health = 30.0;
        stand_by(&mut game, 0, 1.2, 0.0);
        let busy = pressing(&[Action::Act, Action::Attack, Action::Eat]);
        let events = stepped(&mut game, world, busy);
        assert_eq!(
            events,
            [Event::ItemCueStarted {
                item: RustedHatchet
            }],
            "nothing but the cue starts"
        );
        assert_eq!(game.swing_view().phase, SwingPhase::Idle, "no swing began");
        assert_eq!(
            (game.health(), game.loadout.pack().herbs),
            (30.0, 1),
            "no herb was eaten"
        );
    }

    /// The steps an item flies into the player: the last of them gives the item.
    const STOW_STEPS: usize = 30;
    /// The steps of a whole cue that runs out: the held time (174 steps) and the flight.
    const CUE_STEPS: usize = 174 + STOW_STEPS;

    /// Steps the flight of the item of a cue that has just begun it, to its last step, and gives
    /// the events of that last step.
    fn fly_in(game: &mut Game) -> Vec<Event> {
        wait(game, STOW_STEPS - 1);
        stepped(game, first(), idle())
    }

    #[test]
    fn the_cue_holds_the_item_2_9_s_then_flies_it_in_for_half_a_second_and_the_pack_gets_it_then() {
        let world = first();
        let mut game = cue_of(Loadout::default(), 0);
        for step in 1..174 {
            wait(&mut game, 1);
            let cue = game.item_cue().expect("the cue goes on");
            assert!(
                (cue.elapsed - step as f32 * STEP).abs() < 1e-4,
                "{} s",
                cue.elapsed
            );
            assert_eq!(cue.stow, None, "step {step}: still held");
        }
        // The 174th step ends the held time: the flight begins and the pack has nothing yet.
        wait(&mut game, 1);
        assert_eq!(game.item_cue().expect("it flies").stow, Some(0.0));
        assert!(!game.loadout.pack().contains(RustedHatchet));
        for step in 1..STOW_STEPS {
            wait(&mut game, 1);
            let cue = game.item_cue().expect("the cue goes on");
            let stow = cue.stow.expect("it flies");
            assert!((stow - step as f32 * STEP).abs() < 1e-4, "{stow} s");
            assert!(!game.loadout.pack().contains(RustedHatchet), "step {step}");
        }
        let events = stepped(&mut game, world, idle());
        assert_eq!(
            events,
            [Event::ItemTaken {
                item: RustedHatchet
            }]
        );
        assert!(game.item_cue().is_none());
        assert!(game.loadout.pack().contains(RustedHatchet));
        assert_eq!(
            game.items_in_world().len(),
            6,
            "and it does not lie in the world"
        );
    }

    #[test]
    fn the_action_key_sends_the_item_in_early_only_once_the_cue_has_lasted_a_second() {
        let world = first();
        let mut game = cue_of(Loadout::default(), 0);
        // Pressed in every step before the 60th, the key does nothing.
        for step in 1..60 {
            let events = stepped(&mut game, world, act());
            assert!(events.is_empty(), "step {step}: {events:?}");
        }
        assert_eq!(game.item_cue().expect("held").stow, None);
        // The press of the 60th step, a second after the first, sends the item on its flight.
        let events = stepped(&mut game, world, act());
        assert!(events.is_empty(), "{events:?}");
        assert_eq!(game.item_cue().expect("it flies").stow, Some(0.0));
        // The flight takes its half second whatever is pressed: a press does not hurry it.
        for step in 1..STOW_STEPS {
            let events = stepped(&mut game, world, act());
            assert!(events.is_empty(), "step {step}: {events:?}");
        }
        let events = stepped(&mut game, world, act());
        assert_eq!(
            events,
            [Event::ItemTaken {
                item: RustedHatchet
            }]
        );
        assert!(game.item_cue().is_none() && game.loadout.pack().contains(RustedHatchet));
        // A key that is held, not pressed, never sends it.
        let mut game = cue_of(Loadout::default(), 0);
        for step in 1..100 {
            let events = stepped(&mut game, world, keys(&[Action::Act]));
            assert!(events.is_empty(), "step {step}: {events:?}");
        }
        assert_eq!(game.item_cue().expect("held").stow, None);
        let events = stepped(&mut game, world, act());
        assert!(events.is_empty(), "{events:?}");
        assert_eq!(
            fly_in(&mut game),
            [Event::ItemTaken {
                item: RustedHatchet
            }]
        );
    }

    /// What a cue must hold still: the numbers and the pictures of the world, the cue apart. The
    /// flashes, the fade and the hurt's dip of the view are the screen's and run out through a cue
    /// (the next test), so the view is the player's own, with no dip.
    fn the_world(game: &Game) -> (f32, f32, Pose, Vec<MonsterView>, SwingView) {
        (
            game.health(),
            game.swing_fraction(),
            game.player.pose(1.0),
            game.monsters(),
            game.swing_view(),
        )
    }

    #[test]
    fn nothing_else_advances_during_a_cue_and_every_press_but_the_action_key_is_dropped() {
        let world = first();
        let loadout = Loadout::new(&[HealingHerb], &[GraveMaul]);
        let mut game = Game::new(world, Start::Ravine, loadout);
        stand_by(&mut game, 0, 1.2, 0.0);
        // A worm is awake 2.5 m to the right, within its reach, and would wind up; the bar is
        // half spent, and the health is low with a herb at hand.
        put_monster_at(&mut game, 0, 0.0, 2.5);
        set_phase(&mut game, 0, MonsterPhase::Alert);
        game.set_monsters_act(true);
        game.player.swing_mut().spend(0.5);
        game.health = 30.0;
        stepped(&mut game, world, act());
        assert!(game.item_cue().is_some());
        let still = the_world(&game);
        let busy = pressing(&[
            Action::Forward,
            Action::TurnRight,
            Action::Run,
            Action::Attack,
            Action::Eat,
        ]);
        for step in 1..CUE_STEPS {
            let events = stepped(&mut game, world, busy);
            assert!(events.is_empty(), "step {step}: {events:?}");
            assert_eq!(the_world(&game), still, "step {step}");
        }
        // The last step of the cue gives the item and nothing else.
        let events = stepped(&mut game, world, busy);
        assert_eq!(
            events,
            [Event::ItemTaken {
                item: RustedHatchet
            }]
        );
        assert_eq!(the_world(&game), still);
        assert_eq!(game.loadout.pack().herbs, 1, "the herb was not eaten");
        assert_eq!(game.swing_view().phase, SwingPhase::Idle, "no swing began");
        // Then the world goes on: the worm winds up.
        let events = stepped(&mut game, world, idle());
        assert!(
            events.contains(&Event::MonsterWindup { monster: 0 }),
            "{events:?}"
        );
    }

    #[test]
    fn the_flashes_the_dip_and_the_fade_run_out_through_a_cue_as_without_one() {
        let world = first();
        let mut game = Game::new(world, Start::Ravine, Loadout::default());
        stand_by(&mut game, 0, 1.2, 0.0);
        // A hurt, a waystone's touch and a standing up again, a moment before the press.
        game.since_hurt = 0.05;
        game.since_touch = 0.1;
        game.since_respawn = 0.3;
        let locked = game.player.pose(1.0);
        // The same game with no press: the cue must not change what the screen shows of these.
        let mut free = game.clone();
        let screen = |game: &Game| {
            (
                [game.hurt_flash(), game.touch_flash(), game.fade()],
                locked.pitch - game.pose(1.0).pitch,
            )
        };
        let events = stepped(&mut game, world, act());
        assert_eq!(
            events,
            [Event::ItemCueStarted {
                item: RustedHatchet
            }]
        );
        stepped(&mut free, world, idle());
        let (flashes, dip) = screen(&game);
        assert!(
            flashes.iter().all(|&flash| flash > 0.0) && dip > 0.0,
            "all four are still running at the press: {flashes:?}, {dip}"
        );
        for step in 1..=100 {
            stepped(&mut game, world, idle());
            stepped(&mut free, world, idle());
            assert!(game.item_cue().is_some(), "step {step}");
            assert_eq!(screen(&game), screen(&free), "step {step}");
            // The view itself stays on the item: only the dip moves its pitch.
            for alpha in [0.0, 0.5, 1.0] {
                let pose = game.pose(alpha);
                assert_eq!(
                    (pose.eye, pose.yaw),
                    (locked.eye, locked.yaw),
                    "step {step}, alpha {alpha}"
                );
            }
        }
        assert_eq!(screen(&game), ([0.0; 3], 0.0), "all four have run out");
        assert_eq!(game.pose(1.0), locked, "and the view is level again");
    }

    #[test]
    fn no_monster_acts_during_a_cue_but_one_acts_without_it() {
        let world = first();
        let setup = |game: &mut Game| {
            put_monster_at(game, 0, 0.0, 2.5);
            set_phase(game, 0, MonsterPhase::Alert);
            game.set_monsters_act(true);
        };
        // Without a cue the worm winds up, strikes and hurts the player within three seconds.
        let mut game = Game::new(world, Start::Ravine, Loadout::default());
        stand_by(&mut game, 0, 1.2, 0.0);
        setup(&mut game);
        let mut hurt = false;
        for _ in 0..174 {
            let events = stepped(&mut game, world, idle());
            hurt |= events.iter().any(|e| matches!(e, Event::PlayerHurt { .. }));
        }
        assert!(hurt, "the worm strikes in 2.9 s");
        // In a cue, the item's flight included, it does not stir.
        let mut game = Game::new(world, Start::Ravine, Loadout::default());
        stand_by(&mut game, 0, 1.2, 0.0);
        setup(&mut game);
        stepped(&mut game, world, act());
        let before = game.monsters();
        for _ in 1..CUE_STEPS {
            let events = stepped(&mut game, world, idle());
            assert!(events.is_empty(), "{events:?}");
        }
        assert_eq!(game.monsters(), before);
        assert_eq!(game.health(), HEALTH_MAX);
    }

    #[test]
    fn the_mark_of_a_blow_stands_still_through_a_cue_and_ages_again_after_it() {
        let world = first();
        let mut game = Game::new(world, Start::Ravine, Loadout::default());
        stand_by(&mut game, 0, 1.2, 0.0);
        // A worm that acts took a blow a moment before the press.
        put_monster_at(&mut game, 0, 0.0, 2.5);
        set_phase(&mut game, 0, MonsterPhase::Alert);
        game.set_monsters_act(true);
        game.monsters[0].mark_blow(0.8);
        stepped(&mut game, world, act());
        assert!(game.item_cue().is_some());
        let marked = game.monsters()[0];
        assert_eq!((marked.since_blow, marked.blow_strength), (0.0, 0.8));
        // The cue lasts its time in steps, the flight included; the last of them gives the item.
        let steps = ((CUE_TIME + CUE_STOW_TIME) / STEP).round() as usize;
        for step in 1..steps {
            stepped(&mut game, world, pressing(&[Action::Attack]));
            let view = game.monsters()[0];
            assert_eq!(view, marked, "step {step}");
            // What the picture shows stands still too, at any alpha.
            for alpha in [0.0, 0.5, 1.0] {
                assert_eq!(view.flash(alpha), marked.flash(1.0), "step {step}, {alpha}");
                assert_eq!(view.jolt_progress(alpha), marked.jolt_progress(1.0));
            }
        }
        // The last step of the cue gives the item and still leaves the world as it was.
        let events = stepped(&mut game, world, idle());
        assert_eq!(
            events,
            [Event::ItemTaken {
                item: RustedHatchet
            }]
        );
        assert_eq!(game.monsters()[0], marked);
        // Then the world goes on and the mark ages by a step.
        stepped(&mut game, world, idle());
        let view = game.monsters()[0];
        assert_eq!((view.since_blow, view.blow_strength), (STEP, 0.8));
        assert!(!view.frozen);
    }

    #[test]
    fn the_view_is_locked_during_the_cue_and_free_again_after_it() {
        let world = first();
        let mut game = cue_of(Loadout::default(), 0);
        let locked = game.pose(1.0);
        for step in 1..CUE_STEPS {
            game.look(0.4, -0.2);
            wait(&mut game, 1);
            for alpha in [0.0, 0.5, 1.0] {
                assert_eq!(game.pose(alpha), locked, "step {step}, alpha {alpha}");
            }
        }
        game.look(0.4, -0.2);
        let events = stepped(&mut game, world, idle());
        assert_eq!(
            events,
            [Event::ItemTaken {
                item: RustedHatchet
            }]
        );
        assert_eq!(game.pose(1.0), locked, "the last of the locked view");
        game.look(0.4, 0.0);
        assert_ne!(game.pose(1.0).yaw, locked.yaw, "free again");
    }

    #[test]
    fn an_item_taken_is_never_taken_twice_and_each_herb_counts_once() {
        let world = first();
        // The grove's herb (the third item).
        let mut game = cue_of(Loadout::default(), 2);
        wait(&mut game, CUE_STEPS - 1);
        let events = stepped(&mut game, world, idle());
        assert_eq!(events, [Event::ItemTaken { item: HealingHerb }]);
        assert_eq!(game.loadout.pack().herbs, 1);
        // The player stays where the herb lay: the action key finds nothing there now.
        assert!(stepped(&mut game, world, act()).is_empty());
        assert!(game.item_cue().is_none());
        assert_eq!(game.items_in_world().len(), 6);
        // The other herb is another item.
        stand_by(&mut game, 1, 1.2, 0.0);
        let events = stepped(&mut game, world, act());
        assert_eq!(events, [Event::ItemCueStarted { item: HealingHerb }]);
        wait(&mut game, CUE_STEPS - 1);
        stepped(&mut game, world, idle());
        assert_eq!(game.loadout.pack().herbs, 2);
        assert_eq!(game.items_in_world().len(), 5);
        // (The second worm is awake beside this herb, so the step may have other events.)
        stepped(&mut game, world, act());
        assert!(game.item_cue().is_none(), "nothing left to take there");
    }

    #[test]
    fn an_item_out_of_reach_or_out_of_the_arc_of_the_look_is_not_taken() {
        let world = first();
        let arc = ACT_HALF_ARC_DEGREES.to_radians();
        let cases = [
            (ACT_REACH - 0.05, 0.0, true),
            (ACT_REACH + 0.05, 0.0, false),
            (1.0, arc - 0.05, true),
            (1.0, -(arc - 0.05), true),
            (1.0, arc + 0.05, false),
            (1.0, -(arc + 0.05), false),
            (1.0, PI, false),
        ];
        for (metres, off, taken) in cases {
            let mut game = Game::new(world, Start::Ravine, Loadout::default());
            stand_by(&mut game, 0, metres, off);
            let events = stepped(&mut game, world, act());
            assert_eq!(
                game.item_cue().is_some(),
                taken,
                "{metres} m, {off} rad: {events:?}"
            );
            assert_eq!(
                events.is_empty(),
                !taken,
                "{metres} m, {off} rad: {events:?}"
            );
        }
    }

    #[test]
    fn the_action_key_pressed_while_dying_starts_no_cue_and_the_death_ends_on_time() {
        let world = first();
        // The player dies 1.2 m from the hatchet. The steps from the death to the respawn are
        // counted twice, with no key touched and with the action key pressed in every one.
        let steps_to_stand = |input: Input| -> usize {
            let mut game = Game::new(world, Start::Ravine, Loadout::default());
            stand_by(&mut game, 0, 1.2, 0.0);
            game.health = 0.0;
            assert_eq!(stepped(&mut game, world, idle()), [Event::PlayerDied]);
            for step in 1..=(DYING_TIME / STEP) as usize + 10 {
                let events = stepped(&mut game, world, input);
                assert!(game.item_cue().is_none(), "step {step}: a cue began");
                if events.contains(&Event::Respawned) {
                    assert_eq!(events, [Event::Respawned], "step {step}");
                    assert_eq!(
                        game.items_in_world(),
                        world.markers.items,
                        "nothing was taken"
                    );
                    return step;
                }
                assert!(events.is_empty(), "step {step}: {events:?}");
            }
            panic!("the player did not stand again");
        };
        let quiet = steps_to_stand(idle());
        assert_eq!(quiet, (DYING_TIME / STEP).round() as usize);
        assert_eq!(steps_to_stand(act()), quiet, "the death ends on schedule");
    }

    #[test]
    fn the_nearest_of_an_item_and_a_waystone_is_what_the_action_key_acts_on() {
        let world = first();
        let stone = world.markers.waystones[0];
        let statue = plan(stone.statue);
        let toward = (plan(stone.respawn.position) - statue).normalize();
        // How far the player stands from the statue, how far in front of the player the herb of
        // the grove is put, and whether the herb is the nearer.
        for (from_statue, herb_ahead, herb_nearer) in [(1.8, 0.5, true), (1.2, 1.9, false)] {
            let mut game = Game::new(world, Start::Ravine, Loadout::default());
            let here = statue + toward * from_statue;
            let y = world.terrain.height(here.x, here.y);
            put_player(
                &mut game,
                world,
                Vec3::new(here.x, y, here.y),
                yaw_of(-toward),
            );
            let herb = here - toward * herb_ahead;
            game.items[2].spawn.position = Vec3::new(herb.x, y, herb.y);
            let events = stepped(&mut game, world, act());
            if herb_nearer {
                assert_eq!(events, [Event::ItemCueStarted { item: HealingHerb }]);
            } else {
                assert!(
                    events.contains(&Event::WaystoneTouched { index: 0 }),
                    "{events:?}"
                );
                assert!(game.item_cue().is_none());
                assert!(game.items[2].lies, "the herb still lies");
            }
        }
    }

    #[test]
    fn r_eats_a_herb_only_below_the_most_health_and_a_held_key_does_not() {
        let world = first();
        let loadout = Loadout::new(&[HealingHerb, HealingHerb], &[]);
        let mut game = Game::new(world, Start::Ravine, loadout.clone());
        game.health = 50.0;
        let events = stepped(&mut game, world, pressing(&[Action::Eat]));
        assert_eq!(events, [Event::HerbEaten]);
        assert_eq!((game.health(), game.loadout.pack().herbs), (70.0, 1));
        assert!(stepped(&mut game, world, keys(&[Action::Eat])).is_empty());
        let events = stepped(&mut game, world, pressing(&[Action::Eat]));
        assert_eq!(events, [Event::HerbEaten]);
        assert_eq!((game.health(), game.loadout.pack().herbs), (HEALTH_MAX, 0));
        assert!(stepped(&mut game, world, pressing(&[Action::Eat])).is_empty());
        // At the most health the herb is kept.
        let mut game = Game::new(world, Start::Ravine, loadout);
        assert!(stepped(&mut game, world, pressing(&[Action::Eat])).is_empty());
        assert_eq!((game.health(), game.loadout.pack().herbs), (HEALTH_MAX, 2));
    }

    #[test]
    fn wearing_a_weapon_through_the_game_ends_the_swing_and_sets_the_hand_and_the_refill() {
        let world = first();
        let loadout = Loadout::new(&[GraveMaul], &[RustedHatchet]);
        let mut game = Game::new(world, Start::Ravine, loadout);
        stepped(&mut game, world, attack());
        assert_ne!(game.swing_view().phase, SwingPhase::Idle);
        assert_eq!(game.wear(Slot::Weapon, GraveMaul), Ok(()));
        assert_eq!(game.weapon(), Some(Weapon::Maul));
        assert_eq!(game.swing_view().phase, SwingPhase::Idle, "the swing ended");
        // The maul refills the bar at 0.28 a second, a bare hand at 0.5.
        game.player.swing_mut().spend(1.0);
        wait(&mut game, 60);
        assert!(
            (game.swing_fraction() - 0.28).abs() < 0.01,
            "{}",
            game.swing_fraction()
        );
        assert_eq!(game.take_off(Slot::Weapon), Some(GraveMaul));
        assert_eq!(game.weapon(), None);
        game.player.swing_mut().spend(1.0);
        wait(&mut game, 60);
        assert!(
            (game.swing_fraction() - 0.5).abs() < 0.01,
            "{}",
            game.swing_fraction()
        );
        assert_eq!(game.wear(Slot::Head, GraveMaul), Err(WearError::WrongSlot));
        assert_eq!(game.wear(Slot::Weapon, HideCap), Err(WearError::NotInPack));
        assert_eq!(game.weapon(), None, "a refusal changes nothing");
        assert_eq!(game.take_off(Slot::Weapon), None);
    }

    #[test]
    fn wearing_the_weapon_already_in_hand_keeps_the_swing_going() {
        let world = first();
        let loadout = Loadout::new(&[GraveMaul], &[RustedHatchet]);
        let mut game = Game::new(world, Start::Ravine, loadout);
        stepped(&mut game, world, attack());
        wait(&mut game, 5);
        let swinging = game.swing_view();
        assert_eq!(swinging.phase, SwingPhase::Startup);
        assert_eq!(game.wear(Slot::Weapon, RustedHatchet), Ok(()));
        assert_eq!(
            game.swing_view(),
            swinging,
            "the same weapon, the same swing"
        );
        assert_eq!(game.wear(Slot::Weapon, GraveMaul), Ok(()));
        assert_eq!(
            game.swing_view().phase,
            SwingPhase::Idle,
            "another weapon ends it"
        );
    }

    #[test]
    fn a_held_swing_ends_with_a_change_of_weapon_and_a_button_still_down_starts_nothing() {
        let world = first();
        let loadout = Loadout::new(&[GraveMaul], &[RustedHatchet]);
        let mut game = Game::new(world, Start::Ravine, loadout);
        stepped(&mut game, world, attack());
        for _ in 0..90 {
            stepped(&mut game, world, hold_attack());
        }
        assert_eq!(game.swing_view().phase, SwingPhase::Held);
        assert_eq!(game.wear(Slot::Weapon, RustedHatchet), Ok(()));
        assert_eq!(
            game.swing_view().phase,
            SwingPhase::Held,
            "the same weapon, the same swing"
        );
        assert_eq!(game.wear(Slot::Weapon, GraveMaul), Ok(()));
        assert_eq!(
            game.swing_view().phase,
            SwingPhase::Idle,
            "another weapon ends it"
        );
        // The button is still down, and a button that stays down is no press: no swing starts.
        for _ in 0..30 {
            let events = stepped(&mut game, world, hold_attack());
            assert!(!events.contains(&Event::SwingStarted));
        }
        assert_eq!(game.swing_view().phase, SwingPhase::Idle);
    }

    #[test]
    fn the_pack_what_is_worn_and_the_items_taken_survive_a_death() {
        let world = first();
        let mut game = Game::new(world, Start::Forest, Start::Forest.loadout(None));
        // The maul on the traveller (the fourth item) is taken and put in hand.
        stand_by(&mut game, 3, 1.2, 0.0);
        stepped(&mut game, world, act());
        wait(&mut game, CUE_STEPS - 1);
        stepped(&mut game, world, idle());
        assert!(game.loadout.pack().contains(GraveMaul));
        assert_eq!(
            game.weapon(),
            Some(Weapon::Hatchet),
            "taking a weapon does not put it in hand"
        );
        assert_eq!(game.wear(Slot::Weapon, GraveMaul), Ok(()));
        let loadout = game.loadout.clone();
        let lying = game.items_in_world();
        assert_eq!(
            lying.len(),
            4,
            "the hatchet, the cap and the maul do not lie"
        );
        // The player dies and stands up again.
        game.health = 0.0;
        let mut events = stepped(&mut game, world, idle());
        assert_eq!(events, [Event::PlayerDied]);
        let mut steps = 0;
        while !events.contains(&Event::Respawned) {
            events = stepped(&mut game, world, idle());
            steps += 1;
            assert!(steps < (DYING_TIME / STEP) as usize + 10, "no respawn");
        }
        assert_eq!(
            game.loadout, loadout,
            "the pack and what is worn are as they were"
        );
        assert_eq!(game.items_in_world(), lying, "the items taken stay taken");
        assert_eq!(game.weapon(), Some(Weapon::Maul));
        assert_eq!(game.health(), HEALTH_MAX);
    }

    #[test]
    fn the_cue_view_gives_the_float_the_turn_and_the_flight_between_the_steps() {
        let item = first().markers.items[0];
        let progress = |elapsed: f32, alpha: f32| {
            CueView {
                item,
                elapsed,
                stow: None,
            }
            .progress(alpha)
        };
        let nothing = CueProgress {
            float: 0.0,
            turn: 0.0,
            stow: 0.0,
        };
        for alpha in [0.0, 0.5, 1.0] {
            assert_eq!(progress(0.0, alpha), nothing, "at the press, alpha {alpha}");
        }
        let half = progress(0.35, 1.0);
        assert!(close(half.float, 0.5) && half.turn == 0.0, "{half:?}");
        let between = progress(0.35, 0.5);
        assert!(
            close(between.float, (0.35 - 0.5 * STEP) / 0.7),
            "{between:?}"
        );
        let floated = progress(1.7, 1.0);
        assert!(
            close(floated.float, 1.0) && close(floated.turn, 40.0_f32.to_radians()),
            "{floated:?}: 40 degrees a second, a second after the float"
        );
        let end = progress(2.9, 1.0);
        assert!(
            close(end.turn, 88.0_f32.to_radians()),
            "{end:?}: 2.2 s at 40 degrees"
        );
        assert_eq!(
            progress(1.0, 5.0),
            progress(1.0, 1.0),
            "alpha is held within 0 and 1"
        );
        assert_eq!(progress(1.0, -3.0), progress(1.0, 0.0));
        // The flight: 0 while the item is held, then its share of half a second, the turn going on.
        let flying = |stow: f32, alpha: f32| {
            CueView {
                item,
                elapsed: 2.9 + stow,
                stow: Some(stow),
            }
            .progress(alpha)
        };
        assert_eq!(flying(0.0, 1.0).stow, 0.0, "the flight has just begun");
        assert_eq!(flying(0.0, 0.0).stow, 0.0, "and is not before its start");
        assert!(close(flying(0.25, 1.0).stow, 0.5), "half way");
        assert!(
            close(flying(0.25, 0.5).stow, (0.25 - 0.5 * STEP) / 0.5),
            "between two steps"
        );
        assert_eq!(flying(0.5, 1.0).stow, 1.0, "arrived");
        let (held, flown) = (progress(2.9, 1.0), flying(0.5, 1.0));
        assert!(
            flown.turn > held.turn && close(flown.float, 1.0),
            "it goes on turning: {held:?} then {flown:?}"
        );
    }

    #[test]
    fn the_cue_view_names_each_item_once_it_has_floated_into_view() {
        let base = first().markers.items[0];
        for kind in KINDS {
            let item = ItemSpawn { kind, ..base };
            let name = |elapsed: f32| {
                CueView {
                    item,
                    elapsed,
                    stow: None,
                }
                .name()
            };
            for elapsed in [0.0, 0.35, 0.69] {
                assert_eq!(name(elapsed), None, "{kind:?} at {elapsed} s");
            }
            for elapsed in [0.7, 0.7 - 1e-5, 1.2, 2.8] {
                assert_eq!(
                    name(elapsed),
                    Some(texts::item_name(kind)),
                    "{kind:?} at {elapsed} s"
                );
            }
        }
    }

    #[test]
    fn the_cue_names_the_item_from_step_42_until_it_flies_away() {
        let world = first();
        let mut game = cue_of(Loadout::default(), 0);
        let name = |game: &Game| game.item_cue().expect("the cue goes on").name();
        assert_eq!(name(&game), None, "the press");
        for step in 1..174 {
            wait(&mut game, 1);
            let expected = (step >= 42).then_some("Rusted Hatchet");
            assert_eq!(name(&game), expected, "step {step}");
        }
        // The step that sends the item on its flight takes the name with it.
        wait(&mut game, 1);
        assert_eq!(name(&game), None, "it flies");
        let events = fly_in(&mut game);
        assert_eq!(
            events,
            [Event::ItemTaken {
                item: RustedHatchet
            }]
        );
        assert!(game.item_cue().is_none(), "no cue, no name");
        // A key that sends the item in early takes the name with it.
        let mut game = cue_of(Loadout::default(), 0);
        for _ in 1..60 {
            stepped(&mut game, world, idle());
        }
        assert!(name(&game).is_some());
        stepped(&mut game, world, act());
        assert_eq!(name(&game), None, "the item flies early");
    }
}
