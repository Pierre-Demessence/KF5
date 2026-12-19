//! Scripted games for the pictures: a view of the world that shows a monster or a swing is a moment
//! of the real game, not a drawing made for it. The player is stood where the view's table row says
//! and the game is stepped with a fixed script of keys until the moment the picture wants, so the
//! monster is in the pose its rules put it in and the weapon is where the swing's curve has it.
//! The same arguments always give the same moment, since the game runs in fixed steps.
//!
//! `ravine-monster` is the first worm woken by the player's coming near and left to rise: it faces
//! the player, risen and alert, swaying. `ravine-fight` is the player close to it, the attack
//! button held down while it rises (the weapon draws back and stays readied) and let go once it is
//! up, cut at the middle of the swing's active part. `item-get` is the player in front of the
//! Rusted Hatchet pressing the action key, cut while the item turns in the view. Every other view
//! is a camera in the world with nothing moving in it. The overlay over a moment is the game's
//! too: in `item-get` the item has floated into view, so its name is shown ([`item_name`]).

use crate::actors::{actors, frame_of};
use crate::game::combat::{SwingPhase, Weapon};
use crate::game::items::Loadout;
use crate::game::monsters::MonsterPhase;
use crate::game::{Game, Input};
use crate::input::{Action, Actions};
use crate::render::{Actors, Camera, Frame};
use crate::world::World;
use crate::world::markers::Placement;
use crate::world::views::{FIGHT, ITEM_GET, MONSTER, View};

/// The steps the first worm is left to wake and rise, and to stand alert, before `ravine-monster`:
/// it rises in 0.8 s (48 steps) and a second of swaying follows.
const SETTLE_STEPS: usize = 110;
/// The most steps each of the fight's two waits runs (the worm's rise, then the swing's active
/// part) before it gives the picture it has.
const FIGHT_LIMIT: usize = 240;
/// The steps `item-get` lets the cue run after the action key goes down: 1.2 s, when the item has
/// floated into view (0.7 s) and turned for half a second.
const CUE_STEPS: usize = 72;

/// Whether the view named `name` is a moment of the game and not a camera alone.
pub fn is_scripted(name: &str) -> bool {
    name == MONSTER || name == FIGHT || name == ITEM_GET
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

/// The frame of `view` at `time` seconds of the play clock with a picture of `lines` lines.
///
/// A view that is a moment of the game ([`is_scripted`]) is that moment: the camera is the player's
/// view, and the monsters, the items, the weapon, the cue and the flashes are the game's. Any other
/// is a camera with nothing moving in it. `weapon` is the weapon drawn in hand: none draws none,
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
        _ => {
            // A weapon in hand with nothing else moving: the game puts it where it rests.
            let weapon = weapon.and_then(|weapon| {
                let game = Game::placed(
                    world,
                    Placement {
                        position: view.eye,
                        yaw: view.yaw,
                    },
                    world.markers.start,
                    Loadout::default().with_weapon(Some(weapon)),
                );
                actors(&game, 1.0, time).weapon
            });
            Frame {
                time,
                actors: Actors {
                    weapon,
                    ..Actors::default()
                },
                ..Frame::new(Camera::from(*view), lines)
            }
        }
    }
}

/// The fight: the player stands where `view` puts the eye and presses the attack at once, and
/// keeps it down while the first worm rises, so the weapon draws back and is readied whatever
/// its startup. The button comes up when the worm is up: the weapon strikes then, or as soon as
/// its startup is over, and the game runs on to the middle of the swing's active part. The worm
/// stays out of the weapon's reach.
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
    let active = weapon.stats().active;
    for _ in 0..FIGHT_LIMIT {
        let swing = game.swing_view();
        if swing.phase == SwingPhase::Active && swing.elapsed >= active * 0.5 {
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
    let mut press = Actions::default();
    press.insert(Action::Act);
    game.update(
        world,
        &Input {
            held: press,
            pressed: press,
        },
    );
    run(&mut game, world, CUE_STEPS, Actions::default());
    game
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
    use crate::game::tuning::STEP;
    use crate::render::Species;
    use crate::world::meshes::fixture::first;
    use crate::world::views;

    fn view(name: &str) -> View {
        views::named(&first().world, name).expect("the view exists")
    }

    #[test]
    fn only_the_monster_the_fight_and_the_item_are_moments_of_the_game() {
        for name in views::NAMES {
            assert_eq!(
                is_scripted(name),
                name == "ravine-monster" || name == "ravine-fight" || name == "item-get"
            );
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
    fn the_fight_view_is_the_middle_of_the_swings_active_part_with_the_worm_close() {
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
    fn the_fights_swing_is_in_its_active_part_when_the_script_stops() {
        let world = &first().world;
        for weapon in [Weapon::Hatchet, Weapon::Maul] {
            let game = fight(world, &view("ravine-fight"), weapon);
            let swing = game.swing_view();
            assert_eq!(swing.phase, SwingPhase::Active, "{weapon:?}");
            let active = weapon.stats().active;
            assert!(
                swing.elapsed >= active * 0.5 && swing.elapsed < active * 0.5 + STEP,
                "{weapon:?}: {} s into an active part of {active} s",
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

    #[test]
    fn a_plain_view_draws_nothing_that_moves_and_a_weapon_only_when_asked() {
        let world = &first().world;
        let plain = frame(world, &view("ravine-start"), 540, 0.0, None);
        assert_eq!(plain, Frame::new(Camera::from(view("ravine-start")), 540));
        let armed = frame(world, &view("ravine-start"), 540, 0.0, Some(Weapon::Maul));
        assert!(armed.actors.creatures.is_empty());
        assert_eq!(
            armed.actors.weapon.expect("in hand").kind,
            crate::art::items::WeaponKind::Maul
        );
    }
}
