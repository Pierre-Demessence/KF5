//! Scripted games for the pictures: a view of the world that shows a monster or a swing is a moment
//! of the real game, not a drawing made for it. The player is stood where the view's table row says
//! and the game is stepped with a fixed script of keys until the moment the picture wants, so the
//! monster is in the pose its rules put it in and the weapon is where the swing's curve has it.
//! The same arguments always give the same moment, since the game runs in fixed steps.
//!
//! `ravine-monster` is the first worm woken by the player's coming near and left to rise: it faces
//! the player, risen and alert, swaying. `ravine-fight` is the player close to it, the attack
//! button held down while it rises (the weapon draws back and stays readied) and let go once it is
//! up, cut at the impact time, when the head crosses the middle of the view. `item-get` is the
//! player in front of the Rusted Hatchet pressing the action key, cut while the item turns in the
//! view. `ravine-stranger` is the player come up the path to the stranger, who looks into his fire,
//! with the hatchet leaning on the cliff behind him. `stranger` is the player before him who has
//! pressed the action key and listened as far as the longest of his lines, whole. Every other view
//! is a camera in the world with nothing moving in it but the stranger's breath, and in
//! `forest-gate` the breath of the monsters, which stand or lie unaware at their posts. The overlay
//! over a moment is the game's too: in `item-get` the item has floated into view, so its name is
//! shown ([`item_name`]), and in `stranger` the line is ([`conversation`]).
//!
//! [`blow`] is a moment of the game that no view names: three frames of the maul landing on the
//! first worm, for the pictures of what a monster does when it takes a blow. The player runs at the
//! worm from its side with the maul drawn back, which wears the swing bar down to a power that does
//! not make it flinch, and lets the maul fall 2.8 m from it.

use glam::Vec2;

use crate::actors::{actors, frame_of};
use crate::art::trig::{forward_of, yaw_of};
use crate::game::combat::{SwingPhase, Weapon};
use crate::game::dialogue::{DialogueView, STRANGER_LINES};
use crate::game::items::Loadout;
use crate::game::monsters::MonsterPhase;
use crate::game::tuning::{RUN_COST, RUN_SPEED, STEP, TALK_EASE_TIME};
use crate::game::{Event, Game, Input};
use crate::input::{Action, Actions};
use crate::render::{Actors, Camera, Frame};
use crate::world::World;
use crate::world::markers::Placement;
use crate::world::views::{FIGHT, GATE, ITEM_GET, MONSTER, STRANGER, TALK, View};

/// The steps the first worm is left to wake and rise, and to stand alert, before `ravine-monster`:
/// it rises in 0.8 s (48 steps) and a second of swaying follows.
const SETTLE_STEPS: usize = 110;
/// The most steps each wait of a scripted moment runs (a worm's rise, a swing's active part, a
/// hit-stop, a flash's fall) before it gives the picture it has.
const FIGHT_LIMIT: usize = 240;
/// The steps `item-get` lets the cue run after the action key goes down: 1.2 s, when the item has
/// floated into view (0.7 s) and turned for half a second.
const CUE_STEPS: usize = 72;

/// The weapon of the blow: the maul, which reaches far enough (2.3 m, and the worm's radius on top)
/// for the player to stand where the worm is whole in the picture.
const BLOW_WEAPON: Weapon = Weapon::Maul;
/// How far from the first worm's post the player stands when the blow lands, in metres. The worm's
/// head is in the picture from here as the blow lands (at 2.3 m its body fills it), and the maul
/// reaches it. The jolt stands the worm up, and in the second frame its head leaves the picture's
/// top edge.
const BLOW_DISTANCE: f32 = 2.8;
/// Where round the worm the player stands, in degrees clockwise from the way the worm faces: on
/// its left, so that it shows in profile, head to the left, and has not turned to face the player
/// (and so has not reared) by the time the blow's frames are taken, since the worm turns toward
/// the player at 120 degrees a second once it is up. The line the run-up takes from here is open
/// ground all the way out; between 120 and 252 degrees it leaves the walkable ground.
const BLOW_BEARING_DEGREES: f32 = 260.0;
/// The swing bar's value when the blow falls, which is the blow's power. A power under
/// [`FLINCH_POWER`] does not make the worm flinch, and a flinching worm does not jolt; one over
/// [`GLANCING_POWER`] is not a glancing blow, whose flash is the weakest.
///
/// [`FLINCH_POWER`]: crate::game::tuning::FLINCH_POWER
/// [`GLANCING_POWER`]: crate::game::tuning::GLANCING_POWER
const BLOW_POWER: f32 = 0.6;
/// How far down the player looks in the blow, in degrees: the fight's own.
const BLOW_PITCH_DEGREES: f32 = -2.0;
/// How long after the hit-stop ends the second frame of the blow is taken, in seconds.
const AFTER_THE_STOP: f32 = 0.1;

/// Whether the view named `name` is a moment of the game and not a camera alone.
pub fn is_scripted(name: &str) -> bool {
    [MONSTER, FIGHT, ITEM_GET, STRANGER, TALK].contains(&name)
}

/// The name of the item the overlay shows over the moment `view` is: the item of the cue in
/// `item-get`, whose name stands under it once it is held, and none in any other view. It is read
/// from the same game as the frame, so the two always agree on the moment.
pub fn item_name(world: &World, view: &View) -> Option<&'static str> {
    match view.name {
        ITEM_GET => take(world, view).item_cue().and_then(|cue| cue.name()),
        _ => None,
    }
}

/// What the stranger says over the moment `view` is: his longest line, whole, in `stranger`, and
/// nothing in any other view. It is read from the same game as the frame, as [`item_name`] is.
pub fn conversation(world: &World, view: &View) -> Option<DialogueView> {
    match view.name {
        TALK => listen(world, view, None).conversation(),
        _ => None,
    }
}

/// The frame of `view` at `time` seconds of the play clock with a picture of `lines` lines.
///
/// A view that is a moment of the game ([`is_scripted`]) is that moment: the camera is the player's
/// view, and the monsters, the items, the weapon, the cue and the flashes are the game's. Any other
/// is a camera with nothing moving in it but the stranger's breath. `weapon` is the weapon drawn in hand: none draws none,
/// except in the fight, which holds the hatchet unless told another, and in `item-get`, where the
/// item of the cue takes the weapon's place and the weapon is not held (the hatchet, which is what
/// the player takes there, would not be left to take).
pub fn frame(world: &World, view: &View, lines: u32, time: f32, weapon: Option<Weapon>) -> Frame {
    match view.name {
        MONSTER => {
            let mut game = stand(world, view, weapon);
            run(&mut game, world, SETTLE_STEPS, Actions::default());
            frame_of(&game, lines, 1.0, time)
        }
        FIGHT => {
            let game = fight(world, view, weapon.unwrap_or(Weapon::Hatchet));
            frame_of(&game, lines, 1.0, time)
        }
        ITEM_GET => {
            let game = take(world, view);
            frame_of(&game, lines, 1.0, time)
        }
        STRANGER => frame_of(&stand(world, view, weapon), lines, 1.0, time),
        TALK => frame_of(&listen(world, view, weapon), lines, 1.0, time),
        _ => {
            // The stranger on his rock and a weapon in hand, with nothing else moving: the game
            // puts them where they rest. The gate's view has the monsters too, unaware at their
            // posts, so that the Warden stands before its gate.
            let Actors {
                creatures,
                stranger,
                weapon,
                ..
            } = actors(&stand(world, view, weapon), 1.0, time);
            let creatures = if view.name == GATE {
                creatures
            } else {
                Vec::new()
            };
            Frame {
                time,
                actors: Actors {
                    creatures,
                    stranger,
                    weapon,
                    ..Actors::default()
                },
                ..Frame::new(Camera::from(*view), lines)
            }
        }
    }
}

/// The three frames of a blow ([`blow`]).
#[derive(Clone, Debug, PartialEq)]
pub struct BlowFrames {
    /// The step the blow lands in: the monster flashes and jolts from its strongest, and the game is
    /// about to stand still for the hit-stop.
    pub at: Frame,
    /// [`AFTER_THE_STOP`] after the hit-stop is over: the flash has begun to fade and the jolt is
    /// at its furthest.
    pub after_the_stop: Frame,
    /// The first step after the flash is gone, [`HIT_FLASH_TIME`] after the blow (the hit-stop not
    /// counted): the monster is lit as ever and has all but settled from its jolt.
    ///
    /// [`HIT_FLASH_TIME`]: crate::game::tuning::HIT_FLASH_TIME
    pub later: Frame,
}

/// A blow in the ravine, for the pictures of what a monster does when it takes one: the maul falls
/// on the first worm while it stands up, from the side, and the worm is not made to flinch (a
/// flinching worm does not jolt). It is a moment of the game, like the fight, and no named view: it
/// is the three frames [`BlowFrames`] holds, all drawn at `time` seconds of the play clock with a
/// picture of `lines` lines. The same arguments always give the same frames.
pub fn blow(world: &World, lines: u32, time: f32) -> BlowFrames {
    let mut game = blow_game(world);
    let at = frame_of(&game, lines, 1.0, time);
    // The hit-stop stands the game still for a few steps: the first step that moves it again is
    // the end of it.
    let rest = Input::default();
    for _ in 0..FIGHT_LIMIT {
        game.update(world, &rest);
        if !game.monsters()[0].frozen {
            break;
        }
    }
    for _ in 0..steps_of(AFTER_THE_STOP) {
        game.update(world, &rest);
    }
    let after_the_stop = frame_of(&game, lines, 1.0, time);
    for _ in 0..FIGHT_LIMIT {
        if game.monsters()[0].flash(1.0) == 0.0 {
            break;
        }
        game.update(world, &rest);
    }
    let later = frame_of(&game, lines, 1.0, time);
    BlowFrames {
        at,
        after_the_stop,
        later,
    }
}

/// The fight: the player stands where `view` puts the eye and presses the attack at once, and
/// keeps it down while the first worm rises, so the weapon draws back and is readied whatever
/// its startup. The button comes up when the worm is up: the weapon strikes then, or as soon as
/// its startup is over, and the game runs on to the step nearest the weapon's impact time, when
/// its head crosses the middle of the view. The worm stays out of the weapon's reach.
fn fight(world: &World, view: &View, weapon: Weapon) -> Game {
    let mut game = stand(world, view, Some(weapon));
    let mut button = Actions::default();
    button.insert(Action::Attack);
    game.update(
        world,
        &Input {
            held: button,
            pressed: button,
        },
    );
    let down = Input {
        held: button,
        ..Input::default()
    };
    for _ in 0..FIGHT_LIMIT {
        if game.monsters()[0].phase == MonsterPhase::Alert {
            break;
        }
        game.update(world, &down);
    }
    let impact = weapon.stats().impact;
    for _ in 0..FIGHT_LIMIT {
        let swing = game.swing_view();
        if swing.phase == SwingPhase::Active && swing.elapsed + STEP * 0.5 >= impact {
            break;
        }
        game.update(world, &Input::default());
    }
    game
}

/// The item cue: the player stands where `view` puts the eye, with nothing in hand, presses the
/// action key at the item lying before it and lets the cue run for [`CUE_STEPS`] steps.
fn take(world: &World, view: &View) -> Game {
    let mut game = stand(world, view, None);
    act(&mut game, world);
    run(&mut game, world, CUE_STEPS, Actions::default());
    game
}

/// The conversation: the player stands where `view` puts the eye, with `weapon` in hand, presses
/// the action key at the stranger, lets the view settle on his face and presses on to the longest
/// of his lines, whole.
fn listen(world: &World, view: &View, weapon: Option<Weapon>) -> Game {
    let longest = STRANGER_LINES
        .into_iter()
        .max_by_key(|line| line.len())
        .expect("he has lines");
    let mut game = stand(world, view, weapon);
    act(&mut game, world);
    run(
        &mut game,
        world,
        steps_of(TALK_EASE_TIME),
        Actions::default(),
    );
    // Two presses at most for each line: the rest of it, and the next.
    for _ in 0..2 * STRANGER_LINES.len() {
        if game
            .conversation()
            .is_none_or(|said| said.line == longest && said.is_whole())
        {
            break;
        }
        act(&mut game, world);
    }
    game
}

/// One step in which the action key goes down.
fn act(game: &mut Game, world: &World) {
    let mut press = Actions::default();
    press.insert(Action::Act);
    game.update(
        world,
        &Input {
            held: press,
            pressed: press,
        },
    );
}

/// A game with the player standing where `view` puts the eye, facing and looking the way it does.
fn stand(world: &World, view: &View, weapon: Option<Weapon>) -> Game {
    let feet = world.terrain.ground(view.eye.x, view.eye.z);
    let mut game = Game::placed(
        world,
        Placement {
            position: feet,
            yaw: view.yaw,
        },
        world.markers.start,
        Loadout::default().with_weapon(weapon),
    );
    game.look(0.0, view.pitch);
    game
}

/// The blow: the player runs at the first worm with the maul drawn back, which wears the swing bar
/// down to [`BLOW_POWER`], and lets it fall when the worm is [`BLOW_DISTANCE`] away. The game is
/// stepped on to the step the blow lands in and stops there.
fn blow_game(world: &World) -> Game {
    let spawn = &world.markers.monsters[0];
    let post = Vec2::new(spawn.post.x, spawn.post.z);
    let away = forward_of(spawn.yaw + BLOW_BEARING_DEGREES.to_radians());
    // The bar is full at the start and a run takes `RUN_COST` of it a second.
    let run_steps = (((1.0 - BLOW_POWER) / (RUN_COST * STEP)).round() as usize).max(1);
    let start = post + away * (BLOW_DISTANCE + RUN_SPEED * STEP * run_steps as f32);
    let mut game = Game::placed(
        world,
        Placement {
            position: world.terrain.ground(start.x, start.y),
            yaw: yaw_of(post - start),
        },
        world.markers.start,
        Loadout::default().with_weapon(Some(BLOW_WEAPON)),
    );
    game.look(0.0, BLOW_PITCH_DEGREES.to_radians());

    // The attack button goes down with the first step of the run and stays down: the maul draws
    // back as the player runs, and is held readied once its startup is over.
    let mut hold = Actions::default();
    hold.insert(Action::Attack);
    let mut running = hold;
    running.insert(Action::Forward);
    running.insert(Action::Run);
    game.update(
        world,
        &Input {
            held: running,
            pressed: hold,
        },
    );
    run(&mut game, world, run_steps - 1, running);
    // The worm is up before the blow falls: it has woken as the player came within its reach of
    // waking, and the maul waits readied (a held weapon refills the bar slowly) while it rises.
    for _ in 0..FIGHT_LIMIT {
        if game.monsters()[0].phase == MonsterPhase::Alert {
            break;
        }
        run(&mut game, world, 1, hold);
    }
    for _ in 0..FIGHT_LIMIT {
        let events = game.update(world, &Input::default());
        if events
            .iter()
            .any(|event| matches!(event, Event::Hit { monster: 0, .. }))
        {
            break;
        }
    }
    game
}

/// The number of steps `seconds` last, to the nearest.
fn steps_of(seconds: f32) -> usize {
    (seconds / STEP).round() as usize
}

/// Runs `steps` steps with the same `held` keys and none pressed.
fn run(game: &mut Game, world: &World, steps: usize, held: Actions) {
    let input = Input {
        held,
        pressed: Actions::default(),
    };
    for _ in 0..steps {
        game.update(world, &input);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::art::creatures::Act;
    use crate::game::tuning::{HIT_FLASH_TIME, HIT_JOLT_TIME};
    use crate::render::Species;
    use crate::world::meshes::fixture::first;
    use crate::world::views;

    fn view(name: &str) -> View {
        views::named(&first().world, name).expect("the view exists")
    }

    #[test]
    fn only_the_places_with_someone_or_something_to_act_on_are_moments_of_the_game() {
        for name in views::NAMES {
            assert_eq!(
                is_scripted(name),
                [
                    "ravine-stranger",
                    "stranger",
                    "ravine-monster",
                    "ravine-fight",
                    "item-get"
                ]
                .contains(&name)
            );
        }
    }

    #[test]
    fn the_gates_view_shows_the_guardian_waiting_at_its_post() {
        let world = &first().world;
        let frame = frame(world, &view("forest-gate"), 54, 0.0, None);
        let warden = world
            .markers
            .monsters
            .last()
            .expect("the level has monsters");
        assert!(
            frame.actors.creatures.iter().any(|creature| {
                creature.species == Species::Warden
                    && creature.position == warden.post
                    && creature.act == Act::Sleep
            }),
            "{:?}",
            frame.actors.creatures
        );
    }

    #[test]
    fn the_strangers_view_shows_him_by_his_fire_and_the_hatchet_behind_him() {
        use crate::art::items::ItemShape;
        let world = &first().world;
        let frame = frame(world, &view("ravine-stranger"), 540, 0.0, None);
        let stranger = frame.actors.stranger.expect("he is there");
        assert_eq!(stranger.position, world.markers.stranger.position);
        let hatchet = |item: &crate::render::ItemDraw| item.shape == ItemShape::Hatchet;
        assert!(frame.actors.items.iter().any(hatchet));
        assert!(frame.actors.weapon.is_none() && frame.actors.cue.is_none());
        // He sits turned to the fire and looks down into it.
        assert!(stranger.gaze.turn.abs() < 0.01 && stranger.gaze.tilt < -0.1);
    }

    #[test]
    fn the_conversations_view_is_his_longest_line_whole_with_his_face_turned_to_the_player() {
        let world = &first().world;
        let view = view("stranger");
        let said = conversation(world, &view).expect("he talks");
        assert_eq!(said.line, "The last one left his hatchet here.");
        assert!(said.is_whole());
        let shown = frame(world, &view, 540, 0.0, None);
        let light = crate::game::tuning::TALK_LIGHT;
        assert!((shown.dim - light).abs() < 1e-3, "{}", shown.dim);
        let him = shown.actors.stranger.expect("he is there");
        let looks = forward_of(him.yaw + him.gaze.turn);
        let to_player = -forward_of(shown.camera.yaw);
        assert!(looks.dot(to_player) > 0.998, "at the player: {him:?}");
        assert!(shown.camera.pitch < 0.0, "down at a man who sits");
        for name in views::NAMES.into_iter().filter(|name| *name != "stranger") {
            let view = views::named(world, name).expect("the view exists");
            assert_eq!(conversation(world, &view), None, "{name}");
        }
    }

    #[test]
    fn the_item_view_is_the_hatchets_cue_with_the_item_turning_and_no_weapon_in_hand() {
        use crate::art::items::ItemShape;
        let world = &first().world;
        let shown = frame(world, &view("item-get"), 540, 0.0, None);
        let cue = shown.actors.cue.expect("the hatchet is in its cue");
        assert_eq!(cue.item.shape, ItemShape::Hatchet);
        assert!(cue.item.leaning, "it floats from where it leaned");
        // 1.2 s into the cue: floated (0.7 s) and turned for half a second at 40 degrees a second.
        assert_eq!(cue.float, 1.0);
        assert!(
            (cue.turn - 20.0_f32.to_radians()).abs() < 0.01,
            "turned {} rad",
            cue.turn
        );
        assert_eq!(shown.actors.weapon, None);
        // The hatchet is the cue's and no longer lies; the six others lie where they did.
        assert_eq!(shown.actors.items.len(), world.markers.items.len() - 1);
        assert!(
            shown
                .actors
                .items
                .iter()
                .all(|item| item.shape != ItemShape::Hatchet)
        );
        // The camera is the view's: the player stood still through the cue.
        assert_eq!(shown.camera.yaw, view("item-get").yaw);
        // The same script gives the same moment, and a weapon asked for changes nothing: what the
        // player takes there is the hatchet.
        assert_eq!(shown, frame(world, &view("item-get"), 540, 0.0, None));
        assert_eq!(
            shown,
            frame(world, &view("item-get"), 540, 0.0, Some(Weapon::Maul))
        );
        assert_eq!(
            shown,
            frame(world, &view("item-get"), 540, 0.0, Some(Weapon::Hatchet))
        );
    }

    #[test]
    fn the_item_view_shows_the_hatchets_name_and_no_other_view_shows_a_name() {
        let world = &first().world;
        assert_eq!(
            item_name(world, &view("item-get")),
            Some("Rusted Hatchet"),
            "1.2 s into the cue the item has floated into view"
        );
        for name in views::NAMES.into_iter().filter(|name| *name != "item-get") {
            assert_eq!(item_name(world, &view(name)), None, "{name}");
        }
        // It is the cue of the frame: the name is the one of the item the frame holds.
        let cue = frame(world, &view("item-get"), 540, 0.0, None)
            .actors
            .cue
            .expect("a cue");
        assert_eq!(cue.float, 1.0, "the item is in view when its name is");
    }

    #[test]
    fn the_monster_view_shows_the_first_worm_risen_and_alert_and_no_weapon() {
        let world = &first().world;
        let shown = frame(world, &view("ravine-monster"), 540, 0.0, None);
        assert_eq!(shown.actors.weapon, None);
        let worms: Vec<_> = shown
            .actors
            .creatures
            .iter()
            .filter(|c| c.species == Species::Mawworm)
            .collect();
        assert_eq!(worms.len(), 2, "both worms are in the list");
        let first_worm = worms[0];
        assert_eq!(first_worm.act, crate::art::creatures::Act::Idle);
        // It stands at its post and faces the player.
        let post = world.markers.monsters[0].post;
        assert_eq!(first_worm.position, post);
        let to_player = shown.camera.eye - post;
        let ahead = crate::art::trig::forward_of(first_worm.yaw);
        let facing = ahead.dot(glam::Vec2::new(to_player.x, to_player.z).normalize());
        assert!(facing > 0.99, "it faces the player: {facing}");
        // The other worm sleeps.
        assert_eq!(worms[1].act, crate::art::creatures::Act::Sleep);
    }

    #[test]
    fn the_fight_view_is_the_swings_impact_with_the_worm_close() {
        let world = &first().world;
        let shown = frame(world, &view("ravine-fight"), 540, 0.0, None);
        let weapon = shown.actors.weapon.expect("the hatchet is in hand");
        assert_eq!(weapon.kind, crate::art::items::WeaponKind::Hatchet);
        let close = shown.actors.creatures[0]
            .position
            .distance(shown.camera.eye);
        assert!(close < 4.0, "the worm is {close} m from the eye");
        // The same script again gives the same moment, and the maul's is another.
        assert_eq!(shown, frame(world, &view("ravine-fight"), 540, 0.0, None));
        let maul = frame(world, &view("ravine-fight"), 540, 0.0, Some(Weapon::Maul));
        assert_eq!(
            maul.actors.weapon.expect("the maul").kind,
            crate::art::items::WeaponKind::Maul
        );
    }

    #[test]
    fn the_fights_swing_is_at_its_impact_time_when_the_script_stops() {
        let world = &first().world;
        for weapon in [Weapon::Hatchet, Weapon::Maul] {
            let game = fight(world, &view("ravine-fight"), weapon);
            let swing = game.swing_view();
            assert_eq!(swing.phase, SwingPhase::Active, "{weapon:?}");
            let impact = weapon.stats().impact;
            assert!(
                (swing.elapsed - impact).abs() <= STEP * 0.5 + 1e-6,
                "{weapon:?}: {} s into the active part, the impact at {impact} s",
                swing.elapsed
            );
            assert_ne!(game.monsters()[0].phase, MonsterPhase::Gone, "{weapon:?}");
        }
    }

    #[test]
    fn the_fights_weapon_waits_for_the_worm_to_rise_and_strikes_out_of_its_reach() {
        let world = &first().world;
        for weapon in [Weapon::Hatchet, Weapon::Maul] {
            let game = fight(world, &view("ravine-fight"), weapon);
            // The hatchet's startup is over long before the worm is up: it is held drawn back
            // until then, and a strike that began when the startup ended would be cut while the
            // worm still rises. The maul's startup outlasts the rise.
            let worm = game.monsters()[0];
            assert_eq!(worm.phase, MonsterPhase::Alert, "{weapon:?}");
            // Its reach plus the worm's radius is short of where the player stands: the swing
            // hits nothing, and the worm is whole.
            assert_eq!(worm.health_fraction, 1.0, "{weapon:?}");
        }
    }

    /// The power the blow had and the strength it showed with, read from the game at the step the
    /// blow lands in.
    fn blow_of(game: &Game) -> (f32, f32) {
        let swing = game.swing_view();
        (swing.power, game.monsters()[0].blow_strength)
    }

    #[test]
    fn the_blow_lands_on_the_risen_worm_from_the_side_inside_the_mauls_reach() {
        let world = &first().world;
        let game = blow_game(world);
        let worm = game.monsters()[0];
        // It is up and has neither reared nor flinched, and the blow hurt it without killing it.
        assert_eq!(worm.phase, MonsterPhase::Alert);
        assert!(worm.health_fraction > 0.0 && worm.health_fraction < 1.0);
        // The blow's own step is the first the worm counts from it.
        assert!((worm.since_blow - STEP).abs() < 1e-6, "{}", worm.since_blow);
        // The player stands where the picture wants it, within a step of the run, and inside the
        // reach of the maul and the worm's radius: the maul hit it by the rules, not by the script.
        let eye = game.pose(1.0).eye;
        let away = Vec2::new(eye.x - worm.position.x, eye.z - worm.position.z).length();
        assert!(
            (away - BLOW_DISTANCE).abs() <= RUN_SPEED * STEP,
            "{away} m from the worm"
        );
        assert!(away <= BLOW_WEAPON.stats().reach + worm.kind.radius());
        // The worm is seen in profile: it has turned toward the player for the little time it has
        // been up, and is not yet within the angle at which it rears.
        let to_player = Vec2::new(eye.x - worm.position.x, eye.z - worm.position.z) / away;
        let off = forward_of(worm.yaw).dot(to_player).clamp(-1.0, 1.0).acos();
        let aim = crate::game::monsters::stats(worm.kind).attacks[0].aim_degrees;
        assert!(
            off.to_degrees() > aim,
            "{} degrees off its facing, which rears at {aim}",
            off.to_degrees()
        );
    }

    #[test]
    fn the_blow_is_a_plain_hit_that_does_not_flinch_the_worm() {
        use crate::game::combat::blow_strength;
        use crate::game::tuning::{FLINCH_POWER, GLANCING_POWER};
        let game = blow_game(&first().world);
        assert_eq!(game.swing_view().phase, SwingPhase::Active);
        assert_eq!(game.swing_view().weapon, Some(BLOW_WEAPON));
        let (power, strength) = blow_of(&game);
        // The bar the run wore down gave the power asked for, give or take what a held weapon
        // refills in the steps it waited for the worm.
        assert!(
            (power - BLOW_POWER).abs() < 0.05,
            "a power of {power}, asked for {BLOW_POWER}"
        );
        assert!((GLANCING_POWER..FLINCH_POWER).contains(&power));
        assert_eq!(strength, blow_strength(power, false));
        // A flinch is a phase of its own: the worm stands as before.
        assert_ne!(game.monsters()[0].phase, MonsterPhase::Flinch);
    }

    #[test]
    fn the_frames_of_the_blow_show_the_flash_fall_and_the_jolt_settle() {
        let world = &first().world;
        let frames = blow(world, 540, 0.0);
        let (_, strength) = blow_of(&blow_game(world));
        let worm = |frame: &Frame| frame.actors.creatures[0];
        let (at, stop, later) = (
            worm(&frames.at),
            worm(&frames.after_the_stop),
            worm(&frames.later),
        );
        // At the blow the flash is the blow's strength less the step the blow itself counts, and
        // the jolt has just begun.
        assert!((at.flash - strength * (1.0 - STEP / HIT_FLASH_TIME)).abs() < 1e-5);
        assert!((at.jolt.progress - STEP / HIT_JOLT_TIME).abs() < 1e-5);
        assert_eq!(at.jolt.strength, strength);
        // 0.1 s after the hit-stop the flash has begun to fade: the blow's step, the step that
        // ends the stop and the steps of the 0.1 s have counted.
        let age = (2 + steps_of(AFTER_THE_STOP)) as f32 * STEP;
        assert!((stop.flash - strength * (1.0 - age / HIT_FLASH_TIME)).abs() < 1e-5);
        assert!((stop.jolt.progress - age / HIT_JOLT_TIME).abs() < 1e-5);
        assert!(stop.flash > 0.0 && stop.flash < at.flash);
        // The flash is gone in the last, and the worm has all but settled.
        assert_eq!(later.flash, 0.0);
        assert!(stop.jolt.progress < later.jolt.progress && later.jolt.progress < 1.0);
        assert_eq!(later.jolt.strength, strength);
        // The worm stands up the whole time: it never rears and never flinches.
        for creature in [at, stop, later] {
            assert_eq!(creature.act, crate::art::creatures::Act::Idle);
            assert_eq!(creature.position, world.markers.monsters[0].post);
        }
    }

    #[test]
    fn the_frames_of_the_blow_hold_the_maul_and_the_second_worm_asleep() {
        let world = &first().world;
        let frames = blow(world, 540, 0.0);
        for frame in [&frames.at, &frames.after_the_stop, &frames.later] {
            let weapon = frame.actors.weapon.expect("the maul is in hand");
            assert_eq!(weapon.kind, crate::art::items::WeaponKind::Maul);
            assert_eq!(
                frame.actors.creatures.len(),
                world.markers.monsters.len(),
                "every monster is listed, the worms first"
            );
            assert_eq!(
                frame.actors.creatures[1].act,
                crate::art::creatures::Act::Sleep
            );
            assert_eq!(frame.actors.creatures[1].flash, 0.0);
            assert!(frame.actors.cue.is_none());
        }
    }

    #[test]
    fn the_same_arguments_give_the_same_frames_of_the_blow_and_the_clock_is_the_callers() {
        let world = &first().world;
        let frames = blow(world, 540, 1.5);
        assert_eq!(frames, blow(world, 540, 1.5));
        for frame in [&frames.at, &frames.after_the_stop, &frames.later] {
            assert_eq!(frame.time, 1.5);
        }
        // Only the clock differs between two clocks.
        assert_ne!(frames, blow(world, 540, 0.0));
        assert_eq!(
            frames.at.camera,
            blow(world, 540, 0.0).at.camera,
            "the clock moves nothing of the game"
        );
    }

    #[test]
    fn a_plain_view_draws_only_the_stranger_and_a_weapon_when_asked() {
        let world = &first().world;
        let plain = frame(world, &view("ravine-start"), 540, 0.0, None);
        let mut bare = plain.clone();
        assert!(bare.actors.stranger.take().is_some());
        assert_eq!(bare, Frame::new(Camera::from(view("ravine-start")), 540));
        let armed = frame(world, &view("ravine-start"), 540, 0.0, Some(Weapon::Maul));
        assert!(armed.actors.creatures.is_empty());
        assert_eq!(
            armed.actors.weapon.expect("in hand").kind,
            crate::art::items::WeaponKind::Maul
        );
    }
}
