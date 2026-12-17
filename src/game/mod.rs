//! The rules of the game, as `docs/design/gameplay.md` sets them. Pure: nothing here draws, opens a
//! window or reads a clock. The game goes on in fixed steps of [`tuning::STEP`] seconds, each one
//! a call of [`Game::update`] with the keys, and the window draws the view between the last two
//! steps ([`Game::pose`]) with the mouse's turn applied at every frame ([`Game::look`]).
//!
//! The numbers a player feels are in [`tuning`]. The walk, the run and the view are in [`player`],
//! the bars in [`bars`].

pub mod bars;
pub mod player;
pub mod tuning;

use glam::{Vec2, Vec3};

use self::player::{Ground, Player};
use self::tuning::{HEALTH_MAX, MOUSE_DEGREES_PER_COUNT};
use crate::art::trig::{forward_of, yaw_of};
use crate::input::Actions;
use crate::world::World;
use crate::world::colliders::GateState;
use crate::world::markers::Placement;

/// What the player asks for in one step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Input {
    /// The actions whose keys or buttons are down.
    pub held: Actions,
    /// The actions that went down since the previous step. What happens once for a press (an
    /// attack, the action key) reads this; what goes on while a key is down reads `held`.
    pub pressed: Actions,
}

/// Where the view stands and looks: an eye, a yaw (0 faces north, a quarter turn clockwise faces
/// east) and a pitch (positive looks up), both in radians.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub eye: Vec3,
    pub yaw: f32,
    pub pitch: f32,
}

/// The places the game can start at, which `--start` names for checking.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    /// The wake-up, at the first stretch of the ravine.
    Ravine,
    /// In front of the stranger, turned to face him.
    Stranger,
    /// The first waystone, at the cleft's exit.
    Forest,
    /// The second waystone, before the guardian's ring.
    Gate,
}

/// How far in front of the stranger the start named `stranger` stands, in metres.
const STRANGER_DISTANCE: f32 = 3.0;

impl Start {
    /// The names of the starts, in the order of the variants.
    pub const NAMES: [&'static str; 4] = ["ravine", "stranger", "forest", "gate"];

    const ALL: [Start; 4] = [Start::Ravine, Start::Stranger, Start::Forest, Start::Gate];

    /// The start called `name`, or `None` when there is no such start. The names are exact.
    pub fn named(name: &str) -> Option<Start> {
        Self::NAMES
            .iter()
            .position(|&candidate| candidate == name)
            .map(|index| Self::ALL[index])
    }

    /// Where the player stands and which way it faces at this start, on the ground of `world`.
    pub fn placement(self, world: &World) -> Placement {
        let markers = &world.markers;
        match self {
            Start::Ravine => markers.start,
            Start::Forest => markers.waystones[0].respawn,
            Start::Gate => markers.waystones[1].respawn,
            Start::Stranger => {
                // The stranger faces the path: the spot is out along his facing, turned back to him.
                let stranger = markers.stranger;
                let ahead = forward_of(stranger.yaw);
                let at =
                    Vec2::new(stranger.position.x, stranger.position.z) + ahead * STRANGER_DISTANCE;
                Placement {
                    position: world.terrain.ground(at.x, at.y),
                    yaw: yaw_of(-ahead),
                }
            }
        }
    }
}

/// How the mouse turns the view: counts of movement to radians of `(yaw, pitch)`. A count to the
/// right (`dx` positive, as the window library reports it) turns right, and a count down (`dy`
/// positive) looks down: the mouse is not inverted, so moving it up looks up.
pub fn mouse_look(dx: f32, dy: f32) -> (f32, f32) {
    let radians = MOUSE_DEGREES_PER_COUNT.to_radians();
    (dx * radians, -dy * radians)
}

/// What the player wears, in the unit of the items' weights. The worn weights come with the items
/// (M1.7); until then the player wears nothing and running is never refused for the load.
const WORN_LOAD: f32 = 0.0;

/// The game as it stands: the player and the bars. It changes only in [`Game::update`] (and by
/// the mouse in [`Game::look`]), so a window that does not step it, in a pause or without the
/// focus, stands the game still.
#[derive(Clone, Debug)]
pub struct Game {
    player: Player,
    /// The player's health, from 0 to [`HEALTH_MAX`]. Nothing lowers it yet: the monsters come
    /// with M1.6 and the herbs with M1.7.
    health: f32,
    /// Whether the gate's slab is in the doorway. The gate stays shut until the guardian dies
    /// (M1.10).
    gate: GateState,
}

impl Game {
    /// A new game of `world` at `start`, with full health and a full swing bar.
    pub fn new(world: &World, start: Start) -> Game {
        let gate = GateState::Shut;
        let placement = start.placement(world);
        let ground = Ground::of(world, gate);
        let at = Vec2::new(placement.position.x, placement.position.z);
        Game {
            player: Player::new(&ground, at, placement.yaw),
            health: HEALTH_MAX,
            gate,
        }
    }

    /// Goes on by one fixed step of [`tuning::STEP`] seconds with the keys of `input`.
    pub fn update(&mut self, world: &World, input: &Input) {
        let ground = Ground::of(world, self.gate);
        // No monster walks yet: nothing but the level stands in the player's way.
        self.player.step(&ground, &[], input, WORN_LOAD);
    }

    /// Turns the view by `yaw` (to the right when positive) and `pitch` (up when positive), in
    /// radians, applied at once: the window calls it at every frame with the mouse's turn since
    /// the last, from [`mouse_look`].
    pub fn look(&mut self, yaw: f32, pitch: f32) {
        self.player.look(yaw, pitch);
    }

    /// The view `alpha` of the way, from 0 to 1, between the last two steps.
    pub fn pose(&self, alpha: f32) -> Pose {
        self.player.pose(alpha)
    }

    /// The health as a share of its maximum, from 0 to 1: what the orb shows.
    pub fn health_fraction(&self) -> f32 {
        self.health / HEALTH_MAX
    }

    /// The swing bar, from 0 to 1: what the red bar shows.
    pub fn swing_fraction(&self) -> f32 {
        self.player.swing().value()
    }
}

/// What the tests of the rules share: the levels they walk on, built once.
#[cfg(test)]
pub(crate) mod fixture {
    use std::sync::OnceLock;
    use std::thread;

    use crate::world::World;

    /// The seeds of the levels the tests build.
    pub(crate) const SEEDS: [u64; 3] = [1, 2, 3];

    /// The levels of [`SEEDS`], built together once for every test.
    pub(crate) fn worlds() -> &'static [World] {
        static WORLDS: OnceLock<Vec<World>> = OnceLock::new();
        WORLDS.get_or_init(|| {
            thread::scope(|scope| {
                let builds: Vec<_> = SEEDS
                    .iter()
                    .map(|&seed| scope.spawn(move || World::build(seed)))
                    .collect();
                builds
                    .into_iter()
                    .map(|build| build.join().expect("a level builds"))
                    .collect()
            })
        })
    }

    /// The level of the first seed, for a test that needs one.
    pub(crate) fn first() -> &'static World {
        &worlds()[0]
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::PI;

    use super::fixture::{first, worlds};
    use super::tuning::{
        EYE_HEIGHT, MAX_SLOPE_DEGREES, PLAYER_RADIUS, RUN_COST, STEP, TURN_RATE, WALK_SPEED,
    };
    use super::*;
    use crate::input::Action;

    fn held(actions: &[Action]) -> Actions {
        let mut set = Actions::default();
        for &action in actions {
            set.insert(action);
        }
        set
    }

    fn keys(actions: &[Action]) -> Input {
        Input {
            held: held(actions),
            pressed: Actions::default(),
        }
    }

    fn plan(point: Vec3) -> Vec2 {
        Vec2::new(point.x, point.z)
    }

    #[test]
    fn each_start_is_found_by_its_name_and_nothing_else_is() {
        for (index, name) in Start::NAMES.iter().enumerate() {
            assert_eq!(
                Start::ALL[index] as usize,
                index,
                "the lists agree on the order"
            );
            assert_eq!(Start::named(name), Some(Start::ALL[index]), "{name}");
        }
        assert_eq!(Start::NAMES, ["ravine", "stranger", "forest", "gate"]);
        for bad in [
            "",
            "Ravine",
            "GATE",
            "ravine ",
            " gate",
            "wake",
            "forest-clearing",
            "2",
        ] {
            assert_eq!(Start::named(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn every_start_is_on_walkable_ground_and_inside_no_solid_thing_on_every_seed() {
        let steepest = MAX_SLOPE_DEGREES.to_radians().tan();
        for world in worlds() {
            let grid = world.walk_grid(GateState::Shut);
            for start in Start::ALL {
                let name = Start::NAMES[start as usize];
                let placement = start.placement(world);
                let at = plan(placement.position);
                let seed = world.seed;
                assert!(
                    grid.is_walkable(at),
                    "seed {seed}: {name} is on blocked cells"
                );
                assert!(
                    !world.colliders.overlaps(at, PLAYER_RADIUS, GateState::Shut),
                    "seed {seed}: {name} stands inside a solid thing"
                );
                assert!(
                    world.walkable.sd_at(&world.path, at) < 0.0,
                    "seed {seed}: {name} is off the walkable ground"
                );
                let slope = world.terrain.gradient(at.x, at.y).length();
                assert!(
                    slope < steepest,
                    "seed {seed}: {name} is on a slope of {slope}"
                );
                assert_eq!(
                    placement.position.y,
                    world.terrain.height(at.x, at.y),
                    "seed {seed}: {name} is on the ground"
                );
            }
        }
    }

    #[test]
    fn the_starts_are_the_places_of_the_level() {
        let world = first();
        let markers = &world.markers;
        assert_eq!(Start::Ravine.placement(world), markers.start);
        assert_eq!(Start::Forest.placement(world), markers.waystones[0].respawn);
        assert_eq!(Start::Gate.placement(world), markers.waystones[1].respawn);
        // They lie in order along the path.
        let along: Vec<f32> = Start::ALL
            .iter()
            .map(|start| {
                let at = plan(start.placement(world).position);
                world.path.project(at.x, at.y).s
            })
            .collect();
        assert!(along.windows(2).all(|pair| pair[0] < pair[1]), "{along:?}");
    }

    #[test]
    fn the_stranger_start_is_three_metres_in_front_of_him_turned_to_face_him() {
        let world = first();
        let stranger = world.markers.stranger;
        let placement = Start::Stranger.placement(world);
        let (at, him) = (plan(placement.position), plan(stranger.position));
        // About 3 m: in sight of him, and just outside the 2 m reach of the action key.
        let apart = (at - him).length();
        assert!((apart - 3.0).abs() < 0.5, "{apart} m from him");
        assert!((apart - STRANGER_DISTANCE).abs() < 1e-3);
        let in_front = (at - him).normalize().dot(forward_of(stranger.yaw));
        assert!(
            in_front > 0.9999,
            "out along his facing, toward the path: {in_front}"
        );
        let facing = forward_of(placement.yaw).dot((him - at).normalize());
        assert!(facing > 0.9999, "the player looks at him: {facing}");
    }

    #[test]
    fn a_new_game_stands_at_its_start_looking_level_with_full_health_and_swing() {
        let world = first();
        for start in Start::ALL {
            let game = Game::new(world, start);
            let placement = start.placement(world);
            for alpha in [0.0, 0.5, 1.0] {
                let pose = game.pose(alpha);
                assert_eq!(plan(pose.eye), plan(placement.position), "{start:?}");
                assert_eq!(pose.eye.y, placement.position.y + EYE_HEIGHT, "{start:?}");
                assert!((pose.yaw - placement.yaw).abs() < 1e-5, "{start:?}");
                assert_eq!(pose.pitch, 0.0);
            }
            assert_eq!(game.health_fraction(), 1.0);
            assert_eq!(game.swing_fraction(), 1.0);
        }
    }

    #[test]
    fn the_pose_is_drawn_between_the_last_two_steps() {
        let world = first();
        let mut game = Game::new(world, Start::Ravine);
        let standing = game.pose(0.5);
        game.update(world, &keys(&[Action::Forward]));
        let (before, after) = (game.pose(0.0), game.pose(1.0));
        assert_eq!(before, standing, "the step before is where it stood");
        let moved = (plan(after.eye) - plan(before.eye)).length();
        assert!(
            (moved - WALK_SPEED * STEP).abs() < 1e-4,
            "a step is {moved} m"
        );
        let middle = game.pose(0.5);
        assert!((middle.eye - (before.eye + after.eye) / 2.0).length() < 1e-5);
        assert_eq!(game.pose(7.0), after, "an alpha past 1 is 1");
        assert_eq!(game.pose(-1.0), before, "and one below 0 is 0");
        // A second step moves the two ends on by one.
        game.update(world, &keys(&[Action::Forward]));
        assert_eq!(game.pose(0.0).eye, after.eye);
    }

    #[test]
    fn the_mouses_turn_is_not_smoothed_or_delayed() {
        let world = first();
        let mut game = Game::new(world, Start::Ravine);
        game.update(world, &keys(&[Action::TurnRight, Action::LookUp]));
        let (before, after) = (game.pose(0.0), game.pose(1.0));
        let turn = TURN_RATE * STEP;
        assert!(
            (after.yaw - before.yaw - turn).abs() < 1e-5,
            "the step's own turn"
        );
        assert!(after.pitch > before.pitch, "the step's own tilt");
        game.look(0.3, 0.1);
        for alpha in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let pose = game.pose(alpha);
            let yaw = before.yaw + turn * alpha + 0.3;
            assert!(
                (pose.yaw - yaw).abs() < 1e-5,
                "all of the turn shows at {alpha}"
            );
            let pitch = before.pitch + (after.pitch - before.pitch) * alpha + 0.1;
            assert!(
                (pose.pitch - pitch).abs() < 1e-5,
                "and of the tilt at {alpha}"
            );
        }
        // The mouse changes the view and nothing else.
        assert_eq!(game.pose(0.0).eye, before.eye);
        assert_eq!(game.pose(1.0).eye, after.eye);
        assert_eq!(game.swing_fraction(), 1.0);
        assert_eq!(game.health_fraction(), 1.0);
    }

    #[test]
    fn the_mouse_is_not_inverted() {
        let (yaw, pitch) = mouse_look(10.0, 0.0);
        assert!(
            yaw > 0.0 && pitch == 0.0,
            "to the right turns right, which grows the yaw"
        );
        let (yaw, _) = mouse_look(-10.0, 0.0);
        assert!(yaw < 0.0, "to the left turns left");
        let (yaw, pitch) = mouse_look(0.0, -10.0);
        assert!(
            pitch > 0.0 && yaw == 0.0,
            "up is a negative count and looks up"
        );
        let (_, pitch) = mouse_look(0.0, 10.0);
        assert!(pitch < 0.0, "down looks down");
        // And through the game: a move up and to the right raises the pitch and the yaw.
        let world = first();
        let mut game = Game::new(world, Start::Ravine);
        let start = game.pose(1.0);
        let (yaw, pitch) = mouse_look(40.0, -30.0);
        game.look(yaw, pitch);
        let turned = game.pose(1.0);
        assert!(turned.yaw > start.yaw && turned.pitch > start.pitch);
    }

    #[test]
    fn a_count_of_the_mouse_turns_by_the_sensitivity() {
        let (yaw, pitch) = mouse_look(1.0, -1.0);
        assert!((yaw - MOUSE_DEGREES_PER_COUNT.to_radians()).abs() < 1e-9);
        assert_eq!(yaw, pitch, "the same for both ways");
        let (twice, _) = mouse_look(2.0, 0.0);
        assert!((twice - 2.0 * yaw).abs() < 1e-9, "in proportion");
        assert_eq!(mouse_look(0.0, 0.0), (0.0, 0.0));
    }

    #[test]
    fn a_big_mouse_move_through_the_game_stops_at_the_pitch_limit() {
        let world = first();
        let mut game = Game::new(world, Start::Ravine);
        let (yaw, pitch) = mouse_look(0.0, -100_000.0);
        game.look(yaw, pitch);
        assert_eq!(game.pose(0.5).pitch, tuning::PITCH_LIMIT);
        let (yaw, pitch) = mouse_look(0.0, 1_000_000.0);
        game.look(yaw, pitch);
        assert_eq!(game.pose(0.5).pitch, -tuning::PITCH_LIMIT);
        let (yaw, pitch) = mouse_look(5_000_000.0, 0.0);
        game.look(yaw, pitch);
        assert!(
            game.pose(0.5).yaw.abs() <= PI + 1e-5,
            "the yaw stays within one turn"
        );
    }

    /// A walk that goes everywhere the keys can: the same script for the same step number.
    fn script(step: usize) -> Input {
        let span = step / 45;
        let mut set = Actions::default();
        let mut pressed = Actions::default();
        let choices = [
            Action::Forward,
            Action::TurnRight,
            Action::StrafeLeft,
            Action::Run,
            Action::TurnLeft,
            Action::Back,
        ];
        for (k, action) in choices.into_iter().enumerate() {
            if (span * 7 + k * 3) % 5 < 2 {
                set.insert(action);
                if step.is_multiple_of(45) {
                    pressed.insert(action);
                }
            }
        }
        Input { held: set, pressed }
    }

    #[test]
    fn the_same_steps_give_the_same_game_twice() {
        let world = first();
        for start in Start::ALL {
            let mut a = Game::new(world, start);
            let mut b = Game::new(world, start);
            for step in 0..1500 {
                a.update(world, &script(step));
                b.update(world, &script(step));
                if step % 100 == 0 {
                    a.look(0.01, -0.02);
                    b.look(0.01, -0.02);
                }
            }
            let (pa, pb) = (a.pose(0.37), b.pose(0.37));
            let bits = |p: Pose| [p.eye.x, p.eye.y, p.eye.z, p.yaw, p.pitch].map(f32::to_bits);
            assert_eq!(bits(pa), bits(pb), "{start:?}");
            assert_eq!(a.swing_fraction().to_bits(), b.swing_fraction().to_bits());
            assert_ne!(
                pa,
                Game::new(world, start).pose(0.37),
                "{start:?} went somewhere"
            );
        }
    }

    #[test]
    fn a_run_drains_the_swing_bar_and_leaves_the_health_alone() {
        let world = first();
        let mut game = Game::new(world, Start::Ravine);
        let press = Input {
            held: held(&[Action::Forward, Action::Run]),
            pressed: held(&[Action::Run]),
        };
        game.update(world, &press);
        for _ in 0..59 {
            game.update(world, &keys(&[Action::Forward, Action::Run]));
        }
        let spent = 1.0 - game.swing_fraction();
        assert!(
            (spent - RUN_COST).abs() < 1e-3,
            "a second of running costs {spent}"
        );
        assert_eq!(game.health_fraction(), 1.0, "nothing lowers the health yet");
    }

    #[test]
    fn the_gate_stays_shut_in_the_game_and_stops_the_player() {
        let world = first();
        let gate = world.markers.gate;
        let mut game = Game::new(world, Start::Gate);
        // The player stands in the courtyard before the slab, as a walk along the path would end.
        let ground = Ground::of(world, game.gate);
        game.player = Player::new(&ground, plan(gate.approach), yaw_of(gate.into));
        for _ in 0..600 {
            game.update(world, &keys(&[Action::Forward]));
        }
        let local = gate.slab.to_local(plan(game.player.position()));
        assert!(
            local.y >= gate.slab.half.y + PLAYER_RADIUS - 1e-3,
            "through the shut gate: {local}"
        );
    }
}
