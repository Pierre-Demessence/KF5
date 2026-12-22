//! A conversation: the stranger's lines, which type in letter by letter, and the press of the
//! action key that shows the rest of a line and then goes on to the next. Pure: a [`Dialogue`]
//! counts the steps it is given and knows neither the world nor the picture. The game
//! (`super::Game`) begins one at the stranger and stands the world still while it lasts.

use super::texts;
use super::tuning::{LETTERS_PER_SECOND, STEP};

/// What the stranger says the first time, a line a sentence (`docs/design/gameplay.md`, Talking).
pub const STRANGER_LINES: [&str; 11] = [
    texts::STRANGER_MIST,
    texts::STRANGER_NAME,
    texts::STRANGER_FIRE,
    texts::STRANGER_NOTHING,
    texts::STRANGER_HATCHET,
    texts::STRANGER_TAKE_IT,
    texts::STRANGER_WEIGHT,
    texts::STRANGER_PALE_THINGS,
    texts::STRANGER_WAKE_THEM,
    texts::STRANGER_GUARDIAN,
    texts::STRANGER_MAUL,
];
/// What he says the first time to a player who has a weapon already: the same, less the three lines
/// on having none and where one lies.
pub const STRANGER_LINES_ARMED: [&str; 8] = [
    texts::STRANGER_MIST,
    texts::STRANGER_NAME,
    texts::STRANGER_FIRE,
    texts::STRANGER_WEIGHT,
    texts::STRANGER_PALE_THINGS,
    texts::STRANGER_WAKE_THEM,
    texts::STRANGER_GUARDIAN,
    texts::STRANGER_MAUL,
];
/// What he says every time after: where the way goes on.
pub const STRANGER_HINT: [&str; 1] = [texts::STRANGER_WAY];

/// A conversation going on: which of its lines is said, and how much of it has typed in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dialogue {
    lines: &'static [&'static str],
    /// The line being said, an index of `lines`.
    line: usize,
    /// The steps the line has typed for. Steps and not seconds, so a long line does not gather the
    /// rounding of its many steps.
    steps: u32,
    /// Whether a press has shown the rest of the line.
    shown: bool,
}

impl Dialogue {
    /// A conversation of `lines`, at the start of the first with no letter shown.
    pub fn new(lines: &'static [&'static str]) -> Dialogue {
        Dialogue {
            lines,
            line: 0,
            steps: 0,
            shown: false,
        }
    }

    /// What is being said.
    pub fn view(&self) -> DialogueView {
        let line = self.lines.get(self.line).copied().unwrap_or("");
        let length = line.chars().count();
        // A tenth of a step is far more than the rounding.
        let typed = ((self.steps as f32 + 0.1) * STEP * LETTERS_PER_SECOND) as usize;
        DialogueView {
            line,
            letters: if self.shown {
                length
            } else {
                typed.min(length)
            },
        }
    }

    /// Goes on by one step, `pressed` being whether the action key went down in it. A press while
    /// the line types shows the rest of it, and a press on a whole line begins the next. Returns
    /// whether the conversation is over: the press came on its last line, whole.
    pub fn step(&mut self, pressed: bool) -> bool {
        if !pressed {
            self.steps = self.steps.saturating_add(1);
            return false;
        }
        if !self.view().is_whole() {
            self.shown = true;
            return false;
        }
        if self.line + 1 >= self.lines.len() {
            return true;
        }
        *self = Dialogue {
            line: self.line + 1,
            ..Dialogue::new(self.lines)
        };
        false
    }
}

/// What a conversation shows: the line and how many of its letters, spaces included, have typed in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DialogueView {
    pub line: &'static str,
    pub letters: usize,
}

impl DialogueView {
    /// Whether the whole line shows: the next press goes on.
    pub fn is_whole(&self) -> bool {
        self.letters >= self.line.chars().count()
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::PI;

    use glam::{Vec2, Vec3};

    use super::*;
    use crate::art::trig::{forward_of, yaw_of};
    use crate::game::combat::{SwingPhase, Weapon};
    use crate::game::fixture::first;
    use crate::game::items::Loadout;
    use crate::game::monsters::MonsterPhase;
    use crate::game::player::wrap;
    use crate::game::test_support::{
        act, armed, attack, idle, keys, put_monster_at, put_player, set_phase, stepped,
    };
    use crate::game::tuning::{TALK_EASE_TIME, TALK_LIGHT};
    use crate::game::{Event, Game, Start};
    use crate::input::Action;
    use crate::world::markers::ItemKind;

    const TWO: [&str; 2] = ["So the mist let you walk.", "Go."];

    fn run(dialogue: &mut Dialogue, steps: usize) {
        for _ in 0..steps {
            assert!(!dialogue.step(false), "time alone ends no conversation");
        }
    }

    #[test]
    fn a_line_types_in_letter_by_letter_at_its_rate() {
        let mut dialogue = Dialogue::new(&TWO);
        assert_eq!(dialogue.view().letters, 0, "it begins with nothing shown");
        let mut before = 0;
        for step in 1..=60 {
            run(&mut dialogue, 1);
            let letters = dialogue.view().letters;
            assert!(letters == before || letters == before + 1, "step {step}");
            if step == 30 {
                assert_eq!(letters, 20, "half a second is 20 letters");
            }
            assert_eq!(
                dialogue.view().is_whole(),
                step >= 38,
                "25 letters take 0.625 s, step {step}"
            );
            before = letters;
        }
        assert_eq!(before, TWO[0].len());
    }

    #[test]
    fn a_line_waits_whole_for_as_long_as_no_key_goes_down() {
        let mut dialogue = Dialogue::new(&TWO);
        run(&mut dialogue, 100_000);
        assert_eq!(dialogue.view().line, TWO[0]);
        assert!(dialogue.view().is_whole());
    }

    #[test]
    fn a_press_shows_the_rest_and_the_next_press_goes_on() {
        let mut dialogue = Dialogue::new(&TWO);
        run(&mut dialogue, 5);
        assert!(!dialogue.view().is_whole());
        assert!(!dialogue.step(true));
        let whole = dialogue.view();
        assert_eq!((whole.line, whole.letters), (TWO[0], TWO[0].len()));
        assert!(!dialogue.step(true));
        let next = dialogue.view();
        assert_eq!((next.line, next.letters), (TWO[1], 0), "from no letter");
    }

    #[test]
    fn a_press_on_a_line_that_has_typed_to_its_end_goes_on_at_once() {
        let mut dialogue = Dialogue::new(&TWO);
        run(&mut dialogue, 60);
        assert!(!dialogue.step(true));
        assert_eq!(dialogue.view().line, TWO[1]);
    }

    #[test]
    fn the_press_on_the_last_line_whole_ends_it_and_no_earlier_one_does() {
        let mut dialogue = Dialogue::new(&STRANGER_LINES);
        for line in STRANGER_LINES {
            assert_eq!(dialogue.view().line, line);
            assert!(!dialogue.step(true), "the rest of {line:?}");
            let over = dialogue.step(true);
            assert_eq!(over, line == texts::STRANGER_MAUL, "{line:?}");
        }
    }

    #[test]
    fn his_lines_are_those_of_the_design() {
        let design = include_str!("../../docs/design/gameplay.md");
        let talking = design
            .split("## Talking")
            .nth(1)
            .and_then(|rest| rest.split("\n## ").next())
            .expect("the design has a Talking section");
        for (index, line) in STRANGER_LINES.iter().enumerate() {
            let row = format!("{}. \"{line}\"", index + 1);
            assert!(talking.contains(&row), "{row}");
        }
        assert!(!talking.contains("\n12. "), "eleven lines and no more");
        let hint = format!("Hint when you return: \"{}\"", STRANGER_HINT[0]);
        assert!(talking.contains(&hint), "{hint}");
    }

    // ---- The conversation in the game (AC16, AC19)

    /// A game with `loadout` whose player stands `metres` in front of the stranger's head, looking
    /// `off` radians to the right of it.
    fn before_him(loadout: Loadout, metres: f32, off: f32) -> Game {
        let world = first();
        let mut game = Game::new(world, Start::Stranger, loadout);
        let him = game.stranger(1.0);
        let ahead = forward_of(him.yaw);
        let eyes = him.eyes();
        let at = Vec3::new(eyes.x + ahead.x * metres, 0.0, eyes.z + ahead.y * metres);
        put_player(&mut game, world, at, yaw_of(-ahead) + off);
        game
    }

    fn press(game: &mut Game) -> Vec<Event> {
        stepped(game, first(), act())
    }

    /// Presses the action key until the conversation is over, and gives the lines it showed.
    fn hear_out(game: &mut Game) -> Vec<&'static str> {
        let mut heard = Vec::new();
        while let Some(said) = game.conversation() {
            if heard.last() != Some(&said.line) {
                heard.push(said.line);
            }
            assert!(heard.len() < 20, "it goes on for ever");
            press(game);
        }
        heard
    }

    #[test]
    fn the_action_key_at_him_starts_his_lines_and_then_only_ever_his_hint() {
        let mut game = before_him(Loadout::default(), 1.5, 0.0);
        assert_eq!(game.conversation(), None);
        assert_eq!(press(&mut game), [Event::ConversationStarted]);
        let said = game.conversation().expect("he talks");
        assert_eq!((said.line, said.letters), (STRANGER_LINES[0], 0));
        assert_eq!(hear_out(&mut game), STRANGER_LINES);
        for _ in 0..2 {
            assert_eq!(press(&mut game), [Event::ConversationStarted]);
            assert_eq!(hear_out(&mut game), STRANGER_HINT);
        }
        assert_eq!(
            game.loadout(),
            &Loadout::default(),
            "he gives nothing but words"
        );
    }

    #[test]
    fn a_player_who_has_a_weapon_is_not_told_that_one_lies_behind_him() {
        let lines: Vec<&str> = STRANGER_LINES
            .into_iter()
            .enumerate()
            .filter(|(index, _)| !(3..6).contains(index))
            .map(|(_, line)| line)
            .collect();
        assert_eq!(lines, STRANGER_LINES_ARMED);
        let in_the_pack = Loadout::new(&[ItemKind::RustedHatchet], &[]);
        for loadout in [in_the_pack, armed(Weapon::Maul)] {
            let mut game = before_him(loadout, 1.5, 0.0);
            press(&mut game);
            assert_eq!(hear_out(&mut game), STRANGER_LINES_ARMED);
            press(&mut game);
            assert_eq!(hear_out(&mut game), STRANGER_HINT);
        }
        let mut game = before_him(Loadout::new(&[ItemKind::HealingHerb], &[]), 1.5, 0.0);
        press(&mut game);
        assert_eq!(hear_out(&mut game), STRANGER_LINES, "a herb is no weapon");
    }

    #[test]
    fn he_is_reached_within_two_metres_of_his_head_and_sixty_degrees_of_the_look() {
        for (metres, off, reached) in [
            (0.7, 0.0, true),
            (1.95, 0.0, true),
            (2.05, 0.0, false),
            (1.5, 0.98, true),
            (1.5, -0.98, true),
            (1.5, 1.1, false),
            (1.5, PI, false),
        ] {
            let mut game = before_him(Loadout::default(), metres, off);
            press(&mut game);
            assert_eq!(
                game.conversation().is_some(),
                reached,
                "{metres} m off, {off} rad to the side"
            );
        }
        // Without the key nothing begins.
        let mut game = before_him(Loadout::default(), 1.5, 0.0);
        for _ in 0..60 {
            stepped(&mut game, first(), idle());
        }
        assert_eq!(game.conversation(), None);
    }

    #[test]
    fn the_world_stands_still_while_he_talks_and_goes_on_after() {
        let world = first();
        let mut game = before_him(armed(Weapon::Hatchet), 1.5, 0.0);
        // A swing that has struck, so the bar is on its way back, and a worm at the player's back,
        // out of the swing's way, that is awake and winds up.
        stepped(&mut game, world, attack());
        while game.swing_view().phase != SwingPhase::Active {
            stepped(&mut game, world, idle());
        }
        assert!(game.swing_fraction() < 0.5);
        put_monster_at(&mut game, 0, -1.5, 0.0);
        set_phase(&mut game, 0, MonsterPhase::Windup);
        game.set_monsters_act(true);
        press(&mut game);
        let (worm, bar) = (game.monsters()[0], game.swing_fraction());
        let at = game.pose(1.0).eye;
        assert!(worm.frozen);
        assert_eq!(
            game.swing_view().phase,
            SwingPhase::Idle,
            "the weapon comes down"
        );
        let mut everything = keys(&[
            Action::Forward,
            Action::Run,
            Action::Attack,
            Action::StrafeLeft,
            Action::TurnLeft,
        ]);
        everything.pressed = everything.held;
        everything.pressed.insert(Action::Eat);
        for step in 0..600 {
            assert_eq!(stepped(&mut game, world, everything), [], "step {step}");
        }
        assert_eq!(game.monsters()[0], worm);
        assert_eq!(game.swing_fraction(), bar);
        assert_eq!(game.pose(1.0).eye, at);
        assert_eq!(game.conversation().unwrap().line, STRANGER_LINES[0]);
        hear_out(&mut game);
        for _ in 0..90 {
            stepped(&mut game, world, keys(&[Action::StrafeLeft]));
        }
        let after = game.monsters()[0];
        assert_ne!(
            (after.phase, after.elapsed),
            (worm.phase, worm.elapsed),
            "the monsters act again"
        );
        assert!(game.swing_fraction() > bar, "the bar refills");
        assert!((game.pose(1.0).eye - at).length() > 0.3, "and he walks");
    }

    #[test]
    fn the_view_eases_onto_his_face_and_the_mouse_does_not_move_it() {
        let world = first();
        let mut game = before_him(Loadout::default(), 1.5, 0.9);
        let start = game.pose(1.0);
        press(&mut game);
        assert_eq!(game.pose(0.0), start);
        assert_eq!(game.pose(1.0), start);
        let mut before = start;
        for step in 1..=30 {
            stepped(&mut game, world, idle());
            game.look(0.4, 0.3);
            assert_eq!(game.pose(0.0), before, "step {step}: no jump between steps");
            let now = game.pose(1.0);
            let turned = wrap(now.yaw - before.yaw);
            assert!((-0.06..=0.0).contains(&turned), "step {step}: {turned} rad");
            before = now;
        }
        let there = game.pose(1.0);
        let to = game.stranger(1.0).eyes() - there.eye;
        assert!(wrap(there.yaw - yaw_of(Vec2::new(to.x, to.z))).abs() < 1e-3);
        // Under his eyes and over his lap.
        let level = to.y.atan2(Vec2::new(to.x, to.z).length());
        assert!((0.05..0.3).contains(&(level - there.pitch)));
        for _ in 0..30 {
            stepped(&mut game, world, idle());
        }
        assert_eq!(game.pose(1.0), there, "and stays there");
        hear_out(&mut game);
        game.look(0.4, 0.0);
        let turned = wrap(game.pose(1.0).yaw - there.yaw);
        assert!((turned - 0.4).abs() < 1e-4, "the mouse turns it again");
    }

    #[test]
    fn the_scene_dims_and_he_turns_to_the_player_as_it_begins_and_both_come_back_after() {
        let world = first();
        let mut game = before_him(Loadout::default(), 1.5, 0.0);
        assert_eq!((game.scene_light(1.0), game.stranger(1.0).heed), (1.0, 0.0));
        press(&mut game);
        let ease = (TALK_EASE_TIME / STEP).round() as usize;
        let mut light = 1.0;
        for step in 1..=ease {
            stepped(&mut game, world, idle());
            assert_eq!(game.scene_light(0.0), light, "step {step}");
            let now = game.scene_light(1.0);
            assert!(now < light && light - now < 0.05, "step {step}: {now}");
            assert!((game.scene_light(0.5) - (light + now) / 2.0).abs() < 0.01);
            light = now;
        }
        assert!((game.scene_light(1.0) - TALK_LIGHT).abs() < 1e-4);
        assert!((game.stranger(1.0).heed - 1.0).abs() < 1e-4);
        assert_eq!(game.stranger(1.0).visitor, game.pose(1.0).eye);
        hear_out(&mut game);
        for _ in 0..=ease {
            stepped(&mut game, world, idle());
        }
        assert_eq!((game.scene_light(1.0), game.stranger(1.0).heed), (1.0, 0.0));
    }

    #[test]
    fn something_has_the_keys_only_while_he_talks() {
        let mut game = before_him(Loadout::default(), 1.5, 0.0);
        assert!(!game.is_held());
        press(&mut game);
        assert!(game.is_held());
        hear_out(&mut game);
        assert!(!game.is_held());
    }
}
