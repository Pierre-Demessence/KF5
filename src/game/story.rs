//! What the game remembers of the story and tells the player as it goes: whether the stranger has
//! said his lines, and the hints ([`Hint`]), each of which shows once, the first time it is of use,
//! until the player has acted on it or its time is up ([`Story`]). [`Prompt`] is the word of what
//! the action key does at the thing before the player. Pure: the game (`super::Game`) says what
//! happened and counts the steps; `src/ui/notices.rs` draws the two.

use super::combat::TIME_SLACK;
use super::items::Loadout;
use super::texts;
use super::tuning::{HINT_LEAST_TIME, HINT_TIME, STEP};

/// A hint, in the order the game first has a use for them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hint {
    /// How to walk, look and act: once the player has woken.
    Walk,
    /// Which key opens the pack: once the first item is taken.
    Pack,
    /// How to strike: once the first weapon is worn.
    Strike,
}

impl Hint {
    pub const ALL: [Hint; 3] = [Hint::Walk, Hint::Pack, Hint::Strike];

    /// What it says.
    pub fn text(self) -> &'static str {
        match self {
            Hint::Walk => texts::HINT_WALK,
            Hint::Pack => texts::HINT_PACK,
            Hint::Strike => texts::HINT_STRIKE,
        }
    }

    /// How long it stays at least once the player has acted on it, in seconds since it came up: a
    /// player who already walks still reads how to look. The pack's says one thing, so it goes at
    /// once.
    fn least(self) -> f32 {
        match self {
            Hint::Walk | Hint::Strike => HINT_LEAST_TIME,
            Hint::Pack => 0.0,
        }
    }
}

/// What the action key does at the thing before the player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prompt {
    /// At the stranger.
    Talk,
    /// At an item.
    Take,
    /// At a waystone.
    Touch,
}

impl Prompt {
    pub const ALL: [Prompt; 3] = [Prompt::Talk, Prompt::Take, Prompt::Touch];

    /// The word beside the action key's cap.
    pub fn word(self) -> &'static str {
        match self {
            Prompt::Talk => texts::PROMPT_TALK,
            Prompt::Take => texts::PROMPT_TAKE,
            Prompt::Touch => texts::PROMPT_TOUCH,
        }
    }
}

/// The hint that shows.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Showing {
    hint: Hint,
    /// Seconds it has shown.
    elapsed: f32,
    /// Whether the player has done what it says.
    heeded: bool,
}

/// What has happened of the story, as far as the game needs to know.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Story {
    /// Whether the stranger has said his lines, after which he has only his last word.
    pub talked: bool,
    /// Which hints have been given, in [`Hint::ALL`]'s order: none is given twice.
    given: [bool; 3],
    showing: Option<Showing>,
}

impl Story {
    /// The story of a player who starts with `loadout`: one who has things in the pack, or a weapon
    /// in hand, is not told how to use them.
    pub fn new(loadout: &Loadout) -> Story {
        let mut given = [false; 3];
        given[Hint::Pack as usize] = loadout.pack() != Loadout::default().pack();
        given[Hint::Strike as usize] = loadout.worn().weapon().is_some();
        Story {
            talked: false,
            given,
            showing: None,
        }
    }

    /// Shows `hint` from now on, in place of the one that shows, unless it has been given.
    pub fn give(&mut self, hint: Hint) {
        let given = &mut self.given[hint as usize];
        if !*given {
            *given = true;
            self.showing = Some(Showing {
                hint,
                elapsed: 0.0,
                heeded: false,
            });
        }
    }

    /// The player did what `hint` says: it goes, at once or when it has shown for its least time.
    pub fn heed(&mut self, hint: Hint) {
        if let Some(showing) = self.showing.as_mut().filter(|now| now.hint == hint) {
            showing.heeded = true;
        }
        self.clear_when_over();
    }

    /// Goes on by one step in which the hint could be read.
    pub fn step(&mut self) {
        if let Some(showing) = &mut self.showing {
            showing.elapsed += STEP;
        }
        self.clear_when_over();
    }

    fn clear_when_over(&mut self) {
        self.showing = self.showing.filter(|now| {
            let time = if now.heeded {
                now.hint.least()
            } else {
                HINT_TIME
            };
            now.elapsed < time - TIME_SLACK
        });
    }

    /// The hint that shows.
    pub fn hint(&self) -> Option<Hint> {
        self.showing.map(|showing| showing.hint)
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::PI;

    use glam::{Vec2, Vec3};

    use super::*;
    use crate::art::trig::{forward_of, yaw_of};
    use crate::game::combat::SwingPhase;
    use crate::game::fixture::first;
    use crate::game::items::Slot;
    use crate::game::monsters::MonsterPhase;
    use crate::game::test_support::{
        act, attack, hold_attack, idle, keys, put_monster_at, put_player, set_health, set_phase,
        stepped,
    };
    use crate::game::tuning::{WAKE_EYE_DROP, WAKE_TIME};
    use crate::game::{Event, Game, Start};
    use crate::input::Action;
    use crate::world::markers::ItemKind;

    /// The seconds `story`'s hint goes on showing for, from now.
    fn lasts(story: &mut Story) -> f32 {
        let hint = story.hint().expect("a hint shows");
        let mut steps = 0;
        while story.hint() == Some(hint) {
            story.step();
            steps += 1;
            assert!(steps < 10_000, "{hint:?} never goes");
        }
        steps as f32 * STEP
    }

    fn fresh() -> Story {
        Story::new(&Loadout::default())
    }

    #[test]
    fn each_hint_shows_once_for_eight_seconds() {
        let mut story = fresh();
        assert_eq!(story.hint(), None);
        for hint in Hint::ALL {
            story.give(hint);
            assert_eq!(story.hint(), Some(hint));
            assert!((lasts(&mut story) - 8.0).abs() < 0.02, "{hint:?}");
            assert_eq!(story.hint(), None);
            story.give(hint);
            assert_eq!(story.hint(), None, "{hint:?} a second time");
        }
    }

    #[test]
    fn a_hint_the_player_acts_on_goes_once_it_could_be_read_and_the_packs_at_once() {
        for hint in [Hint::Walk, Hint::Strike] {
            let mut story = fresh();
            story.give(hint);
            story.heed(hint);
            assert!((lasts(&mut story) - HINT_LEAST_TIME).abs() < 0.02);
            // Acted on late, it goes at once.
            let mut story = fresh();
            story.give(hint);
            for _ in 0..300 {
                story.step();
            }
            assert_eq!(story.hint(), Some(hint));
            story.heed(hint);
            assert_eq!(story.hint(), None);
        }
        let mut story = fresh();
        story.give(Hint::Pack);
        story.heed(Hint::Pack);
        assert_eq!(story.hint(), None);
    }

    #[test]
    fn a_new_hint_takes_the_place_of_the_old_and_only_its_own_act_ends_it() {
        let mut story = fresh();
        story.give(Hint::Walk);
        story.give(Hint::Pack);
        assert_eq!(story.hint(), Some(Hint::Pack));
        story.heed(Hint::Walk);
        story.heed(Hint::Strike);
        assert_eq!(story.hint(), Some(Hint::Pack));
        // Given again while another shows, a hint that has gone does not come back.
        story.give(Hint::Walk);
        assert_eq!(story.hint(), Some(Hint::Pack));
    }

    #[test]
    fn a_player_who_starts_with_things_is_not_told_how_to_use_them() {
        let mut story = Story::new(&Loadout::new(&[ItemKind::HealingHerb], &[]));
        story.give(Hint::Pack);
        assert_eq!(story.hint(), None);
        story.give(Hint::Strike);
        assert_eq!(story.hint(), Some(Hint::Strike), "a herb is no weapon");
        let mut story = Story::new(&Loadout::new(&[], &[ItemKind::RustedHatchet]));
        story.give(Hint::Strike);
        story.give(Hint::Pack);
        assert_eq!(story.hint(), None);
    }

    #[test]
    fn the_hints_and_the_prompts_are_those_of_the_design() {
        let design = include_str!("../../docs/design/gameplay.md");
        for hint in Hint::ALL {
            assert_eq!(Hint::ALL[hint as usize], hint);
            let quoted = format!(": \"{}\"", hint.text());
            assert!(design.contains(&quoted), "{quoted}");
        }
        for prompt in Prompt::ALL {
            let quoted = format!("\"{} {}\"", texts::KEY_ACT, prompt.word());
            assert!(design.contains(&quoted), "{quoted}");
        }
    }

    // ---- In the game (AC19)

    /// A game that begins at the wake-up, the player lying there.
    fn waking() -> Game {
        let mut game = Game::new(first(), Start::Ravine, Loadout::default());
        game.wake_up();
        game
    }

    /// Steps `game` until its waking is over, and gives the steps it took.
    fn wake(game: &mut Game) -> usize {
        for step in 1..1000 {
            if stepped(game, first(), idle()).contains(&Event::Woke) {
                return step;
            }
        }
        panic!("the player never wakes");
    }

    #[test]
    fn the_view_fades_in_from_black_while_it_rises_and_no_key_is_heard_until_it_is_up() {
        let world = first();
        let up = Game::new(world, Start::Ravine, Loadout::default()).pose(1.0);
        let mut game = waking();
        assert_eq!(game.fade(), 1.0);
        let low = game.pose(1.0);
        assert!((up.eye.y - low.eye.y - WAKE_EYE_DROP).abs() < 1e-4);
        assert!(low.pitch > 0.5, "it looks up from the ground");
        let mut everything = keys(&[Action::Forward, Action::TurnLeft, Action::Attack]);
        everything.pressed = act().pressed;
        let steps = (WAKE_TIME / STEP).round() as usize;
        let mut before = (game.fade(), low);
        for step in 1..steps {
            assert_eq!(stepped(&mut game, world, everything), [], "step {step}");
            game.look(0.5, 0.5);
            assert!(game.is_held());
            let now = (game.fade(), game.pose(1.0));
            assert!(now.0 < before.0, "step {step}: it clears");
            assert!(now.1.eye.y >= before.1.eye.y && now.1.eye.y - before.1.eye.y < 0.03);
            assert!(now.1.pitch <= before.1.pitch);
            assert!((game.pose(0.0).eye.y - before.1.eye.y).abs() < 1e-4);
            assert_eq!(now.1.yaw, up.yaw);
            before = now;
        }
        assert_eq!(stepped(&mut game, world, everything), [Event::Woke]);
        assert_eq!((game.fade(), game.pose(1.0)), (0.0, up));
        assert!(!game.is_held());
    }

    #[test]
    fn a_death_does_not_wake_the_player_at_the_start_again() {
        let world = first();
        let mut game = waking();
        wake(&mut game);
        set_health(&mut game, 1.0);
        put_monster_at(&mut game, 0, 2.0, 0.0);
        set_phase(&mut game, 0, MonsterPhase::Alert);
        game.set_monsters_act(true);
        let mut lived = 0;
        while !stepped(&mut game, world, idle()).contains(&Event::Respawned) {
            lived += 1;
            assert!(lived < 2000, "the worm kills");
        }
        assert!(!game.is_held(), "it stands at once");
        let there = game.pose(1.0);
        let up = Game::new(world, Start::Ravine, Loadout::default()).pose(1.0);
        assert_eq!((there.eye, there.pitch), (up.eye, up.pitch));
        for _ in 0..600 {
            assert!(!stepped(&mut game, world, idle()).contains(&Event::Woke));
        }
        assert_eq!(game.hint(), None);
    }

    #[test]
    fn the_walk_hint_follows_the_waking_and_goes_when_the_player_walks() {
        let world = first();
        let mut game = waking();
        assert_eq!(game.hint(), None);
        assert_eq!(wake(&mut game), (WAKE_TIME / STEP).round() as usize);
        assert_eq!(game.hint(), Some(Hint::Walk));
        let shown = |game: &mut Game, input: crate::game::Input| {
            let mut steps = 0;
            while game.hint().is_some() {
                stepped(game, world, input);
                steps += 1;
            }
            steps as f32 * STEP
        };
        let walked = shown(&mut game, keys(&[Action::StrafeLeft]));
        assert!((walked - HINT_LEAST_TIME).abs() < 0.05, "{walked}");
        let mut game = waking();
        wake(&mut game);
        let stood = shown(&mut game, keys(&[Action::TurnLeft]));
        assert!((stood - HINT_TIME).abs() < 0.05, "{stood}");
        // Without the waking there is no hint.
        let mut game = Game::new(world, Start::Stranger, Loadout::default());
        stepped(&mut game, world, idle());
        assert_eq!(game.hint(), None);
    }

    #[test]
    fn taking_wearing_and_striking_bring_and_end_the_two_other_hints() {
        let world = first();
        let mut game = Game::new(world, Start::Stranger, Loadout::default());
        let hatchet = world.markers.items[0];
        let ahead = forward_of(hatchet.yaw);
        let at = hatchet.position - Vec3::new(ahead.x, 0.0, ahead.y) * 1.2;
        put_player(&mut game, world, at, hatchet.yaw);
        stepped(&mut game, world, idle());
        assert_eq!(game.prompt(), Some(Prompt::Take));
        stepped(&mut game, world, act());
        while game.item_cue().is_some() {
            assert_eq!((game.prompt(), game.hint()), (None, None), "in the cue");
            stepped(&mut game, world, idle());
        }
        assert_eq!(game.hint(), Some(Hint::Pack));
        assert_eq!(game.prompt(), None, "nothing is left to take there");
        game.pack_opened();
        assert_eq!(game.hint(), None);
        game.wear(Slot::Weapon, ItemKind::RustedHatchet).unwrap();
        assert_eq!(game.hint(), Some(Hint::Strike));
        // Readied it stays; struck, it goes once it has shown for its least time.
        for _ in 0..240 {
            let held = if game.swing_view().phase == SwingPhase::Idle {
                attack()
            } else {
                hold_attack()
            };
            stepped(&mut game, world, held);
        }
        assert_eq!(game.hint(), Some(Hint::Strike));
        stepped(&mut game, world, idle());
        stepped(&mut game, world, idle());
        assert_eq!(game.hint(), None);
        game.take_off(Slot::Weapon);
        game.wear(Slot::Weapon, ItemKind::RustedHatchet).unwrap();
        assert_eq!(game.hint(), None, "once");
    }

    #[test]
    fn a_hint_is_hidden_and_its_time_stands_still_while_something_else_has_the_keys() {
        let world = first();
        let mut game = waking();
        wake(&mut game);
        let him = game.stranger(1.0);
        let visit = world.markers.visit;
        let before = him.eyes() + Vec3::new(visit.x, 0.0, visit.y) * 1.5;
        let to_him = yaw_of(-visit);
        put_player(&mut game, world, before, to_him);
        for _ in 0..60 {
            stepped(&mut game, world, idle());
        }
        assert_eq!(game.hint(), Some(Hint::Walk));
        stepped(&mut game, world, act());
        // Longer than the hint lasts.
        for _ in 0..600 {
            assert!(game.conversation().is_some());
            assert_eq!(game.hint(), None);
            stepped(&mut game, world, idle());
        }
        while game.conversation().is_some() {
            assert_eq!(game.hint(), None);
            stepped(&mut game, world, act());
        }
        let mut left = 0;
        while game.hint() == Some(Hint::Walk) {
            stepped(&mut game, world, idle());
            left += 1;
        }
        let left = left as f32 * STEP;
        assert!((left - (HINT_TIME - 1.0)).abs() < 0.05, "{left} s are left");
    }

    #[test]
    fn the_prompt_names_the_nearest_thing_the_action_key_acts_on() {
        let world = first();
        let mut game = Game::new(world, Start::Stranger, Loadout::default());
        stepped(&mut game, world, idle());
        assert_eq!(game.prompt(), None, "the start is out of his reach");
        let him = game.stranger(1.0);
        let visit = world.markers.visit;
        let before = him.eyes() + Vec3::new(visit.x, 0.0, visit.y) * 1.5;
        let to_him = yaw_of(-visit);
        for (turn, prompt) in [(0.0, Some(Prompt::Talk)), (PI, None)] {
            put_player(&mut game, world, before, to_him + turn);
            stepped(&mut game, world, idle());
            assert_eq!(game.prompt(), prompt);
        }
        put_player(&mut game, world, before, to_him);
        stepped(&mut game, world, act());
        assert!(game.conversation().is_some());
        assert_eq!(game.prompt(), None, "he talks");
        let mut game = Game::new(world, Start::Forest, Start::Forest.loadout(None));
        let stone = world.markers.waystones[0];
        let at = stone.respawn.position;
        let to = stone.statue - at;
        let near = stone.statue - to.normalize() * 1.6;
        put_player(&mut game, world, near, yaw_of(Vec2::new(to.x, to.z)));
        stepped(&mut game, world, idle());
        assert_eq!(game.prompt(), Some(Prompt::Touch));
        let events = stepped(&mut game, world, act());
        assert_eq!(events, [Event::WaystoneTouched { index: 0 }]);
    }
}
