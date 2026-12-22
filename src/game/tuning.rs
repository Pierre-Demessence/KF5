//! The numbers a player feels, one constant each: how fast the player walks and turns, what a run
//! costs, how far the view bobs. `docs/design/gameplay.md` holds the table they come from. Each is
//! a first guess, tuned at the two stops of milestone M1 (`docs/roadmap.md`), and the tests read
//! these constants, so a change here moves the code and its checks together.
//!
//! The player's size and the limits of the ground it climbs live in `src/world/`, since the level's
//! own tests and its walk grid need them and `world` cannot import `game`; they are re-exported
//! here, so that this file names every number.

pub use crate::world::views::EYE_HEIGHT;
pub use crate::world::walk::{MAX_SLOPE_DEGREES, PLAYER_RADIUS, STEP_HEIGHT};

/// The length of one step of the game, in seconds. The game moves in fixed steps of 1/60 s,
/// whatever the display's rate; the window draws between the last two.
pub const STEP: f32 = 1.0 / 60.0;

/// The speed walking forward, in metres a second.
pub const WALK_SPEED: f32 = 3.0;
/// The speed sideways, in metres a second.
pub const STRAFE_SPEED: f32 = 2.4;
/// The speed walking backward, in metres a second.
pub const BACK_SPEED: f32 = 2.0;
/// The speed running forward, in metres a second. A run goes forward only.
pub const RUN_SPEED: f32 = 5.0;

/// How fast the arrow keys turn the view to the left and to the right, in radians a second: 90
/// degrees, so a full turn takes 4 seconds (the original's takes about 10; here the mouse is the
/// main way to turn).
pub const TURN_RATE: f32 = 90.0_f32.to_radians();
/// How fast the arrow keys look up and down, in radians a second: 90 degrees.
pub const LOOK_RATE: f32 = 90.0_f32.to_radians();
/// How far up or down the view can look, in radians: 75 degrees, by the mouse and the keys alike.
pub const PITCH_LIMIT: f32 = 75.0_f32.to_radians();
/// How far one count of mouse movement turns the view, in degrees. A mouse that reports 800 counts
/// to the inch turns the view about 56 degrees to the inch.
pub const MOUSE_DEGREES_PER_COUNT: f32 = 0.07;

/// What a run takes from the swing bar, in bar a second: a full bar is gone after 3.33 s of
/// running. The bar never stops a run: it only decides how hard the next swing hits, so a player
/// who runs on with an empty bar swings weakly until it refills.
pub const RUN_COST: f32 = 0.30;
/// How fast the swing bar refills, in bar a second, when no weapon is in hand. A weapon sets its
/// own rate (M1.6).
pub const NO_WEAPON_REFILL: f32 = 0.5;
/// The share of the weapon's refill rate at which the swing bar refills from the press of the
/// attack button to the start of the active part, while the weapon draws back and while it is
/// held readied: half. A run costs the bar all the same and stops the refill, so holding the
/// button is no way to run free, and the power of a swing is what the bar holds when the active
/// part starts.
pub const READY_REFILL_SHARE: f32 = 0.5;

/// What the player can carry, in the unit of the items' weights.
pub const LOAD_CAPACITY: f32 = 18.0;
/// The share of [`LOAD_CAPACITY`] above which the player cannot run.
pub const RUN_LOAD_FRACTION: f32 = 0.6;
/// The heaviest load the player can run with: [`RUN_LOAD_FRACTION`] of [`LOAD_CAPACITY`], 10.8. A
/// load of exactly this may run.
pub const RUN_LOAD_LIMIT: f32 = LOAD_CAPACITY * RUN_LOAD_FRACTION;

/// The most health the player has, and the most the orb shows. Health never regenerates.
pub const HEALTH_MAX: f32 = 80.0;

/// How far the eye rises and falls with the walk, in metres: the bob stays within this much above
/// and below the eye's height.
pub const BOB_HEIGHT: f32 = 0.04;
/// How far the player walks for one rise and fall of the eye, in metres. The bob goes by the
/// distance covered, so a run bobs faster than a walk and standing still bobs not at all.
pub const BOB_CYCLE: f32 = 1.8;
/// How long the bob takes to fade in as the player sets off, and to fade out as it stops, in
/// seconds, so the eye never jumps.
pub const BOB_FADE_TIME: f32 = 0.25;

/// The ground the player covers while the eye glides onto a new tread, up or down, in metres: a
/// tread's depth, so the glide lasts as long as one tread takes, at a walk or a run, and a flight
/// of steps is one even slope to the eye.
pub const EYE_GLIDE_LENGTH: f32 = 0.4;

/// A swing whose power is under this is a glancing blow: the weapon clinks off for
/// [`GLANCING_SHARE`] of the damage, with no flinch.
pub const GLANCING_POWER: f32 = 0.25;
/// The share of the weapon's damage that a glancing blow deals, a power of 0 included: a swing
/// never deals none.
pub const GLANCING_SHARE: f32 = 0.1;
/// A swing of power 0 (and at least [`GLANCING_POWER`]) deals this share of the damage; the power
/// adds [`POWER_SLOPE`] times itself on top, so a full bar deals all of it.
pub const POWER_BASE: f32 = 0.25;
/// What the power adds to [`POWER_BASE`]: the damage factor is `POWER_BASE + POWER_SLOPE * power`.
pub const POWER_SLOPE: f32 = 0.75;
/// The power from which a swing makes a monster flinch (the guardian never does).
pub const FLINCH_POWER: f32 = 0.8;
/// How long a flinching monster recovers, in seconds.
pub const FLINCH_TIME: f32 = 0.6;
/// What a monster takes while it recovers (after a strike or in a flinch), as a factor.
pub const RECOVERING_BONUS: f32 = 1.5;
/// How long a walking monster takes to ease from standing into its full walk, and out of it, in
/// seconds, so its legs never jump.
pub const WALK_EASE_TIME: f32 = 0.2;

/// How long a landed hit freezes the game, in seconds.
pub const HIT_STOP: f32 = 0.06;
/// How long a monster that took a blow flashes, in seconds: it is brightest and reddest at the
/// blow and plain again after this long.
pub const HIT_FLASH_TIME: f32 = 0.30;
/// How long a monster that took a blow jolts back and settles again, in seconds. One that
/// flinches or dies moves on its own instead.
pub const HIT_JOLT_TIME: f32 = 0.35;
/// How strongly a glancing blow shows on the monster that takes it, from 0 to 1: the peak of its
/// flash and the size of its jolt, as a share of the most.
pub const GLANCING_BLOW_STRENGTH: f32 = 0.25;
/// How strongly a blow that is not glancing shows with a power of 0, and what the power adds on top
/// of it: the strength is `BLOW_STRENGTH_BASE + BLOW_STRENGTH_SLOPE * power`, so a harder swing
/// shows more and a full one shows the most.
pub const BLOW_STRENGTH_BASE: f32 = 0.5;
/// What the power adds to [`BLOW_STRENGTH_BASE`].
pub const BLOW_STRENGTH_SLOPE: f32 = 0.5;
/// How far to each side of where the player looks a swing reaches, in degrees.
pub const ATTACK_HALF_ARC_DEGREES: f32 = 60.0;

/// How long the picture stays red after the player is hurt, in seconds.
pub const HURT_FLASH_TIME: f32 = 0.2;
/// How far the view dips when the player is hurt, in degrees.
pub const HURT_KICK_DEGREES: f32 = 4.0;
/// How long the view takes to ease back from the dip, in seconds.
pub const HURT_KICK_TIME: f32 = 0.2;
/// How long the touch of a waystone shows, in seconds.
pub const TOUCH_FLASH_TIME: f32 = 0.4;

/// How long the player dies for, in seconds: the view falls and fades to black over this time.
pub const DYING_TIME: f32 = 2.0;
/// How long the view takes to fall to the ground when the player dies, in seconds.
pub const DEATH_FALL_TIME: f32 = 0.8;
/// How far the eye falls when the player dies, in metres.
pub const DEATH_EYE_DROP: f32 = 1.2;
/// How long the view takes to come back from black after the player stands up again, in seconds.
pub const FADE_IN_TIME: f32 = 1.0;

/// How long the gate's slab takes to sink into the ground once the guardian is gone, in seconds.
pub const GATE_OPEN_TIME: f32 = 3.0;
/// How long the view takes to fade to black once the player steps into the open gate, in seconds.
pub const ENDING_FADE_TIME: f32 = 2.0;

/// How near the thing that the action key acts on must be, in metres (centre to centre): a
/// waystone's statue, an item lying on the ground, the stranger's head.
pub const ACT_REACH: f32 = 2.0;
/// How far to each side of where the player looks that thing may lie, in degrees.
pub const ACT_HALF_ARC_DEGREES: f32 = 60.0;

/// What a herb heals when it is eaten, in health.
pub const HERB_HEAL: f32 = 20.0;

/// How long an item floats from where it lies into view in the item cue, in seconds.
pub const CUE_FLOAT_TIME: f32 = 0.7;
/// How long the item turns in the cue once it has floated into view, in seconds.
pub const CUE_TURN_TIME: f32 = 2.2;
/// The item cue's held part, in seconds: the item is then stowed, and goes into the pack.
pub const CUE_TIME: f32 = CUE_FLOAT_TIME + CUE_TURN_TIME;
/// How long the item flies from where it is held into the player's stomach, in seconds, at the end
/// of the item cue: it goes into the pack as it arrives.
pub const CUE_STOW_TIME: f32 = 0.5;
/// How fast the item turns in the cue, in radians a second: 40 degrees.
pub const CUE_TURN_RATE: f32 = 40.0_f32.to_radians();
/// How long the item cue must have lasted before the action key can send the item on its flight, in seconds.
pub const CUE_EARLY_END: f32 = 1.0;

/// How fast a line of a conversation types in, in letters a second, spaces included.
pub const LETTERS_PER_SECOND: f32 = 40.0;
/// How bright the scene is while the stranger talks: half its light. The ravine is dark
/// already, and his face is what the player looks at.
pub const TALK_LIGHT: f32 = 0.5;
/// How long the scene takes to dim, the stranger to turn his head and the view to ease onto his
/// face as a conversation begins, in seconds, and the first two to come back once it is over.
pub const TALK_EASE_TIME: f32 = 0.5;
/// How far under the stranger's eyes the view settles, in metres, which puts his face over the
/// middle of the picture, clear of what he says at its foot.
pub const TALK_AIM_DROP: f32 = 0.25;

/// How long the player takes to wake and stand at the start of a game, in seconds: the view fades
/// in from black over this time.
pub const WAKE_TIME: f32 = 2.0;
/// How far under its height the eye is as the player lies on the ground, in metres.
pub const WAKE_EYE_DROP: f32 = 1.3;
/// How far up the player looks as it lies there, in degrees: at the storm over the ravine.
pub const WAKE_PITCH_DEGREES: f32 = 40.0;
/// How long a hint shows when the player does not act on it, in seconds.
pub const HINT_TIME: f32 = 8.0;
/// How long a hint of more than one key shows at least, in seconds, when the player acts on it
/// before having read it.
pub const HINT_LEAST_TIME: f32 = 3.0;
