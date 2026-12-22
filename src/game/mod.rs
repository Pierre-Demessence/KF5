//! The rules of the game, as `docs/design/gameplay.md` sets them. Pure: nothing here draws, opens a
//! window or reads a clock. The game goes on in fixed steps of [`tuning::STEP`] seconds, each one
//! a call of [`Game::update`] with the keys, and the window draws the view between the last two
//! steps ([`Game::pose`]) with the mouse's turn applied at every frame ([`Game::look`]).
//!
//! The numbers a player feels are in [`tuning`]. The walk, the run and the view are in [`player`],
//! the bars in [`bars`], the weapons, the swing and the damage in [`combat`], the monsters in
//! [`monsters`], the items, the pack, what is worn and the item cue in [`items`], the stranger's
//! conversation in [`dialogue`], the hints and the prompts in [`story`], and every string the game
//! shows in [`texts`].
//!
//! **One step** of [`Game::update`] goes in this order: while the player wakes
//! ([`Game::wake_up`]) the view only rises, and no key is heard; while the hit-stop lasts it only
//! counts down; in every other step the red flash, the waystone's touch and the fade of a respawn run out
//! (they are what the screen shows, not the world), and then: while an item cue lasts the step
//! only counts the cue down (the action key can end it); when the action key is pressed at an item
//! lying within reach the cue begins and nothing else of the step runs; while a conversation lasts
//! the step only types its line and eases the view onto the stranger's face (the action key shows
//! the rest of a line and goes on), and one begins, as a cue does, when the action key is pressed
//! at the stranger; while the player is dying
//! only the fall and the fade go on; otherwise the action key touches a waystone, R eats a herb,
//! the attack key starts a swing (pressed, or still down as the return of the last one ends), the
//! player walks (the monsters' circles are in the way, the load of what is worn decides whether a
//! run is allowed, the swing bar refills or a run drains it),
//! the swing goes on (the attack key still down once its startup is over holds the weapon drawn
//! back, and the key up lets it strike) and hurts what its active part touches from the weapon's
//! impact time on (a monster it reaches takes the blow, which marks it for the flash and the jolt
//! of its picture), the monsters act, and a strike that lands lowers the health, less what the
//! worn pieces stop. Once the guardian is gone the gate's slab sinks, in the steps in which the
//! player is up and the world runs, and the gate is open when it is down. Stepping into the open
//! doorway begins the ending: from then on no key is heard and no monster acts, the view fades to
//! black, and the game is over. At 0 health the player dies
//! ([`tuning::DYING_TIME`] seconds of a falling, fading view), then stands again at the last
//! waystone touched, with full health and a full bar, the monsters that live whole and asleep and
//! the dead ones still dead, and the pack, what is worn and the items taken as they were.
//!
//! **What the window draws from the game** (part of the interface, no type of the graphics
//! library): [`Game::pose`] (with the dip of a hurt, the fall of a death
//! and the rise of the waking in it),
//! [`Game::monsters`] and [`Game::swing_view`] (each with a `progress(alpha)` that gives the time
//! between the last two steps, as `pose` does; a monster's view also gives the `flash(alpha)` and
//! the `jolt_progress(alpha)` of the blow it took), [`Game::items_in_world`] and [`Game::item_cue`]
//! (the cue's `progress(alpha)` goes on between the steps while the rest stands still),
//! [`Game::health_fraction`] and [`Game::swing_fraction`] for the orb and the bar,
//! [`Game::stranger`] and [`Game::conversation`] for the stranger's look and what he says,
//! [`Game::scene_light`] for the dim of the scene while he talks, [`Game::prompt`] and
//! [`Game::hint`] for what the player is told,
//! [`Game::hurt_flash`], [`Game::touch_flash`] and [`Game::fade`] for the red flash, the waystone's
//! touch and the black of the screen, [`Game::gate_sunk`] for the gate's slab, [`Game::is_ending`]
//! and [`Game::ending_shows`] for the closing screen, and the [`Event`]s that [`Game::update`] returns, for the
//! sounds and the flashes.

pub mod bars;
pub mod combat;
pub mod dialogue;
pub mod items;
pub mod monsters;
pub mod player;
pub mod story;
pub mod texts;
pub mod tuning;

use glam::{Vec2, Vec3};

use self::combat::{
    Swing, SwingPhase, TIME_SLACK, Weapon, blow_strength, damage_to_monster, damage_to_player,
    in_sweep, makes_flinch, within_arc,
};
use self::dialogue::{Dialogue, DialogueView, STRANGER_LATER, STRANGER_LINES};
use self::items::{Cue, CueView, LevelItem, Loadout, Slot, WearError};
use self::monsters::{Monster, MonsterPhase, Surroundings};
use self::player::{Ground, Player};
use self::story::{Hint, Prompt, Story};
use self::tuning::{
    ACT_HALF_ARC_DEGREES, ACT_REACH, DEATH_EYE_DROP, DEATH_FALL_TIME, DYING_TIME, ENDING_FADE_TIME,
    FADE_IN_TIME, GATE_OPEN_TIME, HEALTH_MAX, HIT_FLASH_TIME, HIT_JOLT_TIME, HIT_STOP,
    HURT_FLASH_TIME, HURT_KICK_DEGREES, HURT_KICK_TIME, MOUSE_DEGREES_PER_COUNT, NO_WEAPON_REFILL,
    PITCH_LIMIT, READY_REFILL_SHARE, STEP, TALK_AIM_DROP, TALK_EASE_TIME, TALK_LIGHT,
    TOUCH_FLASH_TIME, WAKE_EYE_DROP, WAKE_PITCH_DEGREES, WAKE_TIME,
};
use crate::art::stranger;
use crate::art::trig::{forward_of, yaw_of};
use crate::input::{Action, Actions};
use crate::world::World;
use crate::world::colliders::{Circle, GateState};
use crate::world::markers::{ItemKind, ItemSpawn, MonsterKind, Placement};
use crate::world::props::PropKind;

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

/// How far from the stranger the start named `stranger` stands, in metres.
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
                // Beside his fire, turned to him.
                let him = markers.stranger.position;
                let at = Vec2::new(him.x, him.z) + markers.visit * STRANGER_DISTANCE;
                Placement {
                    position: world.terrain.ground(at.x, at.y),
                    yaw: yaw_of(-markers.visit),
                }
            }
        }
    }

    /// What the player has taken and wears at this start, for checking (`docs/design/gameplay.md`,
    /// Moving): `ravine` and `stranger` have nothing; `forest` has the hatchet and the cap worn and
    /// two herbs; `gate` has the maul, the cap, the coat and the boots worn, the hatchet in the pack
    /// and three herbs. `weapon`, from `--weapon`, is taken too and worn in place of the start's own
    /// weapon, which stays in the pack. A thing the loadout holds does not lie in the world as well.
    pub fn loadout(self, weapon: Option<Weapon>) -> Loadout {
        use ItemKind::{GraveMaul, HealingHerb, HideCap, PaddedCoat, RustedHatchet, WrappedBoots};
        let loadout = match self {
            Start::Ravine | Start::Stranger => Loadout::default(),
            Start::Forest => Loadout::new(&[HealingHerb, HealingHerb], &[RustedHatchet, HideCap]),
            Start::Gate => Loadout::new(
                &[RustedHatchet, HealingHerb, HealingHerb, HealingHerb],
                &[GraveMaul, HideCap, PaddedCoat, WrappedBoots],
            ),
        };
        loadout.with_weapon(weapon)
    }
}

/// How the mouse turns the view: counts of movement to radians of `(yaw, pitch)`. A count to the
/// right (`dx` positive, as the window library reports it) turns right, and a count down (`dy`
/// positive) looks down: the mouse is not inverted, so moving it up looks up.
pub fn mouse_look(dx: f32, dy: f32) -> (f32, f32) {
    let radians = MOUSE_DEGREES_PER_COUNT.to_radians();
    (dx * radians, -dy * radians)
}

/// What happened in a step, for the window to turn into sounds and flashes. A monster is named by
/// its index in [`Game::monsters`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// The player's swing began, at the press of the attack button: the strike comes when the
    /// button is up and the startup is over.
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
    /// The action key took an item lying within reach: its cue begins.
    ItemCueStarted { item: ItemKind },
    /// An item went into the pack, when its cue ran out or the action key ended it.
    ItemTaken { item: ItemKind },
    /// A herb was eaten: it healed and is used up.
    HerbEaten,
    /// The action key at the stranger began a conversation: the world stands still.
    ConversationStarted,
    /// The press on his last line ended the conversation: the world goes on.
    ConversationEnded,
    /// The player has woken and stands: the keys are heard from now on.
    Woke,
    /// The guardian is gone: the gate's slab begins to sink.
    GateOpening,
    /// The player stepped into the open doorway: the view fades and the game is over.
    EndingStarted,
}

/// What the action key acts on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    /// Waystone `index` of the level's two.
    Waystone(usize),
    /// Item `index` of the level's items, which lies in the world.
    Item(usize),
    /// The stranger.
    Stranger,
}

/// A conversation in progress.
#[derive(Clone, Copy, Debug)]
struct Talk {
    dialogue: Dialogue,
    /// The yaw and the pitch the player looked with as it began, which the view eases from.
    from: (f32, f32),
    /// Seconds since it began.
    elapsed: f32,
}

/// Whether the player lives, and if it is waking or dying for how long.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Life {
    /// Waking on the ground, this many seconds in.
    Waking(f32),
    Alive,
    /// Dying, this many seconds in.
    Dying(f32),
    /// Through the gate, this many seconds into the fade; it stays, and the game is over.
    Ending(f32),
}

/// A monster as the window draws it: the numbers are enough to pose its rig (a curve of the phase
/// and the time into it) and to put its glow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MonsterView {
    pub kind: MonsterKind,
    /// Where it stands on the ground as of the last step, in metres.
    pub position: Vec3,
    /// Where it faces (0 north, clockwise) as of the last step, in radians.
    pub yaw: f32,
    /// The same two as of the step before: a walker is drawn between them
    /// ([`MonsterView::position_at`], [`MonsterView::yaw_at`]).
    pub previous_position: Vec3,
    pub previous_yaw: f32,
    /// The metres it has walked and how much it walks, from 0 (standing) to 1, as of the last
    /// step and as of the one before.
    pub stride: f32,
    pub previous_stride: f32,
    pub gait: f32,
    pub previous_gait: f32,
    /// Whether its attack in progress, or its last, is a sweep.
    pub sweep: bool,
    pub phase: MonsterPhase,
    /// Seconds into the phase, as of the last step.
    pub elapsed: f32,
    /// How long the phase lasts, in seconds: 0 for a phase that goes on until something happens
    /// (`Sleeping`, `Alert`, `Returning`, `Gone`).
    pub length: f32,
    /// Its health as a share of its most, from 0 to 1. The window does not draw it; the tests of
    /// the damage rules read it, as the only way to see a monster's health.
    pub health_fraction: f32,
    /// Seconds since the monster took its last blow, as of the last step; infinite when it has
    /// taken none. The blow's own step counts as one.
    pub since_blow: f32,
    /// How strong that blow was, from 0 to 1; 0 when the monster has taken none.
    pub blow_strength: f32,
    /// Whether no step moves the monster: the game stands still, in a hit-stop or in an item cue,
    /// or the monsters do not act (a conversation, the waking and the player's death).
    /// What takes an `alpha` then ignores it.
    pub frozen: bool,
}

impl MonsterView {
    /// How far into its phase the monster is `alpha` of the way from the step before the last to
    /// the last, from 0 to 1 (0 for a phase with no length). Draw with the same `alpha` as
    /// [`Game::pose`]; while the monster is frozen (see [`MonsterView::frozen`]) the `alpha` does
    /// not count.
    pub fn progress(&self, alpha: f32) -> f32 {
        progress(self.elapsed, self.length, view_alpha(alpha, self.frozen))
    }

    /// Where it stands `alpha` of the way from the step before the last to the last, as
    /// [`MonsterView::progress`] counts `alpha`.
    pub fn position_at(&self, alpha: f32) -> Vec3 {
        self.previous_position
            .lerp(self.position, view_alpha(alpha, self.frozen))
    }

    /// Where it faces at the same moment, the short way round.
    pub fn yaw_at(&self, alpha: f32) -> f32 {
        let turned = player::wrap(self.yaw - self.previous_yaw);
        player::wrap(self.previous_yaw + turned * view_alpha(alpha, self.frozen))
    }

    /// The metres it has walked at the same moment.
    pub fn stride_at(&self, alpha: f32) -> f32 {
        let alpha = view_alpha(alpha, self.frozen);
        self.previous_stride + (self.stride - self.previous_stride) * alpha
    }

    /// How much it walks at the same moment, from 0 to 1.
    pub fn gait_at(&self, alpha: f32) -> f32 {
        let alpha = view_alpha(alpha, self.frozen);
        self.previous_gait + (self.gait - self.previous_gait) * alpha
    }

    /// Seconds since the monster's last blow `alpha` of the way from the step before the last to
    /// the last (0 at the blow, never less), as [`MonsterView::progress`] counts `alpha`.
    fn blow_age(&self, alpha: f32) -> f32 {
        let behind = (1.0 - view_alpha(alpha, self.frozen)) * STEP;
        (self.since_blow - behind).max(0.0)
    }

    /// How strongly the monster flashes, from 0 to 1: the blow's strength at the blow, falling in
    /// a line to 0 after [`HIT_FLASH_TIME`]. 0 for a monster that took no blow.
    pub fn flash(&self, alpha: f32) -> f32 {
        self.blow_strength * (1.0 - self.blow_age(alpha) / HIT_FLASH_TIME).clamp(0.0, 1.0)
    }

    /// How far through its jolt the monster is, from 0 at the blow to 1 after [`HIT_JOLT_TIME`],
    /// when it has settled. The jolt's size is the blow's [`MonsterView::blow_strength`]; a monster
    /// that took no blow has none, whatever this gives.
    pub fn jolt_progress(&self, alpha: f32) -> f32 {
        (self.blow_age(alpha) / HIT_JOLT_TIME).clamp(0.0, 1.0)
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
    /// How long the phase lasts, in seconds: 0 when idle and while the weapon is held, which
    /// lasts until the button comes up.
    pub length: f32,
    /// The power the swing's active part started with (0 until it has started). The window does
    /// not draw it; the tests of the damage rules read it, as the only way to see it.
    pub power: f32,
    /// Whether the game stands still, in a hit-stop or in an item cue: `progress` then ignores its
    /// `alpha`.
    pub frozen: bool,
}

impl SwingView {
    /// How far into its phase the swing is `alpha` of the way from the step before the last to
    /// the last, from 0 to 1 (0 when idle and while the weapon is held, phases with no length).
    /// Draw with the same `alpha` as [`Game::pose`]; while the game is frozen (a hit-stop, an
    /// item cue) the `alpha` does not count.
    pub fn progress(&self, alpha: f32) -> f32 {
        progress(self.elapsed, self.length, view_alpha(alpha, self.frozen))
    }
}

/// The stranger as the window draws him.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StrangerView {
    /// The ground at the middle of the rock he sits on, in metres, and the way the rock faces (0
    /// north, clockwise), in radians.
    pub position: Vec3,
    pub yaw: f32,
    /// The foot of his fire, which he looks into.
    pub fire: Vec3,
    /// The player's eye, which he turns to in a conversation, and how far he has turned to it, from
    /// 0 (he looks into his fire) to 1.
    pub visitor: Vec3,
    pub heed: f32,
}

impl StrangerView {
    /// Where his eyes are as he looks straight ahead.
    pub fn eyes(&self) -> Vec3 {
        eyes_of(self.position, self.yaw)
    }
}

/// Where the eyes of the stranger are who sits at `position` and faces `yaw`.
fn eyes_of(position: Vec3, yaw: f32) -> Vec3 {
    let ahead = forward_of(yaw) * stranger::EYES_AHEAD;
    position + Vec3::new(ahead.x, stranger::EYES_HEIGHT, ahead.y)
}

/// The one place that maps the window's `alpha` (how far the frame is from the step before the
/// last to the last, from 0 to 1) to the one the views are drawn at. While the game is frozen, by a
/// hit-stop or by an item cue, no step moves it, yet the window's `alpha` goes on running from 0 to
/// 1 over each step it counts, so the views would swing back and forth: they are drawn at 1, the
/// state of the last step, for as long as the freeze lasts. The monsters' views are frozen as well
/// while the monsters do not act, which is also a time when no step moves them. [`Game::pose`],
/// [`SwingView::progress`], [`MonsterView::progress`] and the age of a monster's blow
/// ([`MonsterView::flash`] and [`MonsterView::jolt_progress`]) all go through this.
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

/// The game as it stands: the player, what is taken and worn, the items lying in the world and the
/// monsters. It changes only in [`Game::update`] (and by the mouse in [`Game::look`], by
/// [`Game::wear`], [`Game::take_off`] and [`Game::pack_opened`], and by [`Game::wake_up`] before it
/// begins), so a window that does not step it, in a pause or without
/// the focus, stands the game still.
#[derive(Clone, Debug)]
pub struct Game {
    player: Player,
    /// The player's health, from 0 to [`HEALTH_MAX`].
    health: f32,
    /// Whether the gate's slab is in the doorway: shut until the guardian is gone and the slab has
    /// sunk. It outlives a death.
    gate: GateState,
    /// How long the slab has been sinking, in seconds, at the step before the last and at the
    /// last.
    sinking: [f32; 2],
    /// What the player has taken and wears: the weapon in hand, the load that decides the run and
    /// what the worn pieces stop of a strike come from it. It outlives a death.
    loadout: Loadout,
    swing: Swing,
    /// The level's items in the order of `markers.items`, each with whether it still lies in the
    /// world. An item taken stays taken, a death included.
    items: Vec<LevelItem>,
    /// The item cue in progress: the world stands still while it lasts.
    cue: Option<Cue>,
    /// The monsters of the level, in the order of `markers.monsters`.
    monsters: Vec<Monster>,
    /// Where the stranger sits, and the foot of his fire.
    stranger: Placement,
    fire: Vec3,
    /// The conversation in progress: the world stands still while it lasts.
    talk: Option<Talk>,
    /// Whether he has said his lines, and the hints.
    story: Story,
    /// What the action key would act on, as of the last step in which the player was free.
    target: Option<Target>,
    /// How far the scene has given way to the conversation, from 0 to 1, at the step before the
    /// last and at the last: it rises as one begins and falls once it is over, with the world
    /// going on. The dim of the scene and the turn of the stranger's head follow it.
    heed: [f32; 2],
    /// Where the player stands after dying: the wake-up, or the waystone of the start (`forest`,
    /// `gate`) or last touched.
    respawn: Placement,
    life: Life,
    /// How long the game is still frozen by a landed hit, in seconds.
    hit_stop: f32,
    /// Whether the last step was a frozen one, a hit-stop's or an item cue's: the views are drawn
    /// at the state of the step before it (see [`view_alpha`]). It stays until the next step that
    /// runs.
    frozen: bool,
    /// Seconds since the player was hurt, since a waystone was touched and since the player
    /// stood up again; infinite when it has not happened. They are what the screen shows, so they
    /// run in every step but a hit-stop's, the steps of an item cue included.
    since_hurt: f32,
    since_touch: f32,
    since_respawn: f32,
    /// Whether the monsters act: false while a conversation goes on, so that their views stand
    /// still as the player's eases (an item cue freezes every view instead).
    monsters_act: bool,
}

impl Game {
    /// A new game of `world` at `start`, with full health and a full swing bar, `loadout` taken
    /// and worn (the weapon of its weapon slot in hand) and every monster asleep. After dying the
    /// player wakes at the wake-up point, or at the waystone of the start for `forest` and `gate`
    /// (starting there counts as having touched it), until another waystone is touched.
    pub fn new(world: &World, start: Start, loadout: Loadout) -> Game {
        let respawn = match start {
            Start::Ravine | Start::Stranger => world.markers.start,
            Start::Forest => world.markers.waystones[0].respawn,
            Start::Gate => world.markers.waystones[1].respawn,
        };
        Game::placed(world, start.placement(world), respawn, loadout)
    }

    /// A new game with the player at `placement` and waking at `respawn` after dying, for the
    /// pictures that stand the player where a view wants it (`src/script.rs`). A thing that
    /// `loadout` holds does not lie in the world, so it cannot be taken a second time.
    pub fn placed(
        world: &World,
        placement: Placement,
        respawn: Placement,
        loadout: Loadout,
    ) -> Game {
        let gate = GateState::Shut;
        let ground = Ground::of(world, gate);
        let story = Story::new(&loadout);
        let at = Vec2::new(placement.position.x, placement.position.z);
        let items = world
            .markers
            .items
            .iter()
            .map(|&spawn| LevelItem {
                spawn,
                lies: !loadout.pack().holds_thing(spawn.kind),
            })
            .collect();
        Game {
            player: Player::new(&ground, at, placement.yaw),
            health: HEALTH_MAX,
            gate,
            sinking: [0.0; 2],
            loadout,
            swing: Swing::idle(),
            items,
            cue: None,
            monsters: world.markers.monsters.iter().map(Monster::new).collect(),
            stranger: world.markers.stranger,
            fire: world
                .props
                .iter()
                .find(|prop| prop.kind == PropKind::Campfire)
                .map_or(world.markers.stranger.position, |fire| fire.position),
            talk: None,
            story,
            target: None,
            heed: [0.0; 2],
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

    /// Lays the player down where it stands, to wake over the next [`WAKE_TIME`] seconds: the view
    /// fades in from black as it rises from the ground, and nothing is heard until it is up. The
    /// window calls it on a game that begins at the wake-up; a death does not come back through it.
    pub fn wake_up(&mut self) {
        self.life = Life::Waking(0.0);
    }

    /// Goes on by one fixed step of [`tuning::STEP`] seconds with the keys of `input`, and gives
    /// what happened in it. A step frozen by the hit-stop does nothing but count it down and gives
    /// no event. A step of an item cue stands the whole world still too: it counts the cue down,
    /// and only the action key is heard (it sends the item on its way once the cue is old enough);
    /// the flashes and the fade, which are the screen's, run out in it as in any other step. A
    /// conversation stands the world still in the same way, but for the view, which eases onto the
    /// stranger's face, and only the action key is heard in it. The keys pressed in a frozen step,
    /// or while the player wakes or dies, are dropped (a press is heard once, in the step it
    /// arrives).
    pub fn update(&mut self, world: &World, input: &Input) -> Vec<Event> {
        let events = self.step(world, input);
        self.target = if self.is_held() {
            None
        } else {
            self.act_target(world)
        };
        events
    }

    fn step(&mut self, world: &World, input: &Input) -> Vec<Event> {
        let mut events = Vec::new();
        if let Life::Waking(elapsed) = self.life {
            self.wake_a_step(elapsed, &mut events);
            return events;
        }
        if self.hit_stop > TIME_SLACK {
            self.hit_stop -= STEP;
            self.stand_still();
            return events;
        }
        self.since_hurt += STEP;
        self.since_touch += STEP;
        self.since_respawn += STEP;
        let heed = if self.talk.is_some() { 1.0 } else { 0.0 };
        let most = STEP / TALK_EASE_TIME;
        self.heed = [
            self.heed[1],
            self.heed[1] + (heed - self.heed[1]).clamp(-most, most),
        ];
        self.sinking[0] = self.sinking[1];
        if let Some(cue) = self.cue {
            self.cue_a_step(cue, input, &mut events);
            return events;
        }
        if let Some(talk) = self.talk {
            self.talk_a_step(talk, input, &mut events);
            return events;
        }
        let target = if input.pressed.contains(Action::Act) && !self.is_dying() {
            self.act_target(world)
        } else {
            None
        };
        if let Some(Target::Item(index)) = target {
            self.start_cue(index, &mut events);
            return events;
        }
        if target == Some(Target::Stranger) {
            self.start_talk(&mut events);
            return events;
        }
        self.hit_stop = 0.0;
        self.frozen = false;
        if let Life::Ending(elapsed) = self.life {
            self.player.hold_pose();
            let next = elapsed + STEP;
            // The last step lands on the full time, so that the picture is all black.
            let done = next >= ENDING_FADE_TIME - TIME_SLACK;
            self.life = Life::Ending(if done { ENDING_FADE_TIME } else { next });
            return events;
        }
        if let Life::Dying(elapsed) = self.life {
            self.die_a_step(world, elapsed, &mut events);
            return events;
        }
        let moves = [
            Action::Forward,
            Action::Back,
            Action::StrafeLeft,
            Action::StrafeRight,
        ];
        if moves.into_iter().any(|key| input.held.contains(key)) {
            self.story.heed(Hint::Walk);
        }
        self.story.step();

        if let Some(Target::Waystone(index)) = target {
            self.touch_waystone(world, index, &mut events);
        }
        if input.pressed.contains(Action::Eat) {
            self.eat_a_herb(&mut events);
        }
        // A button pressed during the swing and still down as the return ends readies the next
        // swing in that step, just as a press in it would: the return is cut a step short.
        let chained = input.held.contains(Action::Attack) && self.swing.return_ends_in_a_step();
        if chained {
            self.swing = Swing::idle();
        }
        if (input.pressed.contains(Action::Attack) || chained)
            && let Some(weapon) = self.weapon()
            && self.swing.start(weapon)
        {
            events.push(Event::SwingStarted);
        }

        let ground = Ground::of(world, self.gate);
        let circles: Vec<Circle> = self.monsters.iter().filter_map(Monster::circle).collect();
        let refill = self.refill_rate();
        self.player.set_refill_rate(refill);
        let load = self.loadout.worn().load();
        self.player.step(&ground, &circles, input, load);

        if self.gate == GateState::Open && world.markers.gate.trigger.contains(self.aim().0) {
            self.life = Life::Ending(0.0);
            self.swing = Swing::idle();
            events.push(Event::EndingStarted);
            return events;
        }

        let attack_down = input.held.contains(Action::Attack);
        self.swing.advance(attack_down, self.player.swing_mut());
        if self.swing.phase() == SwingPhase::Active {
            self.story.heed(Hint::Strike);
        }
        if self.swing.is_hurting() {
            self.sweep(&mut events);
        }
        self.monsters_act_a_step(world, &mut events);
        self.gate_a_step(&mut events);
        if self.health <= 0.0 {
            self.health = 0.0;
            self.life = Life::Dying(0.0);
            self.swing = Swing::idle();
            events.push(Event::PlayerDied);
        }
        events
    }

    /// Once the guardian is gone, the slab sinks for [`GATE_OPEN_TIME`] and the gate is then open.
    fn gate_a_step(&mut self, events: &mut Vec<Event>) {
        let gone = self.monsters.iter().any(|monster| {
            monster.kind() == MonsterKind::HollowWarden && monster.phase() == MonsterPhase::Gone
        });
        if !gone || self.gate == GateState::Open {
            return;
        }
        if self.sinking[1] == 0.0 {
            events.push(Event::GateOpening);
        }
        self.sinking[1] += STEP;
        if self.sinking[1] >= GATE_OPEN_TIME - TIME_SLACK {
            self.sinking[1] = GATE_OPEN_TIME;
            self.gate = GateState::Open;
        }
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
            monster.mark_blow(blow_strength(power, blow.glancing));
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
    fn monsters_act_a_step(&mut self, world: &World, events: &mut Vec<Event>) {
        let (here, _) = self.aim();
        let ground = Ground::of(world, self.gate);
        for index in 0..self.monsters.len() {
            let others: Vec<Circle> = self
                .monsters
                .iter()
                .enumerate()
                .filter(|&(other, _)| other != index)
                .filter_map(|(_, monster)| monster.circle())
                .collect();
            let around = Surroundings {
                ground,
                others: &others,
            };
            let cues = self.monsters[index].advance(&around, here, self.monsters_act);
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
                let damage = damage_to_player(damage, kind, &self.loadout.worn().defence());
                self.health -= damage;
                self.since_hurt = 0.0;
                events.push(Event::PlayerHurt { damage });
            }
        }
    }

    /// One step of the player's waking, which ends with the player standing and told how to walk.
    fn wake_a_step(&mut self, elapsed: f32, events: &mut Vec<Event>) {
        let elapsed = elapsed + STEP;
        if elapsed < WAKE_TIME - TIME_SLACK {
            self.life = Life::Waking(elapsed);
            return;
        }
        self.life = Life::Alive;
        self.story.give(Hint::Walk);
        events.push(Event::Woke);
    }

    /// One step of the player's dying: the view falls and fades while the player stands still,
    /// and when the time is up the player stands again.
    fn die_a_step(&mut self, world: &World, elapsed: f32, events: &mut Vec<Event>) {
        let ground = Ground::of(world, self.gate);
        self.player.set_refill_rate(NO_WEAPON_REFILL);
        let load = self.loadout.worn().load();
        self.player.step(&ground, &[], &Input::default(), load);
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

    /// What the action key acts on: the nearest of the waystones, of the items lying in the world
    /// and of the stranger (his head, which leans out from his rock) that is within [`ACT_REACH`] and within [`ACT_HALF_ARC_DEGREES`] to each side of where
    /// the player looks, on the ground plan. Nothing when there is none.
    fn act_target(&self, world: &World) -> Option<Target> {
        let (here, yaw) = self.aim();
        let plan = |at: Vec3| Vec2::new(at.x, at.z);
        let waystones = world
            .markers
            .waystones
            .iter()
            .enumerate()
            .map(|(index, stone)| (Target::Waystone(index), plan(stone.statue)));
        let items = self
            .items
            .iter()
            .enumerate()
            .filter(|(_, item)| item.lies)
            .map(|(index, item)| (Target::Item(index), plan(item.spawn.position)));
        let eyes = eyes_of(self.stranger.position, self.stranger.yaw);
        waystones
            .chain(items)
            .chain([(Target::Stranger, plan(eyes))])
            .filter(|&(_, there)| {
                here.distance(there) <= ACT_REACH
                    && within_arc(here, yaw, there, ACT_HALF_ARC_DEGREES)
            })
            .min_by(|a, b| here.distance(a.1).total_cmp(&here.distance(b.1)))
            .map(|(target, _)| target)
    }

    /// The action key at waystone `index` heals fully and sets the respawn point there.
    fn touch_waystone(&mut self, world: &World, index: usize, events: &mut Vec<Event>) {
        self.health = HEALTH_MAX;
        self.respawn = world.markers.waystones[index].respawn;
        self.since_touch = 0.0;
        events.push(Event::WaystoneTouched { index });
    }

    /// The action key at item `index` begins its cue: the item no longer lies in the world, and the
    /// world stands still from this step on.
    fn start_cue(&mut self, index: usize, events: &mut Vec<Event>) {
        self.items[index].lies = false;
        self.cue = Some(Cue::new(index));
        self.stand_still();
        events.push(Event::ItemCueStarted {
            item: self.items[index].spawn.kind,
        });
    }

    /// One step of an item cue: the world stands still, the cue's time goes on, and the item goes
    /// into the pack when the item has flown into the player, which it starts to do when the held
    /// time is up or the action key, going down in this step, cuts it short.
    fn cue_a_step(&mut self, mut cue: Cue, input: &Input, events: &mut Vec<Event>) {
        self.stand_still();
        if cue.step(input.pressed.contains(Action::Act)) {
            let item = self.items[cue.item].spawn.kind;
            self.cue = None;
            self.loadout.take(item);
            self.story.give(Hint::Pack);
            events.push(Event::ItemTaken { item });
        } else {
            self.cue = Some(cue);
        }
    }

    /// The action key at the stranger begins a conversation: his lines the first time and his last
    /// word after that. The weapon comes down (a swing in progress ends), and the world stands still
    /// from this step on.
    fn start_talk(&mut self, events: &mut Vec<Event>) {
        self.player.hold_pose();
        let look = self.player.pose(1.0);
        self.talk = Some(Talk {
            dialogue: if self.story.talked {
                Dialogue::new(&STRANGER_LATER)
            } else {
                Dialogue::new(&STRANGER_LINES)
            },
            from: (look.yaw, look.pitch),
            elapsed: 0.0,
        });
        self.frozen = false;
        self.swing = Swing::idle();
        self.set_monsters_act(false);
        events.push(Event::ConversationStarted);
    }

    /// One step of a conversation: the view goes on easing onto the stranger's face, the line goes
    /// on typing, and the action key, going down in this step, shows the rest of it or goes on. The
    /// press on the last line ends it, and the world goes on from the next step.
    fn talk_a_step(&mut self, mut talk: Talk, input: &Input, events: &mut Vec<Event>) {
        talk.elapsed += STEP;
        // No monster steps, so the walkers are drawn still, also in the frames after the last
        // line and before the next step.
        self.monsters.iter_mut().for_each(Monster::hold);
        let eye = self.player.pose(1.0).eye;
        let to = eyes_of(self.stranger.position, self.stranger.yaw) - Vec3::Y * TALK_AIM_DROP - eye;
        let plan = Vec2::new(to.x, to.z);
        let share = smooth(talk.elapsed / TALK_EASE_TIME);
        let (yaw, pitch) = talk.from;
        self.player.turn_to(
            yaw + player::wrap(yaw_of(plan) - yaw) * share,
            pitch + (to.y.atan2(plan.length()) - pitch) * share,
        );
        if talk.dialogue.step(input.pressed.contains(Action::Act)) {
            self.talk = None;
            self.story.talked = true;
            self.set_monsters_act(true);
            events.push(Event::ConversationEnded);
        } else {
            self.talk = Some(talk);
        }
    }

    /// What a hit-stop and an item cue do to the views in each of their steps: the player's view
    /// stays as it was at the last step, and the views of the swing and the monsters are drawn at
    /// the state of the last step whatever the window's `alpha` (see [`view_alpha`]).
    fn stand_still(&mut self) {
        self.frozen = true;
        self.player.hold_pose();
    }

    /// R eats a herb of the pack when the health is under its most.
    fn eat_a_herb(&mut self, events: &mut Vec<Event>) {
        if let Some(health) = self.loadout.eat(self.health) {
            self.health = health;
            events.push(Event::HerbEaten);
        }
    }

    /// How fast the swing bar refills, in bar a second: the weapon in hand sets it, and from the
    /// press to the start of the active part, while the weapon is readied, the bar refills at
    /// [`READY_REFILL_SHARE`] of it.
    fn refill_rate(&self) -> f32 {
        let Some(weapon) = self.weapon() else {
            return NO_WEAPON_REFILL;
        };
        let rate = weapon.stats().refill;
        if self.swing.is_readying() {
            rate * READY_REFILL_SHARE
        } else {
            rate
        }
    }

    /// The weapon in hand changed: the swing in progress ends. The bar refills at the new weapon's
    /// rate from the next step, which sets the swing's rules from the weapon in hand.
    fn weapon_changed(&mut self) {
        self.swing = Swing::idle();
    }

    /// Turns the view by `yaw` (to the right when positive) and `pitch` (up when positive), in
    /// radians, applied at once: the window calls it at every frame with the mouse's turn since
    /// the last, from [`mouse_look`].
    ///
    /// The mouse is not heard while something else has the keys ([`Game::is_held`]): the view
    /// falls as it is in a death, and stays on the item of a cue and on the stranger's face.
    pub fn look(&mut self, yaw: f32, pitch: f32) {
        if self.is_held() {
            return;
        }
        self.player.look(yaw, pitch);
    }

    /// The view `alpha` of the way, from 0 to 1, between the last two steps: the player's, with
    /// the dip of a hurt (the pitch falls by [`tuning::HURT_KICK_DEGREES`] and eases back over
    /// [`tuning::HURT_KICK_TIME`]), the fall of a death (the eye drops by
    /// [`tuning::DEATH_EYE_DROP`]) and the rise of the waking in it. A hit-stop and an item cue
    /// hold the view where it was (the `alpha` does not count), but the dip of a hurt runs out through a cue, a step at a time.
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
        match self.life {
            Life::Alive | Life::Ending(_) => {}
            Life::Dying(elapsed) => {
                let fallen = smooth((elapsed - behind).max(0.0) / DEATH_FALL_TIME);
                pose.eye.y -= DEATH_EYE_DROP * fallen;
            }
            Life::Waking(elapsed) => {
                let left = 1.0 - smooth((elapsed - behind).max(0.0) / WAKE_TIME);
                pose.eye.y -= WAKE_EYE_DROP * left;
                pose.pitch += WAKE_PITCH_DEGREES.to_radians() * left;
            }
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

    /// The weapon in hand: the one the weapon slot's item gives.
    pub fn weapon(&self) -> Option<Weapon> {
        self.loadout.worn().weapon()
    }

    /// What the player has taken and wears: what the equipment screen shows and changes.
    pub fn loadout(&self) -> &Loadout {
        &self.loadout
    }

    /// The weapon and its swing, for the view-model.
    pub fn swing_view(&self) -> SwingView {
        SwingView {
            weapon: self.weapon(),
            phase: self.swing.phase(),
            elapsed: self.swing.elapsed(),
            length: self.swing.length(),
            power: self.swing.power(),
            frozen: self.frozen,
        }
    }

    /// Every monster of the level, in the order that [`Event`]s name them. The
    /// dead that are gone (phase `Gone`) are in the list, so the indexes hold: draw none of those.
    /// The views are frozen whenever no step moves the monsters: in a freeze of the game, while the
    /// monsters do not act and while the player wakes or dies (no monster steps then).
    pub fn monsters(&self) -> Vec<MonsterView> {
        let frozen = self.frozen || !self.monsters_act || self.life != Life::Alive;
        self.monsters
            .iter()
            .map(|monster| MonsterView {
                kind: monster.kind(),
                position: monster.position(),
                yaw: monster.yaw(),
                previous_position: monster.stand_before().position,
                previous_yaw: monster.stand_before().yaw,
                stride: monster.stand().stride,
                previous_stride: monster.stand_before().stride,
                gait: monster.stand().gait,
                previous_gait: monster.stand_before().gait,
                sweep: monster.sweeps(),
                phase: monster.phase(),
                elapsed: monster.elapsed(),
                length: monster.length(),
                health_fraction: monster.health() / monster.stats().health,
                since_blow: monster.since_blow(),
                blow_strength: monster.blow_strength(),
                frozen,
            })
            .collect()
    }

    /// The stranger on his rock `alpha` of the way between the last two steps (as [`Game::pose`]):
    /// in a conversation he turns his head from his fire to the player, and back after it.
    pub fn stranger(&self, alpha: f32) -> StrangerView {
        StrangerView {
            position: self.stranger.position,
            yaw: self.stranger.yaw,
            fire: self.fire,
            visitor: self.player.pose(view_alpha(alpha, self.frozen)).eye,
            heed: self.heed(alpha),
        }
    }

    /// What the stranger is saying, while a conversation lasts.
    pub fn conversation(&self) -> Option<DialogueView> {
        self.talk.map(|talk| talk.dialogue.view())
    }

    /// How bright the scene is `alpha` of the way between the last two steps, from 1 down to
    /// [`TALK_LIGHT`] while the stranger talks.
    pub fn scene_light(&self, alpha: f32) -> f32 {
        1.0 + (TALK_LIGHT - 1.0) * self.heed(alpha)
    }

    /// How far the scene has given way to a conversation, eased, from 0 to 1.
    fn heed(&self, alpha: f32) -> f32 {
        let [before, now] = self.heed;
        smooth(before + (now - before) * view_alpha(alpha, self.frozen))
    }

    /// Whether something has the player's keys: an item cue, a conversation, the waking, the
    /// player's death or the ending. The mouse does not turn the view then, the equipment screen does not open,
    /// and neither a prompt nor a hint shows.
    pub fn is_held(&self) -> bool {
        self.cue.is_some() || self.talk.is_some() || self.life != Life::Alive
    }

    /// What the action key does at the thing before the player, when there is one it acts on.
    pub fn prompt(&self) -> Option<Prompt> {
        self.target.map(|target| match target {
            Target::Waystone(_) => Prompt::Touch,
            Target::Item(_) => Prompt::Take,
            Target::Stranger => Prompt::Talk,
        })
    }

    /// The hint that shows. Its time stands still while something else has the player's keys.
    pub fn hint(&self) -> Option<Hint> {
        self.story.hint().filter(|_| !self.is_held())
    }

    /// The player opened the equipment screen, which is what the pack's hint asks for.
    pub fn pack_opened(&mut self) {
        self.story.heed(Hint::Pack);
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

    /// How black the picture is, from 0 (clear) to 1 (black): falling over the waking
    /// ([`tuning::WAKE_TIME`]), rising over the dying ([`tuning::DYING_TIME`]), then falling over
    /// [`tuning::FADE_IN_TIME`] once the player stands again; rising over the ending
    /// ([`tuning::ENDING_FADE_TIME`]), where it stays.
    pub fn fade(&self) -> f32 {
        match self.life {
            Life::Waking(elapsed) => (1.0 - elapsed / WAKE_TIME).clamp(0.0, 1.0),
            Life::Dying(elapsed) => (elapsed / DYING_TIME).clamp(0.0, 1.0),
            Life::Ending(elapsed) => (elapsed / ENDING_FADE_TIME).clamp(0.0, 1.0),
            Life::Alive => (1.0 - self.since_respawn / FADE_IN_TIME).clamp(0.0, 1.0),
        }
    }

    /// How far down the gate's slab is `alpha` of the way between the last two steps (as
    /// [`Game::pose`]), from 0 (shut) to 1 (in the ground).
    pub fn gate_sunk(&self, alpha: f32) -> f32 {
        let [before, now] = self.sinking;
        smooth((before + (now - before) * view_alpha(alpha, self.frozen)) / GATE_OPEN_TIME)
    }

    /// Whether the player has stepped through the gate: the view fades, and the game is over.
    pub fn is_ending(&self) -> bool {
        matches!(self.life, Life::Ending(_))
    }

    /// Whether the fade of the ending is over, so that the closing screen shows its lines.
    pub fn ending_shows(&self) -> bool {
        matches!(self.life, Life::Ending(elapsed) if elapsed >= ENDING_FADE_TIME)
    }

    /// Whether the player is dying: the view falls and fades, and no key is heard.
    pub fn is_dying(&self) -> bool {
        matches!(self.life, Life::Dying(_))
    }

    /// The items still lying in the world, in the order of the level's items (`markers.items`):
    /// where each lies and how. An item in the item cue or in the pack is not in the list.
    pub fn items_in_world(&self) -> Vec<ItemSpawn> {
        self.items
            .iter()
            .filter(|item| item.lies)
            .map(|item| item.spawn)
            .collect()
    }

    /// The item cue in progress: the item that floats from where it lay into view, turns and flies
    /// into the player, with the time it has lasted. `None` when no cue goes on.
    pub fn item_cue(&self) -> Option<CueView> {
        self.cue.map(|cue| CueView {
            item: self.items[cue.item].spawn,
            elapsed: cue.elapsed,
            stow: cue.stow,
        })
    }

    /// Wears `item` in `slot` (see [`Loadout::wear`]). A change of the weapon ends the swing in
    /// progress.
    pub fn wear(&mut self, slot: Slot, item: ItemKind) -> Result<(), WearError> {
        let before = self.loadout.worn().item(slot);
        self.loadout.wear(slot, item)?;
        if slot == Slot::Weapon && self.loadout.worn().item(slot) != before {
            self.weapon_changed();
            self.story.give(Hint::Strike);
        }
        Ok(())
    }

    /// Takes off what `slot` holds, which stays in the pack, and gives it. Taking off the weapon
    /// ends the swing in progress.
    pub fn take_off(&mut self, slot: Slot) -> Option<ItemKind> {
        let taken = self.loadout.take_off(slot);
        if slot == Slot::Weapon && taken.is_some() {
            self.weapon_changed();
        }
        taken
    }

    /// Sets whether the monsters act: a monster that does not act does not advance at all. A
    /// conversation clears it for as long as it lasts.
    pub fn set_monsters_act(&mut self, acts: bool) {
        self.monsters_act = acts;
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

    use super::combat::Weapon;
    use super::items::Loadout;
    use super::monsters::MonsterPhase;
    use super::player::{Ground, Player};
    use super::{Actions, Event, Game, Input};
    use crate::art::trig::{forward_of, yaw_of};
    use crate::input::Action;
    use crate::world::World;

    /// Strikes the guardian dead, so that its fall and the gate's opening follow.
    pub(crate) fn slay_warden(game: &mut Game) {
        for monster in &mut game.monsters {
            if monster.kind() == crate::world::markers::MonsterKind::HollowWarden {
                monster.take_hit(1.0e6, false);
            }
        }
    }

    /// A loadout with nothing but `weapon`, taken and in hand.
    pub(crate) fn armed(weapon: Weapon) -> Loadout {
        Loadout::default().with_weapon(Some(weapon))
    }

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

    /// The attack button going down in this step and still down when it ends.
    pub(crate) fn attack() -> Input {
        let mut input = keys(&[Action::Attack]);
        input.pressed = input.held;
        input
    }

    /// The attack button going down and up within this step, as a quick click does: pressed, and
    /// not held by the time the step runs.
    pub(crate) fn click() -> Input {
        let mut input = attack();
        input.held = Actions::default();
        input
    }

    /// The attack button still down from an earlier step.
    pub(crate) fn hold_attack() -> Input {
        keys(&[Action::Attack])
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

    /// Sets the player's health, so that a test outside the rules can bring a death near.
    pub(crate) fn set_health(game: &mut Game, health: f32) {
        game.health = health;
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
        ENDING_FADE_TIME, EYE_HEIGHT, GATE_OPEN_TIME, MAX_SLOPE_DEGREES, PLAYER_RADIUS, RUN_COST,
        STEP, TURN_RATE, WALK_SPEED,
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
    fn the_stranger_start_is_three_metres_from_him_beside_his_fire_turned_to_face_him() {
        let world = first();
        let stranger = world.markers.stranger;
        let placement = Start::Stranger.placement(world);
        let (at, him) = (plan(placement.position), plan(stranger.position));
        // About 3 m: in sight of him, and just outside the 2 m reach of the action key.
        let apart = (at - him).length();
        assert!((apart - 3.0).abs() < 0.5, "{apart} m from him");
        assert!((apart - STRANGER_DISTANCE).abs() < 1e-3);
        let beside = (at - him).normalize().dot(world.markers.visit);
        assert!(beside > 0.9999, "beside his fire: {beside}");
        let facing = forward_of(placement.yaw).dot((him - at).normalize());
        assert!(facing > 0.9999, "the player looks at him: {facing}");
    }

    #[test]
    fn a_new_game_stands_at_its_start_looking_level_with_full_health_and_swing() {
        let world = first();
        for start in Start::ALL {
            let game = Game::new(world, start, Loadout::default());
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
        let mut game = Game::new(world, Start::Ravine, Loadout::default());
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
        let mut game = Game::new(world, Start::Ravine, Loadout::default());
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
        let mut game = Game::new(world, Start::Ravine, Loadout::default());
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
        let mut game = Game::new(world, Start::Ravine, Loadout::default());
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
            let mut a = Game::new(world, start, Loadout::default());
            let mut b = Game::new(world, start, Loadout::default());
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
                Game::new(world, start, Loadout::default()).pose(0.37),
                "{start:?} went somewhere"
            );
        }
    }

    #[test]
    fn a_run_drains_the_swing_bar_and_leaves_the_health_alone() {
        let world = first();
        let mut game = Game::new(world, Start::Ravine, Loadout::default());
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
        let mut game = Game::new(world, Start::Gate, Loadout::default());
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

    use super::monsters::{Attack, MonsterPhase, Shape, stats};
    use super::test_support::{
        act, armed, attack, hold_attack, idle, put_monster, put_player, set_phase, stepped,
    };
    use super::tuning::{
        ACT_REACH, BACK_SPEED, DEATH_EYE_DROP, DYING_TIME, FADE_IN_TIME, HEALTH_MAX,
        HURT_FLASH_TIME, HURT_KICK_DEGREES, STRAFE_SPEED, TOUCH_FLASH_TIME,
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
        let mut game = Game::new(world, Start::Ravine, Loadout::default());
        stand_before(&mut game, 0, 2.0);
        let steps = until(&mut game, 400, |_, events| {
            events.iter().any(|e| matches!(e, Event::PlayerHurt { .. }))
        });
        assert_eq!(
            game.health(),
            HEALTH_MAX - 14.0,
            "14 of kind Hit, no defence"
        );
        // The worm woke at once (2 m), rose 0.8 s, wound up 0.8 s and struck 0.2 s: the strike
        // lands as the head reaches the ground, after 1.8 s.
        assert!(
            (steps as f32 * STEP - 1.8).abs() < 0.1,
            "the first strike landed after {} s",
            steps as f32 * STEP
        );
        // With the cap, the coat and the boots worn, the hit is stopped by 0.04 + 0.10 + 0.05.
        let pieces = [
            ItemKind::HideCap,
            ItemKind::PaddedCoat,
            ItemKind::WrappedBoots,
        ];
        let mut game = Game::new(world, Start::Ravine, Loadout::new(&[], &pieces));
        stand_before(&mut game, 0, 2.0);
        until(&mut game, 400, |_, events| {
            events.iter().any(|e| matches!(e, Event::PlayerHurt { .. }))
        });
        assert!(
            (game.health() - (HEALTH_MAX - 14.0 * (1.0 - 0.19))).abs() < 1e-4,
            "{}",
            game.health()
        );
    }

    /// How far inside or outside an edge of distance the dodge tests put the player, in metres, so
    /// that the rounding of the game's arithmetic cannot decide it: where the worm rears, where its
    /// strike reaches and the edge of its lane.
    const REACH_MARGIN: f32 = 0.1;

    /// The worm's one attack.
    fn bite() -> &'static Attack {
        &stats(MonsterKind::Mawworm).attacks[0]
    }

    /// The steps the windup of `attack` lasts, as the game counts them. A player who holds a key
    /// through the windup moves in each, the one that begins the strike included.
    fn windup_steps(attack: &Attack) -> f32 {
        (attack.windup / STEP - TIME_SLACK / STEP).ceil()
    }

    /// Plays the first worm against a player who stands `metres` before its post, facing it, up to
    /// the end of its first strike: it wakes, rises, and rears once it is alert. The player holds
    /// `moving` through the last `held_steps` steps of the windup and stands before and after them
    /// (none: he stands throughout). Gives whether he was hurt, and how far from the post he stood
    /// as the strike began, in metres.
    fn first_strike_against(metres: f32, moving: &[Action], held_steps: usize) -> (bool, f32) {
        let world = first();
        let mut game = Game::new(world, Start::Ravine, Loadout::default());
        stand_before(&mut game, 0, metres);
        let post = plan(world.markers.monsters[0].post);
        let first_held = (windup_steps(bite()) as usize).saturating_sub(held_steps);
        let (mut hurt, mut apart, mut wound) = (false, 0.0, 0);
        for _ in 0..400 {
            let winding = game.monsters()[0].phase == MonsterPhase::Windup;
            let holding = winding && wound >= first_held;
            wound += usize::from(winding);
            let events = stepped(
                &mut game,
                world,
                if holding { keys(moving) } else { idle() },
            );
            hurt |= events.iter().any(|e| matches!(e, Event::PlayerHurt { .. }));
            if events.contains(&Event::MonsterStrike { monster: 0 }) {
                apart = (plan(game.player.position()) - post).length();
            }
            if game.monsters()[0].phase == MonsterPhase::Recovery {
                return (hurt, apart);
            }
        }
        panic!("the worm did not strike in 400 steps");
    }

    #[test]
    fn a_player_who_steps_back_during_the_windup_is_not_hurt_and_one_who_stands_is() {
        let row = bite();
        // The strike lands when the player's centre is within the strike's reach plus his radius
        // of the worm's. He starts as far out as the worm still rears and the strike still lands,
        // less a margin, and the Back key takes him further out through the windup.
        let reach = row.reach + PLAYER_RADIUS;
        let start = row.within.min(reach) - REACH_MARGIN;
        let end = start + windup_steps(row) * BACK_SPEED * STEP;
        assert!(
            start > MonsterKind::Mawworm.radius() + PLAYER_RADIUS,
            "the worm's attack distance or reach is so short that there is no room to stand \
             between it and where the player starts: retune this test's start"
        );
        assert!(
            end > reach + REACH_MARGIN,
            "a step back through the windup no longer takes the player out of the strike's reach \
             (the windup, BACK_SPEED, the reach or the attack distance changed), so the dodge \
             this test shows is gone: retune those numbers or this test's geometry"
        );
        let whole = windup_steps(row) as usize;
        let (hurt, apart) = first_strike_against(start, &[], whole);
        assert!(hurt, "a player who stands is struck");
        assert!(
            (apart - start).abs() < 1e-3,
            "and stays where he was: {apart} m"
        );
        let (hurt, apart) = first_strike_against(start, &[Action::Back], whole);
        assert!(!hurt, "a player who steps back is not");
        assert!(
            (apart - end).abs() < 0.05,
            "and he stepped back the whole way: {apart} m from its post, not {end} m"
        );
    }

    #[test]
    fn a_late_sidestep_out_of_the_worms_lane_dodges_its_strike_as_it_does_not_follow() {
        let row = bite();
        let reach = row.reach + PLAYER_RADIUS;
        let Shape::Lane(width) = row.shape else {
            panic!("the worm's strike is a lane");
        };
        // The strike hurts the player whose circle touches the worm's body where it lands: a lane
        // along where it faced as it reared. A strafe that takes him further aside than its edge
        // dodges, one that stops short of it does not. Both start straight ahead of the worm, in
        // its line, and end within its reach, so the lane alone decides.
        let edge = width / 2.0 + PLAYER_RADIUS;
        let per_step = STRAFE_SPEED * STEP;
        let short = ((edge - REACH_MARGIN) / per_step).floor();
        let long = ((edge + REACH_MARGIN) / per_step).ceil();
        let start: f32 = 2.0;
        let after = |steps: f32| start.hypot(steps * per_step);
        assert!(
            long <= windup_steps(row),
            "a strafe through the whole windup no longer clears the lane: the width, the windup \
             or STRAFE_SPEED changed, and a sidestep no longer dodges"
        );
        assert!(
            start > MonsterKind::Mawworm.radius() + PLAYER_RADIUS
                && start <= row.within - REACH_MARGIN
                && after(long) <= reach - REACH_MARGIN,
            "the start is inside the worm, out of its attack distance, or the dodge ends out of \
             its reach, where a worm that followed would miss him too: retune this test's start"
        );
        for side in [Action::StrafeLeft, Action::StrafeRight] {
            let (hurt, apart) = first_strike_against(start, &[side], long as usize);
            assert!(!hurt, "{side:?} for the windup's last {long} steps dodges");
            assert!(
                (apart - after(long)).abs() < 0.05,
                "{side:?}: he strafed the whole way, {apart} m from its post, not {} m",
                after(long)
            );
            let (hurt, apart) = first_strike_against(start, &[side], short as usize);
            assert!(
                hurt,
                "{side:?} for the windup's last {short} steps stops in its lane and is struck"
            );
            assert!(
                (apart - after(short)).abs() < 0.05,
                "{side:?}: he strafed the whole way, {apart} m from its post, not {} m",
                after(short)
            );
        }
    }

    #[test]
    fn the_player_slides_along_a_sleeping_worm_and_never_enters_its_circle() {
        let world = first();
        let mut game = Game::new(world, Start::Ravine, Loadout::default());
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
        let mut game = Game::new(world, Start::Ravine, armed(Weapon::Maul));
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
        let mut game = Game::new(world, Start::Ravine, armed(Weapon::Hatchet));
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
            let mut game = Game::new(world, Start::Ravine, Loadout::default());
            game.set_monsters_act(false);
            game.health = 10.0;
            let statue = plan(stone.statue);
            let toward = (plan(stone.respawn.position) - statue).normalize();
            let at = statue + toward * (ACT_REACH - 0.2);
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
            let mut game = Game::new(world, Start::Ravine, Loadout::default());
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
        let mut game = Game::new(world, Start::Ravine, Loadout::default());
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
        let mut game = Game::new(world, Start::Ravine, armed(Weapon::Hatchet));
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
        let mut game = Game::new(world, Start::Ravine, armed(Weapon::Maul));
        put_monster(&mut game, 0, 40.0);
        stepped(&mut game, world, attack());
        for _ in 0..29 {
            stepped(&mut game, world, idle());
        }
        let view = game.swing_view();
        let startup = Weapon::Maul.stats().startup;
        assert_eq!(view.phase, SwingPhase::Startup);
        assert_eq!(view.length, startup);
        let (a, b) = (view.progress(0.0), view.progress(1.0));
        assert!(
            (b - 30.0 * STEP / startup).abs() < 1e-3,
            "30 steps of a startup of {startup} s: {b}"
        );
        assert!((b - a - STEP / startup).abs() < 1e-4, "a step apart");
        assert!(view.progress(0.5) > a && view.progress(0.5) < b);
        // And the weapon's view shows the swing's own numbers; with none in hand it is idle.
        assert_eq!(view.weapon, Some(Weapon::Maul));
        let none = Game::new(world, Start::Ravine, Loadout::default()).swing_view();
        assert_eq!(
            (none.weapon, none.phase, none.length, none.progress(0.5)),
            (None, SwingPhase::Idle, 0.0, 0.0)
        );
        assert_eq!(
            game.monsters()[0].progress(0.5),
            0.0,
            "a sleeper has no phase length"
        );
        let kinds: Vec<_> = game.monsters().iter().map(|view| view.kind).collect();
        let spawned: Vec<_> = world.markers.monsters.iter().map(|m| m.kind).collect();
        assert_eq!(kinds, spawned, "every monster of the level, in its order");
    }

    #[test]
    fn the_view_of_a_held_swing_has_no_length_and_no_progress_at_any_alpha() {
        let world = first();
        for weapon in Weapon::ALL {
            let mut game = Game::new(world, Start::Ravine, armed(weapon));
            put_monster(&mut game, 0, 40.0);
            stepped(&mut game, world, attack());
            // The button stays down through the startup and thirty steps more.
            for _ in 0..(weapon.stats().startup / STEP).ceil() as usize + 30 {
                stepped(&mut game, world, hold_attack());
            }
            let view = game.swing_view();
            assert_eq!(view.phase, SwingPhase::Held, "{weapon:?}");
            assert_eq!(
                (view.weapon, view.elapsed, view.length),
                (Some(weapon), 0.0, 0.0)
            );
            for alpha in [0.0, 0.5, 1.0] {
                assert_eq!(view.progress(alpha), 0.0, "alpha {alpha}");
            }
        }
    }

    /// The view of a worm that took a blow of `strength` `since` seconds before the last step.
    fn blown_view(since: f32, strength: f32, frozen: bool) -> MonsterView {
        MonsterView {
            previous_position: Vec3::ZERO,
            previous_yaw: 0.0,
            stride: 0.0,
            previous_stride: 0.0,
            gait: 0.0,
            previous_gait: 0.0,
            sweep: false,
            kind: MonsterKind::Mawworm,
            position: Vec3::ZERO,
            yaw: 0.0,
            phase: MonsterPhase::Alert,
            elapsed: 0.0,
            length: 0.0,
            health_fraction: 1.0,
            since_blow: since,
            blow_strength: strength,
            frozen,
        }
    }

    #[test]
    fn a_blows_flash_is_its_strength_at_the_blow_and_falls_in_a_line_to_nothing() {
        let strength = 0.8;
        let flash = |since: f32| blown_view(since, strength, false).flash(1.0);
        assert_eq!(flash(0.0), strength, "at the blow");
        let mut last = flash(0.0);
        for tenth in 1..10 {
            let left = 1.0 - tenth as f32 / 10.0;
            let now = flash(HIT_FLASH_TIME * tenth as f32 / 10.0);
            assert!(
                (now - strength * left).abs() < 1e-5,
                "{tenth} tenths: {now}"
            );
            assert!(now < last);
            last = now;
        }
        assert_eq!(flash(HIT_FLASH_TIME), 0.0, "plain again after its time");
        assert_eq!(flash(HIT_FLASH_TIME + 3.0), 0.0);
        // A harder blow flashes more at every age, and a glancing one least.
        for tenth in 0..10 {
            let since = HIT_FLASH_TIME * tenth as f32 / 10.0;
            let at = |strength: f32| blown_view(since, strength, false).flash(1.0);
            assert!(at(0.9) > at(0.6) && at(0.6) > at(0.25), "{tenth} tenths");
        }
    }

    #[test]
    fn a_blows_jolt_starts_at_the_blow_and_is_done_after_the_jolt_time() {
        let progress = |since: f32| blown_view(since, 0.8, false).jolt_progress(1.0);
        assert_eq!(progress(0.0), 0.0, "at the blow");
        assert!((progress(HIT_JOLT_TIME / 2.0) - 0.5).abs() < 1e-5);
        assert_eq!(progress(HIT_JOLT_TIME), 1.0, "settled after its time");
        assert_eq!(progress(HIT_JOLT_TIME + 3.0), 1.0);
    }

    #[test]
    fn the_flash_and_the_jolt_are_drawn_between_the_last_two_steps_and_never_before_the_blow() {
        // Not frozen: alpha 0 is the step before the last, a step nearer the blow.
        let view = blown_view(5.0 * STEP, 0.8, false);
        assert!(view.flash(0.0) > view.flash(0.5) && view.flash(0.5) > view.flash(1.0));
        let step = view.jolt_progress(1.0) - view.jolt_progress(0.0);
        assert!(
            (step - STEP / HIT_JOLT_TIME).abs() < 1e-5,
            "a step is {step}"
        );
        // In the blow's own step the first frame is the blow itself, in full.
        let own = blown_view(STEP, 0.8, false);
        assert_eq!((own.flash(0.0), own.jolt_progress(0.0)), (0.8, 0.0));
        // A mark that no step has aged (no monster acts) is as strong as at the blow at any alpha.
        let still = blown_view(0.0, 0.8, false);
        for alpha in [0.0, 0.5, 1.0] {
            assert_eq!((still.flash(alpha), still.jolt_progress(alpha)), (0.8, 0.0));
        }
    }

    #[test]
    fn a_frozen_view_shows_the_blow_as_of_the_last_step_whatever_the_alpha() {
        let frozen = blown_view(5.0 * STEP, 0.8, true);
        let last = blown_view(5.0 * STEP, 0.8, false);
        for alpha in [0.0, 0.25, 0.5, 1.0, 3.0] {
            assert_eq!(frozen.flash(alpha), last.flash(1.0), "alpha {alpha}");
            assert_eq!(frozen.jolt_progress(alpha), last.jolt_progress(1.0));
        }
    }

    #[test]
    fn a_monster_that_took_no_blow_shows_neither_a_flash_nor_a_jolt() {
        let world = first();
        let game = Game::new(world, Start::Ravine, armed(Weapon::Hatchet));
        for view in game.monsters() {
            assert_eq!((view.since_blow, view.blow_strength), (f32::INFINITY, 0.0));
            for alpha in [0.0, 0.5, 1.0] {
                assert_eq!(view.flash(alpha), 0.0, "alpha {alpha}");
            }
        }
    }

    #[test]
    fn a_death_keeps_the_marks_of_blows_until_the_player_stands_and_then_clears_them() {
        let world = first();
        let mut game = Game::new(world, Start::Ravine, armed(Weapon::Hatchet));
        game.monsters[0].mark_blow(0.9);
        game.monsters[1].mark_blow(0.4);
        game.monsters[1].take_hit(100.0, false);
        die(&mut game);
        let marked = game.monsters();
        assert_eq!(
            (marked[0].blow_strength, marked[1].blow_strength),
            (0.9, 0.4)
        );
        // No monster acts while he dies, so no mark ages, in any step of it.
        let mut steps = 0;
        while game.is_dying() {
            stepped(&mut game, world, idle());
            if game.is_dying() {
                assert_eq!(game.monsters(), marked, "dying step {steps}");
            }
            steps += 1;
        }
        assert!(
            steps as f32 * STEP >= DYING_TIME - STEP,
            "he died for {steps} steps"
        );
        for view in game.monsters() {
            assert_eq!((view.since_blow, view.blow_strength), (f32::INFINITY, 0.0));
        }
        assert_eq!(
            game.monsters()[1].phase,
            MonsterPhase::Gone,
            "the dead stays dead"
        );
    }

    #[test]
    fn the_views_of_the_monsters_are_drawn_as_of_the_last_step_whenever_no_step_moves_them() {
        let world = first();
        // A worm in the middle of its recovery (a phase with a length) that took a blow.
        let mut game = Game::new(world, Start::Ravine, armed(Weapon::Hatchet));
        put_monster(&mut game, 0, 40.0);
        set_phase(&mut game, 0, MonsterPhase::Recovery);
        game.monsters[0].mark_blow(0.8);
        game.set_monsters_act(true);
        for _ in 0..5 {
            stepped(&mut game, world, idle());
        }
        // While the world goes on, the views are drawn between the last two steps.
        let running = game.monsters()[0];
        assert!(!running.frozen);
        assert!(running.progress(0.0) < running.progress(1.0));
        assert!(running.flash(0.0) > running.flash(1.0));
        assert!(running.jolt_progress(0.0) < running.jolt_progress(1.0));
        let stands_still = |view: MonsterView| {
            assert!(view.frozen);
            for alpha in [0.0, 0.5, 1.0] {
                assert_eq!(view.progress(alpha), view.progress(1.0), "alpha {alpha}");
                assert_eq!(view.flash(alpha), view.flash(1.0), "alpha {alpha}");
                assert_eq!(
                    view.jolt_progress(alpha),
                    view.jolt_progress(1.0),
                    "alpha {alpha}"
                );
            }
        };
        // The monsters do not act, as in a conversation: no step moves them.
        game.set_monsters_act(false);
        stepped(&mut game, world, idle());
        let view = game.monsters()[0];
        stands_still(view);
        stepped(&mut game, world, idle());
        assert_eq!(game.monsters()[0], view);
        // The player dies: no monster steps while he does.
        game.set_monsters_act(true);
        game.health = 0.0;
        stepped(&mut game, world, idle());
        assert!(game.is_dying());
        stepped(&mut game, world, idle());
        let view = game.monsters()[0];
        stands_still(view);
        stepped(&mut game, world, idle());
        assert_eq!(game.monsters()[0], view);
    }

    #[test]
    fn the_same_steps_with_a_fight_give_the_same_game_twice() {
        let world = first();
        let play = || {
            let mut game = Game::new(world, Start::Ravine, armed(Weapon::Hatchet));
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
            let mut game = Game::new(world, start, Loadout::default());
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
                Game::new(world, start, Loadout::default()).respawn,
                world.markers.start,
                "{start:?}"
            );
        }
    }

    /// The level's walkers, in the order of its monsters: a husk that stands, one that walks a
    /// loop, and the warden. The two worms come before them.
    const HUSK: usize = 2;
    const LOOP_HUSK: usize = 3;
    const WARDEN: usize = 4;

    /// Steps until a strike hurts the player, up to `limit` steps, and gives every event.
    fn until_hurt(game: &mut Game, limit: usize) -> Vec<Event> {
        let mut all = Vec::new();
        for _ in 0..limit {
            all.extend(stepped(game, first(), idle()));
            if all
                .iter()
                .any(|event| matches!(event, Event::PlayerHurt { .. }))
            {
                return all;
            }
        }
        panic!("no hurt in {limit} steps: {all:?}");
    }

    #[test]
    fn walkers_neither_walk_nor_act_in_a_conversation_an_item_cue_the_waking_or_a_death() {
        let world = first();
        for name in ["a conversation", "an item cue", "the waking", "a death"] {
            let mut game = Game::new(world, Start::Ravine, Loadout::default());
            for _ in 0..90 {
                stepped(&mut game, world, idle());
            }
            let walking = game.monsters()[LOOP_HUSK];
            assert!(walking.stride > 0.5 && walking.gait > 0.9, "{walking:?}");
            match name {
                "a conversation" => game.start_talk(&mut Vec::new()),
                "an item cue" => game.start_cue(0, &mut Vec::new()),
                "the waking" => game.life = Life::Waking(0.0),
                _ => game.life = Life::Dying(0.0),
            }
            stepped(&mut game, world, idle());
            let held = game.monsters();
            for _ in 0..20 {
                stepped(&mut game, world, idle());
                assert_eq!(game.monsters(), held, "{name}");
            }
            for view in &held {
                assert!(view.frozen, "{name}");
                for alpha in [0.0, 0.5] {
                    assert_eq!(view.position_at(alpha), view.position, "{name}");
                    assert_eq!(view.stride_at(alpha), view.stride, "{name}");
                }
            }
        }
    }

    #[test]
    fn a_walker_is_drawn_between_where_it_stood_at_the_last_two_steps() {
        let world = first();
        let mut game = Game::new(world, Start::Ravine, Loadout::default());
        for _ in 0..90 {
            stepped(&mut game, world, idle());
        }
        let view = game.monsters()[LOOP_HUSK];
        let moved = view.position.distance(view.previous_position);
        assert!((moved - 0.8 * STEP).abs() < 1e-3, "{moved} m a step");
        let middle = view.previous_position.lerp(view.position, 0.5);
        assert_eq!(view.position_at(0.5), middle);
        assert!((view.stride_at(0.5) - (view.stride - 0.4 * STEP)).abs() < 1e-3);
        assert_eq!(view.gait_at(1.0), view.gait);
    }

    #[test]
    fn a_husk_of_the_level_notices_walks_up_and_strikes_and_a_death_puts_it_back() {
        let world = first();
        let mut game = Game::new(world, Start::Ravine, Loadout::default());
        let spawn = world.markers.monsters[HUSK].clone();
        stand_before(&mut game, HUSK, 6.0);
        let events = until_hurt(&mut game, 600);
        for event in [
            Event::MonsterRose { monster: HUSK },
            Event::MonsterWindup { monster: HUSK },
            Event::MonsterStrike { monster: HUSK },
            Event::PlayerHurt { damage: 18.0 },
        ] {
            assert!(events.contains(&event), "{event:?} in {events:?}");
        }
        let husk = game.monsters()[HUSK];
        assert!(husk.stride > 2.0, "it walked up: {} m", husk.stride);
        game.health = 5.0;
        until(&mut game, 600, |_, events| {
            events.contains(&Event::PlayerDied)
        });
        while game.is_dying() {
            stepped(&mut game, world, idle());
        }
        let husk = game.monsters()[HUSK];
        assert_eq!(husk.phase, MonsterPhase::Sleeping);
        assert_eq!((husk.position, husk.yaw), (spawn.post, spawn.yaw));
        assert_eq!((husk.previous_position, husk.gait), (spawn.post, 0.0));
    }

    #[test]
    fn no_monster_notices_a_player_who_stands_at_a_start() {
        for world in worlds() {
            for start in Start::ALL {
                let mut game = Game::new(world, start, Loadout::default());
                // Long enough for the walking husk to go round its loop.
                for step in 0..3600 {
                    stepped(&mut game, world, idle());
                    let noticed = game
                        .monsters()
                        .iter()
                        .position(|view| view.phase != MonsterPhase::Sleeping);
                    assert_eq!(noticed, None, "seed {}, {start:?}, step {step}", world.seed);
                }
            }
        }
    }

    #[test]
    fn the_loop_husk_goes_round_its_whole_loop_on_every_seed() {
        for world in worlds() {
            let spawn = &world.markers.monsters[LOOP_HUSK];
            let points = &spawn.patrol;
            let length: f32 = (0..points.len())
                .map(|i| plan(points[(i + 1) % points.len()]).distance(plan(points[i])))
                .sum();
            let mut game = Game::new(world, Start::Ravine, Loadout::default());
            let mut next = 1;
            let mut reached = 0;
            // The loop at 0.8 m/s, and a quarter more for its turns.
            for _ in 0..(length / 0.8 / STEP * 1.25) as usize {
                stepped(&mut game, world, idle());
                let husk = game.monsters()[LOOP_HUSK];
                if plan(husk.position).distance(plan(points[next])) < 0.05 {
                    next = (next + 1) % points.len();
                    reached += 1;
                }
            }
            assert!(
                reached >= points.len(),
                "seed {}: {reached} of {} points of a {length} m loop",
                world.seed,
                points.len()
            );
        }
    }

    #[test]
    fn a_warden_walks_up_and_its_blows_hurt_by_their_damage() {
        let world = first();
        let mut game = Game::new(world, Start::Gate, Loadout::default());
        stand_before(&mut game, WARDEN, 8.0);
        let events = until_hurt(&mut game, 900);
        assert!(events.contains(&Event::MonsterStrike { monster: WARDEN }));
        let damage = events.iter().find_map(|event| match event {
            Event::PlayerHurt { damage } => Some(*damage),
            _ => None,
        });
        assert!(matches!(damage, Some(26.0 | 38.0)), "{damage:?}");
    }

    #[test]
    fn the_mouse_is_not_heard_while_the_player_dies() {
        let world = first();
        let mut game = Game::new(world, Start::Ravine, Loadout::default());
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
        let mut game = Game::new(world, Start::Ravine, armed(Weapon::Hatchet));
        // Monster 1 winds up far away, acting, so its elapsed time is not zero at the freeze.
        put_monster(&mut game, 0, 50.0);
        set_phase(&mut game, 1, MonsterPhase::Windup);
        game.set_monsters_act(true);
        let reach = Weapon::Hatchet.stats().reach + 0.6;
        stepped(&mut game, world, attack());
        while game.swing_view().phase != SwingPhase::Active {
            stepped(&mut game, world, idle());
        }
        // As the active part starts a worm comes into reach and a hurt dip starts: the weapon
        // reaches the worm at its impact time, and the hit freezes the game with the dip running.
        put_monster(&mut game, 0, reach - 0.1);
        game.since_hurt = 0.0;
        let mut events = Vec::new();
        for _ in 0..20 {
            events = stepped(&mut game, world, idle());
            if !events.is_empty() {
                break;
            }
        }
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

    /// A game at the gate's waystone, the guardian struck dead and the gate run open.
    fn gate_opened(world: &World) -> Game {
        let mut game = Game::new(world, Start::Gate, Start::Gate.loadout(None));
        test_support::slay_warden(&mut game);
        let mut events = Vec::new();
        for _ in 0..600 {
            events.extend(game.update(world, &Input::default()));
            if game.gate == GateState::Open {
                return game;
            }
        }
        panic!("the gate did not open: {events:?}");
    }

    /// Stands the player in front of the doorway, facing into it.
    fn at_the_doorway(game: &mut Game, world: &World) {
        let gate = &world.markers.gate;
        test_support::put_player(game, world, gate.approach, yaw_of(gate.into));
    }

    #[test]
    fn a_death_while_the_slab_sinks_only_delays_the_gate() {
        let world = first();
        let mut game = Game::new(world, Start::Gate, Start::Gate.loadout(None));
        test_support::slay_warden(&mut game);
        for _ in 0..600 {
            if game.gate_sunk(1.0) > 0.0 {
                break;
            }
            game.update(world, &Input::default());
        }
        let sunk = game.gate_sunk(1.0);
        assert!(sunk > 0.0 && sunk < 1.0, "{sunk}");
        test_support::set_health(&mut game, 0.0);
        let mut events = Vec::new();
        for _ in 0..600 {
            events.extend(game.update(world, &Input::default()));
            if game.gate == GateState::Open {
                break;
            }
        }
        assert!(events.contains(&Event::Respawned), "{events:?}");
        assert!(!events.contains(&Event::GateOpening), "it opens once");
        assert_eq!((game.gate, game.gate_sunk(1.0)), (GateState::Open, 1.0));
    }

    fn walk_in(game: &mut Game, world: &World, steps: usize) -> Vec<Event> {
        let input = keys(&[Action::Forward]);
        (0..steps)
            .flat_map(|_| game.update(world, &input))
            .collect()
    }

    #[test]
    fn the_gate_is_shut_while_the_guardian_lives_and_walking_at_it_stops_at_the_slab() {
        let world = first();
        let mut game = Game::new(world, Start::Gate, Start::Gate.loadout(None));
        game.set_monsters_act(false);
        at_the_doorway(&mut game, world);
        let events = walk_in(&mut game, world, 300);
        assert_eq!((game.gate, game.gate_sunk(1.0)), (GateState::Shut, 0.0));
        assert!(!game.is_ending(), "{events:?}");
        let (at, _) = game.aim();
        assert!(!world.markers.gate.trigger.contains(at), "{at}");
    }

    #[test]
    fn the_slab_sinks_once_the_guardian_has_fallen_and_the_gate_is_open_when_it_is_down() {
        let world = first();
        let mut game = Game::new(world, Start::Gate, Start::Gate.loadout(None));
        test_support::slay_warden(&mut game);
        // The fall goes first: nothing moves while it lasts.
        let mut steps = 0;
        let mut began = None;
        let mut opened = None;
        let mut sunk = 0.0;
        while opened.is_none() {
            let events = game.update(world, &Input::default());
            steps += 1;
            if events.contains(&Event::GateOpening) {
                assert!(began.replace(steps).is_none(), "it begins once");
                assert!(
                    game.monsters()
                        .iter()
                        .any(|m| m.kind == MonsterKind::HollowWarden
                            && m.phase == MonsterPhase::Gone),
                    "the fall is over"
                );
            }
            let now = game.gate_sunk(1.0);
            assert!(now >= sunk, "it only goes down");
            sunk = now;
            if game.gate == GateState::Open {
                opened = Some(steps);
            }
            assert!(steps < 600);
        }
        let (began, opened) = (began.expect("it began"), opened.expect("it opened"));
        assert_eq!(opened - began + 1, (GATE_OPEN_TIME / STEP).round() as usize);
        assert_eq!(sunk, 1.0);
    }

    #[test]
    fn a_gate_that_is_open_stays_open_after_the_player_dies() {
        let world = first();
        let mut game = gate_opened(world);
        game.health = 0.0;
        for _ in 0..600 {
            game.update(world, &Input::default());
            if game.life == Life::Alive {
                break;
            }
        }
        assert_eq!((game.gate, game.gate_sunk(1.0)), (GateState::Open, 1.0));
    }

    #[test]
    fn stepping_into_the_open_doorway_drops_the_keys_stills_the_monsters_and_fades_to_black() {
        let world = first();
        let mut game = gate_opened(world);
        at_the_doorway(&mut game, world);
        let events = walk_in(&mut game, world, 90);
        assert!(events.contains(&Event::EndingStarted), "{events:?}");
        assert!(game.is_ending() && game.is_held() && !game.ending_shows());
        assert_eq!(game.prompt(), None);
        assert_eq!(game.hint(), None);
        let pose = game.pose(1.0);
        let monsters = game.monsters();
        assert!(monsters.iter().all(|m| m.frozen));
        let mut all = keys(&[Action::Forward, Action::Attack, Action::Eat, Action::Act]);
        all.pressed = all.held;
        let mut fade = game.fade();
        let mut steps = 0;
        while !game.ending_shows() {
            assert!(game.update(world, &all).is_empty(), "no key is heard");
            assert!(game.fade() >= fade);
            fade = game.fade();
            steps += 1;
            assert!(steps < 200);
        }
        assert_eq!(game.fade(), 1.0);
        assert!(steps as f32 * STEP <= ENDING_FADE_TIME);
        for _ in 0..600 {
            assert!(game.update(world, &all).is_empty());
        }
        assert_eq!(game.pose(0.0), pose);
        assert_eq!(game.pose(1.0), pose);
        assert_eq!(game.fade(), 1.0);
        for (before, after) in monsters.iter().zip(game.monsters()) {
            assert_eq!(
                (before.position, before.phase),
                (after.position, after.phase)
            );
        }
    }
}
