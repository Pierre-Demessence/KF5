//! The player: a circle on the ground with a facing, who walks, strafes, backs up, runs, turns,
//! looks and bobs. Pure: [`Player::step`] takes the keys and the ground and gives no event.
//!
//! **One step** (1/60 s) goes in this order: the arrow keys turn and look; whether the player runs
//! is worked out; the speeds along the player's own axes are worked out; the move is made against
//! the ground ([`Ground::walk`]); the swing bar drains or refills; the eye is put at the ground's
//! height plus the eye height plus the bob, short of it by what is left of its glide.
//!
//! **The ground.** [`Ground`] is what the step runs against: the terrain, the treads over it, the
//! solid things and the gate. A test builds one from a flat plane, a ramp or a single circle, and
//! the game builds one from the level. A move is allowed by the terrain's rule
//! (`world::walk::move_allowed_on`: no step up or down over the step height, treads included, no
//! ground over the slope limit) and ends outside every solid thing (`Colliders::push_out`). A refused move keeps its part along the wall: the player
//! slides.
//! Nothing lifts the player off the ground: its height is the terrain's or a tread's, and only
//! the eye bobs and glides.
//!
//! **The view.** The pose is kept at the last two steps, and [`Player::pose`] draws between them.
//! The mouse's turn is added to both ends ([`Player::look`]), so it is never smoothed or delayed.

use std::f32::consts::{PI, TAU};

use glam::{Vec2, Vec3};

use super::bars::Bar;
use super::tuning::{
    BACK_SPEED, BOB_CYCLE, BOB_FADE_TIME, BOB_HEIGHT, EYE_GLIDE_LENGTH, EYE_HEIGHT, LOOK_RATE,
    NO_WEAPON_REFILL, PITCH_LIMIT, PLAYER_RADIUS, RUN_COST, RUN_LOAD_LIMIT, RUN_SPEED, STEP,
    STRAFE_SPEED, TURN_RATE, WALK_SPEED,
};
use super::{Input, Pose};
use crate::art::trig::forward_of;
use crate::input::{Action, Actions};
use crate::world::World;
use crate::world::colliders::{Circle, Colliders, GateState};
use crate::world::path::right_of;
use crate::world::stairs::Stairs;
use crate::world::terrain::Terrain;
use crate::world::walk::move_allowed_on;

/// How many times a walker is pushed out of the solid things around it before the move is given
/// up: leaving one can press against another.
const PASSES: usize = 4;

/// What a walker stands on and runs into: the terrain, the treads over it, the solid things and
/// the state of the gate, whose slab is solid only while the gate is shut.
#[derive(Clone, Copy, Debug)]
pub struct Ground<'a> {
    pub terrain: &'a Terrain,
    pub stairs: &'a Stairs,
    pub colliders: &'a Colliders,
    pub gate: GateState,
}

impl<'a> Ground<'a> {
    /// The ground of a level, with the gate in the given state.
    pub fn of(world: &'a World, gate: GateState) -> Ground<'a> {
        Ground {
            terrain: &world.terrain,
            stairs: &world.stairs,
            colliders: &world.colliders,
            gate,
        }
    }

    /// The ground's height at the point, in metres: the terrain's, or a tread's over it.
    pub fn height(&self, at: Vec2) -> f32 {
        self.stairs.height(self.terrain, at)
    }

    /// The top of the tread that holds a walker at the point over the terrain, if one does, and
    /// how far over the terrain it holds them, in metres.
    fn tread(&self, at: Vec2) -> (Option<f32>, f32) {
        let height = self.height(at);
        let lift = height - self.terrain.height(at.x, at.y);
        ((lift > 0.0).then_some(height), lift)
    }

    /// Where a walker of `radius` (the player, a monster) that stands at `from` ends when it
    /// moves by `delta` in one step. `others` are the circles of the other things that walk,
    /// which stop the walker as a trunk does. The move is tried as it is; when the terrain refuses
    /// it or a solid thing leaves no room, the walker tries the part of it that runs along the
    /// wall (the move less its part along the slope that refused it), then the longer and the
    /// shorter of its two axes alone. The walker that no part of the move suits stays where it
    /// is.
    ///
    /// A move ends outside the solid things of the level and on ground the terrain's rule allows,
    /// so a walker that starts on such ground never leaves it. Only the things that walk can be
    /// overlapped, by the walker pushed into them by a wall.
    pub fn walk(&self, from: Vec2, delta: Vec2, radius: f32, others: &[Circle]) -> Vec2 {
        let (major, minor) = if delta.x.abs() >= delta.y.abs() {
            (Vec2::new(delta.x, 0.0), Vec2::new(0.0, delta.y))
        } else {
            (Vec2::new(0.0, delta.y), Vec2::new(delta.x, 0.0))
        };
        let attempts = [
            Some(delta),
            self.along_the_wall(from + delta, delta),
            Some(major),
            Some(minor),
        ];
        for attempt in attempts.into_iter().flatten() {
            let to = self.settle(from + attempt, radius, others);
            let allowed = move_allowed_on(self.terrain, self.stairs, from, to)
                && !self.colliders.overlaps(to, radius, self.gate);
            if allowed {
                return to;
            }
        }
        from
    }

    /// The walker moved out of the circles of `others` and of every solid thing of the level. The
    /// level's things are pushed last, so that they win where a monster presses the walker into
    /// a wall.
    fn settle(&self, at: Vec2, radius: f32, others: &[Circle]) -> Vec2 {
        let mut at = at;
        for _ in 0..PASSES {
            let before = at;
            for circle in others {
                if let Some(push) = circle.push(at, radius) {
                    at += push;
                }
            }
            at = self.colliders.push_out(at, radius, self.gate);
            if at == before {
                break;
            }
        }
        at
    }

    /// The part of the move `delta`, ending at `to`, that runs along the wall in its way: the move
    /// less its part along the slope of the ground at `to`, which is the way a wall faces. `None`
    /// where the ground has no slope to go along.
    fn along_the_wall(&self, to: Vec2, delta: Vec2) -> Option<Vec2> {
        let uphill = self.terrain.gradient(to.x, to.y).try_normalize()?;
        Some(delta - uphill * delta.dot(uphill))
    }
}

/// The bob of the eye: it rises and falls once for each [`BOB_CYCLE`] metres the player covers.
#[derive(Clone, Copy, Debug, Default)]
struct Bob {
    /// How far into its cycle the bob is, from 0 to 1.
    phase: f32,
    /// How much of the bob shows, from 0 to 1. It follows how fast the player really goes and
    /// moves toward it by a fixed amount each step, so the eye never jumps.
    weight: f32,
}

impl Bob {
    /// Goes on by one step in which the player covered `moved` metres. Returns how far the eye
    /// is above its height, in metres: within [`BOB_HEIGHT`] either way, and 0 when the player
    /// has stood still for as long as the fade takes.
    fn advance(&mut self, moved: f32) -> f32 {
        let target = (moved / (WALK_SPEED * STEP)).min(1.0);
        let fade = STEP / BOB_FADE_TIME;
        self.weight += (target - self.weight).clamp(-fade, fade);
        self.phase = (self.phase + moved / BOB_CYCLE).fract();
        BOB_HEIGHT * self.weight * (self.phase * TAU).sin()
    }
}

/// The glide of the eye onto a new tread. The player is on it at once and the eye follows, over
/// [`EYE_GLIDE_LENGTH`] metres of walking. The terrain's own slopes never start a glide.
#[derive(Clone, Copy, Debug, Default)]
struct Glide {
    /// What [`Ground::tread`] gave at the last step.
    tread: Option<f32>,
    lift: f32,
    /// How far the eye is above its height, in metres: under 0 while it rises.
    off: f32,
    /// The metres left to cover before the eye arrives.
    left: f32,
}

impl Glide {
    /// A glide at rest where the player starts, so nothing glides into a new game or a respawn.
    fn at(ground: &Ground<'_>, at: Vec2) -> Glide {
        let (tread, lift) = ground.tread(at);
        Glide {
            tread,
            lift,
            ..Glide::default()
        }
    }

    /// Goes on by one step in which the player covered `moved` metres and came to `at`. Returns
    /// how far the eye is above its height. A player slower than the slowest walk, or standing,
    /// counts as going at it, so the eye always arrives.
    fn advance(&mut self, ground: &Ground<'_>, at: Vec2, moved: f32) -> f32 {
        let (tread, lift) = ground.tread(at);
        if tread != self.tread {
            self.off -= lift - self.lift;
            self.left = EYE_GLIDE_LENGTH;
            self.tread = tread;
        }
        self.lift = lift;
        let covered = moved.max(BACK_SPEED * STEP);
        if covered < self.left {
            self.off -= self.off * covered / self.left;
            self.left -= covered;
        } else {
            (self.off, self.left) = (0.0, 0.0);
        }
        self.off
    }
}

/// An angle in radians brought into -PI to PI (give or take the last digit of the float).
pub(super) fn wrap(angle: f32) -> f32 {
    angle - TAU * ((angle + PI) / TAU).floor()
}

/// 1 when `positive` is held and `negative` is not, -1 the other way round, and 0 when both or
/// neither are: opposite keys cancel.
fn axis(held: Actions, positive: Action, negative: Action) -> f32 {
    f32::from(held.contains(positive)) - f32::from(held.contains(negative))
}

/// Whether the held keys and the load make a run: Shift and Forward are held, Back is not (backing
/// up is never a run) and the load is within [`RUN_LOAD_LIMIT`]. The swing bar does not decide it:
/// a run drains the bar and goes on at 0, so a swing right after a run is a weak one.
fn runs(held: Actions, load: f32) -> bool {
    let ahead = held.contains(Action::Forward) && !held.contains(Action::Back);
    ahead && held.contains(Action::Run) && load <= RUN_LOAD_LIMIT
}

/// The speed the held keys ask for along the player's own axes, in metres a second: `x` to the
/// right and `y` ahead. The speeds of the two axes are their own, and a move that has both parts
/// is held to the faster of the two speeds, so a diagonal is never faster than its faster part.
fn local_velocity(held: Actions, running: bool) -> Vec2 {
    let along = axis(held, Action::Forward, Action::Back);
    let across = axis(held, Action::StrafeRight, Action::StrafeLeft);
    let along_speed = if along < 0.0 {
        BACK_SPEED
    } else if running {
        RUN_SPEED
    } else {
        WALK_SPEED
    };
    let mut fastest = 0.0_f32;
    if along != 0.0 {
        fastest = fastest.max(along_speed);
    }
    if across != 0.0 {
        fastest = fastest.max(STRAFE_SPEED);
    }
    Vec2::new(across * STRAFE_SPEED, along * along_speed).clamp_length_max(fastest)
}

/// The player.
#[derive(Clone, Debug)]
pub struct Player {
    /// The centre of the player's circle on the ground plan, in metres.
    at: Vec2,
    /// The ground's height at `at` (the terrain's or a tread's): the player stands on it.
    height: f32,
    /// The view at the step before the last and at the last step, plus the mouse's turn since
    /// each: what [`Player::pose`] draws between.
    before: Pose,
    now: Pose,
    running: bool,
    /// The swing bar, which a run drains and a weapon's swing empties.
    swing: Bar,
    /// How fast the bar refills, in bar a second: the weapon in hand sets it, and the game sets it
    /// lower while the weapon is readied.
    refill_rate: f32,
    bob: Bob,
    glide: Glide,
    /// How far the eye is above its height at the step before the last and at the last step: the
    /// view-model rides on the same bob, so the weapon and the eye move together.
    eye_bob: [f32; 2],
}

impl Player {
    /// A player standing at `at` on the ground, facing `yaw` and looking level, with a full swing
    /// bar.
    pub fn new(ground: &Ground<'_>, at: Vec2, yaw: f32) -> Player {
        let height = ground.height(at);
        let pose = Pose {
            eye: Vec3::new(at.x, height + EYE_HEIGHT, at.y),
            yaw: wrap(yaw),
            pitch: 0.0,
        };
        Player {
            at,
            height,
            before: pose,
            now: pose,
            running: false,
            swing: Bar::full(),
            refill_rate: NO_WEAPON_REFILL,
            bob: Bob::default(),
            glide: Glide::at(ground, at),
            eye_bob: [0.0; 2],
        }
    }

    /// Sets how fast the swing bar refills, in bar a second: the game says it before each step. A
    /// run drains the bar and stops the refill whatever the rate.
    pub fn set_refill_rate(&mut self, refill_rate: f32) {
        self.refill_rate = refill_rate;
    }

    /// The swing bar, to be emptied by a swing.
    pub fn swing_mut(&mut self) -> &mut Bar {
        &mut self.swing
    }

    /// Makes the view of the last step the view of the step before, so a game that stands still
    /// (a hit-stop, an item cue) draws no motion between the two.
    pub fn hold_pose(&mut self) {
        self.before = self.now;
        self.eye_bob[0] = self.eye_bob[1];
    }

    /// Turns the view to `yaw` and `pitch` over one step in which the player stands where it is: a
    /// conversation turns it so to the one who talks.
    pub fn turn_to(&mut self, yaw: f32, pitch: f32) {
        self.hold_pose();
        self.now.yaw = wrap(yaw);
        self.now.pitch = pitch.clamp(-PITCH_LIMIT, PITCH_LIMIT);
    }

    /// Goes on by one step of [`STEP`] seconds. `others` are the circles of the monsters, `load`
    /// is the weight the player wears (running is refused above [`RUN_LOAD_LIMIT`]).
    pub fn step(&mut self, ground: &Ground<'_>, others: &[Circle], input: &Input, load: f32) {
        let held = input.held;
        self.before = self.now;

        let turn = axis(held, Action::TurnRight, Action::TurnLeft) * TURN_RATE * STEP;
        let tilt = axis(held, Action::LookUp, Action::LookDown) * LOOK_RATE * STEP;
        self.now.yaw = wrap(self.now.yaw + turn);
        self.now.pitch = (self.now.pitch + tilt).clamp(-PITCH_LIMIT, PITCH_LIMIT);

        self.running = runs(held, load);

        let facing = forward_of(self.now.yaw);
        let speed = local_velocity(held, self.running);
        let delta = (facing * speed.y + right_of(facing) * speed.x) * STEP;
        let from = self.at;
        self.at = ground.walk(from, delta, PLAYER_RADIUS, others);
        let moved = (self.at - from).length();

        if self.running {
            self.swing.spend(RUN_COST * STEP);
        }
        self.swing.tick(STEP, self.refill_rate, !self.running);

        self.height = ground.height(self.at);
        let bob = self.bob.advance(moved);
        self.eye_bob = [self.eye_bob[1], bob];
        let glide = self.glide.advance(ground, self.at, moved);
        let eye = self.height + EYE_HEIGHT + glide + bob;
        self.now.eye = Vec3::new(self.at.x, eye, self.at.y);
    }

    /// Turns the view by `yaw` (to the right when positive) and `pitch` (up when positive), in
    /// radians, at once. The turn is added to both ends of the interpolation, so the mouse is
    /// never smoothed or delayed, and the pitch stays within [`PITCH_LIMIT`] at both.
    pub fn look(&mut self, yaw: f32, pitch: f32) {
        for end in [&mut self.before, &mut self.now] {
            end.yaw = wrap(end.yaw + yaw);
            end.pitch = (end.pitch + pitch).clamp(-PITCH_LIMIT, PITCH_LIMIT);
        }
    }

    /// The view `alpha` of the way from the step before the last to the last one, `alpha` held
    /// between 0 and 1. The yaw goes the short way round, so no spin shows across the turn from
    /// PI to -PI.
    pub fn pose(&self, alpha: f32) -> Pose {
        let alpha = alpha.clamp(0.0, 1.0);
        let (before, now) = (&self.before, &self.now);
        Pose {
            eye: before.eye.lerp(now.eye, alpha),
            yaw: wrap(before.yaw + wrap(now.yaw - before.yaw) * alpha),
            pitch: (before.pitch + (now.pitch - before.pitch) * alpha)
                .clamp(-PITCH_LIMIT, PITCH_LIMIT),
        }
    }

    /// How far the eye is above its height, in metres, `alpha` of the way from the step before the
    /// last to the last one (`alpha` held between 0 and 1): what the pose's eye holds of the walk's
    /// bob.
    pub fn bob(&self, alpha: f32) -> f32 {
        let alpha = alpha.clamp(0.0, 1.0);
        self.eye_bob[0] + (self.eye_bob[1] - self.eye_bob[0]) * alpha
    }

    /// The point of the ground the player stands on: its height is the terrain's there.
    pub fn position(&self) -> Vec3 {
        Vec3::new(self.at.x, self.height, self.at.y)
    }

    /// Whether the player is running.
    pub fn running(&self) -> bool {
        self.running
    }

    /// The swing bar.
    pub fn swing(&self) -> &Bar {
        &self.swing
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};

    use super::*;
    use crate::art::props::{STEP_RISE, STEP_RUN, STEPS};
    use crate::art::trig::yaw_of;
    use crate::game::Start;
    use crate::game::fixture::first;
    use crate::game::tuning::{LOAD_CAPACITY, MAX_SLOPE_DEGREES};
    use crate::world::colliders::OrientedBox;
    use crate::world::markers::MonsterKind;
    use crate::world::props::{DOORWAY_HALF, Footprint, PropKind, TORCH_RADIUS, doorway_solids};
    use crate::world::walk::STEP_HEIGHT;

    /// Ten seconds of steps.
    const TEN_SECONDS: usize = 600;
    /// Where the tests on a made ground start: well inside the level, far from its edges.
    const CENTRE: Vec2 = Vec2::new(200.0, 200.0);

    /// Every action there is.
    const ALL_ACTIONS: [Action; 15] = [
        Action::Forward,
        Action::Back,
        Action::StrafeLeft,
        Action::StrafeRight,
        Action::TurnLeft,
        Action::TurnRight,
        Action::LookUp,
        Action::LookDown,
        Action::Run,
        Action::Attack,
        Action::Act,
        Action::Eat,
        Action::Equipment,
        Action::Pause,
        Action::Confirm,
    ];

    /// A ground made for a test: a terrain and the solid things on it.
    struct Scene {
        terrain: Terrain,
        stairs: Stairs,
        colliders: Colliders,
    }

    impl Scene {
        fn new(
            height: impl Fn(f32, f32) -> f32,
            circles: Vec<Circle>,
            boxes: Vec<OrientedBox>,
        ) -> Scene {
            // The gate's slab lies in a corner that no test walks to.
            let slab = OrientedBox::from_yaw(Vec2::new(5.0, 5.0), Vec2::new(1.65, 0.3), 0.0);
            Scene {
                terrain: Terrain::from_fn(height),
                stairs: Stairs::default(),
                colliders: Colliders::new(circles, boxes, slab),
            }
        }

        fn flat() -> Scene {
            Scene::new(|_, _| 0.0, Vec::new(), Vec::new())
        }

        /// Level ground that turns into a wall rising at `degrees` along the line x = 100.
        fn ramp(degrees: f32) -> Scene {
            let rise = degrees.to_radians().tan();
            Scene::new(
                move |x, _| (x - 100.0).max(0.0) * rise,
                Vec::new(),
                Vec::new(),
            )
        }

        fn with_circles(circles: Vec<Circle>) -> Scene {
            Scene::new(|_, _| 0.0, circles, Vec::new())
        }

        fn with_boxes(boxes: Vec<OrientedBox>) -> Scene {
            Scene::new(|_, _| 0.0, Vec::new(), boxes)
        }

        fn ground(&self) -> Ground<'_> {
            Ground {
                terrain: &self.terrain,
                stairs: &self.stairs,
                colliders: &self.colliders,
                gate: GateState::Shut,
            }
        }
    }

    fn held(actions: &[Action]) -> Actions {
        let mut set = Actions::default();
        for &action in actions {
            set.insert(action);
        }
        set
    }

    /// The input of a step in which `actions` are down and none of them just went down.
    fn keys(actions: &[Action]) -> Input {
        Input {
            held: held(actions),
            pressed: Actions::default(),
        }
    }

    /// The input of a step in which `actions` are down and `pressed` just went down.
    fn pressing(pressed: &[Action], actions: &[Action]) -> Input {
        Input {
            held: held(actions),
            pressed: held(pressed),
        }
    }

    fn plan(point: Vec3) -> Vec2 {
        Vec2::new(point.x, point.z)
    }

    /// Goes on `steps` steps with `input`, with no monster and no load.
    fn hold_for(player: &mut Player, ground: &Ground<'_>, input: &Input, steps: usize) {
        for _ in 0..steps {
            player.step(ground, &[], input, 0.0);
        }
    }

    /// One step with a load, and how far the player moved in it.
    fn stepped(player: &mut Player, ground: &Ground<'_>, input: &Input, load: f32) -> f32 {
        let before = plan(player.position());
        player.step(ground, &[], input, load);
        (plan(player.position()) - before).length()
    }

    /// How far the player goes in ten seconds of holding `actions` on flat ground, facing `yaw`.
    fn ten_seconds(actions: &[Action], yaw: f32) -> f32 {
        let scene = Scene::flat();
        let ground = scene.ground();
        let mut player = Player::new(&ground, CENTRE, yaw);
        let start = player.position();
        hold_for(&mut player, &ground, &keys(actions), TEN_SECONDS);
        (player.position() - start).length()
    }

    fn within_percent(value: f32, expected: f32, percent: f32) -> bool {
        (value - expected).abs() <= expected * percent / 100.0
    }

    // Looking (AC9)

    #[test]
    fn the_arrow_keys_turn_at_the_turn_rate_and_right_is_clockwise() {
        let scene = Scene::flat();
        let ground = scene.ground();
        let mut player = Player::new(&ground, CENTRE, 0.0);
        // 60 steps are a second.
        hold_for(&mut player, &ground, &keys(&[Action::TurnRight]), 60);
        let yaw = player.pose(1.0).yaw;
        assert!(
            (yaw - TURN_RATE).abs() < 1e-3,
            "right turns clockwise, so the yaw grows: {yaw}"
        );
        hold_for(&mut player, &ground, &keys(&[Action::TurnLeft]), 120);
        let yaw = player.pose(1.0).yaw;
        assert!((yaw + TURN_RATE).abs() < 1e-3, "{yaw}");
        let both = keys(&[Action::TurnLeft, Action::TurnRight]);
        hold_for(&mut player, &ground, &both, 60);
        assert!(
            (player.pose(1.0).yaw - yaw).abs() < 1e-6,
            "opposite keys cancel"
        );
    }

    #[test]
    fn the_arrow_keys_look_up_and_down_and_stop_at_the_limit() {
        let scene = Scene::flat();
        let ground = scene.ground();
        let mut player = Player::new(&ground, CENTRE, 0.0);
        // Half a second, which is under the limit at the look rate.
        hold_for(&mut player, &ground, &keys(&[Action::LookUp]), 30);
        let pitch = player.pose(1.0).pitch;
        assert!(
            (pitch - (LOOK_RATE * 0.5).min(PITCH_LIMIT)).abs() < 1e-3,
            "up is positive: {pitch}"
        );
        for _ in 0..TEN_SECONDS {
            player.step(&ground, &[], &keys(&[Action::LookUp]), 0.0);
            assert!(player.pose(1.0).pitch <= PITCH_LIMIT, "past the limit");
        }
        assert_eq!(player.pose(1.0).pitch, PITCH_LIMIT);
        // Nothing is wound up past the limit: the view comes down as soon as Down is held.
        hold_for(&mut player, &ground, &keys(&[Action::LookDown]), 30);
        let down = player.pose(1.0).pitch;
        assert!(
            (down - (PITCH_LIMIT - LOOK_RATE * 0.5).max(-PITCH_LIMIT)).abs() < 1e-3,
            "wound up past the limit: {down}"
        );
        for _ in 0..2 * TEN_SECONDS {
            player.step(&ground, &[], &keys(&[Action::LookDown]), 0.0);
            assert!(player.pose(1.0).pitch >= -PITCH_LIMIT, "past the limit");
        }
        assert_eq!(player.pose(1.0).pitch, -PITCH_LIMIT);
    }

    #[test]
    fn a_big_move_of_the_mouse_cannot_pass_the_pitch_limit() {
        let scene = Scene::flat();
        let ground = scene.ground();
        let mut player = Player::new(&ground, CENTRE, 0.0);
        player.look(0.0, 100.0);
        for alpha in [0.0, 0.5, 1.0] {
            assert_eq!(player.pose(alpha).pitch, PITCH_LIMIT, "up, at {alpha}");
        }
        player.look(0.0, -1000.0);
        for alpha in [0.0, 0.5, 1.0] {
            assert_eq!(player.pose(alpha).pitch, -PITCH_LIMIT, "down, at {alpha}");
        }
        // From the bottom to the top and a little back, and the keys go on from there.
        player.look(0.0, 2.0 * PITCH_LIMIT + 0.3);
        assert_eq!(player.pose(1.0).pitch, PITCH_LIMIT);
        player.look(0.0, -0.1);
        assert!((player.pose(1.0).pitch - (PITCH_LIMIT - 0.1)).abs() < 1e-6);
        hold_for(&mut player, &ground, &keys(&[Action::LookUp]), 30);
        assert_eq!(player.pose(1.0).pitch, PITCH_LIMIT);
        assert_eq!(player.pose(0.0).pitch, PITCH_LIMIT);
    }

    #[test]
    fn the_mouses_yaw_turns_right_when_positive_and_never_leaves_one_turn() {
        let scene = Scene::flat();
        let ground = scene.ground();
        let mut player = Player::new(&ground, CENTRE, 0.0);
        player.look(0.5, 0.0);
        assert!(
            (player.pose(1.0).yaw - 0.5).abs() < 1e-6,
            "right: yaw grows"
        );
        for turn in [3.0, 7.0, -20.0, 1000.0] {
            player.look(turn, 0.0);
            let yaw = player.pose(1.0).yaw;
            assert!(yaw.abs() <= PI + 1e-5, "{yaw} after {turn}");
            // The drawn yaw is wrapped anyway; the stored one is what the step walks along, and
            // `forward_of` is exact only within two turns of zero.
            for stored in [player.before.yaw, player.now.yaw] {
                assert!(stored.abs() <= PI + 1e-5, "stored {stored} after {turn}");
            }
        }
    }

    #[test]
    fn the_view_turns_the_short_way_across_the_half_turn() {
        let scene = Scene::flat();
        let ground = scene.ground();
        let mut player = Player::new(&ground, CENTRE, 0.0);
        // The two ends lie either side of the turn from PI to -PI, 0.083 radians apart.
        player.before.yaw = 3.1;
        player.now.yaw = -3.1;
        for alpha in [0.1, 0.5, 0.9] {
            assert!(
                player.pose(alpha).yaw.abs() > 3.1,
                "a spin through 0 at {alpha}: {}",
                player.pose(alpha).yaw
            );
        }
        // And the other way.
        player.before.yaw = -3.1;
        player.now.yaw = 3.1;
        assert!(player.pose(0.5).yaw.abs() > 3.1);
        // Turning by the keys across the wrap shows no jump in the poses drawn between steps.
        let mut player = Player::new(&ground, CENTRE, 3.0);
        let mut last = player.pose(0.0).yaw;
        for _ in 0..60 {
            player.step(&ground, &[], &keys(&[Action::TurnRight]), 0.0);
            for alpha in [0.0, 0.5, 1.0] {
                let yaw = player.pose(alpha).yaw;
                assert!(yaw.abs() <= PI + 1e-5, "{yaw}");
                assert!(wrap(yaw - last).abs() < 0.03, "a jump from {last} to {yaw}");
                last = yaw;
            }
        }
        assert!(last < 0.0, "it went past the half turn");
    }

    // Walking (AC10)

    #[test]
    fn forward_held_for_ten_seconds_covers_the_walk_speed_times_ten() {
        for yaw in [0.0, 1.0, -2.5, FRAC_PI_2] {
            let covered = ten_seconds(&[Action::Forward], yaw);
            assert!(
                within_percent(covered, WALK_SPEED * 10.0, 2.0),
                "facing {yaw}: {covered} m"
            );
        }
    }

    #[test]
    fn strafing_and_walking_back_use_their_own_speeds() {
        for (action, speed) in [
            (Action::StrafeLeft, STRAFE_SPEED),
            (Action::StrafeRight, STRAFE_SPEED),
            (Action::Back, BACK_SPEED),
        ] {
            let covered = ten_seconds(&[action], 0.7);
            assert!(
                within_percent(covered, speed * 10.0, 2.0),
                "{action:?}: {covered} m"
            );
        }
    }

    #[test]
    fn the_keys_move_the_player_along_its_own_axes() {
        let facings = [
            (0.0, Vec2::NEG_Y),
            (FRAC_PI_2, Vec2::X),
            (PI, Vec2::Y),
            (-FRAC_PI_2, Vec2::NEG_X),
        ];
        for (yaw, ahead) in facings {
            let right = right_of(ahead);
            let moves = [
                (Action::Forward, ahead),
                (Action::Back, -ahead),
                (Action::StrafeRight, right),
                (Action::StrafeLeft, -right),
            ];
            for (action, direction) in moves {
                let scene = Scene::flat();
                let ground = scene.ground();
                let mut player = Player::new(&ground, CENTRE, yaw);
                hold_for(&mut player, &ground, &keys(&[action]), 60);
                let moved = (plan(player.position()) - CENTRE).normalize();
                assert!(
                    moved.dot(direction) > 0.999,
                    "{action:?} facing {yaw} went {moved}, not {direction}"
                );
            }
        }
    }

    #[test]
    fn opposite_keys_cancel() {
        let fixed = |covered: f32, what: &str| assert!(covered < 1e-3, "{what}: {covered} m");
        fixed(
            ten_seconds(&[Action::Forward, Action::Back], 0.3),
            "forward and back",
        );
        fixed(
            ten_seconds(&[Action::StrafeLeft, Action::StrafeRight], 0.3),
            "left and right",
        );
        let all = [
            Action::Forward,
            Action::Back,
            Action::StrafeLeft,
            Action::StrafeRight,
        ];
        fixed(ten_seconds(&all, 0.3), "all four");
        // A pair that cancels leaves the other axis as it is.
        let sideways = ten_seconds(&[Action::Forward, Action::Back, Action::StrafeRight], 0.0);
        assert!(
            within_percent(sideways, STRAFE_SPEED * 10.0, 2.0),
            "{sideways}"
        );
    }

    #[test]
    fn a_diagonal_is_no_faster_than_the_faster_of_its_two_parts() {
        // Forward and sideways go at the walk speed, back and sideways at the strafe speed: the
        // faster of the two parts in each pair.
        let cases = [
            (&[Action::Forward, Action::StrafeRight], WALK_SPEED),
            (&[Action::Forward, Action::StrafeLeft], WALK_SPEED),
            (&[Action::Back, Action::StrafeLeft], STRAFE_SPEED),
            (&[Action::Back, Action::StrafeRight], STRAFE_SPEED),
        ];
        for (actions, speed) in cases {
            let covered = ten_seconds(actions, 0.4);
            assert!(
                covered <= speed * 10.0 * 1.0001,
                "{actions:?}: {covered} m is too fast"
            );
            assert!(
                covered >= speed * 10.0 * 0.98,
                "{actions:?}: {covered} m is slow"
            );
        }
        // Both parts show: facing north, forward and right go north and east.
        let scene = Scene::flat();
        let ground = scene.ground();
        let mut player = Player::new(&ground, CENTRE, 0.0);
        hold_for(
            &mut player,
            &ground,
            &keys(&[Action::Forward, Action::StrafeRight]),
            TEN_SECONDS,
        );
        let moved = plan(player.position()) - CENTRE;
        assert!(moved.x > 5.0 && moved.y < -5.0, "{moved}");
    }

    #[test]
    fn a_slope_over_the_limit_is_not_climbed_and_one_under_it_is() {
        for (over, climbs) in [
            (5.0, false),
            (1.0, false),
            (-1.0, true),
            (-5.0, true),
            (-15.0, true),
        ] {
            let degrees = MAX_SLOPE_DEGREES + over;
            let scene = Scene::ramp(degrees);
            let ground = scene.ground();
            let mut player = Player::new(&ground, Vec2::new(90.0, 200.0), FRAC_PI_2);
            hold_for(&mut player, &ground, &keys(&[Action::Forward]), TEN_SECONDS);
            let at = player.position();
            if climbs {
                let expected = (at.x - 100.0) * degrees.to_radians().tan();
                assert!(at.x > 119.0, "{degrees} degrees: only to x = {}", at.x);
                assert!(
                    (at.y - expected).abs() < 1e-2,
                    "on the ramp: {} {expected}",
                    at.y
                );
            } else {
                assert!(
                    at.x < 100.0 && at.x > 99.9,
                    "{degrees} degrees: stopped at {}",
                    at.x
                );
                assert_eq!(at.y, 0.0, "{degrees} degrees: it did not climb");
            }
        }
    }

    #[test]
    fn walking_at_a_cliff_at_an_angle_slides_along_it_and_never_up_it() {
        let scene = Scene::ramp(63.0);
        let ground = scene.ground();
        // North-east, at a wall that runs north and south from x = 100: the east part is lost
        // and the north part is kept in full.
        let mut player = Player::new(&ground, Vec2::new(95.0, 200.0), FRAC_PI_4);
        for _ in 0..5 * 60 {
            player.step(&ground, &[], &keys(&[Action::Forward]), 0.0);
            assert!(player.position().x < 100.0, "inside the wall");
            assert_eq!(player.position().y, 0.0, "up the wall");
        }
        let along = 200.0 - player.position().z;
        let expected = FRAC_PI_4.cos() * WALK_SPEED * 5.0;
        assert!(
            within_percent(along, expected, 2.0),
            "slid {along} m of {expected}"
        );
        // Straight at it, it stops and stays.
        let mut player = Player::new(&ground, Vec2::new(95.0, 200.0), FRAC_PI_2);
        hold_for(&mut player, &ground, &keys(&[Action::Forward]), TEN_SECONDS);
        let at = player.position();
        assert!(
            at.x < 100.0 && at.x > 99.9 && (at.z - 200.0).abs() < 1e-3,
            "{at}"
        );
    }

    #[test]
    fn a_cliff_that_runs_across_the_grid_is_slid_along_too() {
        // A wall on the far side of the line x - z = 10, which is the diagonal of every cell it
        // crosses: walking east at it, the part of the move along it goes south-east.
        let scene = Scene::new(|x, z| (x - z - 10.0).max(0.0) * 1.5, Vec::new(), Vec::new());
        let ground = scene.ground();
        let mut player = Player::new(&ground, CENTRE, FRAC_PI_2);
        for _ in 0..TEN_SECONDS {
            player.step(&ground, &[], &keys(&[Action::Forward]), 0.0);
            let at = player.position();
            assert!(at.x - at.z < 10.0 + 1e-2, "inside the wall at {at}");
            assert_eq!(at.y, 0.0);
        }
        let at = plan(player.position());
        assert!(
            at.y - CENTRE.y > 8.0,
            "it should slide south along the wall: {at}"
        );
        assert!(at.x - CENTRE.x > 18.0, "and east with it: {at}");
    }

    #[test]
    fn a_wall_on_a_cross_slope_is_slid_along_by_the_parts_of_the_move() {
        // The ground falls to the north at nine tenths of the limit, so the slope of the wall
        // leans away from the line of the wall: what is left of a diagonal move, once its part
        // along that slope is taken off, still points a little into the wall. The player slides by
        // the part of the move along the wall's line instead.
        let limit = MAX_SLOPE_DEGREES.to_radians().tan();
        let wall = (MAX_SLOPE_DEGREES + 20.0).to_radians().tan();
        let scene = Scene::new(
            move |x, z| (x - 100.0).max(0.0) * wall + 0.9 * limit * z,
            Vec::new(),
            Vec::new(),
        );
        let ground = scene.ground();
        let mut player = Player::new(&ground, Vec2::new(95.0, 205.0), FRAC_PI_4);
        for _ in 0..5 * 60 {
            player.step(&ground, &[], &keys(&[Action::Forward]), 0.0);
            assert!(player.position().x < 100.0 + 1e-2, "inside the wall");
        }
        // The diagonal takes it 5 m north by the time it reaches the wall, 2.4 s in.
        let north = 205.0 - player.position().z;
        assert!(north > 8.0, "stuck at the wall after {north} m north");
    }

    #[test]
    fn the_eye_is_the_grounds_height_plus_the_eye_height_plus_a_bob_under_the_limit() {
        const { assert!(BOB_HEIGHT < 0.06, "the bob is a little one") };
        for scene in [Scene::flat(), Scene::ramp(40.0)] {
            let ground = scene.ground();
            let mut player = Player::new(&ground, Vec2::new(90.0, 200.0), FRAC_PI_2);
            let mut highest = f32::MIN;
            for _ in 0..TEN_SECONDS {
                player.step(&ground, &[], &keys(&[Action::Forward]), 0.0);
                let eye = player.pose(1.0).eye;
                let height = ground.height(plan(eye));
                assert_eq!(
                    player.position().y,
                    height,
                    "the player stands on the terrain"
                );
                let bob = eye.y - height - EYE_HEIGHT;
                assert!(
                    bob.abs() <= BOB_HEIGHT + 1e-5,
                    "the eye is {bob} off its height"
                );
                highest = highest.max(bob);
            }
            assert!(highest > 0.5 * BOB_HEIGHT, "the eye does rise: {highest}");
        }
    }

    #[test]
    fn no_key_lifts_the_player_off_the_ground() {
        let scene = Scene::ramp(30.0);
        let ground = scene.ground();
        for action in ALL_ACTIONS {
            let mut player = Player::new(&ground, Vec2::new(98.0, 200.0), FRAC_PI_2);
            for _ in 0..120 {
                player.step(&ground, &[], &pressing(&[action], &[action]), 0.0);
                let at = plan(player.position());
                assert_eq!(player.position().y, ground.height(at), "{action:?}");
                let eye = player.pose(1.0).eye.y;
                assert!((eye - player.position().y - EYE_HEIGHT).abs() <= BOB_HEIGHT + 1e-5);
            }
        }
    }

    #[test]
    fn a_circle_stops_a_walker_head_on_and_the_walker_slides_round_it_off_centre() {
        // A husk, a statue, a rock, a trunk.
        for radius in [0.4, 0.75, 1.0, 2.0] {
            let rock = Circle {
                centre: Vec2::new(200.0, 190.0),
                radius,
            };
            let touching = radius + PLAYER_RADIUS;
            let scene = Scene::with_circles(vec![rock]);
            let ground = scene.ground();

            let mut player = Player::new(&ground, CENTRE, 0.0);
            for _ in 0..TEN_SECONDS {
                player.step(&ground, &[], &keys(&[Action::Forward]), 0.0);
                let apart = (plan(player.position()) - rock.centre).length();
                assert!(
                    apart >= touching - 1e-3,
                    "inside it, {apart} from its centre"
                );
            }
            let apart = (plan(player.position()) - rock.centre).length();
            assert!(
                apart < touching + 0.01,
                "head on, it stands against it: {apart}"
            );

            let aside = CENTRE + Vec2::new(0.3 * touching, 0.0);
            let mut player = Player::new(&ground, aside, 0.0);
            for _ in 0..TEN_SECONDS {
                player.step(&ground, &[], &keys(&[Action::Forward]), 0.0);
                let apart = (plan(player.position()) - rock.centre).length();
                assert!(
                    apart >= touching - 1e-3,
                    "inside it, {apart} from its centre"
                );
            }
            let beyond = rock.centre.y - touching - 1.0;
            assert!(
                player.position().z < beyond,
                "off the centre line it slides round and on: {}",
                player.position().z
            );
        }
    }

    #[test]
    fn a_monster_is_as_solid_as_a_trunk_and_a_wall_wins_over_it() {
        let scene = Scene::flat();
        let ground = scene.ground();
        let monster = Circle {
            centre: Vec2::new(200.0, 190.0),
            radius: MonsterKind::Mawworm.radius(),
        };
        let touching = monster.radius + PLAYER_RADIUS;
        let monsters = [monster];
        let mut player = Player::new(&ground, CENTRE, 0.0);
        for _ in 0..TEN_SECONDS {
            player.step(&ground, &monsters, &keys(&[Action::Forward]), 0.0);
            let apart = (plan(player.position()) - monster.centre).length();
            assert!(apart >= touching - 1e-3, "inside the monster: {apart}");
        }
        let aside = CENTRE + Vec2::new(0.3 * touching, 0.0);
        let mut player = Player::new(&ground, aside, 0.0);
        for _ in 0..TEN_SECONDS {
            player.step(&ground, &monsters, &keys(&[Action::Forward]), 0.0);
        }
        assert!(
            player.position().z < monster.centre.y - touching - 1.0,
            "slid past it"
        );

        // A monster that walks into a standing player pushes it out of the way.
        let mut player = Player::new(&ground, CENTRE, 0.0);
        let into_player = [Circle {
            centre: CENTRE + Vec2::new(0.0, -0.5),
            radius: monster.radius,
        }];
        player.step(&ground, &into_player, &keys(&[]), 0.0);
        let apart = (plan(player.position()) - into_player[0].centre).length();
        assert!(apart >= touching - 1e-3, "pushed out: {apart}");

        // Pressed against a wall by a monster, the player is not pushed into the wall.
        let wall = OrientedBox::from_yaw(Vec2::new(200.0, 205.0), Vec2::new(30.0, 0.5), 0.0);
        let scene = Scene::with_boxes(vec![wall]);
        let ground = scene.ground();
        let start = Vec2::new(200.0, 205.0 - 0.5 - PLAYER_RADIUS);
        let mut player = Player::new(&ground, start, 0.0);
        let pressing_south = [Circle {
            centre: start + Vec2::new(0.0, -0.3),
            radius: monster.radius,
        }];
        for _ in 0..60 {
            player.step(&ground, &pressing_south, &keys(&[]), 0.0);
            assert!(
                !scene
                    .colliders
                    .overlaps(plan(player.position()), PLAYER_RADIUS, GateState::Shut),
                "squeezed into the wall"
            );
        }

        // Pressed at a slant, the player slides along the wall by what the wall leaves of the
        // push: the walls are pushed last, so their part of it is undone and the rest is kept.
        let slant = [Circle {
            centre: start + Vec2::new(-0.2, -0.2),
            radius: monster.radius,
        }];
        let mut player = Player::new(&ground, start, 0.0);
        player.step(&ground, &slant, &keys(&[]), 0.0);
        let at = plan(player.position());
        assert!(
            at.x - start.x > 0.2,
            "moved along the wall by the push: {at}"
        );
        assert!((at.y - start.y).abs() < 1e-3, "and still against it: {at}");
    }

    #[test]
    fn a_box_stops_a_walker_head_on_and_the_walker_slides_along_its_face() {
        let wall = OrientedBox::from_yaw(Vec2::new(200.0, 190.0), Vec2::new(30.0, 0.5), 0.0);
        let scene = Scene::with_boxes(vec![wall]);
        let ground = scene.ground();
        let face = 190.5 + PLAYER_RADIUS;

        let mut player = Player::new(&ground, CENTRE, 0.0);
        for _ in 0..TEN_SECONDS {
            player.step(&ground, &[], &keys(&[Action::Forward]), 0.0);
            assert!(player.position().z >= face - 1e-3, "inside the box");
        }
        assert!(
            (player.position().z - face).abs() < 1e-2,
            "head on, it stands at the face"
        );

        // North-west: the north part is lost, the west part is kept in full.
        let mut player = Player::new(&ground, CENTRE, -FRAC_PI_4);
        for _ in 0..TEN_SECONDS {
            player.step(&ground, &[], &keys(&[Action::Forward]), 0.0);
            assert!(player.position().z >= face - 1e-3, "inside the box");
        }
        let west = CENTRE.x - player.position().x;
        let expected = FRAC_PI_4.cos() * WALK_SPEED * 10.0;
        assert!(
            within_percent(west, expected, 2.0),
            "slid {west} m of {expected}"
        );
        assert!(
            (player.position().z - face).abs() < 1e-2,
            "and stayed at the face"
        );
    }

    #[test]
    fn a_turned_box_is_never_entered_from_any_side() {
        let door = OrientedBox::from_yaw(Vec2::new(200.0, 200.0), Vec2::new(2.9, 1.9), 0.6);
        let scene = Scene::with_boxes(vec![door]);
        let ground = scene.ground();
        for k in 0..24 {
            let around = k as f32 * TAU / 24.0;
            let from = CENTRE - forward_of(around) * 8.0;
            let mut player = Player::new(&ground, from, around + 0.2);
            for _ in 0..TEN_SECONDS {
                player.step(&ground, &[], &keys(&[Action::Forward]), 0.0);
                let at = plan(player.position());
                assert!(
                    !door.overlaps(at, PLAYER_RADIUS - 1e-3),
                    "inside it at {at}"
                );
            }
        }
    }

    // The real level

    /// The step by which the player, who starts 2.3 m from the first statue, stands against it.
    const STANDING_AT_THE_STATUE: usize = 90;

    #[test]
    fn the_statue_and_the_shut_gate_stop_the_player() {
        let world = first();
        let shut = Ground::of(world, GateState::Shut);

        // The first waystone's statue, walked at from its respawn point.
        let waystone = world.markers.waystones[0];
        let Some(Footprint::Circle(statue_radius)) = PropKind::Waystone.footprint() else {
            panic!("the waystone has a round footprint");
        };
        let from = plan(waystone.respawn.position);
        let statue = plan(waystone.statue);
        let touching = statue_radius + PLAYER_RADIUS;
        let mut player = Player::new(&shut, from, yaw_of(statue - from));
        for step in 0..TEN_SECONDS {
            player.step(&shut, &[], &keys(&[Action::Forward]), 0.0);
            let apart = (plan(player.position()) - statue).length();
            assert!(apart >= touching - 1e-3, "inside the statue");
            // Straight at the middle of a round thing is a balance that the last float digits
            // lose: after a few seconds of pushing, the player slides off to one side. It stands
            // against the statue long before that, which is when it is looked at.
            if step == STANDING_AT_THE_STATUE {
                assert!((apart - touching).abs() < 0.02, "{apart} from the statue");
            }
        }

        // The gate: its slab stops the player while it is shut and is not there once it is open.
        let gate = world.markers.gate;
        let approach = plan(gate.approach);
        let into_gate = yaw_of(gate.into);
        let mut player = Player::new(&shut, approach, into_gate);
        for _ in 0..TEN_SECONDS {
            player.step(&shut, &[], &keys(&[Action::Forward]), 0.0);
            let local = gate.slab.to_local(plan(player.position()));
            assert!(
                local.y >= gate.slab.half.y + PLAYER_RADIUS - 1e-3,
                "through the slab"
            );
        }
        let local = gate.slab.to_local(plan(player.position()));
        assert!(
            (local.y - (gate.slab.half.y + PLAYER_RADIUS)).abs() < 0.02,
            "{local}"
        );
        assert!(local.x.abs() < 0.2, "at the slab's middle: {local}");

        let open = Ground::of(world, GateState::Open);
        let mut player = Player::new(&open, approach, into_gate);
        hold_for(&mut player, &open, &keys(&[Action::Forward]), TEN_SECONDS);
        let local = gate.slab.to_local(plan(player.position()));
        assert!(
            local.y < -gate.slab.half.y,
            "the open gate lets the player in: {local}"
        );
    }

    /// The step by which the player, who starts 1.5 m from a torch, stands against it.
    const AGAINST_A_TORCH: usize = 45;

    #[test]
    fn each_torch_of_the_level_stops_the_player_at_its_poles() {
        let world = first();
        let ground = Ground::of(world, GateState::Shut);
        let torches: Vec<_> = world
            .props
            .iter()
            .filter(|prop| prop.kind == PropKind::Torch)
            .collect();
        assert_eq!(torches.len(), 4);
        for torch in torches {
            // Walked at from 1.5 m away, along the way the torch faces.
            let at = plan(torch.position);
            let from = at + torch.forward() * 1.5;
            let mut player = Player::new(&ground, from, yaw_of(-torch.forward()));
            let touching = TORCH_RADIUS + PLAYER_RADIUS;
            for step in 0..TEN_SECONDS {
                player.step(&ground, &[], &keys(&[Action::Forward]), 0.0);
                let apart = (plan(player.position()) - at).length();
                assert!(apart >= touching - 1e-3, "inside a torch");
                // Straight at the middle of a round thing, the player slides off to one side
                // after a while (see the statue); it stands against it before that.
                if step == AGAINST_A_TORCH {
                    assert!(
                        (apart - touching).abs() < 0.05,
                        "the player stands against the torch: {apart} m from it"
                    );
                }
            }
        }
    }

    #[test]
    fn the_player_walks_into_the_doorways_notch_climbs_its_steps_and_stops_at_the_shut_door() {
        let world = first();
        let ground = Ground::of(world, GateState::Shut);
        let doorway = world
            .props
            .iter()
            .find(|prop| prop.kind == PropKind::RavineDoorway)
            .expect("the ravine has its doorway");
        let solids = doorway_solids(&world.terrain, doorway);
        let axis = doorway.forward();
        // Walked at along the axis from the ravine's floor, a few metres out of the notch.
        let start = doorway.plan() + axis * 8.0;
        assert!(
            !world
                .colliders
                .overlaps(start, PLAYER_RADIUS, GateState::Shut),
            "the way in is free of solid things"
        );
        let mut player = Player::new(&ground, start, yaw_of(-axis));
        let mut highest: f32 = 0.0;
        for _ in 0..TEN_SECONDS {
            player.step(&ground, &[], &keys(&[Action::Forward]), 0.0);
            highest = highest.max(ground.height(plan(player.position())));
        }
        let end = plan(player.position());
        let facade_front = solids.facade.centre + axis * solids.facade.half.y;
        let gap = (facade_front - end).dot(-axis);
        assert!(
            (gap - PLAYER_RADIUS).abs() < 0.03,
            "the player stands against the facade: {gap} m from it, at {end}"
        );
        assert!(
            (end - doorway.plan()).dot(axis) < DOORWAY_HALF.y - 2.0,
            "the player went in past the mouth of the notch"
        );
        let top = doorway.position.y + STEPS as f32 * STEP_RISE;
        assert!(
            (ground.height(end) - top).abs() < 1e-4,
            "the player stands on the top step: {} against {top}",
            ground.height(end)
        );
        assert!(
            (end - doorway.plan()).dot(right_of(axis)).abs() < 0.05,
            "the player stayed on the axis"
        );
        assert!(highest <= top + 1e-4, "never above the top step");
    }

    #[test]
    fn the_eye_glides_up_and_down_the_doorways_steps() {
        let world = first();
        let ground = Ground::of(world, GateState::Shut);
        let doorway = world
            .props
            .iter()
            .find(|prop| prop.kind == PropKind::RavineDoorway)
            .expect("the ravine has its doorway");
        let axis = doorway.forward();
        let start = doorway.plan() + axis * 8.0;
        let top = doorway.position.y + STEPS as f32 * STEP_RISE;
        let mut player = Player::new(&ground, start, yaw_of(-axis));

        // Holds `actions` for `steps` steps: the eye never jumps, never falls more than a riser
        // behind its height, and arrives within the time a tread takes at `speed`.
        let go = |player: &mut Player, actions: &[Action], steps, speed: f32, most: f32| {
            let tread = (STEP_RUN / (speed * STEP)).ceil() as usize;
            let mut last = player.pose(1.0).eye.y;
            let mut height = player.position().y;
            let mut since_a_tread = usize::MAX;
            for step in 0..steps {
                player.step(&ground, &[], &keys(actions), 0.0);
                let eye = player.pose(1.0).eye.y;
                let at = player.position();
                assert!(
                    (eye - last).abs() <= most,
                    "{actions:?}, step {step}: the eye moved {} m",
                    eye - last
                );
                let behind = eye - at.y - EYE_HEIGHT - player.bob(1.0);
                assert!(
                    behind.abs() <= STEP_RISE + 1e-4,
                    "{actions:?}, step {step}: the eye is {behind} m off"
                );
                since_a_tread = if (at.y - height).abs() > STEP_RISE / 2.0 {
                    0
                } else {
                    since_a_tread.saturating_add(1)
                };
                if since_a_tread > tread {
                    assert!(
                        behind.abs() < 1e-4,
                        "{actions:?}, step {step}: still {behind} m off"
                    );
                }
                (last, height) = (eye, at.y);
            }
        };

        let forward = &[Action::Forward][..];
        let back = &[Action::Back][..];
        let run = &[Action::Forward, Action::Run][..];
        // Going up, the walker stops against the door, and a glide goes on at the slowest pace.
        go(&mut player, forward, 240, BACK_SPEED, 0.04);
        assert!((player.position().y - top).abs() < 1e-4, "walked up");
        let on_top = plan(player.position());
        go(&mut player, back, 240, BACK_SPEED, 0.04);
        assert!(player.position().y < top - 0.7, "walked back down");
        go(&mut player, run, 150, BACK_SPEED, 0.06);
        assert!((player.position().y - top).abs() < 1e-4, "ran up");
        player.look(PI, 0.0);
        go(&mut player, run, 90, RUN_SPEED, 0.06);
        assert!(player.position().y < top - 0.7, "ran down");

        // A game that begins on a step, as a respawn does, has the eye at its height at once.
        let mut player = Player::new(&ground, on_top, yaw_of(-axis));
        for _ in 0..30 {
            player.step(&ground, &[], &keys(&[]), 0.0);
            assert_eq!(player.pose(1.0).eye.y, top + EYE_HEIGHT);
            assert_eq!(player.pose(0.0).eye.y, top + EYE_HEIGHT);
        }
    }

    #[test]
    fn the_lining_of_the_doorways_notch_stops_the_player_at_its_wall() {
        let world = first();
        let ground = Ground::of(world, GateState::Shut);
        let doorway = world
            .props
            .iter()
            .find(|prop| prop.kind == PropKind::RavineDoorway)
            .expect("the ravine has its doorway");
        let solids = doorway_solids(&world.terrain, doorway);
        let axis = doorway.forward();
        let mut tested = 0;
        for wall in &solids.walls {
            // From the notch's axis, level with the wall's middle, straight at it.
            let along = (wall.centre - doorway.plan()).dot(axis);
            let start = doorway.plan() + axis * along;
            if world
                .colliders
                .overlaps(start, PLAYER_RADIUS, GateState::Shut)
            {
                continue;
            }
            let across = (wall.centre - start).normalize();
            let mut player = Player::new(&ground, start, yaw_of(across));
            for _ in 0..TEN_SECONDS {
                player.step(&ground, &[], &keys(&[Action::Forward]), 0.0);
                let local = wall.to_local(plan(player.position()));
                assert!(
                    local.x.abs() >= wall.half.x + PLAYER_RADIUS - 1e-3
                        || local.y.abs() > wall.half.y,
                    "inside the wall: {local}"
                );
            }
            let local = wall.to_local(plan(player.position()));
            // Level with a high step, the block's side is a ledge the player does not step off:
            // it stands short of the wall; level with a low one it steps off and reaches the wall.
            let against = (local.x.abs() - wall.half.x - PLAYER_RADIUS).abs() < 0.03;
            let held = local.x.abs() > wall.half.x + PLAYER_RADIUS + 0.1
                && ground.height(start) != world.terrain.height(start.x, start.y);
            assert!(against || held, "the player is stopped, but where? {local}");
            tested += 1;
        }
        assert!(tested >= 1, "{tested} walls tested");
    }

    #[test]
    fn the_walls_of_the_ravine_and_the_forest_are_not_climbed() {
        let world = first();
        let ground = Ground::of(world, GateState::Shut);
        for start in [Start::Ravine, Start::Forest] {
            let placement = start.placement(world);
            let from = plan(placement.position);
            let mut reached_a_wall = 0;
            for k in 0..16 {
                let yaw = k as f32 * TAU / 16.0;
                let mut player = Player::new(&ground, from, yaw);
                hold_for(&mut player, &ground, &keys(&[Action::Forward]), TEN_SECONDS);
                let at = plan(player.position());
                let risen = player.position().y - placement.position.y;
                assert!(risen < 2.0, "{start:?} facing {yaw}: climbed {risen} m");
                if world.walkable.sd_at(&world.path, at) > -1.5 {
                    reached_a_wall += 1;
                }
            }
            assert!(
                reached_a_wall >= 2,
                "{start:?}: only {reached_a_wall} directions end at a wall"
            );
        }
    }

    /// A small linear congruential generator: the same numbers on every machine and every run.
    struct Lcg(u64);

    impl Lcg {
        fn next(&mut self) -> u32 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (self.0 >> 32) as u32
        }

        /// A number from 0 up to, not including, `n`.
        fn below(&mut self, n: u32) -> u32 {
            self.next() % n
        }
    }

    /// How often, in a hundred spans, each action is held in the walks of the property test:
    /// forward most, the turns often, the others now and then.
    const ODDS: [(Action, u32); 15] = [
        (Action::Forward, 70),
        (Action::Back, 10),
        (Action::StrafeLeft, 15),
        (Action::StrafeRight, 15),
        (Action::TurnLeft, 25),
        (Action::TurnRight, 25),
        (Action::LookUp, 10),
        (Action::LookDown, 10),
        (Action::Run, 40),
        (Action::Attack, 20),
        (Action::Act, 20),
        (Action::Eat, 20),
        (Action::Equipment, 10),
        (Action::Pause, 10),
        (Action::Confirm, 10),
    ];

    #[test]
    fn a_long_random_walk_from_every_start_stays_outside_the_solids_and_on_the_ground() {
        const SPANS: usize = 400;
        let world = first();
        let ground = Ground::of(world, GateState::Shut);
        let steepest = MAX_SLOPE_DEGREES.to_radians().tan();
        let mut random = Lcg(0x4b46_3500_0000_0001);
        let mut steps = 0;
        let mut blocked = 0;
        let mut ran = 0;
        for start in Start::ALL {
            let placement = start.placement(world);
            let mut player = Player::new(&ground, plan(placement.position), placement.yaw);
            let mut before = Actions::default();
            // The steps since the player last got onto or off a tread.
            let mut since_a_tread = usize::MAX;
            for span in 0..SPANS {
                let mut now = Actions::default();
                for (action, percent) in ODDS {
                    if random.below(100) < percent {
                        now.insert(action);
                    }
                }
                let mut pressed = Actions::default();
                for action in ALL_ACTIONS {
                    if now.contains(action) && !before.contains(action) {
                        pressed.insert(action);
                    }
                }
                before = now;
                for step in 0..1 + random.below(150) {
                    let input = Input {
                        held: now,
                        pressed: if step == 0 {
                            pressed
                        } else {
                            Actions::default()
                        },
                    };
                    let from = player.position();
                    player.step(&ground, &[], &input, 0.0);
                    steps += 1;

                    let here = player.position();
                    let at = plan(here);
                    assert!(
                        !world.colliders.overlaps(at, PLAYER_RADIUS, GateState::Shut),
                        "{start:?}, step {steps}: inside a solid thing at {at}"
                    );
                    let slope = world.terrain.gradient(at.x, at.y).length();
                    assert!(
                        slope < steepest,
                        "{start:?}, step {steps}: ground of slope {slope}"
                    );
                    assert_eq!(here.y, ground.height(at), "the ground's height");
                    // A push out of a round corner keeps the angle round it, not the distance, so
                    // a step that slides round one stretches by a hair (under 1 % here), and a
                    // push that carried the player across a wall would stretch it by 4 times.
                    let moved = (at - plan(from)).length();
                    assert!(
                        moved <= RUN_SPEED * STEP * 1.02 + 1e-4,
                        "{start:?}, step {steps}: a step of {moved} m"
                    );
                    // Only a tread rises faster than the slope limit, and by one climb of at most the step height.
                    let on_a_tread = [plan(from), at]
                        .into_iter()
                        .any(|p| ground.height(p) != world.terrain.height(p.x, p.y));
                    let allowed = if on_a_tread {
                        moved.max(STEP_HEIGHT)
                    } else {
                        moved
                    };
                    assert!(
                        (here.y - from.y).abs() <= allowed + 1e-4,
                        "{start:?}: rose {} m over {moved} m",
                        here.y - from.y
                    );
                    // The eye is at its height, but for the glide just after a change of tread.
                    since_a_tread = if ground.tread(plan(from)).0 != ground.tread(at).0 {
                        0
                    } else {
                        since_a_tread.saturating_add(1)
                    };
                    let glide = if since_a_tread as f32 * BACK_SPEED * STEP < EYE_GLIDE_LENGTH {
                        STEP_HEIGHT
                    } else {
                        0.0
                    };
                    let pose = player.pose(1.0);
                    assert!(
                        (pose.eye.y - here.y - EYE_HEIGHT).abs() <= BOB_HEIGHT + glide + 1e-4,
                        "the eye left its height"
                    );
                    assert!(pose.pitch.abs() <= PITCH_LIMIT && pose.yaw.abs() <= PI + 1e-5);

                    let wanted = local_velocity(now, player.running()).length() * STEP;
                    if wanted > 0.01 && moved < 0.5 * wanted {
                        blocked += 1;
                    }
                    if player.running() && moved > 0.0 {
                        ran += 1;
                    }
                }
                if span % 20 == 0 {
                    let sd = world.walkable.sd_at(&world.path, plan(player.position()));
                    assert!(
                        sd < 2.0,
                        "{start:?}: {sd} m past the edge of the walkable ground"
                    );
                }
            }
        }
        // The walks must have met things, or they prove nothing.
        assert!(steps > 100_000, "{steps} steps");
        assert!(blocked > 1_000, "only {blocked} blocked steps of {steps}");
        assert!(ran > 1_000, "only {ran} steps of running");
    }

    // Running (AC11)

    /// The input of the step on which Shift goes down with Forward held.
    fn press_run() -> Input {
        pressing(&[Action::Run], &[Action::Forward, Action::Run])
    }

    /// The input of the steps after, with both still held.
    fn hold_run() -> Input {
        keys(&[Action::Forward, Action::Run])
    }

    const RUN_STEP: f32 = RUN_SPEED * STEP;
    const WALK_STEP: f32 = WALK_SPEED * STEP;

    fn is_running_step(moved: f32) -> bool {
        (moved - RUN_STEP).abs() < 1e-4
    }

    fn is_walking_step(moved: f32) -> bool {
        (moved - WALK_STEP).abs() < 1e-4
    }

    #[test]
    fn a_run_goes_on_with_an_empty_bar_and_the_bar_stays_at_zero() {
        let scene = Scene::flat();
        let ground = scene.ground();
        let mut player = Player::new(&ground, CENTRE, 0.0);
        let start = player.position();
        assert!(is_running_step(stepped(
            &mut player,
            &ground,
            &press_run(),
            0.0
        )));
        // A full bar is gone after 1 / RUN_COST seconds; the run lasts the whole ten.
        let mut emptied_at = None;
        for step in 1..TEN_SECONDS {
            let moved = stepped(&mut player, &ground, &hold_run(), 0.0);
            assert!(is_running_step(moved), "step {step}: {moved}");
            if player.swing().value() == 0.0 {
                emptied_at.get_or_insert(step);
            }
        }
        let emptied = emptied_at.expect("the run emptied the bar") as f32 * STEP;
        assert!(
            (emptied - 1.0 / RUN_COST).abs() < 2.0 * STEP,
            "the bar was empty after {emptied} s"
        );
        assert_eq!(player.swing().value(), 0.0, "and it stays empty");
        assert!(player.running());
        let covered = (player.position() - start).length();
        let expected = RUN_SPEED * TEN_SECONDS as f32 * STEP;
        assert!(
            (covered - expected).abs() < 0.05,
            "{covered} m in ten seconds of running, expected {expected}"
        );
        // The run ends with the key, and the empty bar starts to refill at once.
        let walking = keys(&[Action::Forward]);
        assert!(is_walking_step(stepped(
            &mut player,
            &ground,
            &walking,
            0.0
        )));
        hold_for(&mut player, &ground, &walking, 59);
        let refilled = player.swing().value();
        assert!(
            (refilled - NO_WEAPON_REFILL).abs() < 1e-3,
            "a second after the run the bar holds {refilled}"
        );
    }

    #[test]
    fn a_run_needs_no_press_and_starts_with_any_bar_even_an_empty_one() {
        let scene = Scene::flat();
        let ground = scene.ground();
        for value in [0.0, 0.05, 0.1, 0.5, 1.0] {
            let mut player = Player::new(&ground, CENTRE, 0.0);
            player.swing = Bar::at(value);
            // Both keys are down from the first step and nothing is pressed.
            let moved = stepped(&mut player, &ground, &hold_run(), 0.0);
            assert!(is_running_step(moved), "a bar of {value}: {moved}");
            assert!(player.running(), "a bar of {value}");
            assert!(
                player.swing().value() <= value,
                "a run never fills the bar: {value} became {}",
                player.swing().value()
            );
        }
    }

    #[test]
    fn the_bar_loses_the_run_cost_a_second_and_does_not_refill_while_running() {
        let scene = Scene::flat();
        let ground = scene.ground();
        let mut player = Player::new(&ground, CENTRE, 0.0);
        stepped(&mut player, &ground, &press_run(), 0.0);
        assert!(player.running());
        let mut last = player.swing().value();
        assert!(
            (1.0 - last - RUN_COST * STEP).abs() < 1e-6,
            "the first step of the run is paid"
        );
        for _ in 0..100 {
            stepped(&mut player, &ground, &hold_run(), 0.0);
            let value = player.swing().value();
            assert!(
                (last - value - RUN_COST * STEP).abs() < 1e-5,
                "{last} then {value}"
            );
            last = value;
        }
        let spent = 1.0 - last;
        assert!(
            (spent - RUN_COST * 101.0 * STEP).abs() < 1e-4,
            "{spent} after 101 steps"
        );
    }

    #[test]
    fn the_bar_refills_at_the_rate_the_game_sets_and_a_run_costs_the_same_at_any_rate() {
        let scene = Scene::flat();
        let ground = scene.ground();
        let mut player = Player::new(&ground, CENTRE, 0.0);
        player.swing_mut().spend(0.5);
        // The rate set is the one that refills, not the no-weapon one: a weapon's own, and the
        // slower one of a weapon being readied.
        player.set_refill_rate(0.28);
        hold_for(&mut player, &ground, &keys(&[]), 60);
        assert!((player.swing().value() - (0.5 + 0.28)).abs() < 1e-3);
        player.set_refill_rate(0.14);
        hold_for(&mut player, &ground, &keys(&[]), 60);
        assert!((player.swing().value() - (0.5 + 0.28 + 0.14)).abs() < 1e-3);
        // A run costs the same at any rate, and nothing refills while it lasts.
        for rate in [0.0, 0.14, 0.28, NO_WEAPON_REFILL] {
            let mut player = Player::new(&ground, CENTRE, 0.0);
            player.swing_mut().spend(0.5);
            player.set_refill_rate(rate);
            stepped(&mut player, &ground, &press_run(), 0.0);
            hold_for(&mut player, &ground, &hold_run(), 59);
            assert!(player.running());
            let spent = 0.5 - player.swing().value();
            assert!(
                (spent - RUN_COST).abs() < 1e-3,
                "at a rate of {rate} a second of running cost {spent}"
            );
        }
    }

    #[test]
    fn releasing_shift_ends_the_run_at_once_and_the_bar_refills() {
        let scene = Scene::flat();
        let ground = scene.ground();
        let mut player = Player::new(&ground, CENTRE, 0.0);
        stepped(&mut player, &ground, &press_run(), 0.0);
        hold_for(&mut player, &ground, &hold_run(), 99);
        let low = player.swing().value();
        assert!(
            (low - (1.0 - RUN_COST * 100.0 * STEP)).abs() < 1e-4,
            "{low}"
        );
        let walking = keys(&[Action::Forward]);
        assert!(
            is_walking_step(stepped(&mut player, &ground, &walking, 0.0)),
            "back to the walk"
        );
        assert!(!player.running());
        hold_for(&mut player, &ground, &walking, 29);
        let refilled = player.swing().value() - low;
        assert!(
            (refilled - NO_WEAPON_REFILL * 30.0 * STEP).abs() < 1e-3,
            "30 steps refill {refilled}"
        );
    }

    #[test]
    fn releasing_forward_ends_the_run_and_forward_again_with_shift_down_runs_again() {
        let scene = Scene::flat();
        let ground = scene.ground();
        let mut player = Player::new(&ground, CENTRE, 0.0);
        stepped(&mut player, &ground, &press_run(), 0.0);
        hold_for(&mut player, &ground, &hold_run(), 29);
        let shift = keys(&[Action::Run]);
        assert_eq!(
            stepped(&mut player, &ground, &shift, 0.0),
            0.0,
            "forward is up"
        );
        assert!(!player.running());
        // Shift held for a second with Forward up starts nothing either.
        hold_for(&mut player, &ground, &shift, 60);
        assert!(!player.running());
        // Forward goes down again with Shift still down: a run again.
        let forward_again = pressing(&[Action::Forward], &[Action::Forward, Action::Run]);
        assert!(is_running_step(stepped(
            &mut player,
            &ground,
            &forward_again,
            0.0
        )));
        assert!(is_running_step(stepped(
            &mut player,
            &ground,
            &hold_run(),
            0.0
        )));
        assert!(player.running());
    }

    #[test]
    fn a_run_is_refused_above_the_load_limit_and_allowed_at_exactly_the_limit() {
        let scene = Scene::flat();
        let ground = scene.ground();
        for (load, starts) in [
            (0.0, true),
            (RUN_LOAD_LIMIT, true),
            (RUN_LOAD_LIMIT + 0.01, false),
            (LOAD_CAPACITY, false),
        ] {
            let mut player = Player::new(&ground, CENTRE, 0.0);
            let moved = stepped(&mut player, &ground, &press_run(), load);
            assert_eq!(is_running_step(moved), starts, "a load of {load}");
        }
        // A run in progress ends when the load goes over the limit.
        let mut player = Player::new(&ground, CENTRE, 0.0);
        stepped(&mut player, &ground, &press_run(), 0.0);
        assert!(is_running_step(stepped(
            &mut player,
            &ground,
            &hold_run(),
            RUN_LOAD_LIMIT
        )));
        assert!(is_walking_step(stepped(
            &mut player,
            &ground,
            &hold_run(),
            RUN_LOAD_LIMIT + 1.0
        )));
    }

    #[test]
    fn a_run_runs_whichever_key_went_down_first() {
        let scene = Scene::flat();
        let ground = scene.ground();
        // Shift alone: no run and no move.
        let mut player = Player::new(&ground, CENTRE, 0.0);
        let shift = pressing(&[Action::Run], &[Action::Run]);
        assert_eq!(stepped(&mut player, &ground, &shift, 0.0), 0.0);
        assert!(!player.running());
        // Forward pressed on a later step: a run, whichever key goes down first.
        let then_forward = pressing(&[Action::Forward], &[Action::Forward, Action::Run]);
        assert!(is_running_step(stepped(
            &mut player,
            &ground,
            &then_forward,
            0.0
        )));
        assert!(player.running());
        // Both held for a second with no new press: the run goes on.
        hold_for(&mut player, &ground, &hold_run(), 59);
        assert!(player.running());
    }

    #[test]
    fn a_run_does_not_start_without_forward() {
        let scene = Scene::flat();
        let ground = scene.ground();
        // Forward cancelled by Back: no run, and no move.
        let mut player = Player::new(&ground, CENTRE, 0.0);
        let cancelled = pressing(
            &[Action::Run],
            &[Action::Forward, Action::Back, Action::Run],
        );
        assert_eq!(stepped(&mut player, &ground, &cancelled, 0.0), 0.0);
        assert!(!player.running());
        // Back alone with Shift: backing up is never a run.
        let mut player = Player::new(&ground, CENTRE, 0.0);
        let back = pressing(&[Action::Run], &[Action::Back, Action::Run]);
        let moved = stepped(&mut player, &ground, &back, 0.0);
        assert!((moved - BACK_SPEED * STEP).abs() < 1e-4, "{moved}");
        assert!(!player.running());
    }

    #[test]
    fn a_run_that_strafes_is_no_faster_than_the_run() {
        let scene = Scene::flat();
        let ground = scene.ground();
        let mut player = Player::new(&ground, CENTRE, 0.0);
        let start = player.position();
        let press = pressing(
            &[Action::Run],
            &[Action::Forward, Action::StrafeRight, Action::Run],
        );
        player.step(&ground, &[], &press, 0.0);
        hold_for(
            &mut player,
            &ground,
            &keys(&[Action::Forward, Action::StrafeRight, Action::Run]),
            149,
        );
        let covered = (player.position() - start).length();
        assert!(covered <= RUN_SPEED * 2.5 * 1.0001, "{covered} m in 2.5 s");
        assert!(covered >= RUN_SPEED * 2.5 * 0.98, "{covered} m in 2.5 s");
        assert!(player.running());
    }

    #[test]
    fn the_bar_refills_at_the_no_weapon_rate_when_not_running() {
        let scene = Scene::flat();
        let ground = scene.ground();
        let mut player = Player::new(&ground, CENTRE, 0.0);
        player.swing = Bar::at(0.2);
        hold_for(&mut player, &ground, &keys(&[]), 60);
        let refilled = player.swing().value() - 0.2;
        assert!(
            (refilled - NO_WEAPON_REFILL).abs() < 1e-3,
            "a second refills {refilled}"
        );
        hold_for(&mut player, &ground, &keys(&[Action::Forward]), 600);
        assert_eq!(player.swing().value(), 1.0, "and not above 1");
    }

    // The bob

    #[test]
    fn standing_still_the_eye_does_not_bob() {
        let scene = Scene::flat();
        let ground = scene.ground();
        let mut player = Player::new(&ground, CENTRE, 0.0);
        for _ in 0..120 {
            player.step(&ground, &[], &keys(&[]), 0.0);
            assert_eq!(player.pose(1.0).eye.y, EYE_HEIGHT);
            assert_eq!(player.pose(0.5).eye.y, EYE_HEIGHT);
        }
        // Turning and looking on the spot is not walking.
        hold_for(
            &mut player,
            &ground,
            &keys(&[Action::TurnLeft, Action::LookUp]),
            120,
        );
        assert_eq!(player.pose(1.0).eye.y, EYE_HEIGHT);
    }

    #[test]
    fn the_bob_fades_in_and_out_so_the_eye_never_jumps() {
        let scene = Scene::flat();
        let ground = scene.ground();
        let mut player = Player::new(&ground, CENTRE, 0.0);
        let mut last = EYE_HEIGHT;
        let mut worst = 0.0_f32;
        let mut highest = 0.0_f32;
        let script = [
            (&[Action::Forward][..], 150),
            (&[][..], 60),
            (&[Action::Forward][..], 90),
        ];
        for (actions, steps) in script {
            for _ in 0..steps {
                player.step(&ground, &[], &keys(actions), 0.0);
                let eye = player.pose(1.0).eye.y;
                worst = worst.max((eye - last).abs());
                highest = highest.max((eye - EYE_HEIGHT).abs());
                last = eye;
            }
        }
        assert!(
            highest > 0.9 * BOB_HEIGHT,
            "the bob reaches its height: {highest}"
        );
        assert!(worst < 0.015, "the eye moved {worst} m in one step");
        // After a second's rest the eye is exactly where it stands.
        hold_for(&mut player, &ground, &keys(&[]), 60);
        assert_eq!(player.pose(1.0).eye.y, EYE_HEIGHT);
    }

    #[test]
    fn the_bob_goes_by_the_distance_covered_and_not_by_the_keys_held() {
        // Pushing into a wall for three seconds: no bob.
        let wall = OrientedBox::from_yaw(Vec2::new(200.0, 190.0), Vec2::new(30.0, 0.5), 0.0);
        let scene = Scene::with_boxes(vec![wall]);
        let ground = scene.ground();
        let mut player = Player::new(&ground, CENTRE, 0.0);
        hold_for(&mut player, &ground, &keys(&[Action::Forward]), 300);
        for _ in 0..60 {
            player.step(&ground, &[], &keys(&[Action::Forward]), 0.0);
            let bob = player.pose(1.0).eye.y - EYE_HEIGHT;
            assert!(bob.abs() < 1e-4, "bobbing against a wall: {bob}");
        }

        // The rises and falls of the eye number one for each BOB_CYCLE metres, whatever the speed.
        let cycles = |actions: &[Action]| {
            let scene = Scene::flat();
            let ground = scene.ground();
            let mut player = Player::new(&ground, CENTRE, 0.0);
            let start = player.position();
            let (mut crossings, mut sign) = (0, 0.0_f32);
            for _ in 0..TEN_SECONDS {
                player.step(&ground, &[], &keys(actions), 0.0);
                let bob = player.pose(1.0).eye.y - EYE_HEIGHT;
                if bob != 0.0 {
                    if sign != 0.0 && bob.signum() != sign {
                        crossings += 1;
                    }
                    sign = bob.signum();
                }
            }
            let expected = 2.0 * (player.position() - start).length() / BOB_CYCLE;
            (crossings as f32, expected)
        };
        for actions in [
            &[Action::Forward][..],
            &[Action::StrafeRight],
            &[Action::Back],
        ] {
            let (crossings, expected) = cycles(actions);
            assert!(
                (crossings - expected).abs() <= 2.0,
                "{actions:?}: {crossings} crossings, expected {expected}"
            );
        }
    }
}
