//! The rules of the game, as `docs/design/gameplay.md` sets them. Pure: nothing here draws, opens a
//! window or reads a clock. The game goes on in fixed steps of [`tuning::STEP`] seconds, each one
//! a call of [`Game::update`] with the keys, and the window draws the view between the last two
//! steps ([`Game::pose`]) with the mouse's turn applied at every frame ([`Game::look`]).
//!
//! The numbers a player feels are in [`tuning`]. The walk, the run and the view are in [`player`],
//! the bars in [`bars`], the weapons, the swing and the damage in [`combat`], the monsters in
//! [`monsters`].
//!
//! **One step** of [`Game::update`] goes in this order: while the hit-stop lasts it only counts
//! down; while the player is dying only the fall and the fade go on; otherwise the action key
//! touches a waystone, the attack key starts a swing, the player walks (the monsters' circles are
//! in the way), the swing goes on and hurts what its active part touches, the monsters act, and a
//! strike that lands lowers the health. At 0 health the player dies ([`tuning::DYING_TIME`]
//! seconds of a falling, fading view), then stands again at the last waystone touched, with
//! full health and a full bar, the monsters that live whole and asleep and the dead ones still
//! dead.
//!
//! **What the window draws from the game** (part of the interface, no type of the graphics
//! library): [`Game::pose`] (with the dip of a hurt and the fall of a death in it),
//! [`Game::monsters`] and [`Game::swing_view`] (each with a `progress(alpha)` that gives the time
//! between the last two steps, as `pose` does), [`Game::health_fraction`] and
//! [`Game::swing_fraction`] for the orb and the bar, [`Game::hurt_flash`], [`Game::touch_flash`]
//! and [`Game::fade`] for the red flash, the waystone's touch and the black of the screen, and
//! the [`Event`]s that [`Game::update`] returns, for the sounds and the flashes.

pub mod bars;
pub mod combat;
pub mod monsters;
pub mod player;
pub mod tuning;

use glam::{Vec2, Vec3};

use self::combat::{
    Defence, Swing, SwingPhase, TIME_SLACK, Weapon, damage_to_monster, damage_to_player, in_sweep,
    makes_flinch, within_arc,
};
use self::monsters::{Monster, MonsterPhase};
use self::player::{Ground, Player};
use self::tuning::{
    DEATH_EYE_DROP, DEATH_FALL_TIME, DYING_TIME, FADE_IN_TIME, HEALTH_MAX, HIT_STOP,
    HURT_FLASH_TIME, HURT_KICK_DEGREES, HURT_KICK_TIME, MOUSE_DEGREES_PER_COUNT, NO_WEAPON_REFILL,
    PITCH_LIMIT, STEP, TOUCH_FLASH_TIME, WAYSTONE_HALF_ARC_DEGREES, WAYSTONE_REACH,
};
use crate::art::trig::{forward_of, yaw_of};
use crate::input::{Action, Actions};
use crate::world::World;
use crate::world::colliders::{Circle, GateState};
use crate::world::markers::{MonsterKind, Placement};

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

/// What happened in a step, for the window to turn into sounds and flashes. A monster is named by
/// its index in [`Game::monsters`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// The player's swing began.
    SwingStarted,
    /// The swing's active part hurt a monster. `damage` is what it took; `glancing` is a blow of
    /// a power under the glancing threshold; `flinch` is whether the monster flinched.
    Hit {
        monster: usize,
        damage: f32,
        glancing: bool,
        flinch: bool,
    },
    /// A monster began to rise: it woke, by the player's coming near or by a hit.
    MonsterRose { monster: usize },
    /// A monster began its windup.
    MonsterWindup { monster: usize },
    /// A monster began its strike.
    MonsterStrike { monster: usize },
    /// A monster died: it falls now and is gone after.
    MonsterDied { monster: usize },
    /// A strike hurt the player, for `damage` after the worn defence.
    PlayerHurt { damage: f32 },
    /// The player's health reached 0: the view falls and fades.
    PlayerDied,
    /// The player stands again at the last waystone touched, with full health.
    Respawned,
    /// The player touched waystone `index` (of the level's two, in order): healed, and the
    /// respawn point set there.
    WaystoneTouched { index: usize },
}

/// Whether the player lives, and if not how long the dying has lasted.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Life {
    Alive,
    /// Dying, this many seconds in.
    Dying(f32),
}

/// A monster as the window draws it: the numbers are enough to pose its rig (a curve of the phase
/// and the time into it) and to put its glow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MonsterView {
    pub kind: MonsterKind,
    /// Where it stands on the ground, in metres.
    pub position: Vec3,
    /// Where it faces (0 north, clockwise), in radians.
    pub yaw: f32,
    pub phase: MonsterPhase,
    /// Seconds into the phase, as of the last step.
    pub elapsed: f32,
    /// How long the phase lasts, in seconds: 0 for a phase that goes on until something happens
    /// (`Sleeping`, `Alert`, `Gone`).
    pub length: f32,
    /// Its health as a share of its most, from 0 to 1. The window does not draw it; the tests of
    /// the damage rules read it, as the only way to see a monster's health.
    pub health_fraction: f32,
    /// Whether the game stands still in a hit-stop: `progress` then ignores its `alpha`.
    pub frozen: bool,
}

impl MonsterView {
    /// How far into its phase the monster is `alpha` of the way from the step before the last to
    /// the last, from 0 to 1 (0 for a phase with no length). Draw with the same `alpha` as
    /// [`Game::pose`]; while the game is frozen by a hit-stop the `alpha` does not count.
    pub fn progress(&self, alpha: f32) -> f32 {
        progress(self.elapsed, self.length, view_alpha(alpha, self.frozen))
    }
}

/// The player's weapon and its swing as the window draws them: the view-model's pose is a curve of
/// the phase and the time into it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SwingView {
    /// The weapon in hand, `None` with no weapon.
    pub weapon: Option<Weapon>,
    pub phase: SwingPhase,
    /// Seconds into the phase, as of the last step.
    pub elapsed: f32,
    /// How long the phase lasts, in seconds: 0 when idle.
    pub length: f32,
    /// The power the swing's active part started with (0 until it has started). The window does
    /// not draw it; the tests of the damage rules read it, as the only way to see it.
    pub power: f32,
    /// Whether the game stands still in a hit-stop: `progress` then ignores its `alpha`.
    pub frozen: bool,
}

impl SwingView {
    /// How far into its phase the swing is `alpha` of the way from the step before the last to
    /// the last, from 0 to 1 (0 when idle). Draw with the same `alpha` as [`Game::pose`]; while
    /// the game is frozen by a hit-stop the `alpha` does not count.
    pub fn progress(&self, alpha: f32) -> f32 {
        progress(self.elapsed, self.length, view_alpha(alpha, self.frozen))
    }
}

/// The one place that maps the window's `alpha` (how far the frame is from the step before the
/// last to the last, from 0 to 1) to the one the views are drawn at. While the game is frozen by a
/// hit-stop no step moves, yet the window's `alpha` goes on running from 0 to 1 over each step it
/// counts down, so the views would swing back and forth: they are drawn at 1, the state of the last
/// step, for as long as the freeze lasts. [`Game::pose`], [`SwingView::progress`] and
/// [`MonsterView::progress`] all go through this.
fn view_alpha(alpha: f32, frozen: bool) -> f32 {
    if frozen { 1.0 } else { alpha.clamp(0.0, 1.0) }
}

/// The share of a phase of `length` seconds that has gone by `alpha` of the way between the last
/// two steps, when `elapsed` is the time at the last: the time at `alpha` is `elapsed` less the
/// part of a step still to come.
fn progress(elapsed: f32, length: f32, alpha: f32) -> f32 {
    if length <= 0.0 {
        return 0.0;
    }
    let time = elapsed - (1.0 - alpha) * STEP;
    (time / length).clamp(0.0, 1.0)
}

/// 0 to 1 along a smooth curve that starts and ends flat.
fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// The game as it stands: the player, the weapon in hand and the monsters. It changes only in
/// [`Game::update`] (and by the mouse in [`Game::look`]), so a window that does not step it, in a
/// pause or without the focus, stands the game still.
#[derive(Clone, Debug)]
pub struct Game {
    player: Player,
    /// The player's health, from 0 to [`HEALTH_MAX`].
    health: f32,
    /// Whether the gate's slab is in the doorway. The gate stays shut until the guardian dies
    /// (M1.10).
    gate: GateState,
    /// The weapon in hand: none until M1.7 puts one there (a new game takes it as an argument).
    weapon: Option<Weapon>,
    swing: Swing,
    /// What the worn items stop of each kind of damage: nothing until M1.7.
    defence: Defence,
    /// The monsters of the level that have a row, in the order of `markers.monsters`.
    monsters: Vec<Monster>,
    /// Where the player stands after dying: the wake-up, or the waystone of the start (`forest`,
    /// `gate`) or last touched.
    respawn: Placement,
    life: Life,
    /// How long the game is still frozen by a landed hit, in seconds.
    hit_stop: f32,
    /// Whether the last step was a frozen one: the views are drawn at the state of the step
    /// before it (see [`view_alpha`]). It stays until the next step that runs.
    frozen: bool,
    /// Seconds since the player was hurt, since a waystone was touched and since the player
    /// stood up again; infinite when it has not happened.
    since_hurt: f32,
    since_touch: f32,
    since_respawn: f32,
    /// Whether the monsters act: false while a conversation or an item cue goes on (M1.7, M1.9).
    monsters_act: bool,
}

impl Game {
    /// A new game of `world` at `start`, with full health and a full swing bar, `weapon` in
    /// hand and every monster asleep. After dying the player wakes at the wake-up point, or at the
    /// waystone of the start for `forest` and `gate` (starting there counts as having touched it),
    /// until another waystone is touched.
    pub fn new(world: &World, start: Start, weapon: Option<Weapon>) -> Game {
        let respawn = match start {
            Start::Ravine | Start::Stranger => world.markers.start,
            Start::Forest => world.markers.waystones[0].respawn,
            Start::Gate => world.markers.waystones[1].respawn,
        };
        Game::placed(world, start.placement(world), respawn, weapon)
    }

    /// A new game with the player at `placement` and waking at `respawn` after dying, for the
    /// pictures that stand the player where a view wants it (`src/script.rs`).
    pub fn placed(
        world: &World,
        placement: Placement,
        respawn: Placement,
        weapon: Option<Weapon>,
    ) -> Game {
        let gate = GateState::Shut;
        let ground = Ground::of(world, gate);
        let at = Vec2::new(placement.position.x, placement.position.z);
        Game {
            player: Player::new(&ground, at, placement.yaw),
            health: HEALTH_MAX,
            gate,
            weapon,
            swing: Swing::idle(),
            defence: Defence::NONE,
            monsters: world
                .markers
                .monsters
                .iter()
                .filter_map(Monster::new)
                .collect(),
            respawn,
            life: Life::Alive,
            hit_stop: 0.0,
            frozen: false,
            since_hurt: f32::INFINITY,
            since_touch: f32::INFINITY,
            since_respawn: f32::INFINITY,
            monsters_act: true,
        }
    }

    /// Goes on by one fixed step of [`tuning::STEP`] seconds with the keys of `input`, and gives
    /// what happened in it. A step frozen by the hit-stop does nothing but count it down and gives
    /// no event. The keys pressed in a frozen step, or while the player dies, are dropped (a press
    /// is heard once, in the step it arrives).
    pub fn update(&mut self, world: &World, input: &Input) -> Vec<Event> {
        let mut events = Vec::new();
        if self.hit_stop > TIME_SLACK {
            self.hit_stop -= STEP;
            self.frozen = true;
            self.player.hold_pose();
            return events;
        }
        self.hit_stop = 0.0;
        self.frozen = false;
        self.since_hurt += STEP;
        self.since_touch += STEP;
        self.since_respawn += STEP;
        if let Life::Dying(elapsed) = self.life {
            self.die_a_step(world, elapsed, &mut events);
            return events;
        }

        if input.pressed.contains(Action::Act) {
            self.touch_waystone(world, &mut events);
        }
        if input.pressed.contains(Action::Attack)
            && let Some(weapon) = self.weapon
            && self.swing.start(weapon)
        {
            events.push(Event::SwingStarted);
        }

        let ground = Ground::of(world, self.gate);
        let circles: Vec<Circle> = self.monsters.iter().filter_map(Monster::circle).collect();
        let refill = self.weapon.map_or(NO_WEAPON_REFILL, |w| w.stats().refill);
        self.player.set_swing_rules(refill, self.swing.in_startup());
        self.player.step(&ground, &circles, input, WORN_LOAD);

        self.swing.advance(self.player.swing_mut());
        if self.swing.is_active() {
            self.sweep(&mut events);
        }
        self.monsters_act_a_step(&mut events);
        if self.health <= 0.0 {
            self.health = 0.0;
            self.life = Life::Dying(0.0);
            self.swing = Swing::idle();
            events.push(Event::PlayerDied);
        }
        events
    }

    /// The player's position on the ground plan and the way it looks.
    fn aim(&self) -> (Vec2, f32) {
        let at = self.player.position();
        (Vec2::new(at.x, at.z), self.player.pose(1.0).yaw)
    }

    /// The active part's reach: every monster in the sweep that this swing has not hit yet takes
    /// a blow, and the game freezes for the hit-stop.
    fn sweep(&mut self, events: &mut Vec<Event>) {
        let Some(weapon) = self.swing.weapon() else {
            return;
        };
        let (here, yaw) = self.aim();
        let power = self.swing.power();
        for (index, monster) in self.monsters.iter_mut().enumerate() {
            let there = Vec2::new(monster.position().x, monster.position().z);
            let reached = !monster.is_dead()
                && !self.swing.has_hit(index)
                && in_sweep(
                    here,
                    yaw,
                    weapon.stats().reach,
                    there,
                    monster.kind().radius(),
                );
            if !reached {
                continue;
            }
            self.swing.mark_hit(index);
            let blow = damage_to_monster(
                weapon,
                &monster.stats().weakness,
                power,
                monster.is_recovering(),
            );
            let hard = !blow.glancing && makes_flinch(power);
            let struck = monster.take_hit(blow.damage, hard);
            events.push(Event::Hit {
                monster: index,
                damage: blow.damage,
                glancing: blow.glancing,
                flinch: struck.flinched,
            });
            if struck.woke {
                events.push(Event::MonsterRose { monster: index });
            }
            if struck.died {
                events.push(Event::MonsterDied { monster: index });
            }
            self.hit_stop = HIT_STOP;
        }
    }

    /// Every monster acts by one step (when the world acts), and a strike that lands hurts the
    /// player.
    fn monsters_act_a_step(&mut self, events: &mut Vec<Event>) {
        let (here, _) = self.aim();
        for (index, monster) in self.monsters.iter_mut().enumerate() {
            let cues = monster.step(here, self.monsters_act);
            if cues.rose {
                events.push(Event::MonsterRose { monster: index });
            }
            if cues.windup {
                events.push(Event::MonsterWindup { monster: index });
            }
            if cues.strike {
                events.push(Event::MonsterStrike { monster: index });
            }
            if let Some((damage, kind)) = cues.hit {
                let damage = damage_to_player(damage, kind, &self.defence);
                self.health -= damage;
                self.since_hurt = 0.0;
                events.push(Event::PlayerHurt { damage });
            }
        }
    }

    /// One step of the player's dying: the view falls and fades while the player stands still,
    /// and when the time is up the player stands again.
    fn die_a_step(&mut self, world: &World, elapsed: f32, events: &mut Vec<Event>) {
        let ground = Ground::of(world, self.gate);
        self.player.set_swing_rules(NO_WEAPON_REFILL, false);
        self.player.step(&ground, &[], &Input::default(), WORN_LOAD);
        let elapsed = elapsed + STEP;
        if elapsed < DYING_TIME - TIME_SLACK {
            self.life = Life::Dying(elapsed);
            return;
        }
        let at = Vec2::new(self.respawn.position.x, self.respawn.position.z);
        self.player = Player::new(&ground, at, self.respawn.yaw);
        self.health = HEALTH_MAX;
        self.swing = Swing::idle();
        for monster in &mut self.monsters {
            monster.reset();
        }
        self.life = Life::Alive;
        self.since_hurt = f32::INFINITY;
        self.since_respawn = 0.0;
        events.push(Event::Respawned);
    }

    /// The action key at a waystone within reach and in front of the player heals fully and sets
    /// the respawn point there.
    fn touch_waystone(&mut self, world: &World, events: &mut Vec<Event>) {
        let (here, yaw) = self.aim();
        let plan = |at: Vec3| Vec2::new(at.x, at.z);
        let nearest = world
            .markers
            .waystones
            .iter()
            .enumerate()
            .filter(|(_, stone)| {
                let there = plan(stone.statue);
                here.distance(there) <= WAYSTONE_REACH
                    && within_arc(here, yaw, there, WAYSTONE_HALF_ARC_DEGREES)
            })
            .min_by(|(_, a), (_, b)| {
                here.distance(plan(a.statue))
                    .total_cmp(&here.distance(plan(b.statue)))
            });
        if let Some((index, stone)) = nearest {
            self.health = HEALTH_MAX;
            self.respawn = stone.respawn;
            self.since_touch = 0.0;
            events.push(Event::WaystoneTouched { index });
        }
    }

    /// Turns the view by `yaw` (to the right when positive) and `pitch` (up when positive), in
    /// radians, applied at once: the window calls it at every frame with the mouse's turn since
    /// the last, from [`mouse_look`].
    ///
    /// The mouse is not heard while the player dies (the view falls as it is).
    pub fn look(&mut self, yaw: f32, pitch: f32) {
        if self.is_dying() {
            return;
        }
        self.player.look(yaw, pitch);
    }

    /// The view `alpha` of the way, from 0 to 1, between the last two steps: the player's, with
    /// the dip of a hurt (the pitch falls by [`tuning::HURT_KICK_DEGREES`] and eases back over
    /// [`tuning::HURT_KICK_TIME`]) and the fall of a death (the eye drops by
    /// [`tuning::DEATH_EYE_DROP`]) in it.
    pub fn pose(&self, alpha: f32) -> Pose {
        let alpha = view_alpha(alpha, self.frozen);
        let mut pose = self.player.pose(alpha);
        let behind = (1.0 - alpha) * STEP;
        let hurt = (self.since_hurt - behind).max(0.0);
        if hurt < HURT_KICK_TIME {
            let left = 1.0 - hurt / HURT_KICK_TIME;
            let dip = HURT_KICK_DEGREES.to_radians() * left * left;
            pose.pitch = (pose.pitch - dip).clamp(-PITCH_LIMIT, PITCH_LIMIT);
        }
        if let Life::Dying(elapsed) = self.life {
            let fallen = smooth((elapsed - behind).max(0.0) / DEATH_FALL_TIME);
            pose.eye.y -= DEATH_EYE_DROP * fallen;
        }
        pose
    }

    /// How far the eye is above its height from the walk's bob, in metres, `alpha` of the way
    /// between the last two steps (as [`Game::pose`]): the weapon in the view rides on it.
    pub fn bob(&self, alpha: f32) -> f32 {
        self.player.bob(view_alpha(alpha, self.frozen))
    }

    /// The health as a share of its maximum, from 0 to 1: what the orb shows.
    pub fn health_fraction(&self) -> f32 {
        self.health / HEALTH_MAX
    }

    /// The health, from 0 to [`HEALTH_MAX`].
    pub fn health(&self) -> f32 {
        self.health
    }

    /// The swing bar, from 0 to 1: what the red bar shows.
    pub fn swing_fraction(&self) -> f32 {
        self.player.swing().value()
    }

    /// The weapon in hand.
    pub fn weapon(&self) -> Option<Weapon> {
        self.weapon
    }

    /// The weapon and its swing, for the view-model.
    pub fn swing_view(&self) -> SwingView {
        SwingView {
            weapon: self.weapon,
            phase: self.swing.phase(),
            elapsed: self.swing.elapsed(),
            length: self.swing.length(),
            power: self.swing.power(),
            frozen: self.frozen,
        }
    }

    /// Every monster of the level that has a row, in the order that [`Event`]s name them. The
    /// dead that are gone (phase `Gone`) are in the list, so the indexes hold: draw none of those.
    pub fn monsters(&self) -> Vec<MonsterView> {
        self.monsters
            .iter()
            .map(|monster| MonsterView {
                kind: monster.kind(),
                position: monster.position(),
                yaw: monster.yaw(),
                phase: monster.phase(),
                elapsed: monster.elapsed(),
                length: monster.length(),
                health_fraction: monster.health() / monster.stats().health,
                frozen: self.frozen,
            })
            .collect()
    }

    /// How red the picture is, from 1 at a hurt down to 0 after [`tuning::HURT_FLASH_TIME`].
    pub fn hurt_flash(&self) -> f32 {
        (1.0 - self.since_hurt / HURT_FLASH_TIME).clamp(0.0, 1.0)
    }

    /// How strong the waystone's touch shows, from 1 at the touch down to 0 after
    /// [`tuning::TOUCH_FLASH_TIME`].
    pub fn touch_flash(&self) -> f32 {
        (1.0 - self.since_touch / TOUCH_FLASH_TIME).clamp(0.0, 1.0)
    }

    /// How black the picture is, from 0 (clear) to 1 (black): rising over the dying
    /// ([`tuning::DYING_TIME`]), then falling over [`tuning::FADE_IN_TIME`] once the player stands
    /// again.
    pub fn fade(&self) -> f32 {
        match self.life {
            Life::Dying(elapsed) => (elapsed / DYING_TIME).clamp(0.0, 1.0),
            Life::Alive => (1.0 - self.since_respawn / FADE_IN_TIME).clamp(0.0, 1.0),
        }
    }

    /// Whether the player is dying: the view falls and fades, and no key is heard.
    pub fn is_dying(&self) -> bool {
        matches!(self.life, Life::Dying(_))
    }

    /// Sets whether the monsters act. A conversation or an item cue clears it for as long as it
    /// lasts (M1.7, M1.9): a monster that does not act does not advance at all.
    pub fn set_monsters_act(&mut self, acts: bool) {
        self.monsters_act = acts;
    }

    /// Sets what the worn items stop of each kind of damage (M1.7).
    pub fn set_defence(&mut self, defence: Defence) {
        self.defence = defence;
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

/// What the tests of the fight share: inputs, a step that gives its events, and the monsters put
/// where a test wants them.
#[cfg(test)]
pub(crate) mod test_support {
    use glam::{Vec2, Vec3};

    use super::monsters::MonsterPhase;
    use super::player::{Ground, Player};
    use super::{Actions, Event, Game, Input};
    use crate::art::trig::{forward_of, yaw_of};
    use crate::input::Action;
    use crate::world::World;

    pub(crate) fn keys(actions: &[Action]) -> Input {
        let mut held = Actions::default();
        for &action in actions {
            held.insert(action);
        }
        Input {
            held,
            pressed: Actions::default(),
        }
    }

    pub(crate) fn idle() -> Input {
        Input::default()
    }

    /// The attack button going down in this step.
    pub(crate) fn attack() -> Input {
        let mut input = keys(&[Action::Attack]);
        input.pressed = input.held;
        input
    }

    /// The action key going down in this step.
    pub(crate) fn act() -> Input {
        let mut input = keys(&[Action::Act]);
        input.pressed = input.held;
        input
    }

    pub(crate) fn stepped(game: &mut Game, world: &World, input: Input) -> Vec<Event> {
        game.update(world, &input)
    }

    /// Stands the player at `at` on the ground, facing `yaw`.
    pub(crate) fn put_player(game: &mut Game, world: &World, at: Vec3, yaw: f32) {
        let ground = Ground::of(world, game.gate);
        game.player = Player::new(&ground, Vec2::new(at.x, at.z), yaw);
    }

    /// Puts monster `index` `ahead` metres in front of the player and `aside` to its right,
    /// asleep and facing the player, and stops the monsters acting: the test looks at the
    /// player's side of the fight alone (`set_monsters_act(true)` lets them go on).
    pub(crate) fn put_monster_at(game: &mut Game, index: usize, ahead: f32, aside: f32) {
        let at = game.player.position();
        let here = Vec2::new(at.x, at.z);
        let yaw = game.player.pose(1.0).yaw;
        let forward = forward_of(yaw);
        let right = Vec2::new(-forward.y, forward.x);
        let there = here + forward * ahead + right * aside;
        game.monsters[index].put(
            Vec3::new(there.x, at.y, there.y),
            yaw_of(here - there),
            MonsterPhase::Sleeping,
        );
        game.set_monsters_act(false);
    }

    /// Puts monster `index` `distance` metres straight ahead of the player.
    pub(crate) fn put_monster(game: &mut Game, index: usize, distance: f32) {
        put_monster_at(game, index, distance, 0.0);
    }

    /// Puts monster `index` in `phase` where it stands.
    pub(crate) fn set_phase(game: &mut Game, index: usize, phase: MonsterPhase) {
        let monster = &mut game.monsters[index];
        let (position, yaw) = (monster.position(), monster.yaw());
        monster.put(position, yaw, phase);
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
            let game = Game::new(world, start, None);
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
        let mut game = Game::new(world, Start::Ravine, None);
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
        let mut game = Game::new(world, Start::Ravine, None);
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
        let mut game = Game::new(world, Start::Ravine, None);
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
        let mut game = Game::new(world, Start::Ravine, None);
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
            let mut a = Game::new(world, start, None);
            let mut b = Game::new(world, start, None);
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
                Game::new(world, start, None).pose(0.37),
                "{start:?} went somewhere"
            );
        }
    }

    #[test]
    fn a_run_drains_the_swing_bar_and_leaves_the_health_alone() {
        let world = first();
        let mut game = Game::new(world, Start::Ravine, None);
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
        assert_eq!(
            game.health_fraction(),
            1.0,
            "a run in an empty ravine costs no health"
        );
    }

    #[test]
    fn the_gate_stays_shut_in_the_game_and_stops_the_player() {
        let world = first();
        let gate = world.markers.gate;
        let mut game = Game::new(world, Start::Gate, None);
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

    // ---- The fight and the dying (AC14, AC15)

    use super::combat::Defence;
    use super::monsters::MonsterPhase;
    use super::test_support::{act, attack, idle, put_monster, put_player, set_phase, stepped};
    use super::tuning::{
        DEATH_EYE_DROP, DYING_TIME, FADE_IN_TIME, HEALTH_MAX, HURT_FLASH_TIME, HURT_KICK_DEGREES,
        TOUCH_FLASH_TIME, WAYSTONE_REACH,
    };

    /// Stands the player `metres` in front of monster `index`, looking at it, at the monster's own
    /// post: it wakes, rises, winds up and strikes with no one doing anything.
    fn stand_before(game: &mut Game, index: usize, metres: f32) {
        let world = first();
        let spawn = &world.markers.monsters[index];
        let ahead = forward_of(spawn.yaw);
        let at = plan(spawn.post) + ahead * metres;
        let y = world.terrain.height(at.x, at.y);
        put_player(game, world, Vec3::new(at.x, y, at.y), yaw_of(-ahead));
    }

    /// Steps until `done` says so on the events of a step, up to `limit` steps, and gives the
    /// number of steps taken.
    fn until(
        game: &mut Game,
        limit: usize,
        mut done: impl FnMut(&Game, &[Event]) -> bool,
    ) -> usize {
        let world = first();
        for step in 1..=limit {
            let events = stepped(game, world, idle());
            if done(game, &events) {
                return step;
            }
        }
        panic!("not reached in {limit} steps");
    }

    #[test]
    fn a_strike_that_lands_lowers_the_health_by_its_damage_less_the_defence() {
        let world = first();
        let mut game = Game::new(world, Start::Ravine, None);
        stand_before(&mut game, 0, 2.0);
        let steps = until(&mut game, 400, |_, events| {
            events.iter().any(|e| matches!(e, Event::PlayerHurt { .. }))
        });
        assert_eq!(
            game.health(),
            HEALTH_MAX - 14.0,
            "14 of kind Hit, no defence"
        );
        // The worm woke at once (2 m), rose 0.8 s, wound up 0.8 s: the strike lands after 1.6 s.
        assert!(
            (steps as f32 * STEP - 1.6).abs() < 0.1,
            "the first strike landed after {} s",
            steps as f32 * STEP
        );
        // With a defence of half against hit it is 7; a defence of the whole is still 1.
        for (defence, wanted) in [(0.5, 7.0), (1.0, 1.0)] {
            let mut game = Game::new(world, Start::Ravine, None);
            game.set_defence(Defence {
                hit: defence,
                ..Defence::NONE
            });
            stand_before(&mut game, 0, 2.0);
            until(&mut game, 400, |_, events| {
                events.iter().any(|e| matches!(e, Event::PlayerHurt { .. }))
            });
            assert!(
                (game.health() - (HEALTH_MAX - wanted)).abs() < 1e-4,
                "{defence}"
            );
        }
    }

    #[test]
    fn the_player_slides_along_a_sleeping_worm_and_never_enters_its_circle() {
        let world = first();
        let mut game = Game::new(world, Start::Ravine, None);
        game.set_monsters_act(false);
        stand_before(&mut game, 0, 4.0);
        let post = plan(world.markers.monsters[0].post);
        for _ in 0..300 {
            stepped(&mut game, world, keys(&[Action::Forward]));
            let apart = (plan(game.player.position()) - post).length();
            assert!(
                apart >= 0.6 + PLAYER_RADIUS - 2e-3,
                "{apart} m from the worm's centre"
            );
        }
    }

    /// Plays a player to death: the health is brought low and the worm strikes.
    fn die(game: &mut Game) {
        game.health = 5.0;
        stand_before(game, 0, 2.0);
        until(game, 600, |_, events| events.contains(&Event::PlayerDied));
    }

    #[test]
    fn at_zero_health_the_view_falls_and_fades_then_the_player_stands_at_the_wake_up() {
        let world = first();
        let mut game = Game::new(world, Start::Ravine, Some(Weapon::Maul));
        game.player.swing_mut().spend(0.7);
        die(&mut game);
        assert_eq!(game.health(), 0.0);
        assert!(game.is_dying());
        assert_eq!(game.fade(), 0.0, "the fade starts from clear");
        let standing = game.pose(1.0);
        // Dying: keys are not heard, nothing acts, the eye falls and the fade rises.
        let worm = game.monsters()[0];
        let mut fell = standing.eye.y;
        let mut faded = 0.0;
        let steps = (DYING_TIME / STEP).round() as usize;
        for step in 1..steps - 1 {
            let events = stepped(&mut game, world, {
                let mut input = keys(&[Action::Forward, Action::Run]);
                input.pressed = input.held;
                input.pressed.insert(Action::Attack);
                input
            });
            assert!(events.is_empty(), "step {step}: {events:?}");
            let pose = game.pose(1.0);
            assert!(pose.eye.y <= fell + 1e-5, "the eye only falls");
            assert!(game.fade() >= faded, "the fade only rises");
            (fell, faded) = (pose.eye.y, game.fade());
            assert_eq!(
                plan(pose.eye),
                plan(standing.eye),
                "the player stands where he fell"
            );
            assert_eq!(game.monsters()[0], worm, "no monster acts while he dies");
            assert_eq!(
                game.swing_view().phase,
                SwingPhase::Idle,
                "no attack is heard"
            );
        }
        assert!(
            (standing.eye.y - fell - DEATH_EYE_DROP).abs() < 1e-3,
            "the eye fell to the ground"
        );
        assert!(faded > 0.9);
        // Then he stands at the wake-up (no waystone was touched), whole, with the bar full.
        let mut events = Vec::new();
        while game.is_dying() {
            events.extend(stepped(&mut game, world, idle()));
        }
        assert!(events.contains(&Event::Respawned));
        let start = world.markers.start;
        assert_eq!(plan(game.pose(1.0).eye), plan(start.position));
        assert!((game.pose(1.0).yaw - start.yaw).abs() < 1e-5);
        assert_eq!(game.health_fraction(), 1.0);
        assert_eq!(game.swing_fraction(), 1.0, "the bar is full");
        assert_eq!(
            game.weapon(),
            Some(Weapon::Maul),
            "the weapon stays in hand"
        );
        assert_eq!(game.swing_view().phase, SwingPhase::Idle);
        // The view comes back from black over a second.
        assert!(game.fade() > 0.9);
        let mut last = game.fade();
        for _ in 0..(FADE_IN_TIME / STEP).round() as usize + 2 {
            stepped(&mut game, world, idle());
            assert!(game.fade() <= last, "the fade only falls");
            last = game.fade();
        }
        assert_eq!(game.fade(), 0.0);
    }

    #[test]
    fn the_living_are_whole_and_asleep_at_their_posts_after_a_death_and_the_dead_stay_dead() {
        let world = first();
        let mut game = Game::new(world, Start::Ravine, Some(Weapon::Hatchet));
        // The second worm is killed; the first hurt, awake and about to strike.
        game.monsters[1].take_hit(100.0, false);
        game.monsters[0].take_hit(10.0, false);
        die(&mut game);
        assert_ne!(game.monsters()[0].phase, MonsterPhase::Sleeping);
        while game.is_dying() {
            stepped(&mut game, world, idle());
        }
        let views = game.monsters();
        assert_eq!(views[0].phase, MonsterPhase::Sleeping);
        assert_eq!(views[0].health_fraction, 1.0);
        assert_eq!(views[0].position, world.markers.monsters[0].post);
        assert_eq!(views[0].yaw, world.markers.monsters[0].yaw);
        assert_eq!(views[1].phase, MonsterPhase::Gone, "the dead stay dead");
        assert_eq!(views[1].health_fraction, 0.0);
        // A long time later it is still gone, and the first sleeps while the player is away.
        for _ in 0..600 {
            stepped(&mut game, world, idle());
        }
        assert_eq!(game.monsters()[1].phase, MonsterPhase::Gone);
        assert_eq!(game.monsters()[0].phase, MonsterPhase::Sleeping);
    }

    #[test]
    fn the_action_key_at_a_waystone_heals_fully_and_sets_where_the_player_wakes() {
        let world = first();
        for (index, stone) in world.markers.waystones.iter().enumerate() {
            let mut game = Game::new(world, Start::Ravine, None);
            game.set_monsters_act(false);
            game.health = 10.0;
            let statue = plan(stone.statue);
            let toward = (plan(stone.respawn.position) - statue).normalize();
            let at = statue + toward * (WAYSTONE_REACH - 0.2);
            let y = world.terrain.height(at.x, at.y);
            put_player(&mut game, world, Vec3::new(at.x, y, at.y), yaw_of(-toward));
            let events = stepped(&mut game, world, act());
            assert!(
                events.contains(&Event::WaystoneTouched { index }),
                "{index}"
            );
            assert_eq!(game.health_fraction(), 1.0);
            assert_eq!(game.touch_flash(), 1.0);
            for _ in 0..(TOUCH_FLASH_TIME / STEP).round() as usize + 1 {
                stepped(&mut game, world, idle());
            }
            assert_eq!(game.touch_flash(), 0.0);
            // Dying now sends the player here and not to the wake-up.
            game.set_monsters_act(true);
            game.health = 5.0;
            game.monsters[0].put(
                Vec3::new(at.x + 1.0, y, at.y),
                yaw_of(Vec2::new(-1.0, 0.0)),
                MonsterPhase::Strike,
            );
            until(&mut game, 100, |_, events| {
                events.contains(&Event::PlayerDied)
            });
            while game.is_dying() {
                stepped(&mut game, world, idle());
            }
            assert_eq!(
                plan(game.pose(1.0).eye),
                plan(stone.respawn.position),
                "{index}"
            );
            assert!((game.pose(1.0).yaw - stone.respawn.yaw).abs() < 1e-5);
            assert_eq!(game.health_fraction(), 1.0);
        }
    }

    #[test]
    fn the_waystone_is_not_touched_from_afar_or_looking_away_or_without_the_key() {
        let world = first();
        let stone = world.markers.waystones[0];
        let statue = plan(stone.statue);
        let toward = (plan(stone.respawn.position) - statue).normalize();
        let try_at = |distance: f32, yaw: f32, input: Input| {
            let mut game = Game::new(world, Start::Ravine, None);
            game.set_monsters_act(false);
            game.health = 10.0;
            let at = statue + toward * distance;
            let y = world.terrain.height(at.x, at.y);
            put_player(&mut game, world, Vec3::new(at.x, y, at.y), yaw);
            let events = stepped(&mut game, world, input);
            events
                .iter()
                .any(|e| matches!(e, Event::WaystoneTouched { .. }))
        };
        let facing = yaw_of(-toward);
        assert!(try_at(1.8, facing, act()), "the control");
        assert!(!try_at(2.2, facing, act()), "beyond 2 m");
        assert!(!try_at(1.8, facing + PI, act()), "looking away");
        assert!(!try_at(1.8, facing + 1.2, act()), "70 degrees off");
        assert!(try_at(1.8, facing + 0.9, act()), "50 degrees off");
        assert!(!try_at(1.8, facing, idle()), "no key");
        // Holding the key is not a press.
        assert!(
            !try_at(1.8, facing, keys(&[Action::Act])),
            "held, not pressed"
        );
    }

    #[test]
    fn a_hurt_flashes_red_for_0_2_s_and_kicks_the_view_down_which_eases_back() {
        let world = first();
        let mut game = Game::new(world, Start::Ravine, None);
        assert_eq!(game.hurt_flash(), 0.0);
        stand_before(&mut game, 0, 2.0);
        let level = 0.0;
        until(&mut game, 400, |_, events| {
            events.iter().any(|e| matches!(e, Event::PlayerHurt { .. }))
        });
        assert_eq!(game.hurt_flash(), 1.0);
        let dip = level - game.pose(1.0).pitch;
        assert!(
            (dip - HURT_KICK_DEGREES.to_radians()).abs() < 1e-5,
            "the view dips {} degrees",
            dip.to_degrees()
        );
        let mut last = (game.hurt_flash(), dip);
        for _ in 0..(HURT_FLASH_TIME / STEP).round() as usize + 1 {
            stepped(&mut game, world, idle());
            let now = (game.hurt_flash(), level - game.pose(1.0).pitch);
            assert!(now.0 <= last.0 && now.1 <= last.1 + 1e-6, "both ease off");
            last = now;
        }
        assert_eq!(game.hurt_flash(), 0.0);
        assert!(last.1.abs() < 1e-6, "the view is level again");
    }

    #[test]
    fn the_hit_stop_holds_the_pose_so_the_view_does_not_swing_between_two_steps() {
        let world = first();
        let mut game = Game::new(world, Start::Ravine, Some(Weapon::Hatchet));
        stepped(&mut game, world, keys(&[Action::Forward]));
        game.hit_stop = 0.06;
        let before = game.pose(1.0);
        stepped(&mut game, world, keys(&[Action::Forward]));
        for alpha in [0.0, 0.5, 1.0] {
            assert_eq!(game.pose(alpha), before, "{alpha}");
        }
        assert_eq!(game.swing_view().progress(0.5), 0.0);
    }

    #[test]
    fn the_views_of_a_swing_and_a_monster_give_their_progress_between_two_steps() {
        let world = first();
        let mut game = Game::new(world, Start::Ravine, Some(Weapon::Maul));
        put_monster(&mut game, 0, 40.0);
        stepped(&mut game, world, attack());
        for _ in 0..29 {
            stepped(&mut game, world, idle());
        }
        let view = game.swing_view();
        assert_eq!(view.phase, SwingPhase::Startup);
        assert_eq!(view.length, 1.0);
        let (a, b) = (view.progress(0.0), view.progress(1.0));
        assert!((b - 0.5).abs() < 1e-3, "30 steps of a startup of 1 s: {b}");
        assert!((b - a - STEP).abs() < 1e-4, "a step apart");
        assert!(view.progress(0.5) > a && view.progress(0.5) < b);
        // And the weapon's view shows the swing's own numbers; with none in hand it is idle.
        assert_eq!(view.weapon, Some(Weapon::Maul));
        let none = Game::new(world, Start::Ravine, None).swing_view();
        assert_eq!(
            (none.weapon, none.phase, none.length, none.progress(0.5)),
            (None, SwingPhase::Idle, 0.0, 0.0)
        );
        assert_eq!(
            game.monsters()[0].progress(0.5),
            0.0,
            "a sleeper has no phase length"
        );
        let views = game.monsters();
        assert_eq!(
            views.len(),
            2,
            "the two worms of the ravine, the other kinds wait for M1.10"
        );
        assert!(
            views
                .iter()
                .all(|v| v.kind == crate::world::markers::MonsterKind::Mawworm)
        );
    }

    #[test]
    fn the_same_steps_with_a_fight_give_the_same_game_twice() {
        let world = first();
        let play = || {
            let mut game = Game::new(world, Start::Ravine, Some(Weapon::Hatchet));
            stand_before(&mut game, 0, 2.0);
            let mut log = Vec::new();
            for step in 0..900 {
                let input = if step % 61 == 0 { attack() } else { idle() };
                log.extend(stepped(&mut game, world, input));
            }
            let bits = |pose: Pose| {
                [pose.eye.x, pose.eye.y, pose.eye.z, pose.yaw, pose.pitch].map(f32::to_bits)
            };
            (
                log,
                bits(game.pose(0.3)),
                game.health().to_bits(),
                game.swing_fraction().to_bits(),
                game.monsters(),
            )
        };
        let (a, b) = (play(), play());
        assert!(!a.0.is_empty(), "something happened");
        assert_eq!(a, b);
    }

    #[test]
    fn dying_after_starting_at_a_waystone_stands_at_that_waystone_and_not_in_the_ravine() {
        let world = first();
        for (start, index) in [(Start::Forest, 0), (Start::Gate, 1)] {
            let stone = world.markers.waystones[index];
            let mut game = Game::new(world, start, None);
            game.health = 5.0;
            let mut worm = game.monsters.remove(0);
            worm.put(
                stone.respawn.position + Vec3::new(1.0, 0.0, 0.0),
                yaw_of(Vec2::new(-1.0, 0.0)),
                MonsterPhase::Strike,
            );
            game.monsters.insert(0, worm);
            until(&mut game, 100, |_, events| {
                events.contains(&Event::PlayerDied)
            });
            while game.is_dying() {
                stepped(&mut game, world, idle());
            }
            assert_eq!(
                plan(game.pose(1.0).eye),
                plan(stone.respawn.position),
                "{start:?}"
            );
        }
        // The wake-up and the stranger's place keep the wake-up.
        for start in [Start::Ravine, Start::Stranger] {
            assert_eq!(
                Game::new(world, start, None).respawn,
                world.markers.start,
                "{start:?}"
            );
        }
    }

    #[test]
    fn the_mouse_is_not_heard_while_the_player_dies() {
        let world = first();
        let mut game = Game::new(world, Start::Ravine, None);
        die(&mut game);
        let before = game.pose(1.0);
        game.look(0.5, 0.2);
        assert_eq!(game.pose(1.0), before);
        while game.is_dying() {
            stepped(&mut game, world, idle());
        }
        let level = game.pose(1.0);
        game.look(0.5, 0.2);
        assert!(
            (game.pose(1.0).yaw - level.yaw - 0.5).abs() < 1e-5,
            "heard again once he stands"
        );
    }

    #[test]
    fn during_a_freeze_the_views_ignore_alpha_so_nothing_swings_back_and_forth() {
        let world = first();
        let mut game = Game::new(world, Start::Ravine, Some(Weapon::Hatchet));
        // Monster 1 winds up far away, acting, so its elapsed time is not zero at the freeze.
        put_monster(&mut game, 0, 50.0);
        set_phase(&mut game, 1, MonsterPhase::Windup);
        game.set_monsters_act(true);
        let reach = Weapon::Hatchet.stats().reach + 0.6;
        stepped(&mut game, world, attack());
        while game.swing_view().phase != SwingPhase::Active {
            stepped(&mut game, world, idle());
        }
        // One step into the active part a worm comes into reach: the hit freezes the game, and a
        // hurt dip is running.
        put_monster(&mut game, 0, reach - 0.1);
        game.since_hurt = 0.05;
        let events = stepped(&mut game, world, idle());
        assert!(
            events.iter().any(|e| matches!(e, Event::Hit { .. })),
            "{events:?}"
        );
        for _ in 0..2 {
            assert!(stepped(&mut game, world, idle()).is_empty(), "frozen");
        }
        let alphas = [0.0, 0.25, 0.5, 0.75, 1.0];
        let shown = |alpha: f32| {
            (
                game.pose(alpha),
                game.swing_view().progress(alpha),
                game.monsters()[1].progress(alpha),
            )
        };
        let rest = shown(1.0);
        assert!(rest.0.pitch < 0.0, "the dip is running: {}", rest.0.pitch);
        assert!(
            rest.1 > 0.0 && rest.1 < 1.0,
            "the swing is part of the way: {}",
            rest.1
        );
        assert!(
            rest.2 > 0.0 && rest.2 < 1.0,
            "so is the worm's windup: {}",
            rest.2
        );
        for alpha in alphas {
            assert_eq!(shown(alpha), rest, "alpha {alpha}");
        }
        // Once the freeze is over alpha counts again.
        for _ in 0..4 {
            stepped(&mut game, world, idle());
        }
        assert!(!game.swing_view().frozen);
        assert!(game.swing_view().progress(0.0) < game.swing_view().progress(1.0));
    }
}
