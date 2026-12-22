//! Fighting: the weapons and their numbers, the swing's phases, the power a swing takes from the
//! swing bar, the damage it deals to a monster, how strongly the blow shows on it and the damage a
//! monster deals to the player (`docs/design/gameplay.md`, Fighting and Items and equipment).
//! Pure.
//!
//! **A swing** has a startup (the weapon draws back; nothing hurts yet), a held part (the weapon
//! stays readied for as long as the attack button is down once the startup is over), an active
//! part (it hurts what it touches, from the weapon's impact time on) and a return (the player can
//! walk meanwhile). [`Swing`] holds the phase and counts its time in the game's steps; the startup,
//! the active part and the return each last the number of steps that reaches their row's time, and
//! the remainder of a step carries into the next phase, so together they last their sum. The held
//! part has no time limit. The active part begins in the step in which the startup is over and the
//! button is up: a click draws back and strikes with no wait beyond the startup, and a hold of any
//! length strikes in the step where it ends. A new swing starts at a press when the weapon is at
//! rest, or in the step the return ends when the button is down then
//! ([`Swing::return_ends_in_a_step`]).
//!
//! **The bar** refills at [`READY_REFILL_SHARE`](super::tuning::READY_REFILL_SHARE) of the weapon's
//! rate from the press to the start of the active part (the player's step does it, and a run costs
//! the bar as always). At the start of the active part the swing's power is what the bar holds,
//! the bar empties and stays at 0 until the active part has ended and the weapon's recovery delay
//! after it is over.
//!
//! **The sweep** is the active part's reach, from the weapon's impact time to the end of the
//! active part: [`in_sweep`] says whether a monster is within the weapon's reach plus the
//! monster's radius and within [`ATTACK_HALF_ARC_DEGREES`] to each side of where the player looks,
//! on the ground plan. A monster is hit at most once per swing ([`Swing::mark_hit`]).

use glam::Vec2;

use super::bars::Bar;
use super::tuning::{
    ATTACK_HALF_ARC_DEGREES, BLOW_STRENGTH_BASE, BLOW_STRENGTH_SLOPE, FLINCH_POWER,
    GLANCING_BLOW_STRENGTH, GLANCING_POWER, GLANCING_SHARE, POWER_BASE, POWER_SLOPE,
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
    /// How long the weapon draws back before it can strike, in seconds. The attack button still
    /// down after it keeps the weapon readied; the button up lets it strike at once.
    pub startup: f32,
    /// How long the strike lasts, in seconds: the weapon hurts during it, from `impact` on.
    pub active: f32,
    /// How long into the active part the weapon reaches what it strikes, in seconds: it hurts
    /// from then until the active part ends. 0 hurts from the first step.
    pub impact: f32,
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
    active: 0.25,
    impact: 0.08,
    ret: 0.40,
    delay: 0.30,
    refill: 0.5,
};

const MAUL: WeaponStats = WeaponStats {
    damage: [5.0, 28.0, 0.0],
    reach: 2.3,
    startup: 1.00,
    active: 0.36,
    impact: 0.15,
    ret: 1.00,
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
    /// The weapon stays drawn back for as long as the attack button is down after the startup;
    /// nothing hurts yet. The phase has no time limit.
    Held,
    /// The weapon moves through its arc and hurts what it touches, from its impact time on.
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

    /// Seconds into the phase, counted in whole steps: 0 while the weapon is held, a phase with no
    /// length.
    pub fn elapsed(&self) -> f32 {
        self.elapsed
    }

    /// How long the phase lasts, in seconds: 0 when idle and while the weapon is held, which
    /// lasts until the button comes up.
    pub fn length(&self) -> f32 {
        match (self.weapon, self.phase) {
            (Some(weapon), SwingPhase::Startup) => weapon.stats().startup,
            (Some(weapon), SwingPhase::Active) => weapon.stats().active,
            (Some(weapon), SwingPhase::Return) => weapon.stats().ret,
            _ => 0.0,
        }
    }

    /// The power the active part started with: what the swing bar held when the active part
    /// began. It is 0 until the active part starts.
    pub fn power(&self) -> f32 {
        self.power
    }

    /// Whether the weapon is being readied, from the press to the start of the active part: it
    /// draws back, or it is held drawn back. The swing bar refills at the share of the weapon's
    /// rate meanwhile ([`super::tuning::READY_REFILL_SHARE`]).
    pub fn is_readying(&self) -> bool {
        matches!(self.phase, SwingPhase::Startup | SwingPhase::Held)
    }

    /// Whether the weapon hurts what it touches: the active part has run for the weapon's impact
    /// time and has not ended. The time is judged in whole steps, like the end of a phase.
    pub fn is_hurting(&self) -> bool {
        match (self.weapon, self.phase) {
            (Some(weapon), SwingPhase::Active) => {
                self.elapsed >= weapon.stats().impact - TIME_SLACK
            }
            _ => false,
        }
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

    /// Whether the swing is in its return and the next step ends it, as [`Swing::advance`] judges.
    pub fn return_ends_in_a_step(&self) -> bool {
        self.phase == SwingPhase::Return && self.elapsed + STEP >= self.length() - TIME_SLACK
    }

    /// Goes on by one step, `held` being whether the attack button is down in it. The active part
    /// begins in the step in which the startup is over and the button is up, or, with the weapon
    /// held, in the first step in which the button is up: the swing's power is what `bar` holds,
    /// and the bar empties and stays at 0 for the active part and the weapon's delay after it. A
    /// button still down when the startup is over holds the weapon drawn back, with no time
    /// limit. Returns whether the active part began in this step.
    pub fn advance(&mut self, held: bool, bar: &mut Bar) -> bool {
        let Some(weapon) = self.weapon else {
            return false;
        };
        if self.phase == SwingPhase::Held {
            if held {
                return false;
            }
            self.begin_active(weapon, bar);
            return true;
        }
        self.elapsed += STEP;
        if self.elapsed < self.length() - TIME_SLACK {
            return false;
        }
        let carried = (self.elapsed - self.length()).max(0.0);
        self.elapsed = carried;
        match self.phase {
            SwingPhase::Startup if held => {
                self.phase = SwingPhase::Held;
                self.elapsed = 0.0;
            }
            SwingPhase::Startup => {
                self.begin_active(weapon, bar);
                return true;
            }
            SwingPhase::Active => self.phase = SwingPhase::Return,
            SwingPhase::Return => *self = Swing::idle(),
            SwingPhase::Held | SwingPhase::Idle => {}
        }
        false
    }

    /// The active part begins: the power is what `bar` holds, and the bar empties and stays at 0
    /// for the active part and the weapon's delay after it.
    fn begin_active(&mut self, weapon: Weapon, bar: &mut Bar) {
        let stats = weapon.stats();
        self.phase = SwingPhase::Active;
        self.power = bar.value();
        bar.empty_and_hold(stats.active + stats.delay);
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

/// How strongly a blow of `power` shows on the monster that takes it, from 0 to 1: the peak of its
/// flash and the size of its jolt. A glancing blow shows [`GLANCING_BLOW_STRENGTH`]; any other
/// shows `BLOW_STRENGTH_BASE + BLOW_STRENGTH_SLOPE * power`, so a harder swing shows more and a
/// glancing blow shows less than any other.
pub fn blow_strength(power: f32, glancing: bool) -> f32 {
    if glancing {
        GLANCING_BLOW_STRENGTH
    } else {
        BLOW_STRENGTH_BASE + BLOW_STRENGTH_SLOPE * power.clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::{FRAC_PI_2, PI};

    use super::*;
    use crate::game::fixture::first;
    use crate::game::items::Loadout;
    use crate::game::monsters::MonsterPhase;
    use crate::game::test_support::{
        armed, attack, click, hold_attack, idle, keys, put_monster, put_monster_at, set_phase,
        stepped,
    };
    use crate::game::tuning::{
        HIT_FLASH_TIME, HIT_JOLT_TIME, HIT_STOP, READY_REFILL_SHARE, RUN_COST,
    };
    use crate::game::{Event, Game, MonsterView, Start, SwingView};
    use crate::input::Action;
    use crate::world::markers::MonsterKind;

    fn steps_of(seconds: f32) -> usize {
        (seconds / STEP - TIME_SLACK / STEP).ceil() as usize
    }

    /// What the bar gains in `steps` steps of a weapon being readied: the weapon's rate at the
    /// ready share.
    fn readied_gain(weapon: Weapon, steps: usize) -> f32 {
        steps as f32 * weapon.stats().refill * READY_REFILL_SHARE * STEP
    }

    // ---- AC12: the phases and their times

    /// Runs a swing of `weapon` from its press, the attack button down in the first `down` steps
    /// and up after, to its end. Gives each part it passes through with the number of steps it is
    /// seen at the start of, and the step in which the active part began.
    fn run_swing(weapon: Weapon, down: usize) -> (Vec<(SwingPhase, usize)>, Option<usize>) {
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
            if swing.advance(steps < down, &mut bar) {
                began = Some(steps);
            }
            steps += 1;
            assert!(steps < 1000);
        }
        (seen, began)
    }

    #[test]
    fn a_swing_passes_through_startup_active_and_return_with_the_times_of_its_row() {
        for weapon in Weapon::ALL {
            let stats = weapon.stats();
            // A click: the button is up when the startup ends.
            let (seen, began) = run_swing(weapon, 0);
            let phases: Vec<SwingPhase> = seen.iter().map(|(phase, _)| *phase).collect();
            assert_eq!(
                phases,
                [SwingPhase::Startup, SwingPhase::Active, SwingPhase::Return]
            );
            // Each phase lasts the steps that reach its time, give or take the carried remainder.
            let steps: usize = seen.iter().map(|(_, count)| count).sum();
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
    fn a_swing_with_the_button_down_has_a_held_part_that_ends_in_the_step_the_button_comes_up() {
        for weapon in Weapon::ALL {
            let stats = weapon.stats();
            let startup_steps = steps_of(stats.startup);
            // The button stays down through the startup and two seconds more.
            let down = startup_steps + 120;
            let (seen, began) = run_swing(weapon, down);
            let phases: Vec<SwingPhase> = seen.iter().map(|(phase, _)| *phase).collect();
            assert_eq!(
                phases,
                [
                    SwingPhase::Startup,
                    SwingPhase::Held,
                    SwingPhase::Active,
                    SwingPhase::Return
                ],
                "{weapon:?}"
            );
            assert_eq!(
                seen[0].1, startup_steps,
                "the startup lasts as it does for a click"
            );
            assert_eq!(
                seen[1].1,
                down + 1 - startup_steps,
                "{weapon:?}: held from the end of the startup to the step the button is up"
            );
            assert_eq!(
                began,
                Some(down),
                "the active part begins in the first step the button is up"
            );
            for ((_, count), time) in seen[2..].iter().zip([stats.active, stats.ret]) {
                let lasted = *count as f32 * STEP;
                assert!(
                    (lasted - time).abs() <= STEP + 1e-4,
                    "{weapon:?}: {lasted} for {time}"
                );
            }
        }
    }

    #[test]
    fn the_held_part_has_no_time_and_no_limit_and_the_bar_is_taken_only_when_it_ends() {
        for weapon in Weapon::ALL {
            let mut swing = Swing::idle();
            let mut bar = Bar::at(0.7);
            assert!(swing.start(weapon));
            for _ in 0..steps_of(weapon.stats().startup) {
                assert!(!swing.advance(true, &mut bar));
            }
            // Fifty seconds with the button down change nothing.
            for _ in 0..3000 {
                assert!(!swing.advance(true, &mut bar));
                assert_eq!(swing.phase(), SwingPhase::Held, "{weapon:?}");
                assert_eq!(swing.elapsed(), 0.0);
                assert_eq!(swing.length(), 0.0);
                assert_eq!(swing.power(), 0.0);
                assert!(swing.is_readying() && !swing.is_hurting());
                assert_eq!(bar.value(), 0.7, "the swing leaves the bar alone");
            }
            assert!(swing.advance(false, &mut bar), "the button comes up");
            assert_eq!(swing.phase(), SwingPhase::Active);
            assert_eq!(
                swing.elapsed(),
                0.0,
                "the active part starts from its start"
            );
            assert_eq!(swing.power(), 0.7, "the power is what the bar held");
            assert_eq!(bar.value(), 0.0);
            assert!(bar.is_holding());
            assert!(!swing.is_readying());
        }
    }

    #[test]
    fn the_button_decides_in_the_step_that_ends_the_startup() {
        for weapon in Weapon::ALL {
            let startup_steps = steps_of(weapon.stats().startup);
            let mut bar = Bar::full();
            // Up in that step: the active part begins in it, as for a click.
            let mut swing = Swing::idle();
            assert!(swing.start(weapon));
            for _ in 1..startup_steps {
                assert!(!swing.advance(true, &mut bar));
                assert_eq!(swing.phase(), SwingPhase::Startup, "{weapon:?}");
            }
            assert!(swing.advance(false, &mut bar));
            assert_eq!(swing.phase(), SwingPhase::Active);
            // Down in that step: the weapon is held, and strikes in the first step it is up.
            let mut swing = Swing::idle();
            assert!(swing.start(weapon));
            for _ in 0..startup_steps {
                assert!(!swing.advance(true, &mut bar));
            }
            assert_eq!(swing.phase(), SwingPhase::Held);
            assert!(swing.advance(false, &mut bar));
            assert_eq!(swing.phase(), SwingPhase::Active);
            // Up for the startup, down again at its end: it is held. Only the end counts.
            let mut swing = Swing::idle();
            assert!(swing.start(weapon));
            for _ in 1..startup_steps {
                assert!(!swing.advance(false, &mut bar));
                assert_eq!(swing.phase(), SwingPhase::Startup);
            }
            assert!(!swing.advance(true, &mut bar));
            assert_eq!(swing.phase(), SwingPhase::Held);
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
            swing.advance(false, &mut bar);
        }
        assert_eq!(
            swing.weapon(),
            Some(Weapon::Hatchet),
            "the first swing goes on"
        );
        while swing.phase() == SwingPhase::Return {
            assert!(!swing.start(Weapon::Hatchet), "not during the return");
            swing.advance(false, &mut bar);
        }
        assert_eq!(swing.phase(), SwingPhase::Idle);
        assert!(swing.start(Weapon::Maul), "once the return has ended");
        // Nor while the weapon is held drawn back.
        let mut swing = Swing::idle();
        assert!(swing.start(Weapon::Hatchet));
        while swing.phase() != SwingPhase::Held {
            swing.advance(true, &mut bar);
        }
        assert!(!swing.start(Weapon::Hatchet), "not while it is held");
        assert!(!swing.start(Weapon::Maul));
        assert_eq!(swing.weapon(), Some(Weapon::Hatchet));
        assert_eq!(swing.phase(), SwingPhase::Held);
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
                hatchet.impact,
                hatchet.ret,
                hatchet.delay,
                hatchet.refill
            ],
            [1.8, 0.45, 0.25, 0.08, 0.40, 0.30, 0.5]
        );
        let maul = Weapon::Maul.stats();
        assert_eq!(maul.damage, [5.0, 28.0, 0.0]);
        assert_eq!(
            [
                maul.reach,
                maul.startup,
                maul.active,
                maul.impact,
                maul.ret,
                maul.delay,
                maul.refill
            ],
            [2.3, 1.00, 0.36, 0.15, 1.00, 1.60, 0.28]
        );
    }

    #[test]
    fn a_weapons_impact_lies_inside_its_active_part() {
        for weapon in Weapon::ALL {
            let stats = weapon.stats();
            assert!(
                stats.impact >= 0.0 && stats.impact < stats.active,
                "{weapon:?}: a weapon that reaches at {} s of a strike of {} s",
                stats.impact,
                stats.active
            );
        }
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

    #[test]
    fn a_blows_strength_is_a_fixed_share_when_it_glances_and_grows_with_the_power_otherwise() {
        // Any power under the threshold is a glancing blow, and shows the glancing strength.
        for power in [0.0, 0.1, GLANCING_POWER - 0.001] {
            let blow = damage_to_monster(Weapon::Hatchet, &[1.0; 3], power, false);
            assert!(blow.glancing, "{power}");
            assert_eq!(blow_strength(power, blow.glancing), GLANCING_BLOW_STRENGTH);
        }
        // Any other shows the base plus the slope times the power: a harder swing shows more, and
        // every one more than a glancing blow.
        let mut last = GLANCING_BLOW_STRENGTH;
        for power in [GLANCING_POWER, 0.4, 0.6, FLINCH_POWER, 0.9, 1.0] {
            let blow = damage_to_monster(Weapon::Hatchet, &[1.0; 3], power, false);
            assert!(!blow.glancing, "{power}");
            let strength = blow_strength(power, blow.glancing);
            assert_eq!(strength, BLOW_STRENGTH_BASE + BLOW_STRENGTH_SLOPE * power);
            assert!(
                strength > last,
                "a power of {power}: {strength} after {last}"
            );
            last = strength;
        }
        // The strength is a share from 0 to 1 whatever the power, and a full swing shows the most.
        const {
            assert!(GLANCING_BLOW_STRENGTH > 0.0 && BLOW_STRENGTH_BASE + BLOW_STRENGTH_SLOPE <= 1.0)
        };
        for (power, glancing) in [
            (-1.0, true),
            (0.0, true),
            (0.5, false),
            (1.0, false),
            (9.0, false),
        ] {
            let strength = blow_strength(power, glancing);
            assert!((0.0..=1.0).contains(&strength), "{power}: {strength}");
        }
        assert_eq!(blow_strength(9.0, false), blow_strength(1.0, false));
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
    fn a_swing_hurts_only_in_its_active_part_from_its_impact_time_and_each_monster_once() {
        let world = first();
        for weapon in Weapon::ALL {
            let stats = weapon.stats();
            let mut game = fight(Some(weapon), stats.reach);
            let mut began = None;
            let mut hurting_from = None;
            let mut found = Vec::new();
            for step in 0..200 {
                let events = stepped(&mut game, world, if step == 0 { attack() } else { idle() });
                assert_eq!(
                    events.contains(&Event::SwingStarted),
                    step == 0,
                    "{weapon:?}: only the press starts it"
                );
                let view = game.swing_view();
                if view.phase == SwingPhase::Active {
                    began.get_or_insert(step);
                    if view.elapsed >= stats.impact - TIME_SLACK {
                        hurting_from.get_or_insert(step);
                    }
                }
                if !hits(&[events]).is_empty() {
                    assert!(
                        view.phase == SwingPhase::Active
                            && view.elapsed >= stats.impact - TIME_SLACK,
                        "{weapon:?}: a hit in step {step} in {view:?}"
                    );
                    found.push(step);
                }
            }
            assert_eq!(found.len(), 1, "{weapon:?}: once per monster per swing");
            // The press is in step 0; the active part begins in the step that ends the startup,
            // and the weapon reaches what it strikes `impact` seconds into it.
            let began = began.expect("the active part began");
            assert_eq!(began, steps_of(stats.startup) - 1, "{weapon:?}");
            assert_eq!(
                found[0],
                began + steps_of(stats.impact),
                "{weapon:?}: the hit comes at the weapon's impact time"
            );
            assert_eq!(
                Some(found[0]),
                hurting_from,
                "{weapon:?}: in the first step it hurts"
            );
        }
    }

    #[test]
    fn a_swing_hurts_from_its_impact_time_and_not_before() {
        let world = first();
        for weapon in Weapon::ALL {
            let stats = weapon.stats();
            let mut game = fight(Some(weapon), stats.reach);
            let mut landed = false;
            for step in 0..200 {
                let events = stepped(&mut game, world, if step == 0 { click() } else { idle() });
                let view = game.swing_view();
                let reaches =
                    view.phase == SwingPhase::Active && view.elapsed >= stats.impact - TIME_SLACK;
                let hit = !hits(&[events]).is_empty();
                assert_eq!(
                    hit,
                    reaches && !landed,
                    "{weapon:?} step {step}: {view:?}, hit {hit}"
                );
                landed |= hit;
            }
            assert!(landed, "{weapon:?}");
        }
    }

    #[test]
    fn the_sweep_is_judged_from_the_impact_time_on_where_the_monster_then_stands() {
        let world = first();
        for weapon in Weapon::ALL {
            let stats = weapon.stats();
            let near = stats.reach;
            let far = stats.reach + MonsterKind::Mawworm.radius() + 1.0;
            // The step before the weapon arrives: the active part is on, but the impact is next.
            let before_impact = |game: &Game| {
                let view = game.swing_view();
                view.phase == SwingPhase::Active && view.elapsed + STEP >= stats.impact - TIME_SLACK
            };
            // A monster in reach through the startup and the start of the active part, and gone
            // when the weapon arrives, is not hurt.
            let mut game = fight(Some(weapon), near);
            stepped(&mut game, world, click());
            while !before_impact(&game) {
                let events = stepped(&mut game, world, idle());
                assert!(
                    hits(&[events]).is_empty(),
                    "{weapon:?}: not before the impact"
                );
            }
            put_monster(&mut game, 0, far);
            for _ in 0..200 {
                let events = stepped(&mut game, world, idle());
                assert!(hits(&[events]).is_empty(), "{weapon:?}: it was gone");
            }
            assert_eq!(game.monsters()[0].health_fraction, 1.0);
            // One out of reach until then, and in front of the weapon when it arrives, is hurt in
            // that step.
            let mut game = fight(Some(weapon), far);
            stepped(&mut game, world, click());
            while !before_impact(&game) {
                stepped(&mut game, world, idle());
            }
            put_monster(&mut game, 0, near);
            let events = stepped(&mut game, world, idle());
            assert_eq!(
                hits(&[events]).len(),
                1,
                "{weapon:?}: hit as the weapon arrives"
            );
        }
    }

    #[test]
    fn a_hold_of_two_seconds_then_a_release_strikes_in_that_step() {
        let world = first();
        let held_steps = 120;
        for weapon in Weapon::ALL {
            let stats = weapon.stats();
            let mut game = fight(Some(weapon), stats.reach);
            game.player.swing_mut().spend(0.5);
            let at_press = game.swing_fraction();
            assert!(stepped(&mut game, world, attack()).contains(&Event::SwingStarted));
            for _ in 0..held_steps {
                let events = stepped(&mut game, world, hold_attack());
                assert!(
                    events.is_empty(),
                    "{weapon:?}: nothing happens while it is held"
                );
            }
            let view = game.swing_view();
            assert_eq!(view.phase, SwingPhase::Held, "{weapon:?}");
            assert_eq!(view.power, 0.0, "no power until the strike");
            assert_eq!(game.monsters()[0].health_fraction, 1.0, "nothing hurts yet");
            // The button comes up: the active part begins in this very step, with the bar's value
            // of the step as its power, and the bar is empty.
            let events = stepped(&mut game, world, idle());
            let view = game.swing_view();
            assert_eq!(
                view.phase,
                SwingPhase::Active,
                "{weapon:?}: strikes in that step"
            );
            assert!(view.elapsed < STEP, "from its start");
            assert!(
                !events.contains(&Event::SwingStarted),
                "the press was the start of the swing"
            );
            let steps_readied = 1 + held_steps + 1;
            let wanted = (at_press + readied_gain(weapon, steps_readied)).min(1.0);
            assert!(
                (view.power - wanted).abs() < 1e-3,
                "{weapon:?}: a power of {} for a bar of {wanted}",
                view.power
            );
            assert_eq!(game.swing_fraction(), 0.0, "the strike takes the bar");
            // The weapon reaches the monster at its impact time.
            let mut at = hits(&[events]).first().map(|_| 0);
            for later in 1..=steps_of(stats.impact) + 3 {
                let events = stepped(&mut game, world, idle());
                if !hits(&[events]).is_empty() {
                    at.get_or_insert(later);
                }
            }
            assert_eq!(at, Some(steps_of(stats.impact)), "{weapon:?}");
        }
    }

    #[test]
    fn a_click_strikes_after_the_startup_and_no_sooner() {
        let world = first();
        for weapon in Weapon::ALL {
            let stats = weapon.stats();
            let mut game = fight(Some(weapon), stats.reach);
            assert!(stepped(&mut game, world, click()).contains(&Event::SwingStarted));
            for step in 1..steps_of(stats.startup) - 1 {
                stepped(&mut game, world, idle());
                assert_eq!(
                    game.swing_view().phase,
                    SwingPhase::Startup,
                    "{weapon:?} {step}"
                );
            }
            stepped(&mut game, world, idle());
            let view = game.swing_view();
            assert_eq!(
                view.phase,
                SwingPhase::Active,
                "{weapon:?}: with the startup over"
            );
            assert_eq!(game.swing_fraction(), 0.0, "the strike takes the bar");
            // A click's power is the bar at the end of its startup: the full bar of a swing that
            // began with one.
            assert_eq!(view.power, 1.0);
        }
    }

    #[test]
    fn a_click_that_began_with_a_part_of_the_bar_gains_the_slow_refill_of_its_startup() {
        let world = first();
        for weapon in Weapon::ALL {
            let stats = weapon.stats();
            let mut game = fight(Some(weapon), 50.0);
            game.player.swing_mut().spend(0.4);
            let at_press = game.swing_fraction();
            stepped(&mut game, world, click());
            for _ in 1..steps_of(stats.startup) {
                stepped(&mut game, world, idle());
            }
            let view = game.swing_view();
            assert_eq!(view.phase, SwingPhase::Active);
            let gain = readied_gain(weapon, steps_of(stats.startup));
            assert!(
                (view.power - (at_press + gain)).abs() < 1e-4,
                "{weapon:?}: {} for {at_press} and {gain} more",
                view.power
            );
            // A small bonus: the hatchet's startup adds 0.11 to the bar at most, the maul's 0.14.
            assert!(gain > 0.0 && gain < 0.15, "{weapon:?}: {gain}");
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
        // Held down for two seconds and let go, and clicked: nothing readies and nothing strikes.
        for _ in 0..120 {
            assert!(stepped(&mut game, world, hold_attack()).is_empty());
        }
        assert!(stepped(&mut game, world, idle()).is_empty());
        assert!(stepped(&mut game, world, click()).is_empty());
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
        let total = steps_of(stats.startup) + steps_of(stats.active) + steps_of(stats.ret);
        // A click in every step: the button goes down and up each time.
        for step in 0..total + 10 {
            if stepped(&mut game, world, click()).contains(&Event::SwingStarted) {
                started.push(step);
            }
        }
        assert_eq!(started.len(), 2, "{started:?}");
        assert_eq!(started[0], 0);
        assert!(
            (started[1] as i64 - total as i64).abs() <= 2,
            "the second swing began at {} for a swing of {total} steps",
            started[1]
        );
    }

    #[test]
    fn a_button_held_as_the_return_ends_starts_the_next_swing_and_readies_it() {
        let world = first();
        for weapon in Weapon::ALL {
            let mut game = fight(Some(weapon), 50.0);
            stepped(&mut game, world, click());
            while game.swing_view().phase != SwingPhase::Return {
                stepped(&mut game, world, idle());
            }
            // The button goes down in the return: that press starts nothing, but the button still
            // down as the return ends starts the next swing then, in the step the weapon is back.
            assert!(!stepped(&mut game, world, attack()).contains(&Event::SwingStarted));
            let mut started = None;
            for step in 0..steps_of(weapon.stats().ret) + 5 {
                let events = stepped(&mut game, world, hold_attack());
                if events.contains(&Event::SwingStarted) {
                    started = Some(step);
                    break;
                }
            }
            let step = started.unwrap_or_else(|| panic!("{weapon:?}: no swing started"));
            assert_eq!(game.swing_view().phase, SwingPhase::Startup, "{weapon:?}");
            // The weapon came back in the step the swing started: the return lasted its own
            // steps (the press's step, then the held ones up to that step), and not one more.
            assert_eq!(step + 2, steps_of(weapon.stats().ret), "{weapon:?}");
            // Still down once the startup is over: the weapon is held readied, after as many
            // steps as a press's startup takes.
            let steps_to_held = |game: &mut Game| {
                let mut steps = 0;
                while game.swing_view().phase != SwingPhase::Held {
                    stepped(game, world, hold_attack());
                    steps += 1;
                    assert!(steps < 200, "{weapon:?} is never held");
                }
                steps
            };
            let chained = steps_to_held(&mut game);
            let mut pressed = fight(Some(weapon), 50.0);
            stepped(&mut pressed, world, attack());
            assert_eq!(chained, steps_to_held(&mut pressed), "{weapon:?}");
        }
    }

    #[test]
    fn a_button_up_as_the_return_ends_starts_nothing() {
        let world = first();
        for weapon in Weapon::ALL {
            let mut game = fight(Some(weapon), 50.0);
            stepped(&mut game, world, click());
            while game.swing_view().phase != SwingPhase::Return {
                stepped(&mut game, world, idle());
            }
            // Down and up again within the return: nothing is kept for later.
            stepped(&mut game, world, attack());
            let mut started = false;
            for _ in 0..steps_of(weapon.stats().ret) + 60 {
                started |= stepped(&mut game, world, idle()).contains(&Event::SwingStarted);
            }
            assert!(!started, "{weapon:?}");
            assert_eq!(game.swing_view().phase, SwingPhase::Idle, "{weapon:?}");
        }
    }

    #[test]
    fn the_power_is_the_bar_as_the_active_part_starts_and_the_bar_falls_then_holds_then_refills() {
        let world = first();
        assert_eq!(
            READY_REFILL_SHARE, 0.5,
            "half the weapon's rate, as AC13 says"
        );
        for weapon in Weapon::ALL {
            let stats = weapon.stats();
            let mut game = fight(Some(weapon), 50.0);
            game.player.swing_mut().spend(0.4);
            let at_press = game.swing_fraction();
            assert!((at_press - 0.6).abs() < 1e-5);
            // From the press to the active part the bar refills at the share of the weapon's rate.
            let startup_steps = steps_of(stats.startup);
            stepped(&mut game, world, click());
            for steps in 1..startup_steps {
                assert!(
                    (game.swing_fraction() - (at_press + readied_gain(weapon, steps))).abs() < 1e-5,
                    "{weapon:?}: the bar after {steps} steps of the startup"
                );
                stepped(&mut game, world, idle());
            }
            assert_eq!(game.swing_view().phase, SwingPhase::Active);
            let wanted = at_press + readied_gain(weapon, startup_steps);
            assert!(
                (game.swing_view().power - wanted).abs() < 1e-5,
                "the power is the bar as the active part starts: {} for {wanted}",
                game.swing_view().power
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
    fn the_bar_refills_at_the_ready_share_while_the_weapon_is_held_and_never_above_1() {
        let world = first();
        for weapon in Weapon::ALL {
            let stats = weapon.stats();
            let mut game = fight(Some(weapon), 50.0);
            game.player.swing_mut().spend(0.8);
            let at_press = game.swing_fraction();
            // The button stays down through the startup and thirty steps more: the weapon draws
            // back and is then held.
            let down = steps_of(stats.startup) + 30;
            stepped(&mut game, world, attack());
            for _ in 1..down {
                stepped(&mut game, world, hold_attack());
            }
            assert_eq!(game.swing_view().phase, SwingPhase::Held, "{weapon:?}");
            let gained = game.swing_fraction() - at_press;
            assert!(
                (gained - readied_gain(weapon, down)).abs() < 1e-4,
                "{weapon:?}: the bar gained {gained} in {down} steps of being readied"
            );
            assert!(
                gained < stats.refill * down as f32 * STEP,
                "{weapon:?}: slower than the weapon's own rate"
            );
            // The release takes the bar as it is after that step's refill.
            let events = stepped(&mut game, world, idle());
            assert!(!events.contains(&Event::SwingStarted));
            let power = game.swing_view().power;
            assert!(
                (power - (at_press + readied_gain(weapon, down + 1))).abs() < 1e-4,
                "{weapon:?}: a power of {power}"
            );
            // A long hold fills the bar, and no further: a full blow.
            let mut game = fight(Some(weapon), 50.0);
            game.player.swing_mut().spend(0.8);
            stepped(&mut game, world, attack());
            for _ in 0..1200 {
                stepped(&mut game, world, hold_attack());
            }
            assert_eq!(game.swing_fraction(), 1.0, "{weapon:?}");
            stepped(&mut game, world, idle());
            assert_eq!(game.swing_view().power, 1.0, "{weapon:?}");
        }
    }

    #[test]
    fn a_run_while_the_weapon_is_readied_costs_the_bar_as_always_and_stops_its_refill() {
        let world = first();
        let run = || keys(&[Action::Attack, Action::Forward, Action::Run]);
        for weapon in Weapon::ALL {
            let mut game = fight(Some(weapon), 50.0);
            stepped(&mut game, world, attack());
            let mut last = game.swing_fraction();
            // The button is down and the player runs, through the startup and thirty steps into
            // the held part.
            for step in 1..=steps_of(weapon.stats().startup) + 30 {
                stepped(&mut game, world, run());
                let value = game.swing_fraction();
                assert!(
                    (last - value - RUN_COST * STEP).abs() < 1e-5,
                    "{weapon:?} step {step}: {last} then {value}"
                );
                last = value;
            }
            assert_eq!(game.swing_view().phase, SwingPhase::Held, "{weapon:?}");
            // The run ends and the button stays down: the bar refills at the share again.
            for _ in 0..60 {
                stepped(&mut game, world, hold_attack());
            }
            let gained = game.swing_fraction() - last;
            assert!(
                (gained - readied_gain(weapon, 60)).abs() < 1e-4,
                "{weapon:?}: the bar gained {gained} in a second"
            );
            // The strike takes what the bar holds, the run's cost included.
            stepped(&mut game, world, idle());
            let power = game.swing_view().power;
            assert!(
                (power - (last + readied_gain(weapon, 61))).abs() < 1e-4,
                "{weapon:?}: a power of {power}"
            );
        }
    }

    #[test]
    fn a_swing_with_the_bar_at_zero_still_scratches_and_does_not_flinch() {
        // The slow refill of the startup cannot lift an empty bar to the power of a real blow.
        for weapon in Weapon::ALL {
            let gain = readied_gain(weapon, steps_of(weapon.stats().startup));
            assert!(
                gain < GLANCING_POWER,
                "{weapon:?}: an empty bar reaches {gain}"
            );
        }
        let mut game = fight(Some(Weapon::Hatchet), 1.5);
        game.player.swing_mut().spend(1.0);
        let events = swing_once(&mut game);
        let (damage, glancing, flinch) = first_hit(&events).expect("a hit");
        assert!(glancing && !flinch);
        // 14 times the worm's weakness (1.0 slash, 1.0 hit) times a tenth.
        assert!((damage - 1.4).abs() < 1e-4, "{damage}");
        assert!(game.monsters()[0].health_fraction < 1.0);

        // A run through the whole startup and the release, with the bar empty, keeps it at 0
        // exactly (a run stops the refill): the power is 0 and the blow still scratches.
        let world = first();
        let mut game = fight(Some(Weapon::Hatchet), 1.5);
        game.player.swing_mut().spend(1.0);
        let running = |button: bool| {
            let mut held = vec![Action::Forward, Action::Run];
            if button {
                held.push(Action::Attack);
            }
            keys(&held)
        };
        let mut press = running(true);
        press.pressed = attack().pressed;
        let mut events = vec![stepped(&mut game, world, press)];
        for _ in 0..steps_of(Weapon::Hatchet.stats().startup) + 5 {
            events.push(stepped(&mut game, world, running(true)));
        }
        assert_eq!(game.swing_view().phase, SwingPhase::Held);
        events.push(stepped(&mut game, world, running(false)));
        assert_eq!(game.swing_view().phase, SwingPhase::Active);
        assert_eq!(game.swing_view().power, 0.0);
        for _ in 0..30 {
            events.push(stepped(&mut game, world, idle()));
        }
        let (damage, glancing, flinch) = first_hit(&events).expect("a hit");
        assert!(glancing && !flinch);
        assert!((damage - 1.4).abs() < 1e-4, "{damage}");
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

    // ---- The mark of a blow (AC7)

    /// Clicks with `weapon` at a worm within its reach, after `prepare` has set the game up, and
    /// gives the game and the events of the step the blow lands in. `acts` is whether the monsters
    /// act (they do not in a conversation, and in `fight`'s own setup).
    fn at_the_blow(
        weapon: Weapon,
        acts: bool,
        prepare: impl FnOnce(&mut Game),
    ) -> (Game, Vec<Event>) {
        let world = first();
        let mut game = fight(Some(weapon), weapon.stats().reach);
        game.set_monsters_act(acts);
        prepare(&mut game);
        stepped(&mut game, world, click());
        for _ in 0..400 {
            let events = stepped(&mut game, world, idle());
            if first_hit(std::slice::from_ref(&events)).is_some() {
                return (game, events);
            }
        }
        panic!("{weapon:?}: no blow landed in 400 steps");
    }

    #[test]
    fn a_blow_marks_the_worm_in_its_own_step_with_the_strength_of_its_power() {
        for weapon in Weapon::ALL {
            // A bar spent, half spent and full: from the weakest blow to the strongest.
            let mut shown = Vec::new();
            for spent in [1.0, 0.5, 0.0] {
                let (game, events) = at_the_blow(weapon, true, |game| {
                    game.player.swing_mut().spend(spent);
                });
                let (view, power) = (game.monsters()[0], game.swing_view().power);
                let (_, glancing, _) = first_hit(&[events]).expect("a hit");
                assert_eq!(
                    glancing,
                    power < GLANCING_POWER,
                    "{weapon:?}, {spent} spent"
                );
                // The sweep marks the worm and then the monsters act, which ages the mark by the
                // one step the blow's own update goes on for: it was 0 when the sweep set it.
                assert_eq!(view.since_blow, STEP, "{weapon:?}, {spent} spent");
                let wanted = if glancing {
                    GLANCING_BLOW_STRENGTH
                } else {
                    BLOW_STRENGTH_BASE + BLOW_STRENGTH_SLOPE * power
                };
                assert_eq!(view.blow_strength, wanted, "{weapon:?}, {spent} spent");
                shown.push((power, view.blow_strength));
            }
            assert!(
                shown
                    .windows(2)
                    .all(|pair| pair[0].0 < pair[1].0 && pair[0].1 < pair[1].1),
                "{weapon:?}: a harder blow shows more: {shown:?}"
            );
        }
    }

    #[test]
    fn a_blow_that_flinches_the_worm_marks_it_as_well() {
        // The worm does not act, so that it is awake and not recovering (a recovering worm takes
        // half as much again) when the blow lands.
        let (game, events) = at_the_blow(Weapon::Hatchet, false, |game| {
            set_phase(game, 0, MonsterPhase::Alert);
        });
        let (view, power) = (game.monsters()[0], game.swing_view().power);
        let (_, _, flinch) = first_hit(&[events]).expect("a hit");
        assert!(
            flinch && view.phase == MonsterPhase::Flinch,
            "a power of {power}"
        );
        assert_eq!(view.since_blow, 0.0);
        assert_eq!(
            view.blow_strength,
            BLOW_STRENGTH_BASE + BLOW_STRENGTH_SLOPE * power
        );
    }

    #[test]
    fn a_killing_blow_and_a_blow_on_a_sleeper_mark_the_worm_too() {
        // A worm with one point of health left dies of the blow, and still shows it.
        let (game, events) = at_the_blow(Weapon::Hatchet, true, |game| {
            let health = game.monsters[0].stats().health;
            game.monsters[0].take_hit(health - 1.0, false);
        });
        let (view, power) = (game.monsters()[0], game.swing_view().power);
        assert!(events.contains(&Event::MonsterDied { monster: 0 }));
        assert_eq!(view.phase, MonsterPhase::Dying);
        assert_eq!(view.since_blow, STEP);
        assert_eq!(
            view.blow_strength,
            BLOW_STRENGTH_BASE + BLOW_STRENGTH_SLOPE * power
        );
        // A worm that is still asleep when the blow lands (no monster acts, so nothing has woken
        // it): the hit wakes it and marks it. Nothing ages the mark in that step.
        let (game, events) = at_the_blow(Weapon::Hatchet, false, |_| {});
        let (view, power) = (game.monsters()[0], game.swing_view().power);
        assert!(events.contains(&Event::MonsterRose { monster: 0 }));
        assert_eq!(view.phase, MonsterPhase::Rising, "the hit woke it");
        assert_eq!(view.since_blow, 0.0);
        assert_eq!(
            view.blow_strength,
            BLOW_STRENGTH_BASE + BLOW_STRENGTH_SLOPE * power
        );
    }

    #[test]
    fn a_sweep_marks_each_monster_it_reaches_and_none_it_does_not() {
        // The second worm is out of reach.
        let mut game = fight(Some(Weapon::Hatchet), 1.5);
        put_monster(&mut game, 1, 40.0);
        swing_once(&mut game);
        let views = game.monsters();
        assert!(views[0].since_blow.is_finite() && views[0].blow_strength > 0.0);
        assert_eq!(
            (views[1].since_blow, views[1].blow_strength),
            (f32::INFINITY, 0.0)
        );
        // Both in one sweep: each takes the blow and the mark of it.
        let mut game = fight(Some(Weapon::Hatchet), 1.5);
        put_monster_at(&mut game, 0, 1.5, -0.4);
        put_monster_at(&mut game, 1, 1.5, 0.4);
        assert_eq!(hits(&swing_once(&mut game)).len(), 2);
        let views = game.monsters();
        assert!(views[0].blow_strength > 0.0);
        assert_eq!(views[0].blow_strength, views[1].blow_strength);
    }

    #[test]
    fn a_blows_mark_stands_still_through_the_hit_stop_and_ages_again_after_it() {
        let world = first();
        // The worm acts, so that only the freeze keeps its mark from ageing.
        let (mut game, _) = at_the_blow(Weapon::Hatchet, true, |_| {});
        let blow = game.monsters()[0];
        assert_eq!(blow.since_blow, STEP);
        assert!(blow.flash(1.0) > 0.0);
        for step in 1..=steps_of(HIT_STOP) {
            assert!(
                stepped(&mut game, world, idle()).is_empty(),
                "step {step} is frozen"
            );
            let view = game.monsters()[0];
            assert!(view.frozen);
            assert_eq!(
                (view.since_blow, view.blow_strength),
                (blow.since_blow, blow.blow_strength),
                "step {step}"
            );
            // What the picture shows stands still with it, at any alpha.
            for alpha in [0.0, 0.5, 1.0] {
                assert_eq!(view.flash(alpha), blow.flash(1.0), "step {step}, {alpha}");
                assert_eq!(view.jolt_progress(alpha), blow.jolt_progress(1.0));
            }
        }
        stepped(&mut game, world, idle());
        let view = game.monsters()[0];
        assert!(!view.frozen);
        assert_eq!(view.since_blow, 2.0 * STEP, "then it ages again");
        assert!(view.flash(1.0) < blow.flash(1.0));
    }

    #[test]
    fn a_blows_mark_stands_still_while_the_monsters_do_not_act_as_in_a_conversation() {
        let world = first();
        let (mut game, _) = at_the_blow(Weapon::Hatchet, true, |_| {});
        let marked = game.monsters()[0];
        assert_eq!(marked.since_blow, STEP, "the blow is marked");
        game.set_monsters_act(false);
        for step in 1..=30 {
            stepped(&mut game, world, idle());
            let view = game.monsters()[0];
            assert_eq!(
                (view.since_blow, view.blow_strength),
                (marked.since_blow, marked.blow_strength),
                "step {step}"
            );
        }
        game.set_monsters_act(true);
        stepped(&mut game, world, idle());
        let view = game.monsters()[0];
        assert_eq!(view.since_blow, marked.since_blow + STEP, "then it ages");
        assert_eq!(view.blow_strength, marked.blow_strength);
    }

    #[test]
    fn a_blows_flash_and_jolt_run_out_after_their_times_as_the_game_goes_on() {
        let world = first();
        // Steps a game on until its first worm's blow is `seconds` old.
        let run_to = |game: &mut Game, seconds: f32| {
            for _ in 0..400 {
                if game.monsters()[0].since_blow >= seconds {
                    return;
                }
                stepped(game, world, idle());
            }
            panic!("the blow is not {seconds} s old in 400 steps");
        };
        // A little before its time each is showing, and a little after it each is over.
        let margin = 0.05;
        let (mut game, _) = at_the_blow(Weapon::Hatchet, true, |_| {});
        run_to(&mut game, HIT_FLASH_TIME - margin);
        assert!(game.monsters()[0].flash(1.0) > 0.0);
        run_to(&mut game, HIT_FLASH_TIME + margin);
        assert_eq!(game.monsters()[0].flash(1.0), 0.0);
        let (mut game, _) = at_the_blow(Weapon::Hatchet, true, |_| {});
        run_to(&mut game, HIT_JOLT_TIME - margin);
        assert!(game.monsters()[0].jolt_progress(1.0) < 1.0);
        run_to(&mut game, HIT_JOLT_TIME + margin);
        assert_eq!(game.monsters()[0].jolt_progress(1.0), 1.0);
    }

    #[test]
    fn a_swing_right_after_a_run_is_weak_and_one_after_a_pause_is_strong() {
        let world = first();
        let run = || keys(&[Action::Forward, Action::Run]);
        // Two seconds of running spend 0.6 of the bar: the 0.4 left is what the swing starts with,
        // and the startup's slow refill adds to it before the strike.
        let mut game = Game::new(world, Start::Ravine, armed(Weapon::Hatchet));
        for _ in 0..120 {
            stepped(&mut game, world, run());
        }
        put_monster(&mut game, 0, 1.5);
        let (damage, glancing, _) = first_hit(&swing_once(&mut game)).expect("a hit");
        assert!(!glancing);
        let power = 0.4 + readied_gain(Weapon::Hatchet, steps_of(Weapon::Hatchet.stats().startup));
        assert!(
            (damage - 14.0 * (POWER_BASE + POWER_SLOPE * power)).abs() < 0.05,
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
        assert!(game.monsters()[..2].iter().all(|m| m.health_fraction < 1.0));
        assert!(
            game.monsters()[2..]
                .iter()
                .all(|m| m.health_fraction == 1.0)
        );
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
