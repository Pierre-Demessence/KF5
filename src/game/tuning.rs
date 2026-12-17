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
