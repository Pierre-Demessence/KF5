//! The monsters: what each does on its row of the Monsters table of `docs/design/gameplay.md`.
//! Pure: [`Monster::step`] takes the player's place and whether the world acts, and gives the cues
//! the game turns into events and into the damage the player takes.
//!
//! **The data model is generic and the rows are not all written.** A kind's numbers are a
//! [`MonsterStats`] row from [`stats`]; only the Mawworm has one (M1.6). The Husk and the Hollow
//! Warden walk and the Warden has two attacks, which M1.10 adds with their rows; until then a
//! spawn of those kinds makes no [`Monster`].
//!
//! **The Mawworm** sleeps as a low mound until the player is within its wake distance, rises,
//! and is then alert: it faces the player (and turns to follow while it winds up). When the player
//! is within its attack distance it winds up, strikes and recovers, then goes again. When the
//! player is beyond the sink distance it sinks back into the ground, keeping its health, and
//! sleeps again. A hit on a sleeping worm wakes it; a hit that flinches cancels its windup or
//! strike and makes it recover for [`FLINCH_TIME`].
//!
//! **A strike** hurts the player once, at any step of the strike, when the distance between the
//! centres is at most the strike's reach plus the player's radius and the player lies inside the
//! strike's arc measured from where the monster faces. Where the player looks does not matter. It
//! never lands before the windup ends, and nothing here advances while the world does not act (a
//! conversation, from M1.9; an item cue stops the world's step, so no monster is asked).
//!
//! **Time** counts in the game's steps, as in [`super::combat::Swing`]: a phase ends in the step
//! that reaches its time, and the remainder carries into the next phase.

use glam::{Vec2, Vec3};

use super::combat::{DamageKind, TIME_SLACK, within_arc};
use super::player::wrap;
use super::tuning::{FLINCH_TIME, PLAYER_RADIUS, STEP};
use crate::art::trig::yaw_of;
use crate::world::colliders::Circle;
use crate::world::markers::{MonsterKind, MonsterSpawn};

/// A monster's row of the Monsters table.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MonsterStats {
    pub health: f32,
    /// The weakness to each kind of damage, in the order of [`DamageKind::ALL`].
    pub weakness: [f32; 3],
    /// How near the player must come, in metres, to wake it.
    pub wake_distance: f32,
    /// How long it takes to rise, in seconds.
    pub rise: f32,
    /// How fast it turns toward the player while alert and winding up, in degrees a second.
    pub turn_degrees: f32,
    /// How near the player must be, in metres, for it to wind up.
    pub attack_distance: f32,
    pub windup: f32,
    pub strike: f32,
    pub recovery: f32,
    /// How far the strike reaches from the monster's centre to the player's, less the player's
    /// radius, in metres.
    pub reach: f32,
    /// The whole angle of the strike, in degrees, centred on where the monster faces.
    pub arc_degrees: f32,
    pub damage: f32,
    pub damage_kind: DamageKind,
    /// How far the player must be, in metres, for it to sink back.
    pub sink_distance: f32,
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
    attack_distance: 3.0,
    windup: 0.8,
    strike: 0.2,
    recovery: 1.0,
    reach: 3.0,
    arc_degrees: 100.0,
    damage: 14.0,
    damage_kind: DamageKind::Hit,
    sink_distance: 9.0,
    sink: 0.8,
    fall: 1.5,
};

/// The row of `kind`, or `None` while the kind has none (the Husk and the Hollow Warden, M1.10).
pub const fn stats(kind: MonsterKind) -> Option<&'static MonsterStats> {
    match kind {
        MonsterKind::Mawworm => Some(&MAWWORM),
        MonsterKind::Husk | MonsterKind::HollowWarden => None,
    }
}

/// Whether a swing of enough power makes a monster of `kind` flinch: every kind but the Hollow
/// Warden.
pub const fn can_flinch(kind: MonsterKind) -> bool {
    !matches!(kind, MonsterKind::HollowWarden)
}

/// What a monster is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MonsterPhase {
    /// A low mound in the ground.
    Sleeping,
    /// Coming out of the ground.
    Rising,
    /// Up, facing the player and swaying.
    Alert,
    /// Rearing back before the strike.
    Windup,
    /// The strike: it hurts what is inside its reach and arc.
    Strike,
    /// Spent after a strike, head in the ground.
    Recovery,
    /// Staggered by a hard hit.
    Flinch,
    /// Going back into the ground.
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

/// One monster.
#[derive(Clone, Debug, PartialEq)]
pub struct Monster {
    kind: MonsterKind,
    stats: &'static MonsterStats,
    post: Vec3,
    post_yaw: f32,
    position: Vec3,
    yaw: f32,
    health: f32,
    phase: MonsterPhase,
    /// Seconds into the phase.
    elapsed: f32,
    /// Whether the strike in progress has already hurt the player.
    struck: bool,
}

impl Monster {
    /// The monster of a spawn marker, asleep at its post, or `None` for a kind with no row yet.
    pub fn new(spawn: &MonsterSpawn) -> Option<Monster> {
        let stats = stats(spawn.kind)?;
        Some(Monster {
            kind: spawn.kind,
            stats,
            post: spawn.post,
            post_yaw: spawn.yaw,
            position: spawn.post,
            yaw: spawn.yaw,
            health: stats.health,
            phase: MonsterPhase::Sleeping,
            elapsed: 0.0,
            struck: false,
        })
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
        self.position
    }

    pub fn yaw(&self) -> f32 {
        self.yaw
    }

    pub fn health(&self) -> f32 {
        self.health
    }

    /// Seconds into the phase.
    pub fn elapsed(&self) -> f32 {
        self.elapsed
    }

    /// How long the phase lasts, in seconds; 0 for a phase that lasts until something happens.
    pub fn length(&self) -> f32 {
        match self.phase {
            MonsterPhase::Rising => self.stats.rise,
            MonsterPhase::Windup => self.stats.windup,
            MonsterPhase::Strike => self.stats.strike,
            MonsterPhase::Recovery => self.stats.recovery,
            MonsterPhase::Flinch => FLINCH_TIME,
            MonsterPhase::Sinking => self.stats.sink,
            MonsterPhase::Dying => self.stats.fall,
            MonsterPhase::Sleeping | MonsterPhase::Alert | MonsterPhase::Gone => 0.0,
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
            centre: plan(self.position),
            radius: self.kind.radius(),
        })
    }

    fn turn_toward(&mut self, player: Vec2) {
        let offset = player - plan(self.position);
        if offset.length() < 1e-4 {
            return;
        }
        let most = self.stats.turn_degrees.to_radians() * STEP;
        let gap = wrap(yaw_of(offset.normalize()) - self.yaw);
        self.yaw = wrap(self.yaw + gap.clamp(-most, most));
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
    /// conversation, from M1.9) nothing advances.
    pub fn step(&mut self, player: Vec2, acting: bool) -> Cues {
        let mut cues = Cues::default();
        if !acting {
            return cues;
        }
        let distance = player.distance(plan(self.position));
        let stats = self.stats;
        self.elapsed += STEP;
        match self.phase {
            MonsterPhase::Sleeping => {
                self.elapsed = 0.0;
                if distance <= stats.wake_distance {
                    self.enter(MonsterPhase::Rising);
                    cues.rose = true;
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
                    self.enter(MonsterPhase::Sinking);
                } else {
                    self.turn_toward(player);
                    if distance <= stats.attack_distance {
                        self.enter(MonsterPhase::Windup);
                        cues.windup = true;
                    }
                }
            }
            MonsterPhase::Windup => {
                self.turn_toward(player);
                if self.done() {
                    self.enter(MonsterPhase::Strike);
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
            MonsterPhase::Sinking => {
                if self.done() {
                    self.enter(MonsterPhase::Sleeping);
                }
            }
            MonsterPhase::Dying => {
                if self.done() {
                    self.enter(MonsterPhase::Gone);
                }
            }
            MonsterPhase::Gone => self.elapsed = 0.0,
        }
        cues
    }

    /// The strike's reach and arc against the player's circle, once for each strike.
    fn strike_at(&mut self, player: Vec2, cues: &mut Cues) {
        if self.struck {
            return;
        }
        let here = plan(self.position);
        let stats = self.stats;
        let inside = here.distance(player) <= stats.reach + PLAYER_RADIUS
            && within_arc(here, self.yaw, player, stats.arc_degrees / 2.0);
        if inside {
            self.struck = true;
            cues.hit = Some((stats.damage, stats.damage_kind));
        }
    }

    /// Takes a hit of `damage`. `flinch` is whether the swing was hard enough to stagger. A
    /// sleeping monster wakes and does not flinch; one that is rising or sinking does not flinch
    /// either; one that is up flinches when the swing is hard enough and its kind can, which
    /// cancels its windup or strike and makes it recover for [`FLINCH_TIME`]. A dead monster takes
    /// nothing.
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
            MonsterPhase::Alert | MonsterPhase::Windup | MonsterPhase::Strike
                if flinch && can_flinch(self.kind) =>
            {
                self.enter(MonsterPhase::Flinch);
                self.elapsed = 0.0;
                outcome.flinched = true;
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

    /// The player died: a living monster is whole again and back at its post, asleep; a dead one
    /// stays dead (one still falling is gone).
    pub fn reset(&mut self) {
        if self.is_dead() {
            self.enter(MonsterPhase::Gone);
            self.elapsed = 0.0;
            return;
        }
        self.health = self.stats.health;
        self.position = self.post;
        self.yaw = self.post_yaw;
        self.enter(MonsterPhase::Sleeping);
        self.elapsed = 0.0;
    }
}

/// A point of the ground plan.
fn plan(point: Vec3) -> Vec2 {
    Vec2::new(point.x, point.z)
}

#[cfg(test)]
impl Monster {
    /// Puts the monster in a phase at a place, facing a yaw, for a test.
    pub(super) fn put(&mut self, position: Vec3, yaw: f32, phase: MonsterPhase) {
        self.position = position;
        self.post = position;
        self.yaw = yaw;
        self.phase = phase;
        self.elapsed = 0.0;
        self.struck = false;
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::PI;

    use super::*;
    use crate::world::markers::MonsterSpawn;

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
        Monster::new(&spawn()).expect("the mawworm has a row")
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

    #[test]
    fn the_mawworm_row_is_the_one_of_gameplay_md() {
        let row = stats(MonsterKind::Mawworm).expect("a row");
        assert_eq!((row.health, row.weakness), (40.0, [1.0, 1.0, 1.3]));
        assert_eq!(
            (
                row.wake_distance,
                row.rise,
                row.turn_degrees,
                row.attack_distance
            ),
            (7.0, 0.8, 120.0, 3.0)
        );
        assert_eq!((row.windup, row.strike, row.recovery), (0.8, 0.2, 1.0));
        assert_eq!((row.reach, row.arc_degrees), (3.0, 100.0));
        assert_eq!((row.damage, row.damage_kind), (14.0, DamageKind::Hit));
        assert_eq!((row.sink_distance, row.sink, row.fall), (9.0, 0.8, 1.5));
        assert_eq!(MonsterKind::Mawworm.radius(), 0.6);
        assert!(stats(MonsterKind::Husk).is_none() && stats(MonsterKind::HollowWarden).is_none());
        assert!(
            Monster::new(&MonsterSpawn {
                kind: MonsterKind::Husk,
                ..spawn()
            })
            .is_none()
        );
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
    fn a_worm_winds_up_strikes_and_recovers_with_the_times_of_its_row_then_goes_again() {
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
        worm.step(player, true);
        assert_eq!(worm.phase(), MonsterPhase::Windup, "and again");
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
    fn a_strike_lands_only_after_the_windup_and_does_14_once() {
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
        assert!(seconds(step + 1) >= 0.8 - 1e-3);
    }

    #[test]
    fn the_strike_reaches_three_metres_plus_the_players_radius_inside_a_100_degree_arc() {
        let reach = 3.0 + PLAYER_RADIUS;
        // The worm faces north: the player is 3.3 m ahead, and 3.4 m ahead.
        assert!(strike_step(player_at(reach - 0.02), 0.0).is_some());
        assert!(strike_step(player_at(reach + 0.02), 0.0).is_none());
        // The arc is 100 degrees, 50 to each side of where it faces.
        let at = |degrees: f32| {
            let radians = degrees.to_radians();
            Vec2::new(100.0 + 2.5 * radians.sin(), 100.0 - 2.5 * radians.cos())
        };
        // The windup turns the worm toward the player first, so the arc is of where it faces when
        // the strike lands: with the worm unable to turn (the player beside the facing but the
        // turn rate holds), a strike at 49 degrees still lands, and one at 51 is turned into.
        let mut worm = worm();
        worm.put(spawn().post, 0.0, MonsterPhase::Strike);
        assert!(worm.step(at(49.0), true).hit.is_some());
        let mut worm = self::worm();
        worm.put(spawn().post, 0.0, MonsterPhase::Strike);
        assert!(worm.step(at(51.0), true).hit.is_none());
        let mut worm = self::worm();
        worm.put(spawn().post, 0.0, MonsterPhase::Strike);
        assert!(worm.step(at(180.0), true).hit.is_none(), "not behind it");
    }

    #[test]
    fn a_strike_lands_on_a_player_behind_the_view_whichever_way_he_looks() {
        // The strike reads only where the monster faces: the player's own yaw is not an input.
        let mut worm = worm();
        worm.put(spawn().post, 0.0, MonsterPhase::Strike);
        let cues = worm.step(player_at(2.0), true);
        assert_eq!(cues.hit, Some((14.0, DamageKind::Hit)));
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
            let before = worm.clone();
            for _ in 0..300 {
                let cues = worm.step(player_at(1.5), false);
                assert_eq!(cues, Cues::default(), "{phase:?}");
            }
            assert_eq!(worm, before, "{phase:?} stood still");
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
            assert!(worm.step(player, true).windup, "and winds up again");
        }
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
        worm.reset();
        assert_eq!(worm.phase(), MonsterPhase::Sleeping);
        assert_eq!(worm.health(), 40.0);
        assert_eq!(worm.position(), spawn().post);
        assert_eq!(worm.yaw(), spawn().yaw);
        assert_eq!(worm.elapsed(), 0.0);
        assert!(worm.circle().is_some(), "a sleeping mound is a circle");
    }

    #[test]
    fn a_circle_has_the_kinds_radius_and_the_monsters_place() {
        let worm = worm();
        let circle = worm.circle().expect("a circle");
        assert_eq!(circle.radius, 0.6);
        assert_eq!(circle.centre, Vec2::new(100.0, 100.0));
    }
}
