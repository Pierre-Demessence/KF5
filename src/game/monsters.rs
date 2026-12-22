//! The monsters: what each does on its row of the Monsters table of `docs/design/gameplay.md`.
//! Pure: [`Monster::advance`] takes what is round the monster, the player's place and whether the
//! world acts, and gives the cues the game turns into events and into the damage the player takes.
//!
//! **The data.** A kind's numbers are a [`MonsterStats`] row from [`stats`]: one or two
//! [`Attack`]s, and [`Legs`] for a kind that walks (the Husk and the Hollow Warden; the Mawworm is
//! rooted).
//!
//! **The Mawworm** sleeps as a low mound until the player is within its wake distance, rises,
//! and is then alert: it turns toward the player. It winds up only when the player is within its
//! attack distance, it faces the player within its aim (to either side of where it faces, judged
//! after the step's turn) and its cooldown is over; it then winds up, strikes and recovers. It
//! turns only while it is alert, never in its windup, strike, recovery or flinch, so a player who
//! steps out of its line while it rears is not struck. The strike's first step sets the cooldown,
//! which runs down only in alert steps (the worm turns meanwhile), so after a recovery, or a
//! flinch that cut the strike or the recovery, the worm waits out the whole of it before it
//! rears again; a flinch of an alert or winding worm sets none. When the player is beyond the
//! sink distance it sinks back into the ground, keeping its health and losing its cooldown, and
//! sleeps again. A hit on a sleeping worm wakes it; a hit that flinches cancels its windup or
//! strike and makes it recover for [`FLINCH_TIME`].
//!
//! **A walker** is unaware while it is [`MonsterPhase::Sleeping`]: it stands, or walks the loop of
//! its spawn. It notices the player within its wake distance with no solid thing between, or when
//! it is hit; it then brings its weapon up ([`MonsterPhase::Rising`], standing) and is alert. An
//! alert walker walks up to the player, and picks its attack by the distance. When the player is
//! beyond the sink distance it walks back ([`MonsterPhase::Returning`]), faces the way its post
//! does and lowers its weapon ([`MonsterPhase::Sinking`]). On its way back its weapon is up, so it
//! is alert at once when it notices or is hit; while it lowers the weapon it raises it again from
//! where it is. It walks only unaware, alert or returning, straight toward where it goes once it
//! faces within a quarter turn of it, by the player's own walk rule ([`Ground::walk`]).
//!
//! **A strike** hurts the player once, at any step from the attack's impact time to the end of the
//! strike (the worm's head reaches the ground in the strike's last step, so it hurts in that one
//! alone), when the player's circle touches what comes down ([`Shape`]): a lane along where the
//! monster faces, from its centre out to the reach (the worm's body where it lands, a club, a
//! maul), or an arc about it (the sweep). Where it faces is where it faced when it reared (it does
//! not turn until the strike is over), so a player who steps out in time is not hurt, however near.
//! Where the player looks does not matter. It never lands before the impact time, and nothing
//! here advances while the world does not act (a conversation; an item cue, the waking and the
//! player's death stop the world's step, so no monster is asked).
//!
//! **A blow's mark.** The game marks every monster a swing reaches ([`Monster::mark_blow`]): how
//! strong the blow was and how long ago it landed. The picture shows it as a flash and a jolt
//! (`docs/design/gameplay.md`, Monsters). It changes nothing of what the monster does, which is
//! [`Monster::take_hit`]'s: a glancing blow, a killing one and one on a sleeper are marked alike,
//! and a later blow replaces the mark. The mark ages in the steps in which the world acts, like a
//! phase, so it stands still in a hit-stop, an item cue and a conversation, and a reset clears it.
//!
//! **Time** counts in the game's steps, as in [`super::combat::Swing`]: a phase ends in the step
//! that reaches its time, and the remainder carries into the next phase.

use glam::{Vec2, Vec3};

use super::combat::{DamageKind, TIME_SLACK, within_arc};
use super::player::{Ground, wrap};
use super::tuning::{FLINCH_TIME, PLAYER_RADIUS, STEP, WALK_EASE_TIME};
use crate::art::trig::{forward_of, yaw_of};
use crate::world::colliders::Circle;
use crate::world::markers::{MonsterKind, MonsterSpawn};

/// What comes down in a strike.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    /// A lane along where the monster faces, this wide in metres, from its centre out to the
    /// reach: the worm's body where it lands, a club, a maul.
    Lane(f32),
    /// A sweep across an arc of this whole angle in degrees, centred on where the monster faces.
    Arc(f32),
}

/// One attack of a row of the Monsters table.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Attack {
    /// How near the player must be, in metres (centre to centre), for it to wind up with this
    /// attack.
    pub within: f32,
    /// How far off where it faces the player may be, in degrees to either side, for it to wind
    /// up: it turns to face the player first, and rears once the player is within this angle of
    /// where it faces.
    pub aim_degrees: f32,
    pub windup: f32,
    pub strike: f32,
    /// How long into the strike, in seconds, it reaches what it strikes: the moment the picture
    /// shows the blow land (the worm's head reaches the ground at the end of its strike). Nothing
    /// is hurt before it. At most the strike's time: the strike is judged only while it lasts.
    pub impact: f32,
    pub recovery: f32,
    /// How long it waits, in seconds, from the first step of a strike before it can wind up again.
    /// It counts down only in alert steps: the strike, the recovery and a flinch do not count.
    pub cooldown: f32,
    /// How far the strike reaches from the monster's centre to the player's, less the player's
    /// radius, in metres.
    pub reach: f32,
    pub shape: Shape,
    pub damage: f32,
    pub damage_kind: DamageKind,
}

/// How a kind that walks does it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Legs {
    /// Toward the player and back to its post, in metres a second.
    pub speed: f32,
    /// Round its loop while it is unaware, in metres a second.
    pub patrol_speed: f32,
    /// How near the player it stops, in metres (centre to centre).
    pub stop_distance: f32,
}

/// A monster's row of the Monsters table.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MonsterStats {
    pub health: f32,
    /// The weakness to each kind of damage, in the order of [`DamageKind::ALL`].
    pub weakness: [f32; 3],
    /// How near the player must come, in metres, to wake it. A walker also needs to see the
    /// player: no solid thing between.
    pub wake_distance: f32,
    /// How long it takes to rise, in seconds: the worm out of the ground, a walker bringing its
    /// weapon up.
    pub rise: f32,
    /// How fast it turns, in degrees a second: toward the player while alert, and a walker also
    /// toward where it walks while unaware or returning. It does not turn in any other phase.
    pub turn_degrees: f32,
    /// Its attacks, the nearest first: it takes the first whose distance the player is within.
    pub attacks: &'static [Attack],
    /// The share of its windups' time that they take while its health is under half.
    pub hurt_windup: f32,
    /// `None` for a rooted kind.
    pub legs: Option<Legs>,
    /// How far the player must be, in metres, for it to give up: the worm sinks back, a walker
    /// goes back to its post.
    pub sink_distance: f32,
    /// How long it takes to sink back, in seconds: a walker lowering its weapon at its post.
    pub sink: f32,
    /// How long it falls when killed, in seconds.
    pub fall: f32,
}

const MAWWORM: MonsterStats = MonsterStats {
    health: 40.0,
    weakness: [1.0, 1.0, 1.3],
    wake_distance: 7.0,
    rise: 0.8,
    turn_degrees: 120.0,
    attacks: &[Attack {
        within: 3.0,
        aim_degrees: 10.0,
        windup: 0.8,
        strike: 0.2,
        impact: 0.2,
        recovery: 1.0,
        cooldown: 1.0,
        reach: 3.0,
        shape: Shape::Lane(0.8),
        damage: 14.0,
        damage_kind: DamageKind::Hit,
    }],
    hurt_windup: 1.0,
    legs: None,
    sink_distance: 9.0,
    sink: 0.8,
    fall: 1.5,
};

const HUSK: MonsterStats = MonsterStats {
    health: 80.0,
    weakness: [0.8, 1.3, 0.6],
    wake_distance: 12.0,
    rise: 0.5,
    turn_degrees: 120.0,
    attacks: &[Attack {
        within: 2.1,
        aim_degrees: 15.0,
        windup: 0.9,
        strike: 0.25,
        impact: 0.2,
        recovery: 1.2,
        cooldown: 0.8,
        reach: 1.8,
        shape: Shape::Lane(0.6),
        damage: 18.0,
        damage_kind: DamageKind::Hit,
    }],
    hurt_windup: 1.0,
    legs: Some(Legs {
        speed: 1.6,
        patrol_speed: 0.8,
        stop_distance: 2.0,
    }),
    sink_distance: 20.0,
    sink: 0.5,
    fall: 1.5,
};

const WARDEN: MonsterStats = MonsterStats {
    health: 260.0,
    weakness: [0.6, 1.0, 0.5],
    wake_distance: 14.0,
    rise: 0.5,
    turn_degrees: 120.0,
    attacks: &[
        // The smash.
        Attack {
            within: 2.4,
            aim_degrees: 15.0,
            windup: 1.2,
            strike: 0.3,
            impact: 0.25,
            recovery: 1.4,
            cooldown: 1.0,
            reach: 3.2,
            shape: Shape::Lane(1.0),
            damage: 38.0,
            damage_kind: DamageKind::Hit,
        },
        // The sweep.
        Attack {
            within: 3.1,
            aim_degrees: 45.0,
            windup: 0.9,
            strike: 0.3,
            impact: 0.15,
            recovery: 1.0,
            cooldown: 1.0,
            reach: 3.6,
            shape: Shape::Arc(150.0),
            damage: 26.0,
            damage_kind: DamageKind::Slash,
        },
    ],
    hurt_windup: 0.75,
    legs: Some(Legs {
        speed: 1.3,
        patrol_speed: 1.3,
        stop_distance: 3.0,
    }),
    sink_distance: 24.0,
    sink: 0.5,
    fall: 1.5,
};

impl MonsterStats {
    /// The row's sweep when `sweep` is set and it has one, and otherwise its first attack.
    pub fn attack(&'static self, sweep: bool) -> &'static Attack {
        self.attacks
            .iter()
            .find(|attack| matches!(attack.shape, Shape::Arc(_)) == sweep)
            .unwrap_or(&self.attacks[0])
    }
}

/// The row of `kind`.
pub const fn stats(kind: MonsterKind) -> &'static MonsterStats {
    match kind {
        MonsterKind::Mawworm => &MAWWORM,
        MonsterKind::Husk => &HUSK,
        MonsterKind::HollowWarden => &WARDEN,
    }
}

/// How near a place counts as there, in metres.
const ARRIVED: f32 = 1e-3;

/// Whether a swing of enough power makes a monster of `kind` flinch: every kind but the Hollow
/// Warden.
pub const fn can_flinch(kind: MonsterKind) -> bool {
    !matches!(kind, MonsterKind::HollowWarden)
}

/// What a monster is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MonsterPhase {
    /// Unaware: the worm a low mound in the ground, a walker standing or walking its loop.
    Sleeping,
    /// The worm coming out of the ground, a walker bringing its weapon up.
    Rising,
    /// Up, turning to face the player (a walker also walking up to him). The only phase in which
    /// its cooldown runs down.
    Alert,
    /// Rearing back before the strike. It does not turn.
    Windup,
    /// The strike: it hurts what is inside its lane, from its impact time on.
    Strike,
    /// Spent after a strike, head in the ground.
    Recovery,
    /// Staggered by a hard hit.
    Flinch,
    /// A walker that has lost the player, on its way back to its post, its weapon still up.
    Returning,
    /// The worm going back into the ground, a walker at its post lowering its weapon.
    Sinking,
    /// Falling, killed.
    Dying,
    /// Dead and out of the picture, until a new game.
    Gone,
}

/// What a step of a monster did, for the game to turn into events and damage.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cues {
    /// It began to rise.
    pub rose: bool,
    /// It began its windup.
    pub windup: bool,
    /// It began its strike.
    pub strike: bool,
    /// Its strike reached the player: the damage and its kind.
    pub hit: Option<(f32, DamageKind)>,
}

/// What a hit on a monster did to it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Struck {
    /// It was asleep and the hit woke it.
    pub woke: bool,
    /// It flinched.
    pub flinched: bool,
    /// The hit killed it.
    pub died: bool,
}

/// What a walker sees across, walks over and runs into in a step.
#[derive(Clone, Copy, Debug)]
pub struct Surroundings<'a> {
    pub ground: Ground<'a>,
    /// The circles of the other monsters. The player's is the monster's own to add.
    pub others: &'a [Circle],
}

/// Where a monster stands and faces and how it walks, at the end of one step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stand {
    pub position: Vec3,
    /// 0 north, clockwise, in radians.
    pub yaw: f32,
    /// The metres walked since it was made or reset.
    pub stride: f32,
    /// How much it walks, from 0 (standing) to 1, eased over [`WALK_EASE_TIME`].
    pub gait: f32,
}

/// One monster.
#[derive(Clone, Debug, PartialEq)]
pub struct Monster {
    kind: MonsterKind,
    stats: &'static MonsterStats,
    post: Vec3,
    post_yaw: f32,
    /// The loop it walks while unaware, as points in order; empty for one that stays.
    patrol: Vec<Vec3>,
    /// The point of the loop it walks toward.
    next: usize,
    now: Stand,
    /// As of the step before the last, for the picture between the two.
    before: Stand,
    /// The attack in progress, or the last, as an index into the row's.
    attack: usize,
    /// How long the windup in progress takes, fixed as it begins.
    windup: f32,
    health: f32,
    phase: MonsterPhase,
    /// Seconds into the phase.
    elapsed: f32,
    /// Whether the strike in progress has already hurt the player.
    struck: bool,
    /// Seconds of the cooldown left. The first step of a strike sets it to the row's cooldown; it
    /// runs down by a step in each alert step and in no other; sinking and a reset clear it, and
    /// a flinch leaves it as it is.
    cooldown_left: f32,
    /// Seconds since the last blow, counted in the steps in which the world acts: the blow's own
    /// step counts as one. Infinite when the monster has taken none.
    since_blow: f32,
    /// How strong that blow was, from 0 to 1; 0 when the monster has taken none.
    blow_strength: f32,
}

impl Monster {
    /// The monster of a spawn marker, unaware at its post.
    pub fn new(spawn: &MonsterSpawn) -> Monster {
        let stats = stats(spawn.kind);
        let stand = Stand {
            position: spawn.post,
            yaw: spawn.yaw,
            stride: 0.0,
            gait: 0.0,
        };
        Monster {
            kind: spawn.kind,
            stats,
            post: spawn.post,
            post_yaw: spawn.yaw,
            patrol: spawn.patrol.clone(),
            next: loop_start(&spawn.patrol),
            now: stand,
            before: stand,
            attack: 0,
            windup: stats.attacks[0].windup,
            health: stats.health,
            phase: MonsterPhase::Sleeping,
            elapsed: 0.0,
            struck: false,
            cooldown_left: 0.0,
            since_blow: f32::INFINITY,
            blow_strength: 0.0,
        }
    }

    pub fn kind(&self) -> MonsterKind {
        self.kind
    }

    pub fn stats(&self) -> &'static MonsterStats {
        self.stats
    }

    pub fn phase(&self) -> MonsterPhase {
        self.phase
    }

    pub fn position(&self) -> Vec3 {
        self.now.position
    }

    pub fn yaw(&self) -> f32 {
        self.now.yaw
    }

    /// Where it stands and how it walks at the end of the last step.
    pub fn stand(&self) -> Stand {
        self.now
    }

    /// The same at the end of the step before.
    pub fn stand_before(&self) -> Stand {
        self.before
    }

    /// Whether its attack in progress, or its last, is a sweep.
    pub fn sweeps(&self) -> bool {
        matches!(self.current_attack().shape, Shape::Arc(_))
    }

    fn current_attack(&self) -> &'static Attack {
        &self.stats.attacks[self.attack]
    }

    /// Makes the last step's stand the one before it too, so that a monster that no step moves is
    /// drawn still between the two.
    pub fn hold(&mut self) {
        self.before = self.now;
    }

    pub fn health(&self) -> f32 {
        self.health
    }

    /// Seconds into the phase.
    pub fn elapsed(&self) -> f32 {
        self.elapsed
    }

    /// Seconds since the monster's last blow, counted in the steps in which the world acts;
    /// infinite when it has taken none.
    pub fn since_blow(&self) -> f32 {
        self.since_blow
    }

    /// How strong the monster's last blow was, from 0 to 1; 0 when it has taken none.
    pub fn blow_strength(&self) -> f32 {
        self.blow_strength
    }

    /// How long the phase lasts, in seconds; 0 for a phase that lasts until something happens.
    pub fn length(&self) -> f32 {
        match self.phase {
            MonsterPhase::Rising => self.stats.rise,
            MonsterPhase::Windup => self.windup,
            MonsterPhase::Strike => self.current_attack().strike,
            MonsterPhase::Recovery => self.current_attack().recovery,
            MonsterPhase::Flinch => FLINCH_TIME,
            MonsterPhase::Sinking => self.stats.sink,
            MonsterPhase::Dying => self.stats.fall,
            MonsterPhase::Sleeping
            | MonsterPhase::Alert
            | MonsterPhase::Returning
            | MonsterPhase::Gone => 0.0,
        }
    }

    /// Whether the monster is dead: falling or gone.
    pub fn is_dead(&self) -> bool {
        matches!(self.phase, MonsterPhase::Dying | MonsterPhase::Gone)
    }

    /// Whether the monster recovers (after a strike or in a flinch) and so takes the bonus.
    pub fn is_recovering(&self) -> bool {
        matches!(self.phase, MonsterPhase::Recovery | MonsterPhase::Flinch)
    }

    /// The circle the monster is on the ground plan: the player cannot enter it. A sleeping mound
    /// has one; a dead monster has none.
    pub fn circle(&self) -> Option<Circle> {
        (!self.is_dead()).then(|| Circle {
            centre: plan(self.now.position),
            radius: self.kind.radius(),
        })
    }

    fn turn_toward(&mut self, point: Vec2) {
        let offset = point - plan(self.now.position);
        if offset.length() < 1e-4 {
            return;
        }
        self.turn_to(yaw_of(offset.normalize()));
    }

    fn turn_to(&mut self, yaw: f32) {
        let most = self.stats.turn_degrees.to_radians() * STEP;
        let gap = wrap(yaw - self.now.yaw);
        self.now.yaw = wrap(self.now.yaw + gap.clamp(-most, most));
    }

    /// Whether the player is within the attack's aim to either side of where the monster faces.
    fn aimed_at(&self, player: Vec2, attack: &Attack) -> bool {
        within_arc(
            plan(self.now.position),
            self.now.yaw,
            player,
            attack.aim_degrees,
        )
    }

    /// Whether a walker notices a player `distance` metres off: near enough, and no solid thing
    /// on the line between them.
    fn sees(&self, around: &Surroundings<'_>, player: Vec2, distance: f32) -> bool {
        let ground = &around.ground;
        distance <= self.stats.wake_distance
            && !ground
                .colliders
                .blocks_sight(plan(self.now.position), player, ground.gate)
    }

    /// One step straight toward `target` at `speed`, up to `short` metres of it, once the monster
    /// faces within a quarter turn of it. Returns the share of a whole step that it covered.
    fn walk_toward(
        &mut self,
        around: &Surroundings<'_>,
        player: Vec2,
        target: Vec2,
        speed: f32,
        short: f32,
    ) -> f32 {
        let from = plan(self.now.position);
        let offset = target - from;
        let left = offset.length() - short;
        if left <= ARRIVED {
            return 0.0;
        }
        let way = offset.normalize();
        if forward_of(self.now.yaw).dot(way) < 0.0 {
            return 0.0;
        }
        let most = speed * STEP;
        let mut others = around.others.to_vec();
        others.push(Circle {
            centre: player,
            radius: PLAYER_RADIUS,
        });
        let ground = &around.ground;
        let to = ground.walk(from, way * left.min(most), self.kind.radius(), &others);
        let moved = from.distance(to);
        self.now.position = Vec3::new(to.x, ground.height(to), to.y);
        self.now.stride += moved;
        (moved / most).min(1.0)
    }

    /// The unaware walker's step round its loop. Returns the share of a whole step that it
    /// covered.
    fn patrol_a_step(&mut self, around: &Surroundings<'_>, player: Vec2) -> f32 {
        let (Some(legs), Some(&point)) = (self.stats.legs, self.patrol.get(self.next)) else {
            return 0.0;
        };
        let target = plan(point);
        self.turn_toward(target);
        let share = self.walk_toward(around, player, target, legs.patrol_speed, 0.0);
        if plan(self.now.position).distance(target) <= ARRIVED {
            self.next = (self.next + 1) % self.patrol.len();
        }
        share
    }

    /// The returning walker's step: back to its post, then round to the way the post faces, where
    /// it begins to lower its weapon. Returns the share of a whole step that it covered.
    fn return_a_step(&mut self, around: &Surroundings<'_>, player: Vec2) -> f32 {
        let Some(legs) = self.stats.legs else {
            return 0.0;
        };
        let post = plan(self.post);
        if plan(self.now.position).distance(post) > ARRIVED {
            self.turn_toward(post);
            return self.walk_toward(around, player, post, legs.speed, 0.0);
        }
        self.turn_to(self.post_yaw);
        if wrap(self.post_yaw - self.now.yaw).abs() < 1e-4 {
            self.now.yaw = self.post_yaw;
            self.enter(MonsterPhase::Sinking);
            self.elapsed = 0.0;
        }
        0.0
    }

    /// A walker that was lowering its weapon raises it again from where it is: [`Rise`] at one
    /// less the share of the lowering that is done is the same pose.
    ///
    /// [`Rise`]: MonsterPhase::Rising
    fn raise_again(&mut self) {
        let lowered = (self.elapsed / self.stats.sink).min(1.0);
        self.enter(MonsterPhase::Rising);
        self.elapsed = self.stats.rise * (1.0 - lowered);
    }

    /// Whether `elapsed` has reached the phase's time; the remainder carries on.
    fn done(&mut self) -> bool {
        if self.elapsed < self.length() - TIME_SLACK {
            return false;
        }
        self.elapsed = (self.elapsed - self.length()).max(0.0);
        true
    }

    fn enter(&mut self, phase: MonsterPhase) {
        self.phase = phase;
        self.struck = false;
    }

    /// Goes on by one step with the player's circle at `player`. When `acting` is false (a
    /// conversation) nothing advances.
    pub fn advance(&mut self, around: &Surroundings<'_>, player: Vec2, acting: bool) -> Cues {
        let mut cues = Cues::default();
        self.hold();
        if !acting {
            return cues;
        }
        let distance = player.distance(plan(self.now.position));
        let stats = self.stats;
        let walks = stats.legs.is_some();
        let mut walked = 0.0;
        self.elapsed += STEP;
        self.since_blow += STEP;
        match self.phase {
            MonsterPhase::Sleeping => {
                self.elapsed = 0.0;
                let noticed = if walks {
                    self.sees(around, player, distance)
                } else {
                    distance <= stats.wake_distance
                };
                if noticed {
                    self.enter(MonsterPhase::Rising);
                    cues.rose = true;
                } else {
                    walked = self.patrol_a_step(around, player);
                }
            }
            MonsterPhase::Rising => {
                if self.done() {
                    self.enter(MonsterPhase::Alert);
                }
            }
            MonsterPhase::Alert => {
                self.elapsed = 0.0;
                if distance > stats.sink_distance {
                    self.enter(if walks {
                        MonsterPhase::Returning
                    } else {
                        MonsterPhase::Sinking
                    });
                    self.cooldown_left = 0.0;
                } else {
                    self.turn_toward(player);
                    // The cooldown is over in the step that brings it to 0, within the same slack
                    // as a phase's time (`Monster::done`), so a cooldown of 1.0 s lasts 60 alert
                    // steps. The aim is judged after the turn: the step that brings the player
                    // within it is the step that rears.
                    self.cooldown_left = (self.cooldown_left - STEP).max(0.0);
                    let ready = stats
                        .attacks
                        .iter()
                        .position(|attack| distance <= attack.within)
                        .filter(|&index| {
                            self.cooldown_left <= TIME_SLACK
                                && self.aimed_at(player, &stats.attacks[index])
                        });
                    if let Some(index) = ready {
                        self.wind_up(index);
                        cues.windup = true;
                    } else if let Some(legs) = stats.legs {
                        walked = self.walk_toward(
                            around,
                            player,
                            player,
                            legs.speed,
                            legs.stop_distance,
                        );
                    }
                }
            }
            MonsterPhase::Windup => {
                // No turn from the first step of the windup to the last of the strike: the player
                // can step out of the line it has taken.
                if self.done() {
                    self.enter(MonsterPhase::Strike);
                    self.cooldown_left = self.current_attack().cooldown;
                    cues.strike = true;
                    self.strike_at(player, &mut cues);
                }
            }
            MonsterPhase::Strike => {
                self.strike_at(player, &mut cues);
                if self.done() {
                    self.enter(MonsterPhase::Recovery);
                }
            }
            MonsterPhase::Recovery | MonsterPhase::Flinch => {
                if self.done() {
                    self.enter(MonsterPhase::Alert);
                }
            }
            MonsterPhase::Returning => {
                self.elapsed = 0.0;
                if self.sees(around, player, distance) {
                    self.enter(MonsterPhase::Alert);
                } else {
                    walked = self.return_a_step(around, player);
                }
            }
            MonsterPhase::Sinking => {
                if walks && self.sees(around, player, distance) {
                    self.raise_again();
                    cues.rose = true;
                } else if self.done() {
                    self.enter(MonsterPhase::Sleeping);
                    self.next = loop_start(&self.patrol);
                }
            }
            MonsterPhase::Dying => {
                if self.done() {
                    self.enter(MonsterPhase::Gone);
                }
            }
            MonsterPhase::Gone => self.elapsed = 0.0,
        }
        let most = STEP / WALK_EASE_TIME;
        self.now.gait += (walked - self.now.gait).clamp(-most, most);
        cues
    }

    /// Begins the windup of attack `index`, which takes the row's share of its time when the
    /// monster's health is under half.
    fn wind_up(&mut self, index: usize) {
        self.attack = index;
        let hurt = self.health < self.stats.health / 2.0;
        let share = if hurt { self.stats.hurt_windup } else { 1.0 };
        self.windup = self.current_attack().windup * share;
        self.enter(MonsterPhase::Windup);
    }

    /// The strike against the player's circle, from the attack's impact time on, once for each
    /// strike. The circle touches a lane when its centre lies ahead of the monster's, no further
    /// along where it faces than the reach plus the player's radius, and no further to either side
    /// than half the lane's width plus that radius; it touches an arc when the distance between
    /// the centres is at most the reach plus that radius and the player lies inside the arc's
    /// angle.
    fn strike_at(&mut self, player: Vec2, cues: &mut Cues) {
        let attack = self.current_attack();
        if self.struck || self.elapsed < attack.impact - TIME_SLACK {
            return;
        }
        let centre = plan(self.now.position);
        let offset = player - centre;
        let reach = attack.reach + PLAYER_RADIUS;
        let inside = match attack.shape {
            Shape::Lane(width) => {
                let ahead = forward_of(self.now.yaw);
                (0.0..=reach).contains(&offset.dot(ahead))
                    && offset.perp_dot(ahead).abs() <= width / 2.0 + PLAYER_RADIUS
            }
            Shape::Arc(degrees) => {
                offset.length() <= reach && within_arc(centre, self.now.yaw, player, degrees / 2.0)
            }
        };
        if inside {
            self.struck = true;
            cues.hit = Some((attack.damage, attack.damage_kind));
        }
    }

    /// Takes a hit of `damage`. `flinch` is whether the swing was hard enough to stagger. A
    /// sleeping monster wakes and does not flinch; one that is rising or sinking does not flinch
    /// either (a walker lowering its weapon raises it again); a walker on its way back is alert
    /// at once, or flinches; one that is up flinches when the swing is hard enough and its kind
    /// can, which cancels its windup or strike and makes it recover for [`FLINCH_TIME`]. A dead monster takes
    /// nothing. A hit never touches the cooldown: a flinch that cuts a strike or a recovery leaves
    /// the whole cooldown, and one of an alert or winding monster sets none.
    pub fn take_hit(&mut self, damage: f32, flinch: bool) -> Struck {
        let mut outcome = Struck::default();
        if self.is_dead() {
            return outcome;
        }
        self.health = (self.health - damage.max(0.0)).max(0.0);
        if self.health <= 0.0 {
            self.enter(MonsterPhase::Dying);
            self.elapsed = 0.0;
            outcome.died = true;
            return outcome;
        }
        match self.phase {
            MonsterPhase::Sleeping => {
                self.enter(MonsterPhase::Rising);
                self.elapsed = 0.0;
                outcome.woke = true;
            }
            MonsterPhase::Sinking if self.stats.legs.is_some() => {
                self.raise_again();
                outcome.woke = true;
            }
            MonsterPhase::Alert
            | MonsterPhase::Windup
            | MonsterPhase::Strike
            | MonsterPhase::Returning
                if flinch && can_flinch(self.kind) =>
            {
                self.enter(MonsterPhase::Flinch);
                self.elapsed = 0.0;
                outcome.flinched = true;
            }
            MonsterPhase::Returning => {
                self.enter(MonsterPhase::Alert);
                self.elapsed = 0.0;
            }
            // A flinch never shortens a recovery that is already running: the monster keeps the
            // longer of what is left of it and the flinch's time.
            MonsterPhase::Recovery | MonsterPhase::Flinch
                if flinch
                    && can_flinch(self.kind)
                    && self.length() - self.elapsed < FLINCH_TIME =>
            {
                self.enter(MonsterPhase::Flinch);
                self.elapsed = 0.0;
                outcome.flinched = true;
            }
            _ => {}
        }
        outcome
    }

    /// Marks a blow of `strength` (from 0 to 1, as `blow_strength` in `combat.rs` gives it) that
    /// landed in this step, whatever [`Monster::take_hit`] made of it: a glancing blow, a killing
    /// one and one on a sleeper are marked alike. A later blow replaces the mark. The game calls it
    /// for each monster a swing reaches, before the monsters act, so that step ages the mark by one
    /// step: `take_hit` marks nothing.
    pub fn mark_blow(&mut self, strength: f32) {
        self.since_blow = 0.0;
        self.blow_strength = strength.clamp(0.0, 1.0);
    }

    /// The player died: a living monster is whole again and back at its post, unaware, its loop
    /// begun again; a dead one stays dead (one still falling is gone). Either takes no mark of a
    /// blow with it.
    pub fn reset(&mut self) {
        self.cooldown_left = 0.0;
        self.since_blow = f32::INFINITY;
        self.blow_strength = 0.0;
        if self.is_dead() {
            self.enter(MonsterPhase::Gone);
            self.elapsed = 0.0;
            return;
        }
        self.health = self.stats.health;
        self.now = Stand {
            position: self.post,
            yaw: self.post_yaw,
            stride: 0.0,
            gait: 0.0,
        };
        self.hold();
        self.next = loop_start(&self.patrol);
        self.enter(MonsterPhase::Sleeping);
        self.elapsed = 0.0;
    }
}

/// The point of a loop that a walker at its start walks toward: the loop begins at the post.
fn loop_start(patrol: &[Vec3]) -> usize {
    usize::from(patrol.len() > 1)
}

/// A point of the ground plan.
fn plan(point: Vec3) -> Vec2 {
    Vec2::new(point.x, point.z)
}

#[cfg(test)]
impl Monster {
    /// Puts the monster in a phase at a place, facing a yaw, for a test, with no cooldown.
    pub(super) fn put(&mut self, position: Vec3, yaw: f32, phase: MonsterPhase) {
        self.now.position = position;
        self.now.yaw = yaw;
        self.hold();
        self.phase = phase;
        self.elapsed = 0.0;
        self.struck = false;
        self.cooldown_left = 0.0;
    }

    /// [`Monster::advance`] on flat open ground with no other monster.
    pub(super) fn step(&mut self, player: Vec2, acting: bool) -> Cues {
        static OPEN: std::sync::OnceLock<tests::Field> = std::sync::OnceLock::new();
        let field = OPEN.get_or_init(|| tests::Field::new(Vec::new()));
        self.advance(&field.around(), player, acting)
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::PI;

    use super::*;
    use crate::art::walkers::{
        HUSK_IMPACT, HUSK_REACH, WARDEN_SMASH_IMPACT, WARDEN_SMASH_REACH, WARDEN_SWEEP_IMPACT,
        WARDEN_SWEEP_REACH, WARDEN_SWEEP_SIDE,
    };
    use crate::world::colliders::{Colliders, GateState, OrientedBox};
    use crate::world::stairs::{Stairs, Step};
    use crate::world::terrain::Terrain;

    /// Open ground for a test, level at the height of [`spawn`]'s post, with the solid circles
    /// given.
    pub(super) struct Field {
        terrain: Terrain,
        stairs: Stairs,
        colliders: Colliders,
    }

    impl Field {
        pub(super) fn new(circles: Vec<Circle>) -> Field {
            // The gate's slab lies in a corner that no test walks to.
            let slab = OrientedBox::from_yaw(Vec2::new(5.0, 5.0), Vec2::new(1.65, 0.3), 0.0);
            Field {
                terrain: Terrain::from_fn(|_, _| 5.0),
                stairs: Stairs::default(),
                colliders: Colliders::new(circles, Vec::new(), slab),
            }
        }

        pub(super) fn around(&self) -> Surroundings<'_> {
            Surroundings {
                ground: Ground {
                    terrain: &self.terrain,
                    stairs: &self.stairs,
                    colliders: &self.colliders,
                    gate: GateState::Shut,
                },
                others: &[],
            }
        }
    }

    /// The angle in radians from the facing `yaw` of a monster at `from` to the direction of
    /// `to`, within -PI to PI.
    fn gap(from: Vec2, yaw: f32, to: Vec2) -> f32 {
        wrap(yaw_of((to - from).normalize()) - yaw).clamp(-PI, PI)
    }

    fn spawn() -> MonsterSpawn {
        MonsterSpawn {
            kind: MonsterKind::Mawworm,
            post: Vec3::new(100.0, 5.0, 100.0),
            yaw: 0.0,
            patrol: Vec::new(),
        }
    }

    fn worm() -> Monster {
        Monster::new(&spawn())
    }

    /// A walker of `kind` at the post of [`spawn`], facing north.
    fn walker(kind: MonsterKind) -> Monster {
        Monster::new(&MonsterSpawn { kind, ..spawn() })
    }

    /// The player's circle at `metres` from the worm, north of it (yaw 0 faces north, -z).
    fn player_at(metres: f32) -> Vec2 {
        Vec2::new(100.0, 100.0 - metres)
    }

    /// Steps until `phase` is left or 1000 steps pass; returns the steps taken and whether a
    /// strike hurt the player in any of them.
    fn steps_in_phase_hurt(monster: &mut Monster, player: Vec2) -> (usize, bool) {
        let phase = monster.phase();
        let (mut steps, mut hurt) = (0, false);
        while monster.phase() == phase && steps < 1000 {
            hurt |= monster.step(player, true).hit.is_some();
            steps += 1;
        }
        (steps, hurt)
    }

    /// Steps until `phase` is left; returns the steps taken.
    fn steps_in_phase(monster: &mut Monster, player: Vec2) -> usize {
        steps_in_phase_hurt(monster, player).0
    }

    fn seconds(steps: usize) -> f32 {
        steps as f32 * STEP
    }

    /// The player's circle `metres` from the worm, `degrees` clockwise from north (90 is east).
    fn player_toward(degrees: f32, metres: f32) -> Vec2 {
        let radians = degrees.to_radians();
        Vec2::new(
            100.0 + metres * radians.sin(),
            100.0 - metres * radians.cos(),
        )
    }

    /// Steps until a step begins a windup and returns the steps taken, that one included; panics
    /// when none does in 1000 steps.
    fn steps_to_windup(monster: &mut Monster, player: Vec2) -> usize {
        for steps in 1..=1000 {
            if monster.step(player, true).windup {
                return steps;
            }
        }
        panic!("no windup in 1000 steps");
    }

    /// A worm that has wound up, struck and recovered with the player at `player`, and is alert
    /// again with the whole of its cooldown still to run.
    fn recovered(player: Vec2) -> Monster {
        let mut worm = worm();
        worm.put(spawn().post, 0.0, MonsterPhase::Windup);
        for _ in 0..3 {
            steps_in_phase(&mut worm, player);
        }
        assert_eq!(worm.phase(), MonsterPhase::Alert);
        worm
    }

    #[test]
    fn the_mawworm_row_is_the_one_of_gameplay_md() {
        let row = stats(MonsterKind::Mawworm);
        assert_eq!((row.health, row.weakness), (40.0, [1.0, 1.0, 1.3]));
        assert_eq!(row.attacks.len(), 1);
        let bite = row.attacks[0];
        assert_eq!(
            (
                row.wake_distance,
                row.rise,
                row.turn_degrees,
                bite.within,
                bite.aim_degrees
            ),
            (7.0, 0.8, 120.0, 3.0, 10.0)
        );
        assert_eq!(
            (
                bite.windup,
                bite.strike,
                bite.impact,
                bite.recovery,
                bite.cooldown
            ),
            (0.8, 0.2, 0.2, 1.0, 1.0)
        );
        // A strike is judged only while it lasts, so an impact time past its end would never hurt.
        assert!(bite.impact >= 0.0 && bite.impact <= bite.strike);
        // The strike hurts what the picture shows it land on: the art's landed worm.
        assert_eq!(
            (bite.reach, bite.shape),
            (3.0, Shape::Lane(crate::art::creatures::MAWWORM_WIDTH))
        );
        assert_eq!(bite.reach, crate::art::creatures::MAWWORM_REACH);
        assert_eq!(crate::art::creatures::MAWWORM_WIDTH, 0.8);
        assert_eq!((bite.damage, bite.damage_kind), (14.0, DamageKind::Hit));
        assert_eq!((row.sink_distance, row.sink, row.fall), (9.0, 0.8, 1.5));
        assert_eq!(row.legs, None, "it is rooted");
        assert_eq!(MonsterKind::Mawworm.radius(), 0.6);
    }

    #[test]
    fn the_walkers_rows_are_the_ones_of_gameplay_md() {
        let husk = stats(MonsterKind::Husk);
        let warden = stats(MonsterKind::HollowWarden);
        assert_eq!((husk.health, husk.weakness), (80.0, [0.8, 1.3, 0.6]));
        assert_eq!((warden.health, warden.weakness), (260.0, [0.6, 1.0, 0.5]));
        assert_eq!((husk.wake_distance, husk.sink_distance), (12.0, 20.0));
        assert_eq!((warden.wake_distance, warden.sink_distance), (14.0, 24.0));
        for row in [husk, warden] {
            assert_eq!(
                (row.rise, row.turn_degrees, row.sink, row.fall),
                (0.5, 120.0, 0.5, 1.5)
            );
        }
        assert_eq!((husk.hurt_windup, warden.hurt_windup), (1.0, 0.75));
        let legs = |row: &MonsterStats| {
            let legs = row.legs.expect("it walks");
            (legs.speed, legs.patrol_speed, legs.stop_distance)
        };
        assert_eq!(legs(husk), (1.6, 0.8, 2.0));
        assert_eq!(legs(warden), (1.3, 1.3, 3.0));
        assert_eq!(MonsterKind::Husk.radius(), 0.4);
        assert_eq!(MonsterKind::HollowWarden.radius(), 0.7);
        let numbers = |attack: &Attack| {
            [
                attack.within,
                attack.aim_degrees,
                attack.windup,
                attack.strike,
                attack.recovery,
                attack.cooldown,
                attack.reach,
                attack.damage,
            ]
        };
        assert_eq!((husk.attacks.len(), warden.attacks.len()), (1, 2));
        let [swing, smash, sweep] = [&husk.attacks[0], &warden.attacks[0], &warden.attacks[1]];
        assert_eq!(numbers(swing), [2.1, 15.0, 0.9, 0.25, 1.2, 0.8, 1.8, 18.0]);
        assert_eq!(numbers(smash), [2.4, 15.0, 1.2, 0.3, 1.4, 1.0, 3.2, 38.0]);
        assert_eq!(numbers(sweep), [3.1, 45.0, 0.9, 0.3, 1.0, 1.0, 3.6, 26.0]);
        assert_eq!(
            [swing.shape, smash.shape, sweep.shape],
            [Shape::Lane(0.6), Shape::Lane(1.0), Shape::Arc(150.0)]
        );
        assert_eq!(
            [swing.damage_kind, smash.damage_kind, sweep.damage_kind],
            [DamageKind::Hit, DamageKind::Hit, DamageKind::Slash]
        );
    }

    #[test]
    fn the_walkers_strike_when_and_where_the_art_shows_their_weapons_land() {
        let husk = stats(MonsterKind::Husk);
        let warden = stats(MonsterKind::HollowWarden);
        let swing = husk.attack(false);
        let [smash, sweep] = [warden.attack(false), warden.attack(true)];
        assert_eq!(husk.attack(true), swing, "the husk has no sweep");
        assert!(matches!(sweep.shape, Shape::Arc(_)) && smash != sweep);
        for (attack, reach, share) in [
            (swing, HUSK_REACH, HUSK_IMPACT),
            (smash, WARDEN_SMASH_REACH, WARDEN_SMASH_IMPACT),
            (sweep, WARDEN_SWEEP_REACH, WARDEN_SWEEP_IMPACT),
        ] {
            assert_eq!(attack.reach, reach);
            assert!(
                (attack.impact / attack.strike - share).abs() < 1e-5,
                "it lands at {} of its strike, the art at {share}",
                attack.impact / attack.strike
            );
        }
        let Shape::Arc(degrees) = sweep.shape else {
            panic!("the sweep is an arc");
        };
        assert!((degrees / 2.0 - WARDEN_SWEEP_SIDE.to_degrees()).abs() < 1e-3);
    }

    /// Steps a monster `steps` times on `field` with the player at `player`.
    fn go(monster: &mut Monster, field: &Field, player: Vec2, steps: usize) {
        for _ in 0..steps {
            monster.advance(&field.around(), player, true);
        }
    }

    /// How far the monster stands from its post, on the ground plan.
    fn from_post(monster: &Monster) -> f32 {
        plan(monster.position()).distance(plan(spawn().post))
    }

    #[test]
    fn a_walker_notices_the_player_within_its_distance_with_no_solid_thing_between() {
        for (kind, within) in [(MonsterKind::Husk, 12.0), (MonsterKind::HollowWarden, 14.0)] {
            let mut monster = walker(kind);
            for _ in 0..120 {
                assert_eq!(
                    monster.step(player_at(within + 0.01), true),
                    Cues::default()
                );
            }
            assert_eq!(monster.phase(), MonsterPhase::Sleeping);
            assert_eq!(monster.position(), spawn().post, "it stands");
            assert!(monster.step(player_at(within), true).rose, "{kind:?}");
            assert_eq!(monster.phase(), MonsterPhase::Rising);
        }
        // A trunk on the line between them hides the player; one to the side of it does not.
        let trunk = |x: f32| {
            Field::new(vec![Circle {
                centre: Vec2::new(x, 96.0),
                radius: 0.5,
            }])
        };
        let mut husk = walker(MonsterKind::Husk);
        go(&mut husk, &trunk(100.0), player_at(8.0), 120);
        assert_eq!(husk.phase(), MonsterPhase::Sleeping);
        go(&mut husk, &trunk(101.0), player_at(8.0), 1);
        assert_eq!(husk.phase(), MonsterPhase::Rising);
        // A hit it does not see coming wakes it all the same.
        let mut husk = walker(MonsterKind::Husk);
        assert!(husk.take_hit(5.0, true).woke);
        assert_eq!(husk.phase(), MonsterPhase::Rising);
    }

    #[test]
    fn a_walker_brings_its_weapon_up_for_half_a_second_without_moving() {
        for kind in [MonsterKind::Husk, MonsterKind::HollowWarden] {
            let mut monster = walker(kind);
            let player = player_at(10.0);
            monster.step(player, true);
            assert_eq!(steps_in_phase(&mut monster, player), 30, "{kind:?}");
            assert_eq!(monster.phase(), MonsterPhase::Alert);
            assert_eq!(monster.position(), spawn().post);
            assert_eq!(monster.stand().gait, 0.0);
        }
    }

    #[test]
    fn a_walker_turns_before_it_walks_then_walks_at_its_speed_up_to_its_stopping_distance() {
        let field = Field::new(Vec::new());
        for (kind, speed, stop) in [
            (MonsterKind::Husk, 1.6, 2.0),
            (MonsterKind::HollowWarden, 1.3, 3.0),
        ] {
            let mut monster = walker(kind);
            // Facing south with the player to the north: it must turn a quarter round first.
            monster.put(spawn().post, PI, MonsterPhase::Alert);
            monster.cooldown_left = 100.0;
            let player = player_at(10.0);
            go(&mut monster, &field, player, 44);
            assert_eq!(monster.position(), spawn().post, "{kind:?} turns first");
            go(&mut monster, &field, player, 3);
            assert!(from_post(&monster) > 0.0, "{kind:?} then walks");
            go(&mut monster, &field, player, 60);
            let before = from_post(&monster);
            go(&mut monster, &field, player, 60);
            let walked = from_post(&monster) - before;
            assert!(
                (walked - speed).abs() < 0.02,
                "{kind:?}: {walked} m in a second"
            );
            assert!((monster.stand().gait - 1.0).abs() < 0.01);
            assert!((monster.stand().stride - from_post(&monster)).abs() < 0.01);
            go(&mut monster, &field, player, 600);
            let off = plan(monster.position()).distance(player);
            assert!((off - stop).abs() < 0.01, "{kind:?} stops {off} m short");
            assert_eq!(monster.stand().gait, 0.0, "and stands");
            assert_eq!(monster.position().y, 5.0, "on the ground");
        }
    }

    #[test]
    fn a_walkers_gait_eases_in_over_a_fifth_of_a_second_and_it_keeps_the_stand_before() {
        let mut husk = walker(MonsterKind::Husk);
        husk.put(spawn().post, 0.0, MonsterPhase::Alert);
        let player = player_at(10.0);
        for _ in 0..6 {
            husk.step(player, true);
        }
        let (now, before) = (husk.stand(), husk.stand_before());
        assert!((now.gait - 0.5).abs() < 1e-4, "{}", now.gait);
        assert!((now.gait - before.gait - STEP / 0.2).abs() < 1e-4);
        assert!((now.stride - before.stride - 1.6 * STEP).abs() < 1e-4);
        assert!((before.position.z - now.position.z - 1.6 * STEP).abs() < 1e-4);
        // A step in which the world does not act leaves it where it is, with nothing to move
        // between in the picture.
        for _ in 0..60 {
            husk.step(player, false);
        }
        assert_eq!(husk.stand(), now);
        assert_eq!(husk.stand_before(), now);
    }

    #[test]
    fn a_walker_slides_round_a_trunk_on_its_way() {
        let trunk = Circle {
            centre: Vec2::new(100.25, 96.0),
            radius: 0.4,
        };
        let field = Field::new(vec![trunk]);
        let mut husk = walker(MonsterKind::Husk);
        husk.put(spawn().post, 0.0, MonsterPhase::Alert);
        husk.cooldown_left = 100.0;
        let player = player_at(8.0);
        for step in 0..600 {
            husk.advance(&field.around(), player, true);
            let off = plan(husk.position()).distance(trunk.centre);
            assert!(off >= 0.8 - 1e-3, "inside the trunk at step {step}: {off}");
        }
        let off = plan(husk.position()).distance(player);
        assert!((off - 2.0).abs() < 0.01, "it got round: {off} m short");
    }

    #[test]
    fn a_walker_climbs_a_tread_and_stands_on_it() {
        let mut field = Field::new(Vec::new());
        field.stairs = Stairs::new(vec![Step {
            area: OrientedBox::new(Vec2::new(100.0, 94.0), Vec2::new(2.0, 3.0), Vec2::Y),
            top: 5.2,
        }]);
        let mut husk = walker(MonsterKind::Husk);
        husk.put(spawn().post, 0.0, MonsterPhase::Alert);
        husk.cooldown_left = 100.0;
        go(&mut husk, &field, player_at(10.0), 600);
        assert_eq!(husk.position().y, 5.2);
    }

    /// The steps of an attack's three phases, from the step that reared, and every hit in them.
    fn attack_through(monster: &mut Monster, player: Vec2) -> ([usize; 3], Vec<(f32, DamageKind)>) {
        let mut steps = [0; 3];
        let mut hits = Vec::new();
        for (slot, phase) in [
            MonsterPhase::Windup,
            MonsterPhase::Strike,
            MonsterPhase::Recovery,
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(monster.phase(), phase);
            while monster.phase() == phase && steps[slot] < 1000 {
                hits.extend(monster.step(player, true).hit);
                steps[slot] += 1;
            }
        }
        (steps, hits)
    }

    #[test]
    fn a_husk_strikes_within_2_1_m_and_the_warden_smashes_near_and_sweeps_farther_out() {
        for (kind, metres, sweep, times, hit) in [
            (
                MonsterKind::Husk,
                2.1,
                false,
                [54, 15, 72],
                (18.0, DamageKind::Hit),
            ),
            (
                MonsterKind::HollowWarden,
                2.39,
                false,
                [72, 18, 84],
                (38.0, DamageKind::Hit),
            ),
            (
                MonsterKind::HollowWarden,
                2.45,
                true,
                [54, 18, 60],
                (26.0, DamageKind::Slash),
            ),
            (
                MonsterKind::HollowWarden,
                3.1,
                true,
                [54, 18, 60],
                (26.0, DamageKind::Slash),
            ),
        ] {
            let mut monster = walker(kind);
            monster.put(spawn().post, 0.0, MonsterPhase::Alert);
            let player = player_at(metres);
            assert!(monster.step(player, true).windup, "{kind:?} at {metres} m");
            assert_eq!(monster.sweeps(), sweep, "{kind:?} at {metres} m");
            let (steps, hits) = attack_through(&mut monster, player);
            assert_eq!(steps, times, "{kind:?} at {metres} m");
            assert_eq!(hits, [hit], "{kind:?} at {metres} m, once");
            assert_eq!(monster.phase(), MonsterPhase::Alert);
        }
        // Beyond its distance it walks on instead.
        for (kind, metres) in [(MonsterKind::Husk, 2.12), (MonsterKind::HollowWarden, 3.12)] {
            let mut monster = walker(kind);
            monster.put(spawn().post, 0.0, MonsterPhase::Alert);
            assert!(!monster.step(player_at(metres), true).windup, "{kind:?}");
        }
        // The smash is aimed within 15 degrees, the sweep within 45.
        for (metres, steps) in [(2.0, 8), (2.8, 1)] {
            let mut warden = walker(MonsterKind::HollowWarden);
            warden.put(spawn().post, 0.0, MonsterPhase::Alert);
            assert_eq!(
                steps_to_windup(&mut warden, player_toward(30.0, metres)),
                steps,
                "30 degrees off at {metres} m"
            );
        }
    }

    /// Whether the attack of `kind` at `attack` in its row hurts a player at `player` when it is
    /// wound up facing north.
    fn hurts(kind: MonsterKind, attack: usize, player: Vec2) -> bool {
        let mut monster = walker(kind);
        monster.put(spawn().post, 0.0, MonsterPhase::Alert);
        monster.wind_up(attack);
        (0..120).any(|_| monster.step(player, true).hit.is_some())
    }

    #[test]
    fn the_sweep_hurts_across_its_arc_and_the_smash_and_the_club_along_their_lanes() {
        const WARDEN: MonsterKind = MonsterKind::HollowWarden;
        for side in [1.0, -1.0] {
            assert!(hurts(WARDEN, 1, player_toward(side * 74.0, 2.0)));
            assert!(!hurts(WARDEN, 1, player_toward(side * 76.0, 2.0)));
        }
        assert!(hurts(WARDEN, 1, player_at(3.6 + PLAYER_RADIUS - 0.02)));
        assert!(!hurts(WARDEN, 1, player_at(3.6 + PLAYER_RADIUS + 0.02)));
        assert!(!hurts(WARDEN, 1, player_at(-2.0)), "not behind it");
        for (kind, reach, half) in [(WARDEN, 3.2, 0.5), (MonsterKind::Husk, 1.8, 0.3)] {
            assert!(hurts(kind, 0, player_at(reach + PLAYER_RADIUS - 0.02)));
            assert!(!hurts(kind, 0, player_at(reach + PLAYER_RADIUS + 0.02)));
            let aside = |metres: f32| Vec2::new(100.0 + metres, 100.0 - 1.5);
            assert!(
                hurts(kind, 0, aside(half + PLAYER_RADIUS - 0.02)),
                "{kind:?}"
            );
            assert!(
                !hurts(kind, 0, aside(half + PLAYER_RADIUS + 0.02)),
                "{kind:?}"
            );
        }
    }

    #[test]
    fn below_half_health_the_wardens_windups_take_three_quarters_of_their_time() {
        for (kind, lost, attack, windup) in [
            (MonsterKind::HollowWarden, 130.0, 0, 72),
            (MonsterKind::HollowWarden, 131.0, 0, 54),
            (MonsterKind::HollowWarden, 131.0, 1, 41),
            (MonsterKind::Husk, 60.0, 0, 54),
        ] {
            let mut monster = walker(kind);
            monster.put(spawn().post, 0.0, MonsterPhase::Alert);
            monster.take_hit(lost, false);
            monster.wind_up(attack);
            assert_eq!(
                steps_in_phase(&mut monster, player_at(2.0)),
                windup,
                "{kind:?} with {lost} lost, attack {attack}"
            );
        }
    }

    #[test]
    fn the_warden_keeps_its_windup_through_a_hard_hit_and_a_husk_does_not() {
        for (kind, flinched) in [
            (MonsterKind::Husk, true),
            (MonsterKind::HollowWarden, false),
        ] {
            let mut monster = walker(kind);
            monster.put(spawn().post, 0.0, MonsterPhase::Windup);
            assert_eq!(monster.take_hit(5.0, true).flinched, flinched, "{kind:?}");
            let phase = if flinched {
                MonsterPhase::Flinch
            } else {
                MonsterPhase::Windup
            };
            assert_eq!(monster.phase(), phase, "{kind:?}");
        }
    }

    #[test]
    fn a_walker_that_loses_the_player_goes_back_to_its_post_and_lowers_its_weapon() {
        for (kind, beyond) in [(MonsterKind::Husk, 20.0), (MonsterKind::HollowWarden, 24.0)] {
            let mut monster = walker(kind);
            monster.take_hit(10.0, false);
            monster.phase = MonsterPhase::Alert;
            // 6 m north of its post.
            monster.now.position.z -= 6.0;
            monster.cooldown_left = 100.0;
            let at_the_edge = player_at(6.0 + beyond);
            monster.step(at_the_edge, true);
            assert_eq!(monster.phase(), MonsterPhase::Alert, "{kind:?}");
            // It walked a step toward him, so that much more is beyond.
            monster.step(player_at(6.0 + beyond + 0.1), true);
            assert_eq!(monster.phase(), MonsterPhase::Returning, "{kind:?}");
            assert_eq!(monster.cooldown_left, 0.0);
            assert_eq!(monster.health(), monster.stats().health - 10.0);
            let far = player_at(60.0);
            let mut steps = 0;
            while monster.phase() == MonsterPhase::Returning && steps < 2000 {
                monster.step(far, true);
                steps += 1;
            }
            assert_eq!(monster.phase(), MonsterPhase::Sinking, "{kind:?}");
            assert!(from_post(&monster) <= ARRIVED, "at its post");
            assert_eq!(monster.yaw(), spawn().yaw, "facing as its post does");
            assert_eq!(steps_in_phase(&mut monster, far), 30);
            assert_eq!(monster.phase(), MonsterPhase::Sleeping);
            assert_eq!(monster.health(), monster.stats().health - 10.0);
        }
    }

    #[test]
    fn a_walker_on_its_way_back_is_alert_at_once_when_it_notices_or_is_hit() {
        for kind in [MonsterKind::Husk, MonsterKind::HollowWarden] {
            let mut monster = walker(kind);
            monster.put(spawn().post, 0.0, MonsterPhase::Returning);
            monster.step(player_at(10.0), true);
            assert_eq!(monster.phase(), MonsterPhase::Alert, "{kind:?} sees him");
            monster.put(spawn().post, 0.0, MonsterPhase::Returning);
            monster.take_hit(5.0, false);
            assert_eq!(monster.phase(), MonsterPhase::Alert, "{kind:?} is hit");
            monster.put(spawn().post, 0.0, MonsterPhase::Returning);
            let flinched = monster.take_hit(5.0, true).flinched;
            assert_eq!(flinched, kind == MonsterKind::Husk, "{kind:?}");
            let phase = if flinched {
                MonsterPhase::Flinch
            } else {
                MonsterPhase::Alert
            };
            assert_eq!(monster.phase(), phase, "{kind:?} is hit hard");
        }
    }

    #[test]
    fn a_walker_that_is_lowering_its_weapon_raises_it_again_from_where_it_is() {
        for hit in [false, true] {
            let mut husk = walker(MonsterKind::Husk);
            husk.put(spawn().post, 0.0, MonsterPhase::Sinking);
            for _ in 0..12 {
                husk.step(player_at(30.0), true);
            }
            assert_eq!(husk.phase(), MonsterPhase::Sinking);
            if hit {
                assert!(husk.take_hit(5.0, true).woke);
            } else {
                assert!(husk.step(player_at(8.0), true).rose);
            }
            assert_eq!(husk.phase(), MonsterPhase::Rising);
            // Lowered by this much, it is that much short of up.
            let lowered = if hit { 12.0 } else { 13.0 } * STEP;
            assert!(
                (husk.elapsed() - (0.5 - lowered)).abs() < 1e-4,
                "{}",
                husk.elapsed()
            );
        }
    }

    #[test]
    fn a_husk_with_a_loop_walks_it_until_it_notices_and_begins_it_again_after_a_reset() {
        let post = spawn().post;
        let patrol = vec![
            post,
            post + Vec3::new(2.0, 0.0, 0.0),
            post + Vec3::new(2.0, 0.0, -2.0),
        ];
        let mut husk = Monster::new(&MonsterSpawn {
            kind: MonsterKind::Husk,
            patrol: patrol.clone(),
            ..spawn()
        });
        let field = Field::new(Vec::new());
        let far = player_at(60.0);
        go(&mut husk, &field, far, 60);
        let walked = husk.stand().stride;
        assert!((walked - 0.8).abs() < 0.02, "{walked} m in a second");
        let mut seen = [0; 3];
        for _ in 0..1500 {
            husk.advance(&field.around(), far, true);
            for (count, point) in seen.iter_mut().zip(&patrol) {
                *count += usize::from(husk.position().distance(*point) < 0.005);
            }
        }
        assert!(
            seen.iter().all(|&count| count > 0),
            "it goes round: {seen:?}"
        );
        assert_eq!(husk.phase(), MonsterPhase::Sleeping);
        husk.reset();
        assert_eq!(
            husk.stand(),
            Stand {
                position: post,
                yaw: 0.0,
                stride: 0.0,
                gait: 0.0
            }
        );
        assert_eq!(husk.stand_before(), husk.stand());
        go(&mut husk, &field, far, 30);
        assert!(husk.position().x > post.x, "toward the loop's second point");
        // Noticing, it stops where it is.
        let near = plan(husk.position()) + Vec2::new(0.0, -5.0);
        husk.advance(&field.around(), near, true);
        let stopped = husk.position();
        go(&mut husk, &field, near, 20);
        assert_eq!(husk.phase(), MonsterPhase::Rising);
        assert_eq!(husk.position(), stopped);
        // Noticing on its way to the third point, it begins the loop again once it is home: toward
        // the second point, not from the post straight to the third.
        husk.reset();
        go(&mut husk, &field, far, 200);
        assert!(husk.position().z < post.z - 0.1, "on the second leg");
        let near = plan(husk.position()) + Vec2::new(0.0, -5.0);
        husk.advance(&field.around(), near, true);
        for _ in 0..600 {
            husk.advance(&field.around(), far, true);
            if husk.phase() == MonsterPhase::Sleeping {
                break;
            }
        }
        assert_eq!(husk.phase(), MonsterPhase::Sleeping);
        go(&mut husk, &field, far, 30);
        let at = husk.position();
        assert!(at.x > post.x && (at.z - post.z).abs() < 0.01, "{at}");
    }

    #[test]
    fn the_warden_is_the_one_kind_that_never_flinches() {
        assert!(can_flinch(MonsterKind::Mawworm));
        assert!(can_flinch(MonsterKind::Husk));
        assert!(!can_flinch(MonsterKind::HollowWarden));
    }

    #[test]
    fn a_worm_sleeps_until_the_player_is_within_seven_metres_then_rises_for_0_8_s() {
        let mut worm = worm();
        for _ in 0..120 {
            let cues = worm.step(player_at(7.01), true);
            assert_eq!(cues, Cues::default());
        }
        assert_eq!(worm.phase(), MonsterPhase::Sleeping);
        let cues = worm.step(player_at(7.0), true);
        assert!(cues.rose);
        assert_eq!(worm.phase(), MonsterPhase::Rising);
        let steps = steps_in_phase(&mut worm, player_at(5.0));
        assert!(
            (seconds(steps) - 0.8).abs() <= STEP + 1e-4,
            "{} s",
            seconds(steps)
        );
        assert_eq!(worm.phase(), MonsterPhase::Alert);
    }

    #[test]
    fn an_alert_worm_faces_the_player_at_120_degrees_a_second() {
        let mut worm = worm();
        worm.put(spawn().post, 0.0, MonsterPhase::Alert);
        // The player stands due east, 5 m away: a quarter turn to the right is 90 degrees, 0.75 s.
        let east = Vec2::new(105.0, 100.0);
        for _ in 0..30 {
            worm.step(east, true);
        }
        let turned = worm.yaw().to_degrees();
        assert!(
            (turned - 60.0).abs() < 0.5,
            "half a second turns 60 degrees: {turned}"
        );
        for _ in 0..30 {
            worm.step(east, true);
        }
        assert!(
            (worm.yaw().to_degrees() - 90.0).abs() < 0.1,
            "and then it faces him"
        );
        assert!(gap(plan(worm.position()), worm.yaw(), east).abs() < 0.01);
    }

    #[test]
    fn a_worm_winds_up_strikes_and_recovers_with_the_times_of_its_row_then_waits_its_cooldown() {
        let mut worm = worm();
        worm.put(spawn().post, 0.0, MonsterPhase::Alert);
        let player = player_at(2.9);
        let cues = worm.step(player, true);
        assert!(cues.windup);
        assert_eq!(worm.phase(), MonsterPhase::Windup);
        let windup = steps_in_phase(&mut worm, player);
        assert!(
            (seconds(windup) - 0.8).abs() <= STEP + 1e-4,
            "{}",
            seconds(windup)
        );
        assert_eq!(worm.phase(), MonsterPhase::Strike);
        let strike = steps_in_phase(&mut worm, player);
        assert!(
            (seconds(strike) - 0.2).abs() <= STEP + 1e-4,
            "{}",
            seconds(strike)
        );
        assert_eq!(worm.phase(), MonsterPhase::Recovery);
        let recovery = steps_in_phase(&mut worm, player);
        assert!(
            (seconds(recovery) - 1.0).abs() <= STEP + 1e-4,
            "{}",
            seconds(recovery)
        );
        assert_eq!(worm.phase(), MonsterPhase::Alert);
        // The player stands in range and in its line all along, yet the cooldown, set by the
        // strike's first step and run down only by alert steps, is 1.0 s of them: 59 steps with
        // no windup, and the windup in the 60th, the one that brings the cooldown to 0.
        for step in 1..60 {
            let cues = worm.step(player, true);
            assert!(!cues.windup, "alert step {step}");
            assert_eq!(worm.phase(), MonsterPhase::Alert, "alert step {step}");
        }
        assert!(worm.step(player, true).windup, "and again at the 60th");
        assert_eq!(worm.phase(), MonsterPhase::Windup);
    }

    #[test]
    fn the_cooldown_runs_down_while_the_worm_turns_and_it_rears_when_both_are_done() {
        // The player went round behind it, 150 degrees off, during the recovery. The worm turns
        // 2 degrees a step, so it needs 70 steps to bring the gap to 10 degrees. They are alert
        // steps, so the 60 of the cooldown run in them and the turn decides: 70 steps (or 71,
        // as in the test of the aim), not the 130 that a cooldown counted after the turn would
        // take.
        let mut worm = recovered(player_at(2.0));
        let steps = steps_to_windup(&mut worm, player_toward(150.0, 2.0));
        assert!((70..=71).contains(&steps), "{steps} steps");
        // And the other way round: the player is still in front of it, so the cooldown decides.
        let mut worm = recovered(player_at(2.0));
        assert_eq!(steps_to_windup(&mut worm, player_at(2.0)), 60);
    }

    #[test]
    fn it_aims_before_it_rears_within_10_degrees_to_either_side() {
        // A worm with no cooldown, the player 2.5 m away, in range, at an angle from where it
        // faces. It turns 2 degrees a step toward the player, to either side, and rears in the
        // step that brings the gap to 10 degrees or less, the turn of that step included: the
        // player 11 degrees off is 9 off after the first turn, so the first step rears, where a
        // worm that judged its aim before the turn would rear in the second. Each angle here
        // clears the edge by at least a degree, so the rounding of the arithmetic cannot decide
        // the count; 89 and 91 degrees are the two neighbours of the example below, which stands
        // on the edge itself.
        for side in [1.0, -1.0] {
            for (degrees, expected) in [
                (0.0, 1),
                (9.0, 1),
                (11.0, 1),
                (13.0, 2),
                (31.0, 11),
                (89.0, 40),
                (91.0, 41),
            ] {
                let mut worm = worm();
                worm.put(spawn().post, 0.0, MonsterPhase::Alert);
                let player = player_toward(side * degrees, 2.5);
                assert_eq!(
                    steps_to_windup(&mut worm, player),
                    expected,
                    "{} degrees off",
                    side * degrees
                );
            }
            // A player 90 degrees off, whom a worm that turns 120 degrees a second brings within
            // 10 after 80 degrees of turning: 40 steps, 0.67 s. After exactly 80 degrees the gap
            // is exactly 10, and `within_arc` compares cosines in f32, so the step that crosses
            // it is the 40th here and could be the 41st in another build. The rule under test is
            // that it is aimed after the 80 degrees of turning, within one step of rounding;
            // the rule of the game is not loosened to make the count exact.
            let mut worm = worm();
            worm.put(spawn().post, 0.0, MonsterPhase::Alert);
            let player = player_toward(side * 90.0, 2.5);
            let steps = steps_to_windup(&mut worm, player);
            assert!((40..=41).contains(&steps), "{steps} steps");
            assert!(seconds(steps) < 0.7);
            let off = gap(plan(worm.position()), worm.yaw(), player).abs();
            assert!(
                off <= 10.0_f32.to_radians() + 1e-3,
                "it faces him within 10 degrees: {} degrees",
                off.to_degrees()
            );
            assert_eq!(worm.phase(), MonsterPhase::Windup);
        }
    }

    #[test]
    fn it_does_not_turn_from_the_first_step_of_its_windup_to_the_last_of_its_strike() {
        let mut worm = worm();
        worm.put(spawn().post, 0.0, MonsterPhase::Alert);
        assert!(worm.step(player_at(2.5), true).windup);
        let faced = worm.yaw();
        // The player circles it at 2.5 m, 3 degrees a step, which is half as fast again as the
        // worm can turn. Nothing but an alert step turns it: not the windup, the strike or the
        // recovery.
        let (mut steps, mut hurt) = (0, false);
        while worm.phase() != MonsterPhase::Alert {
            let cues = worm.step(player_toward(3.0 * steps as f32, 2.5), true);
            hurt |= cues.hit.is_some();
            steps += 1;
            assert_eq!(worm.yaw(), faced, "step {steps}: {:?}", worm.phase());
        }
        assert!(
            steps >= 118,
            "the windup, strike and recovery: {steps} steps"
        );
        assert!(
            !hurt,
            "the strike went where the player was, not where he is"
        );
        // And the first alert step turns it again.
        worm.step(player_toward(180.0, 2.5), true);
        assert_ne!(worm.yaw(), faced);
    }

    #[test]
    fn it_winds_up_only_with_the_player_within_three_metres() {
        let mut worm = worm();
        worm.put(spawn().post, 0.0, MonsterPhase::Alert);
        for _ in 0..60 {
            worm.step(player_at(3.01), true);
        }
        assert_eq!(worm.phase(), MonsterPhase::Alert);
        assert!(worm.step(player_at(3.0), true).windup);
    }

    /// Runs a worm from the start of its windup and returns the step (0 is the first step of the
    /// windup) at which a strike first reached the player, with the damage.
    fn strike_step(player: Vec2, facing: f32) -> Option<(usize, f32)> {
        let mut worm = worm();
        worm.put(spawn().post, facing, MonsterPhase::Windup);
        for step in 0..120 {
            let cues = worm.step(player, true);
            if let Some((damage, kind)) = cues.hit {
                assert_eq!(kind, DamageKind::Hit);
                return Some((step, damage));
            }
        }
        None
    }

    #[test]
    fn a_strike_lands_only_after_the_windup_and_its_impact_time_and_does_14_once() {
        let mut worm = worm();
        worm.put(spawn().post, 0.0, MonsterPhase::Windup);
        let player = player_at(2.5);
        let mut landed = Vec::new();
        // One cycle: the windup, the strike and the recovery that follow it.
        for step in 0..120 {
            let cues = worm.step(player, true);
            if cues.hit.is_some() {
                landed.push(step);
            }
            if cues.strike {
                assert!(
                    seconds(step + 1) >= 0.8 - 1e-3,
                    "the strike began at step {step}, before the windup was over"
                );
            }
            if worm.phase() == MonsterPhase::Windup {
                assert!(cues.hit.is_none(), "never during the windup");
            }
        }
        assert_eq!(landed.len(), 1, "once per strike: {landed:?}");
        let (step, damage) = strike_step(player, 0.0).expect("it lands");
        assert_eq!(damage, 14.0);
        assert_eq!(step, landed[0]);
        assert!(
            seconds(step + 1) >= 0.8 + 0.2 - 1e-3,
            "it landed at step {step}, before the windup and the impact time were over"
        );
    }

    #[test]
    fn a_flinch_in_the_strikes_last_step_cancels_it_before_the_head_lands() {
        let mut worm = worm();
        worm.put(spawn().post, 0.0, MonsterPhase::Strike);
        let player = player_at(2.0);
        for _ in 0..11 {
            assert!(worm.step(player, true).hit.is_none());
        }
        assert_eq!(worm.phase(), MonsterPhase::Strike);
        assert!(worm.take_hit(5.0, true).flinched);
        let (_, hurt) = steps_in_phase_hurt(&mut worm, player);
        assert!(!hurt, "the head never landed");
    }

    #[test]
    fn a_worms_strike_lands_in_its_last_step_when_its_head_reaches_the_ground() {
        let mut worm = worm();
        worm.put(spawn().post, 0.0, MonsterPhase::Strike);
        let player = player_at(2.0);
        let mut steps = 0;
        loop {
            let cues = worm.step(player, true);
            steps += 1;
            if worm.phase() != MonsterPhase::Strike {
                assert!(cues.hit.is_some(), "the step that ends the strike lands it");
                break;
            }
            assert!(cues.hit.is_none(), "step {steps}: the head is still up");
        }
        assert_eq!(steps, 12, "0.2 s of steps");
    }

    #[test]
    fn the_strike_hurts_where_the_player_is_when_the_head_lands_not_where_he_was_when_it_began() {
        // In reach for the strike's first steps, then out of it: not hurt.
        let mut worm = worm();
        worm.put(spawn().post, 0.0, MonsterPhase::Strike);
        let mut hurt = false;
        for step in 0..12 {
            let metres = if step < 6 { 2.0 } else { 5.0 };
            hurt |= worm.step(player_at(metres), true).hit.is_some();
        }
        assert_eq!(worm.phase(), MonsterPhase::Recovery);
        assert!(!hurt, "he left before the head landed");
        // Out of reach for its first steps, then into it: hurt.
        let mut worm = self::worm();
        worm.put(spawn().post, 0.0, MonsterPhase::Strike);
        let mut hurt = false;
        for step in 0..12 {
            let metres = if step < 6 { 5.0 } else { 2.0 };
            hurt |= worm.step(player_at(metres), true).hit.is_some();
        }
        assert!(hurt, "he stepped under the head before it landed");
    }

    #[test]
    fn the_strike_reaches_three_metres_plus_the_players_radius_along_a_lane_as_wide_as_the_worm() {
        let reach = 3.0 + PLAYER_RADIUS;
        // The worm faces north: the player is 3.3 m ahead, and 3.4 m ahead.
        assert!(strike_step(player_at(reach - 0.02), 0.0).is_some());
        assert!(strike_step(player_at(reach + 0.02), 0.0).is_none());
        // The player `ahead` metres ahead of the worm and `aside` metres to its right (east).
        let at = |ahead: f32, aside: f32| Vec2::new(100.0 + aside, 100.0 - ahead);
        // The lane is the worm's body where it lands, 0.8 m wide: the player's circle touches it
        // when his centre is within 0.4 m plus his radius of its middle line, to either side.
        let edge = 0.4 + PLAYER_RADIUS;
        for side in [1.0, -1.0] {
            for ahead in [1.2, 2.0, 3.0] {
                assert!(strike_step(at(ahead, side * (edge - 0.02)), 0.0).is_some());
                assert!(strike_step(at(ahead, side * (edge + 0.02)), 0.0).is_none());
            }
            // Beside the worm and off its line, though not far from it: the body lands in front
            // of him, not on him.
            assert!(strike_step(at(2.0, side * 1.5), 0.0).is_none());
            assert!(
                strike_step(at(0.0, side * 1.0), 0.0).is_none(),
                "beside the burrow"
            );
        }
        // The worm turns no more from its windup to the end of its strike, so the lane is where
        // it faced when it reared, and none of it lies behind it.
        assert!(strike_step(at(-2.0, 0.0), 0.0).is_none(), "not behind it");
    }

    #[test]
    fn a_strike_lands_on_a_player_behind_the_view_whichever_way_he_looks() {
        // The strike reads only where the monster faces: the player's own yaw is not an input.
        assert_eq!(strike_step(player_at(2.0), 0.0).map(|(_, d)| d), Some(14.0));
    }

    #[test]
    fn nothing_advances_while_the_world_does_not_act() {
        for phase in [
            MonsterPhase::Sleeping,
            MonsterPhase::Rising,
            MonsterPhase::Alert,
            MonsterPhase::Windup,
            MonsterPhase::Strike,
            MonsterPhase::Recovery,
            MonsterPhase::Flinch,
            MonsterPhase::Sinking,
            MonsterPhase::Dying,
        ] {
            let mut worm = worm();
            worm.put(spawn().post, 0.0, phase);
            // Part of a cooldown is left, and a blow has been marked, so that one that ran down
            // and one that aged would show.
            worm.cooldown_left = 0.7;
            worm.mark_blow(0.8);
            let before = worm.clone();
            for _ in 0..300 {
                let cues = worm.step(player_at(1.5), false);
                assert_eq!(cues, Cues::default(), "{phase:?}");
            }
            assert_eq!(worm, before, "{phase:?} stood still");
        }
    }

    #[test]
    fn a_worm_has_taken_no_blow_until_one_is_marked_and_a_later_blow_replaces_the_mark() {
        let mut worm = worm();
        assert_eq!(
            (worm.since_blow(), worm.blow_strength()),
            (f32::INFINITY, 0.0)
        );
        // A hit alone marks nothing: the game marks the blow it lands, after the hit.
        worm.take_hit(5.0, false);
        assert_eq!(
            (worm.since_blow(), worm.blow_strength()),
            (f32::INFINITY, 0.0)
        );
        worm.mark_blow(0.4);
        assert_eq!((worm.since_blow(), worm.blow_strength()), (0.0, 0.4));
        for _ in 0..10 {
            worm.step(player_at(5.0), true);
        }
        worm.mark_blow(0.9);
        assert_eq!(
            (worm.since_blow(), worm.blow_strength()),
            (0.0, 0.9),
            "the later blow starts again"
        );
        // A strength stays within 0 to 1.
        worm.mark_blow(7.0);
        assert_eq!(worm.blow_strength(), 1.0);
        worm.mark_blow(-3.0);
        assert_eq!(worm.blow_strength(), 0.0);
    }

    #[test]
    fn a_mark_ages_by_a_step_in_each_step_the_world_acts_in_every_phase_and_keeps_its_strength() {
        for phase in [
            MonsterPhase::Sleeping,
            MonsterPhase::Rising,
            MonsterPhase::Alert,
            MonsterPhase::Windup,
            MonsterPhase::Strike,
            MonsterPhase::Recovery,
            MonsterPhase::Flinch,
            MonsterPhase::Sinking,
            MonsterPhase::Dying,
        ] {
            let mut worm = worm();
            worm.put(spawn().post, 0.0, phase);
            worm.mark_blow(0.8);
            // Whatever the phase goes on to do (a sleeper wakes at once), each step ages the mark.
            for steps in 1..=10 {
                worm.step(player_at(5.0), true);
                assert!(
                    (worm.since_blow() - steps as f32 * STEP).abs() < 1e-5,
                    "{phase:?}, step {steps}: {} s",
                    worm.since_blow()
                );
                assert_eq!(worm.blow_strength(), 0.8, "{phase:?}");
            }
        }
    }

    #[test]
    fn a_reset_clears_the_mark_of_a_living_worm_and_of_a_dead_one() {
        for dead in [false, true] {
            let mut worm = worm();
            worm.put(spawn().post, 0.0, MonsterPhase::Alert);
            if dead {
                assert!(worm.take_hit(1000.0, false).died);
            }
            worm.mark_blow(0.7);
            worm.step(player_at(5.0), true);
            assert!(worm.since_blow().is_finite() && worm.blow_strength() == 0.7);
            worm.reset();
            assert_eq!(
                (worm.since_blow(), worm.blow_strength()),
                (f32::INFINITY, 0.0),
                "dead: {dead}"
            );
        }
    }

    #[test]
    fn the_cooldown_runs_down_by_a_step_in_each_alert_step_and_in_no_other_phase() {
        // With the player out of its range, so that no windup interferes, an alert worm cools
        // down by one step in each step.
        let mut worm = worm();
        worm.put(spawn().post, 0.0, MonsterPhase::Alert);
        worm.cooldown_left = 0.7;
        for steps in 1..=10 {
            worm.step(player_at(5.0), true);
            let left = 0.7 - steps as f32 * STEP;
            assert!((worm.cooldown_left - left).abs() < 1e-5, "step {steps}");
        }
        // The windup, the strike, the recovery and the flinch leave it alone, whatever the
        // distance (ten steps end none of them).
        for phase in [
            MonsterPhase::Windup,
            MonsterPhase::Strike,
            MonsterPhase::Recovery,
            MonsterPhase::Flinch,
        ] {
            for metres in [2.0, 5.0] {
                let mut worm = self::worm();
                worm.put(spawn().post, 0.0, phase);
                worm.cooldown_left = 0.7;
                for _ in 0..10 {
                    worm.step(player_at(metres), true);
                }
                assert_eq!(worm.phase(), phase, "ten steps do not end it");
                assert_eq!(worm.cooldown_left, 0.7, "{phase:?} at {metres} m");
            }
        }
    }

    #[test]
    fn the_worm_sinks_beyond_nine_metres_keeping_its_health_and_sleeps_again() {
        let mut worm = worm();
        worm.put(spawn().post, 0.0, MonsterPhase::Alert);
        worm.take_hit(10.0, false);
        let health = worm.health();
        for _ in 0..30 {
            worm.step(player_at(9.0), true);
        }
        assert_eq!(worm.phase(), MonsterPhase::Alert, "at 9 m it is not beyond");
        worm.step(player_at(9.01), true);
        assert_eq!(worm.phase(), MonsterPhase::Sinking);
        let steps = steps_in_phase(&mut worm, player_at(12.0));
        assert!((seconds(steps) - 0.8).abs() <= STEP + 1e-4);
        assert_eq!(worm.phase(), MonsterPhase::Sleeping);
        assert_eq!(worm.health(), health, "it keeps its health");
        worm.step(player_at(5.0), true);
        assert_eq!(
            worm.phase(),
            MonsterPhase::Rising,
            "and wakes again within 7 m"
        );
        assert_eq!(worm.health(), health);
    }

    #[test]
    fn a_worm_in_its_windup_or_strike_does_not_sink() {
        let mut worm = worm();
        worm.put(spawn().post, 0.0, MonsterPhase::Windup);
        for _ in 0..20 {
            worm.step(player_at(12.0), true);
        }
        assert_eq!(worm.phase(), MonsterPhase::Windup);
    }

    #[test]
    fn a_flinch_cancels_the_windup_and_the_strike_and_recovers_for_0_6_s() {
        for phase in [
            MonsterPhase::Windup,
            MonsterPhase::Strike,
            MonsterPhase::Alert,
        ] {
            let mut worm = worm();
            worm.put(spawn().post, 0.0, phase);
            let struck = worm.take_hit(5.0, true);
            assert!(struck.flinched && !struck.died && !struck.woke);
            assert_eq!(worm.phase(), MonsterPhase::Flinch, "{phase:?}");
            assert!(worm.is_recovering());
            let player = player_at(2.0);
            let (steps, hurt) = steps_in_phase_hurt(&mut worm, player);
            assert!(!hurt, "a cancelled strike never lands, {phase:?}");
            assert!(
                (seconds(steps) - 0.6).abs() <= STEP + 1e-4,
                "{}",
                seconds(steps)
            );
            assert_eq!(worm.phase(), MonsterPhase::Alert, "it goes on from alert");
        }
    }

    #[test]
    fn a_flinch_that_cuts_a_strike_or_a_recovery_leaves_the_whole_cooldown() {
        let player = player_at(2.0);
        for cut in [MonsterPhase::Strike, MonsterPhase::Recovery] {
            let mut worm = worm();
            worm.put(spawn().post, 0.0, MonsterPhase::Windup);
            while worm.phase() != cut {
                worm.step(player, true);
            }
            if cut == MonsterPhase::Recovery {
                // A flinch never shortens a recovery that has 0.6 s or more left: it must have
                // less, 0.33 s here.
                for _ in 0..40 {
                    worm.step(player, true);
                }
            }
            assert!(worm.take_hit(5.0, true).flinched, "{cut:?}");
            assert_eq!(steps_in_phase(&mut worm, player), 36, "the flinch, {cut:?}");
            assert_eq!(worm.phase(), MonsterPhase::Alert);
            // The player is in range and in its line, and it waits the whole second of alert
            // steps all the same, the flinch's 0.6 s not counted.
            assert_eq!(steps_to_windup(&mut worm, player), 60, "{cut:?}");
        }
    }

    #[test]
    fn a_flinch_of_an_alert_or_winding_worm_sets_no_cooldown_and_clears_none() {
        let player = player_at(2.0);
        // No cooldown to run: it winds up again in its first alert step after the flinch.
        for phase in [MonsterPhase::Alert, MonsterPhase::Windup] {
            let mut worm = worm();
            worm.put(spawn().post, 0.0, phase);
            assert!(worm.take_hit(5.0, true).flinched, "{phase:?}");
            steps_in_phase(&mut worm, player);
            assert_eq!(worm.phase(), MonsterPhase::Alert);
            assert_eq!(steps_to_windup(&mut worm, player), 1, "{phase:?}");
        }
        // Half a cooldown to run: the flinch neither starts it again nor ends it, and the other
        // half runs in the alert steps after the flinch.
        let mut worm = recovered(player);
        for _ in 0..30 {
            assert!(!worm.step(player, true).windup);
        }
        assert!(worm.take_hit(5.0, true).flinched);
        steps_in_phase(&mut worm, player);
        assert_eq!(steps_to_windup(&mut worm, player), 30);
    }

    #[test]
    fn a_flinch_in_a_recovery_never_shortens_it() {
        let player = player_at(2.0);
        // A fresh recovery has a second left: a flinch (0.6 s) leaves it as it is.
        let mut worm = worm();
        worm.put(spawn().post, 0.0, MonsterPhase::Recovery);
        let struck = worm.take_hit(1.0, true);
        assert!(!struck.flinched, "nothing changes");
        assert_eq!(worm.phase(), MonsterPhase::Recovery);
        // With 0.1 s left, the flinch makes it 0.6 s.
        let mut worm = self::worm();
        worm.put(spawn().post, 0.0, MonsterPhase::Recovery);
        for _ in 0..54 {
            worm.step(player, true);
        }
        assert_eq!(worm.phase(), MonsterPhase::Recovery);
        assert!(worm.take_hit(1.0, true).flinched);
        assert_eq!(worm.phase(), MonsterPhase::Flinch);
        let (steps, hurt) = steps_in_phase_hurt(&mut worm, player);
        assert!(!hurt);
        assert!((seconds(steps) - 0.6).abs() <= STEP + 1e-4);
        // A flinch in a flinch that has 0.5 s left starts it again; one with 0.6 s left or more
        // would leave it, so a second hit at once changes nothing.
        let mut worm = self::worm();
        worm.put(spawn().post, 0.0, MonsterPhase::Alert);
        assert!(worm.take_hit(1.0, true).flinched);
        assert!(
            !worm.take_hit(1.0, true).flinched,
            "0.6 s are left, no more"
        );
        for _ in 0..6 {
            worm.step(player, true);
        }
        assert!(
            worm.take_hit(1.0, true).flinched,
            "less is left: it starts again"
        );
        assert_eq!(worm.elapsed(), 0.0);
    }

    #[test]
    fn a_hit_that_is_not_hard_enough_does_not_flinch_and_a_sleeper_wakes_instead() {
        let mut worm = worm();
        worm.put(spawn().post, 0.0, MonsterPhase::Windup);
        let struck = worm.take_hit(5.0, false);
        assert!(!struck.flinched);
        assert_eq!(worm.phase(), MonsterPhase::Windup);
        let mut sleeper = self::worm();
        let struck = sleeper.take_hit(5.0, true);
        assert!(struck.woke && !struck.flinched);
        assert_eq!(sleeper.phase(), MonsterPhase::Rising, "a hit wakes it");
        let mut rising = self::worm();
        rising.put(spawn().post, 0.0, MonsterPhase::Rising);
        assert!(!rising.take_hit(5.0, true).flinched);
        assert_eq!(rising.phase(), MonsterPhase::Rising);
    }

    #[test]
    fn a_recovering_monster_is_one_in_its_strike_recovery_or_flinch() {
        for (phase, recovering) in [
            (MonsterPhase::Sleeping, false),
            (MonsterPhase::Rising, false),
            (MonsterPhase::Alert, false),
            (MonsterPhase::Windup, false),
            (MonsterPhase::Strike, false),
            (MonsterPhase::Recovery, true),
            (MonsterPhase::Flinch, true),
            (MonsterPhase::Sinking, false),
        ] {
            let mut worm = worm();
            worm.put(spawn().post, 0.0, phase);
            assert_eq!(worm.is_recovering(), recovering, "{phase:?}");
        }
    }

    #[test]
    fn a_killed_worm_falls_for_1_5_s_then_is_gone_and_stays_dead() {
        let mut worm = worm();
        worm.put(spawn().post, 0.0, MonsterPhase::Alert);
        let struck = worm.take_hit(40.0, false);
        assert!(struck.died);
        assert_eq!(worm.phase(), MonsterPhase::Dying);
        assert_eq!(worm.health(), 0.0);
        assert!(worm.circle().is_none(), "a dead monster is no obstacle");
        assert_eq!(
            worm.take_hit(5.0, true),
            Struck::default(),
            "it takes nothing more"
        );
        let steps = steps_in_phase(&mut worm, player_at(1.0));
        assert!((seconds(steps) - 1.5).abs() <= STEP + 1e-4);
        assert_eq!(worm.phase(), MonsterPhase::Gone);
        worm.reset();
        assert_eq!(worm.phase(), MonsterPhase::Gone, "dead until a new game");
        for _ in 0..100 {
            assert_eq!(worm.step(player_at(1.0), true), Cues::default());
        }
    }

    #[test]
    fn a_living_worm_is_whole_and_asleep_at_its_post_after_a_reset() {
        let mut worm = worm();
        worm.put(spawn().post, 1.0, MonsterPhase::Windup);
        worm.take_hit(15.0, false);
        for _ in 0..70 {
            worm.step(player_at(2.0), true);
        }
        assert_eq!(
            worm.cooldown_left, 1.0,
            "the strike set the whole cooldown, which its recovery leaves alone"
        );
        worm.reset();
        assert_eq!(worm.phase(), MonsterPhase::Sleeping);
        assert_eq!(worm.health(), 40.0);
        assert_eq!(worm.position(), spawn().post);
        assert_eq!(worm.yaw(), spawn().yaw);
        assert_eq!(worm.elapsed(), 0.0);
        assert_eq!(worm.cooldown_left, 0.0, "and the reset clears it");
        assert!(worm.circle().is_some(), "a sleeping mound is a circle");
    }

    #[test]
    fn sinking_clears_the_cooldown_so_a_worm_that_wakes_again_rears_in_its_first_alert_step() {
        let near = player_at(2.0);
        let mut worm = recovered(near);
        for _ in 0..10 {
            worm.step(near, true);
        }
        assert!(worm.cooldown_left > 0.0, "the cooldown is running");
        let far = player_at(12.0);
        worm.step(far, true);
        assert_eq!(worm.phase(), MonsterPhase::Sinking);
        assert_eq!(worm.cooldown_left, 0.0);
        steps_in_phase(&mut worm, far);
        assert_eq!(worm.phase(), MonsterPhase::Sleeping);
        // The player comes back: it wakes, rises and then rears at once, aimed and with no wait.
        assert!(worm.step(near, true).rose);
        steps_in_phase(&mut worm, near);
        assert_eq!(worm.phase(), MonsterPhase::Alert);
        assert_eq!(steps_to_windup(&mut worm, near), 1);
    }

    #[test]
    fn a_circle_has_the_kinds_radius_and_the_monsters_place() {
        let worm = worm();
        let circle = worm.circle().expect("a circle");
        assert_eq!(circle.radius, 0.6);
        assert_eq!(circle.centre, Vec2::new(100.0, 100.0));
    }
}
