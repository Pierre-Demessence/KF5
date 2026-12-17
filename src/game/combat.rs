//! Fighting: the weapons and their numbers, the swing's phases, the power a swing takes from the
//! swing bar, the damage it deals to a monster and the damage a monster deals to the player
//! (`docs/design/gameplay.md`, Fighting and Items and equipment). Pure.
//!
//! **A swing** has a startup (nothing hurts yet), an active part (it hurts what it touches) and a
//! return (the player can walk meanwhile). [`Swing`] holds the phase and counts its time in the
//! game's steps; each phase lasts the number of steps that reaches its row's time, and the
//! remainder of a step carries into the next phase, so the three phases together last their sum.
//! The bar does not refill between the press and the active part (the player's step holds it): at
//! the start of the active part the swing's power is what the bar holds, the bar empties and stays
//! at 0 until the active part has ended and the weapon's recovery delay after it is over.
//!
//! **The sweep** is the active part's reach: [`in_sweep`] says whether a monster is within the
//! weapon's reach plus the monster's radius and within [`ATTACK_HALF_ARC_DEGREES`] to each side of
//! where the player looks, on the ground plan. A monster is hit at most once per swing
//! ([`Swing::mark_hit`]).

use glam::Vec2;

use super::bars::Bar;
use super::tuning::{
    ATTACK_HALF_ARC_DEGREES, FLINCH_POWER, GLANCING_POWER, GLANCING_SHARE, POWER_BASE, POWER_SLOPE,
    RECOVERING_BONUS, STEP,
};
use crate::art::trig::forward_of;

/// How close to a whole number of steps a time must be to count as reaching it: a sum of 48 steps
/// of 1/60 s is 0.8 give or take the last digit of the float.
pub(super) const TIME_SLACK: f32 = 1e-4;

/// What a blow does to its target: a weapon's damage and a monster's strike each have one or more.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DamageKind {
    Slash,
    /// Blunt.
    Hit,
    Stab,
}

impl DamageKind {
    /// The three kinds, in the order of the tables' columns.
    pub const ALL: [DamageKind; 3] = [DamageKind::Slash, DamageKind::Hit, DamageKind::Stab];

    /// The kind's place in a table of three columns (slash, hit, stab).
    pub const fn index(self) -> usize {
        match self {
            DamageKind::Slash => 0,
            DamageKind::Hit => 1,
            DamageKind::Stab => 2,
        }
    }
}

/// What the worn items stop of each kind of damage, as a share from 0 to 1: one piece's row of the
/// items table, or the sum of the pieces worn ([`Defence::NONE`] with none).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Defence {
    pub slash: f32,
    pub hit: f32,
    pub stab: f32,
}

impl Defence {
    /// Nothing worn.
    pub const NONE: Defence = Defence {
        slash: 0.0,
        hit: 0.0,
        stab: 0.0,
    };

    /// The share of damage of `kind` that is stopped.
    pub fn against(&self, kind: DamageKind) -> f32 {
        match kind {
            DamageKind::Slash => self.slash,
            DamageKind::Hit => self.hit,
            DamageKind::Stab => self.stab,
        }
    }
}

/// The damage a monster's strike of `damage` and `kind` does to a player who wears `defence`:
/// the damage times one minus the defence against its kind, never below 1.
pub fn damage_to_player(damage: f32, kind: DamageKind, defence: &Defence) -> f32 {
    (damage * (1.0 - defence.against(kind))).max(1.0)
}

/// The weapons.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Weapon {
    /// The Rusted Hatchet: quick and light.
    Hatchet,
    /// The Grave Maul: slow and heavy.
    Maul,
}

/// A weapon's row of the items table of `docs/design/gameplay.md`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WeaponStats {
    /// The damage of each kind, in the order of [`DamageKind::ALL`].
    pub damage: [f32; 3],
    /// How far from the player's centre to the target's edge the weapon reaches, in metres.
    pub reach: f32,
    /// How long the weapon draws back before it hurts, in seconds.
    pub startup: f32,
    /// How long it hurts, in seconds.
    pub active: f32,
    /// How long it takes to come back, in seconds. A new swing cannot start before.
    pub ret: f32,
    /// How long the swing bar stays at 0 after the active part, in seconds.
    pub delay: f32,
    /// How fast the swing bar refills once the delay is over, in bar a second.
    pub refill: f32,
}

const HATCHET: WeaponStats = WeaponStats {
    damage: [11.0, 3.0, 0.0],
    reach: 1.8,
    startup: 0.45,
    active: 0.12,
    ret: 0.25,
    delay: 0.30,
    refill: 0.5,
};

const MAUL: WeaponStats = WeaponStats {
    damage: [5.0, 28.0, 0.0],
    reach: 2.3,
    startup: 1.00,
    active: 0.30,
    ret: 0.50,
    delay: 1.60,
    refill: 0.28,
};

impl Weapon {
    /// Both weapons.
    pub const ALL: [Weapon; 2] = [Weapon::Hatchet, Weapon::Maul];

    /// The names `--weapon` takes, in the order of [`Weapon::ALL`].
    pub const NAMES: [&'static str; 2] = ["hatchet", "maul"];

    /// The weapon called `name`, or `None` when there is none. The names are exact.
    pub fn named(name: &str) -> Option<Weapon> {
        Self::NAMES
            .iter()
            .position(|&candidate| candidate == name)
            .map(|index| Self::ALL[index])
    }

    /// The weapon's numbers.
    pub const fn stats(self) -> &'static WeaponStats {
        match self {
            Weapon::Hatchet => &HATCHET,
            Weapon::Maul => &MAUL,
        }
    }
}

/// The parts of a swing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwingPhase {
    /// No swing: the weapon rests.
    Idle,
    /// The weapon draws back; nothing hurts yet.
    Startup,
    /// The weapon moves through its arc and hurts what it touches.
    Active,
    /// The weapon comes back; a new swing cannot start yet.
    Return,
}

/// One swing: the phase it is in, how long it has been in it and which monsters it has hit.
#[derive(Clone, Debug, PartialEq)]
pub struct Swing {
    weapon: Option<Weapon>,
    phase: SwingPhase,
    /// Seconds into the phase.
    elapsed: f32,
    /// The power the active part started with.
    power: f32,
    /// The monsters (by index) that this swing has already hit.
    hit: Vec<usize>,
}

impl Swing {
    /// A weapon at rest.
    pub const fn idle() -> Swing {
        Swing {
            weapon: None,
            phase: SwingPhase::Idle,
            elapsed: 0.0,
            power: 0.0,
            hit: Vec::new(),
        }
    }

    /// The phase the swing is in.
    pub fn phase(&self) -> SwingPhase {
        self.phase
    }

    /// The weapon of the swing in progress, `None` when idle.
    pub fn weapon(&self) -> Option<Weapon> {
        self.weapon
    }

    /// Seconds into the phase, counted in whole steps.
    pub fn elapsed(&self) -> f32 {
        self.elapsed
    }

    /// How long the phase lasts, in seconds: 0 when idle.
    pub fn length(&self) -> f32 {
        match (self.weapon, self.phase) {
            (Some(weapon), SwingPhase::Startup) => weapon.stats().startup,
            (Some(weapon), SwingPhase::Active) => weapon.stats().active,
            (Some(weapon), SwingPhase::Return) => weapon.stats().ret,
            _ => 0.0,
        }
    }

    /// The power the active part started with: what the swing bar held at the press. It is 0
    /// until the active part starts.
    pub fn power(&self) -> f32 {
        self.power
    }

    /// Whether the swing's startup is running: the swing bar is held until it ends.
    pub fn in_startup(&self) -> bool {
        self.phase == SwingPhase::Startup
    }

    /// Whether the active part is running: the weapon hurts what it touches.
    pub fn is_active(&self) -> bool {
        self.phase == SwingPhase::Active
    }

    /// Starts a swing of `weapon`. A new swing cannot start before the return of the last has
    /// ended: this does nothing and gives `false` unless the weapon is at rest.
    pub fn start(&mut self, weapon: Weapon) -> bool {
        if self.phase != SwingPhase::Idle {
            return false;
        }
        *self = Swing {
            weapon: Some(weapon),
            phase: SwingPhase::Startup,
            elapsed: 0.0,
            power: 0.0,
            hit: Vec::new(),
        };
        true
    }

    /// Goes on by one step. When the startup ends the active part begins: the swing's power is
    /// what `bar` holds, and the bar empties and stays at 0 for the active part and the weapon's
    /// delay after it. Returns whether the active part began in this step.
    pub fn advance(&mut self, bar: &mut Bar) -> bool {
        let Some(weapon) = self.weapon else {
            return false;
        };
        self.elapsed += STEP;
        if self.elapsed < self.length() - TIME_SLACK {
            return false;
        }
        let carried = (self.elapsed - self.length()).max(0.0);
        self.elapsed = carried;
        match self.phase {
            SwingPhase::Startup => {
                self.phase = SwingPhase::Active;
                self.power = bar.value();
                let stats = weapon.stats();
                bar.empty_and_hold(stats.active + stats.delay);
                return true;
            }
            SwingPhase::Active => self.phase = SwingPhase::Return,
            SwingPhase::Return => *self = Swing::idle(),
            SwingPhase::Idle => {}
        }
        false
    }

    /// Whether the swing has already hit monster `index`.
    pub fn has_hit(&self, index: usize) -> bool {
        self.hit.contains(&index)
    }

    /// Records that the swing hit monster `index`: it cannot hit it again.
    pub fn mark_hit(&mut self, index: usize) {
        if !self.has_hit(index) {
            self.hit.push(index);
        }
    }
}

/// The angle test shared by the swing, a monster's strike and the waystone's touch: whether the
/// point `to` lies within `half_arc_degrees` to each side of the direction `yaw` from the point
/// `from`, on the ground plan. A point on top of `from` has no direction and counts as inside.
pub fn within_arc(from: Vec2, yaw: f32, to: Vec2, half_arc_degrees: f32) -> bool {
    let offset = to - from;
    let distance = offset.length();
    if distance < 1e-4 {
        return true;
    }
    forward_of(yaw).dot(offset / distance) >= half_arc_degrees.to_radians().cos()
}

/// Whether a monster of `radius` standing at `target` is struck by a swing of a weapon of `reach`
/// by a player at `player` looking along `yaw`: its centre is within the reach plus its radius and
/// within [`ATTACK_HALF_ARC_DEGREES`] to each side of the look.
pub fn in_sweep(player: Vec2, yaw: f32, reach: f32, target: Vec2, radius: f32) -> bool {
    player.distance(target) <= reach + radius
        && within_arc(player, yaw, target, ATTACK_HALF_ARC_DEGREES)
}

/// The damage of one blow to a monster, and whether it was a glancing one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blow {
    pub damage: f32,
    pub glancing: bool,
}

/// The damage a swing of `power` with `weapon` does to a monster whose weakness to each kind is
/// `weakness` (in the order of [`DamageKind::ALL`]). With `sum` the weapon's damage of each kind
/// times the monster's weakness to it, added up: a power under [`GLANCING_POWER`] is a glancing
/// blow of [`GLANCING_SHARE`] of `sum` (a power of 0 included, so a swing never does none); any
/// other power does `sum` times `POWER_BASE + POWER_SLOPE * power`. A monster that recovers takes
/// [`RECOVERING_BONUS`] times that, a glancing blow's too.
pub fn damage_to_monster(
    weapon: Weapon,
    weakness: &[f32; 3],
    power: f32,
    recovering: bool,
) -> Blow {
    let stats = weapon.stats();
    let sum: f32 = (0..3).map(|kind| stats.damage[kind] * weakness[kind]).sum();
    let power = power.clamp(0.0, 1.0);
    let glancing = power < GLANCING_POWER;
    let mut damage = if glancing {
        sum * GLANCING_SHARE
    } else {
        sum * (POWER_BASE + POWER_SLOPE * power)
    };
    if recovering {
        damage *= RECOVERING_BONUS;
    }
    Blow { damage, glancing }
}

/// Whether a swing of `power` makes a monster that can flinch flinch: a power of
/// [`FLINCH_POWER`] or more. A glancing blow never does ([`FLINCH_POWER`] lies above
/// [`GLANCING_POWER`]).
pub fn makes_flinch(power: f32) -> bool {
    power >= FLINCH_POWER
}

#[cfg(test)]
mod tests {
    use std::f32::consts::{FRAC_PI_2, PI};

    use super::*;
    use crate::game::fixture::first;
    use crate::game::items::Loadout;
    use crate::game::monsters::MonsterPhase;
    use crate::game::test_support::{
        armed, attack, idle, keys, put_monster, put_monster_at, set_phase, stepped,
    };
    use crate::game::tuning::HIT_STOP;
    use crate::game::{Event, Game, MonsterView, Start, SwingView};
    use crate::input::Action;
    use crate::world::markers::MonsterKind;

    fn steps_of(seconds: f32) -> usize {
        (seconds / STEP - TIME_SLACK / STEP).ceil() as usize
    }

    // ---- AC12: the phases and their times

    #[test]
    fn a_swing_passes_through_startup_active_and_return_with_the_times_of_its_row() {
        for weapon in Weapon::ALL {
            let stats = weapon.stats();
            let mut swing = Swing::idle();
            let mut bar = Bar::full();
            assert_eq!(swing.phase(), SwingPhase::Idle);
            assert!(swing.start(weapon));
            let mut seen: Vec<(SwingPhase, usize)> = Vec::new();
            let mut began = None;
            let mut steps = 0;
            while swing.phase() != SwingPhase::Idle {
                match seen.last_mut() {
                    Some((phase, count)) if *phase == swing.phase() => *count += 1,
                    _ => seen.push((swing.phase(), 1)),
                }
                if swing.advance(&mut bar) {
                    began = Some(steps);
                }
                steps += 1;
                assert!(steps < 1000);
            }
            let phases: Vec<SwingPhase> = seen.iter().map(|(phase, _)| *phase).collect();
            assert_eq!(
                phases,
                [SwingPhase::Startup, SwingPhase::Active, SwingPhase::Return]
            );
            // Each phase lasts the steps that reach its time, give or take the carried remainder.
            let total = stats.startup + stats.active + stats.ret;
            let seconds = steps as f32 * STEP;
            assert!(
                (seconds - total).abs() < STEP,
                "{weapon:?}: {seconds} s for {total} s"
            );
            for ((_, count), time) in seen.iter().zip([stats.startup, stats.active, stats.ret]) {
                let lasted = *count as f32 * STEP;
                assert!(
                    (lasted - time).abs() <= STEP + 1e-4,
                    "{weapon:?}: {lasted} for {time}"
                );
            }
            assert_eq!(
                began,
                Some(seen[0].1 - 1),
                "the active part begins in the step that ends the startup"
            );
        }
    }

    #[test]
    fn a_new_swing_cannot_start_before_the_return_ends() {
        let mut swing = Swing::idle();
        let mut bar = Bar::full();
        assert!(swing.start(Weapon::Hatchet));
        assert!(!swing.start(Weapon::Maul), "not during the startup");
        while swing.phase() != SwingPhase::Return {
            assert!(!swing.start(Weapon::Hatchet), "not before the return");
            swing.advance(&mut bar);
        }
        assert_eq!(
            swing.weapon(),
            Some(Weapon::Hatchet),
            "the first swing goes on"
        );
        while swing.phase() == SwingPhase::Return {
            assert!(!swing.start(Weapon::Hatchet), "not during the return");
            swing.advance(&mut bar);
        }
        assert_eq!(swing.phase(), SwingPhase::Idle);
        assert!(swing.start(Weapon::Maul), "once the return has ended");
    }

    #[test]
    fn the_weapons_are_the_rows_of_the_items_table() {
        let hatchet = Weapon::Hatchet.stats();
        assert_eq!(hatchet.damage, [11.0, 3.0, 0.0]);
        assert_eq!(
            [
                hatchet.reach,
                hatchet.startup,
                hatchet.active,
                hatchet.ret,
                hatchet.delay,
                hatchet.refill
            ],
            [1.8, 0.45, 0.12, 0.25, 0.30, 0.5]
        );
        let maul = Weapon::Maul.stats();
        assert_eq!(maul.damage, [5.0, 28.0, 0.0]);
        assert_eq!(
            [
                maul.reach,
                maul.startup,
                maul.active,
                maul.ret,
                maul.delay,
                maul.refill
            ],
            [2.3, 1.00, 0.30, 0.50, 1.60, 0.28]
        );
    }

    #[test]
    fn a_target_is_swept_within_the_reach_plus_its_radius_and_the_arc_in_front() {
        let player = Vec2::new(10.0, 10.0);
        let (reach, radius) = (1.8, 0.6);
        // Yaw 0 looks north: -z.
        let at = |ahead: f32, right: f32| player + Vec2::new(right, -ahead);
        assert!(in_sweep(player, 0.0, reach, at(2.39, 0.0), radius));
        assert!(
            !in_sweep(player, 0.0, reach, at(2.41, 0.0), radius),
            "beyond reach + radius"
        );
        // The arc: 60 degrees to each side, none behind or beside.
        let angle = |degrees: f32| {
            let radians = degrees.to_radians();
            at(2.0 * radians.cos(), 2.0 * radians.sin())
        };
        assert!(in_sweep(player, 0.0, reach, angle(59.0), radius));
        assert!(in_sweep(player, 0.0, reach, angle(-59.0), radius));
        assert!(!in_sweep(player, 0.0, reach, angle(61.0), radius));
        assert!(!in_sweep(player, 0.0, reach, angle(-61.0), radius));
        assert!(
            !in_sweep(player, 0.0, reach, angle(90.0), radius),
            "to the side"
        );
        assert!(
            !in_sweep(player, 0.0, reach, at(-1.0, 0.0), radius),
            "behind"
        );
        // It follows the player's yaw: a quarter turn clockwise looks east.
        assert!(in_sweep(
            player,
            FRAC_PI_2,
            reach,
            player + Vec2::new(2.0, 0.0),
            radius
        ));
        assert!(!in_sweep(player, FRAC_PI_2, reach, at(2.0, 0.0), radius));
        assert!(in_sweep(player, PI, reach, at(-2.0, 0.0), radius));
        // On top of the player counts as inside.
        assert!(in_sweep(player, 0.0, reach, player, radius));
    }

    // ---- AC13: the damage

    #[test]
    fn a_glancing_blow_deals_a_tenth_with_no_flinch_even_at_power_zero() {
        let weakness = [1.0, 1.0, 1.3];
        for weapon in Weapon::ALL {
            let sum: f32 = (0..3).map(|k| weapon.stats().damage[k] * weakness[k]).sum();
            for power in [0.0, 0.1, 0.2499] {
                let blow = damage_to_monster(weapon, &weakness, power, false);
                assert!(blow.glancing, "{power}");
                assert!((blow.damage - sum * GLANCING_SHARE).abs() < 1e-4);
                assert!(blow.damage > 0.0, "a swing never deals none");
                assert!(!makes_flinch(power));
            }
        }
        assert!(!damage_to_monster(Weapon::Hatchet, &weakness, 0.25, false).glancing);
    }

    #[test]
    fn the_damage_is_the_sum_by_kind_times_weakness_times_the_power_factor_and_the_bonus() {
        let weakness = [1.0, 1.0, 1.3];
        // The hatchet: 11 + 3 + 0 = 14; the maul: 5 + 28 = 33; stab does none for either.
        for (weapon, sum) in [(Weapon::Hatchet, 14.0), (Weapon::Maul, 33.0)] {
            for (power, factor) in [(1.0, 1.0), (0.5, 0.625), (0.25, 0.4375), (0.8, 0.85)] {
                let blow = damage_to_monster(weapon, &weakness, power, false);
                assert!(!blow.glancing);
                assert!(
                    (blow.damage - sum * factor).abs() < 1e-3,
                    "{weapon:?} {power}"
                );
                let recovering = damage_to_monster(weapon, &weakness, power, true);
                assert!((recovering.damage - sum * factor * 1.5).abs() < 1e-3);
            }
        }
        // A weakness weighs its kind: 0.8 slash, 1.3 hit, 0.6 stab (the husk) on the hatchet.
        let husk = damage_to_monster(Weapon::Hatchet, &[0.8, 1.3, 0.6], 1.0, false);
        assert!((husk.damage - (11.0 * 0.8 + 3.0 * 1.3)).abs() < 1e-4);
        // The glancing blow of a recovering monster takes the bonus too.
        let glance = damage_to_monster(Weapon::Hatchet, &weakness, 0.0, true);
        assert!((glance.damage - 14.0 * 0.1 * 1.5).abs() < 1e-4);
    }

    #[test]
    fn a_power_of_point_eight_or_more_flinches() {
        const { assert!(FLINCH_POWER > GLANCING_POWER) };
        assert!(!makes_flinch(0.0));
        assert!(!makes_flinch(0.79));
        assert!(makes_flinch(0.8));
        assert!(makes_flinch(1.0));
    }

    // ---- AC14

    #[test]
    fn a_strikes_damage_to_the_player_is_its_damage_times_one_minus_the_defence_never_below_one() {
        let none = Defence::NONE;
        assert_eq!(damage_to_player(14.0, DamageKind::Hit, &none), 14.0);
        let worn = Defence {
            slash: 0.1,
            hit: 0.25,
            stab: 0.5,
        };
        assert!((damage_to_player(14.0, DamageKind::Hit, &worn) - 10.5).abs() < 1e-5);
        assert!((damage_to_player(20.0, DamageKind::Slash, &worn) - 18.0).abs() < 1e-5);
        assert!((damage_to_player(20.0, DamageKind::Stab, &worn) - 10.0).abs() < 1e-5);
        // Never below 1: a strong defence, a weak strike, or a defence of the whole.
        let wall = Defence {
            slash: 1.0,
            hit: 0.99,
            stab: 0.0,
        };
        assert_eq!(damage_to_player(14.0, DamageKind::Slash, &wall), 1.0);
        assert_eq!(damage_to_player(14.0, DamageKind::Hit, &wall), 1.0);
        assert_eq!(damage_to_player(0.5, DamageKind::Stab, &wall), 1.0);
        assert_eq!(DamageKind::ALL.map(DamageKind::index), [0, 1, 2]);
    }

    // ---- The swing in the game (AC12, AC13)

    /// Puts a worm `distance` metres ahead of the player, facing him, with the monsters frozen so
    /// that only the player's side of the fight is looked at.
    fn fight(weapon: Option<Weapon>, distance: f32) -> Game {
        let world = first();
        let mut game = Game::new(world, Start::Ravine, Loadout::default().with_weapon(weapon));
        put_monster(&mut game, 0, distance);
        game
    }

    /// Steps the game with the attack button pressed in the first step only, for 200 steps, and
    /// gives the events of each.
    fn swing_once(game: &mut Game) -> Vec<Vec<Event>> {
        let world = first();
        let mut all = vec![stepped(game, world, attack())];
        for _ in 0..200 {
            all.push(stepped(game, world, idle()));
        }
        all
    }

    /// The `(step, monster)` of each hit among the events of each step.
    fn hits(events: &[Vec<Event>]) -> Vec<(usize, usize)> {
        let mut found = Vec::new();
        for (step, list) in events.iter().enumerate() {
            for event in list {
                if let Event::Hit { monster, .. } = event {
                    found.push((step, *monster));
                }
            }
        }
        found
    }

    /// The first hit among the events: damage, glancing, flinch.
    fn first_hit(events: &[Vec<Event>]) -> Option<(f32, bool, bool)> {
        events.iter().flatten().find_map(|event| match event {
            Event::Hit {
                damage,
                glancing,
                flinch,
                ..
            } => Some((*damage, *glancing, *flinch)),
            _ => None,
        })
    }

    #[test]
    fn a_swing_hurts_only_in_its_active_part_and_each_monster_once() {
        for weapon in Weapon::ALL {
            let stats = weapon.stats();
            let mut game = fight(Some(weapon), stats.reach);
            let events = swing_once(&mut game);
            assert!(
                events[0].contains(&Event::SwingStarted),
                "{weapon:?}: the press starts it"
            );
            let found = hits(&events);
            assert_eq!(found.len(), 1, "{weapon:?}: once per monster per swing");
            // The press is in step 0; the active part begins in the step that ends the startup.
            let (step, _) = found[0];
            assert_eq!(step, steps_of(stats.startup) - 1, "{weapon:?}");
            assert!(
                (step + 1) as f32 * STEP >= stats.startup - 1e-3,
                "{weapon:?}: not before the startup is over"
            );
        }
    }

    #[test]
    fn a_swing_hurts_nothing_in_its_startup_and_nothing_in_its_return() {
        let world = first();
        let weapon = Weapon::Maul;
        let stats = weapon.stats();
        let mut game = fight(Some(weapon), 2.0);
        stepped(&mut game, world, attack());
        let mut phases = Vec::new();
        for _ in 0..200 {
            let events = stepped(&mut game, world, idle());
            let phase = game.swing_view().phase;
            if hits(&[events]).is_empty() {
                continue;
            }
            phases.push(phase);
        }
        assert_eq!(phases.len(), 1);
        assert!(phases[0] == SwingPhase::Active);
        // A monster that steps into reach after the active part is never hurt by this swing.
        let mut game = fight(Some(weapon), 50.0);
        stepped(&mut game, world, attack());
        while game.swing_view().phase != SwingPhase::Return {
            stepped(&mut game, world, idle());
        }
        put_monster(&mut game, 0, 1.5);
        for _ in 0..steps_of(stats.ret) + 2 {
            assert!(hits(&[stepped(&mut game, world, idle())]).is_empty());
        }
    }

    #[test]
    fn the_swing_hurts_what_stands_within_reach_plus_the_radius_and_nothing_further() {
        let reach = Weapon::Hatchet.stats().reach;
        let radius = MonsterKind::Mawworm.radius();
        let mut game = fight(Some(Weapon::Hatchet), reach + radius - 0.02);
        assert_eq!(
            hits(&swing_once(&mut game)).len(),
            1,
            "just inside reach + radius"
        );
        let mut game = fight(Some(Weapon::Hatchet), reach + radius + 0.02);
        assert!(hits(&swing_once(&mut game)).is_empty(), "just outside");
        // To the side of the look the swing misses what is in front of it.
        let mut game = fight(Some(Weapon::Hatchet), 1.5);
        put_monster_at(&mut game, 0, 0.5, 1.5);
        assert!(hits(&swing_once(&mut game)).is_empty(), "outside the arc");
    }

    #[test]
    fn with_no_weapon_in_hand_the_attack_button_does_nothing() {
        let world = first();
        let mut game = fight(None, 1.5);
        let events = stepped(&mut game, world, attack());
        assert!(events.is_empty());
        for _ in 0..120 {
            assert!(stepped(&mut game, world, attack()).is_empty());
        }
        assert_eq!(game.swing_view().phase, SwingPhase::Idle);
        assert_eq!(game.swing_view().weapon, None);
        assert_eq!(game.swing_fraction(), 1.0, "the bar is untouched");
        assert_eq!(
            game.monsters()[0].health_fraction,
            1.0,
            "and so is the monster"
        );
    }

    #[test]
    fn pressing_attack_during_a_swing_is_ignored_until_the_return_has_ended() {
        let world = first();
        let weapon = Weapon::Hatchet;
        let stats = weapon.stats();
        let mut game = fight(Some(weapon), 50.0);
        let mut started = Vec::new();
        for step in 0..90 {
            if stepped(&mut game, world, attack()).contains(&Event::SwingStarted) {
                started.push(step);
            }
        }
        let total = steps_of(stats.startup) + steps_of(stats.active) + steps_of(stats.ret);
        assert_eq!(started.len(), 2, "{started:?}");
        assert_eq!(started[0], 0);
        assert!(
            (started[1] as i64 - total as i64).abs() <= 2,
            "the second swing began at {} for a swing of {total} steps",
            started[1]
        );
    }

    #[test]
    fn the_swings_power_is_the_bar_at_the_press_and_the_bar_falls_then_holds_then_refills() {
        let world = first();
        for weapon in Weapon::ALL {
            let stats = weapon.stats();
            let mut game = fight(Some(weapon), 50.0);
            game.player.swing_mut().spend(0.4);
            let at_press = game.swing_fraction();
            assert!((at_press - 0.6).abs() < 1e-5);
            stepped(&mut game, world, attack());
            // No refill between the press and the active part, which the delay does not change.
            let startup_steps = steps_of(stats.startup);
            for _ in 1..startup_steps - 1 {
                stepped(&mut game, world, idle());
                assert!(
                    (game.swing_fraction() - at_press).abs() < 1e-6,
                    "{weapon:?} held"
                );
            }
            stepped(&mut game, world, idle());
            assert_eq!(game.swing_view().phase, SwingPhase::Active);
            assert!(
                (game.swing_view().power - at_press).abs() < 1e-6,
                "the power is the bar at the press"
            );
            assert_eq!(game.swing_fraction(), 0.0, "the bar fell to 0");
            // It holds at 0 through the active part and the recovery delay after it, then refills.
            let hold_steps = steps_of(stats.active + stats.delay);
            for _ in 0..hold_steps - 2 {
                stepped(&mut game, world, idle());
                assert_eq!(game.swing_fraction(), 0.0, "{weapon:?} held at 0");
            }
            for _ in 0..4 {
                stepped(&mut game, world, idle());
            }
            let refilled = game.swing_fraction();
            assert!(
                refilled > 0.0 && refilled < stats.refill * 4.0 * STEP + 1e-3,
                "{weapon:?} began to refill after the delay: {refilled}"
            );
            // And at the weapon's rate: one more second adds `refill`.
            for _ in 0..60 {
                stepped(&mut game, world, idle());
            }
            let later = game.swing_fraction();
            assert!(
                (later - refilled - stats.refill).abs() < 0.01,
                "{weapon:?}: {} a second against {}",
                later - refilled,
                stats.refill
            );
        }
    }

    #[test]
    fn the_recovery_delay_runs_from_the_end_of_the_active_part() {
        let world = first();
        let weapon = Weapon::Maul;
        let stats = weapon.stats();
        let mut game = fight(Some(weapon), 50.0);
        stepped(&mut game, world, attack());
        let mut steps = 1;
        while game.swing_view().phase != SwingPhase::Active {
            stepped(&mut game, world, idle());
            steps += 1;
        }
        let began = steps;
        while game.swing_fraction() == 0.0 {
            stepped(&mut game, world, idle());
            steps += 1;
            assert!(steps < 600);
        }
        let held = (steps - began) as f32 * STEP;
        let wanted = stats.active + stats.delay;
        assert!(
            (held - wanted).abs() <= 2.0 * STEP,
            "the bar stayed at 0 for {held} s, the active part and its delay are {wanted} s"
        );
    }

    #[test]
    fn a_swing_with_the_bar_at_zero_still_scratches_and_does_not_flinch() {
        let mut game = fight(Some(Weapon::Hatchet), 1.5);
        game.player.swing_mut().spend(1.0);
        let events = swing_once(&mut game);
        let (damage, glancing, flinch) = first_hit(&events).expect("a hit");
        assert!(glancing && !flinch);
        // 14 times the worm's weakness (1.0 slash, 1.0 hit) times a tenth.
        assert!((damage - 1.4).abs() < 1e-4, "{damage}");
        assert!(game.monsters()[0].health_fraction < 1.0);
    }

    #[test]
    fn a_full_bar_hits_for_all_the_damage_and_flinches_a_worm_that_is_up() {
        let mut game = fight(Some(Weapon::Maul), 2.5);
        set_phase(&mut game, 0, MonsterPhase::Alert);
        let events = swing_once(&mut game);
        let (damage, glancing, flinch) = first_hit(&events).expect("a hit");
        // The maul: 5 slash + 28 hit against a weakness of 1.0 each, a full bar: 33.
        assert!((damage - 33.0).abs() < 1e-3, "{damage}");
        assert!(!glancing && flinch, "a power of 1 flinches");
        assert!(game.monsters()[0].phase == MonsterPhase::Flinch);
    }

    #[test]
    fn a_hit_on_a_recovering_monster_takes_the_bonus() {
        let mut game = fight(Some(Weapon::Hatchet), 2.0);
        set_phase(&mut game, 0, MonsterPhase::Recovery);
        let events = swing_once(&mut game);
        let (damage, glancing, _) = first_hit(&events).expect("a hit");
        assert!(!glancing);
        assert!((damage - 14.0 * 1.5).abs() < 1e-3, "{damage}");
    }

    #[test]
    fn a_hit_wakes_a_sleeping_worm_and_a_hit_that_kills_it_is_reported() {
        let mut game = fight(Some(Weapon::Maul), 2.5);
        let events = swing_once(&mut game);
        assert!(
            events
                .iter()
                .flatten()
                .any(|e| matches!(e, Event::MonsterRose { monster: 0 }))
        );
        assert_eq!(game.monsters()[0].phase, MonsterPhase::Rising);
        // 33 a hit: a worm of 40 health needs two; the second is at the maul's own pace.
        let mut game = fight(Some(Weapon::Maul), 2.5);
        game.monsters[0].take_hit(30.0, false);
        let events = swing_once(&mut game);
        assert!(
            events
                .iter()
                .flatten()
                .any(|e| matches!(e, Event::MonsterDied { monster: 0 }))
        );
        assert_eq!(game.monsters()[0].phase, MonsterPhase::Dying);
    }

    #[test]
    fn a_landed_hit_freezes_the_game_for_the_hit_stop_and_nothing_moves_meanwhile() {
        let world = first();
        let mut game = fight(Some(Weapon::Hatchet), 1.5);
        stepped(&mut game, world, attack());
        let mut landed = false;
        for _ in 0..200 {
            if !hits(&[stepped(&mut game, world, idle())]).is_empty() {
                landed = true;
                break;
            }
        }
        assert!(landed);
        let snapshot = |game: &Game| {
            let swing = SwingView {
                frozen: false,
                ..game.swing_view()
            };
            let monsters: Vec<MonsterView> = game
                .monsters()
                .into_iter()
                .map(|monster| MonsterView {
                    frozen: false,
                    ..monster
                })
                .collect();
            (swing, game.swing_fraction(), monsters)
        };
        let before = snapshot(&game);
        let frozen = steps_of(HIT_STOP);
        assert_eq!(frozen, 4, "0.06 s is 3.6 steps, so four");
        for _ in 0..frozen {
            let events = stepped(&mut game, world, idle());
            assert!(events.is_empty());
            assert_eq!(snapshot(&game), before, "nothing moved");
        }
        stepped(&mut game, world, idle());
        assert_ne!(snapshot(&game).0, before.0, "then the game goes on");
    }

    #[test]
    fn a_swing_right_after_a_run_is_weak_and_one_after_a_pause_is_strong() {
        let world = first();
        let run = || keys(&[Action::Forward, Action::Run]);
        // Two seconds of running spend 0.6 of the bar: the swing's power is the 0.4 left.
        let mut game = Game::new(world, Start::Ravine, armed(Weapon::Hatchet));
        for _ in 0..120 {
            stepped(&mut game, world, run());
        }
        put_monster(&mut game, 0, 1.5);
        let (damage, glancing, _) = first_hit(&swing_once(&mut game)).expect("a hit");
        assert!(!glancing);
        assert!(
            (damage - 14.0 * (0.25 + 0.75 * 0.4)).abs() < 0.05,
            "{damage}"
        );
        // Four seconds spend all of it: a glancing blow.
        let mut game = Game::new(world, Start::Ravine, armed(Weapon::Hatchet));
        for _ in 0..240 {
            stepped(&mut game, world, run());
        }
        put_monster(&mut game, 0, 1.5);
        let (damage, glancing, _) = first_hit(&swing_once(&mut game)).expect("a hit");
        assert!(glancing && (damage - 1.4).abs() < 1e-3, "{damage}");
        // A run that ends, then a pause of 2 s, refills the bar: a full blow.
        let mut game = Game::new(world, Start::Ravine, armed(Weapon::Hatchet));
        for _ in 0..240 {
            stepped(&mut game, world, run());
        }
        for _ in 0..120 {
            stepped(&mut game, world, idle());
        }
        put_monster(&mut game, 0, 1.5);
        let (damage, glancing, _) = first_hit(&swing_once(&mut game)).expect("a hit");
        assert!(!glancing && (damage - 14.0).abs() < 1e-3, "{damage}");
    }

    #[test]
    fn running_during_the_startup_does_not_spend_the_bar_the_swing_took() {
        let world = first();
        let mut game = fight(Some(Weapon::Maul), 50.0);
        stepped(&mut game, world, attack());
        for _ in 0..30 {
            stepped(&mut game, world, keys(&[Action::Forward, Action::Run]));
        }
        assert_eq!(
            game.swing_fraction(),
            1.0,
            "held through the startup, run or not"
        );
    }

    #[test]
    fn the_same_fight_twice_gives_the_same_game() {
        let world = first();
        let play = || {
            let mut game = fight(Some(Weapon::Hatchet), 2.0);
            game.set_monsters_act(true);
            let mut log = Vec::new();
            for step in 0..400 {
                let input = if step % 70 == 0 { attack() } else { idle() };
                log.push(stepped(&mut game, world, input));
            }
            (
                log,
                game.health().to_bits(),
                game.swing_fraction().to_bits(),
            )
        };
        assert_eq!(play(), play());
    }

    #[test]
    fn two_monsters_in_one_sweep_are_each_hit_once() {
        let mut game = fight(Some(Weapon::Hatchet), 1.5);
        put_monster_at(&mut game, 0, 1.5, -0.4);
        put_monster_at(&mut game, 1, 1.5, 0.4);
        let events = swing_once(&mut game);
        let mut found = hits(&events);
        found.sort_by_key(|&(_, monster)| monster);
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!(found[0].1, 0);
        assert_eq!(found[1].1, 1);
        assert_eq!(found[0].0, found[1].0, "in the same step");
        assert!(game.monsters().iter().all(|m| m.health_fraction < 1.0));
    }

    #[test]
    fn a_dying_or_gone_monster_is_not_hit() {
        for phase in [MonsterPhase::Dying, MonsterPhase::Gone] {
            let mut game = fight(Some(Weapon::Hatchet), 1.5);
            set_phase(&mut game, 0, phase);
            let events = swing_once(&mut game);
            assert!(hits(&events).is_empty(), "{phase:?}");
            assert_eq!(game.monsters()[0].health_fraction, 1.0);
        }
    }
}
