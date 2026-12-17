//! The bar that fills and drains with play: the swing bar, whose value is how hard the next swing
//! hits and which a run drains (`docs/design/gameplay.md`, The bars). Health is a plain number in
//! [`Game`](super::Game) and not a bar, since nothing lowers it yet.

/// A value from 0 to 1 that starts full. It is spent, or emptied and held at 0 for a delay (a
/// weapon's recovery, from M1.6), and it refills at a rate once the delay is over.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bar {
    value: f32,
    /// How many seconds the bar still stays where it is before it may refill.
    hold: f32,
}

impl Bar {
    /// A full bar.
    pub const fn full() -> Bar {
        Bar {
            value: 1.0,
            hold: 0.0,
        }
    }

    /// A bar holding `value`, kept between 0 and 1.
    pub fn at(value: f32) -> Bar {
        Bar {
            value: value.clamp(0.0, 1.0),
            hold: 0.0,
        }
    }

    /// What the bar holds, from 0 to 1.
    pub fn value(&self) -> f32 {
        self.value
    }

    /// Whether the bar is held at 0 for a delay that has not yet run out.
    pub fn is_holding(&self) -> bool {
        self.hold > 0.0
    }

    /// Takes `amount` from the bar, down to 0 and no lower. A negative amount takes nothing.
    pub fn spend(&mut self, amount: f32) {
        self.value = (self.value - amount.max(0.0)).max(0.0);
    }

    /// Sets the bar to 0 and holds it there for `delay` seconds: the refill starts only after.
    pub fn empty_and_hold(&mut self, delay: f32) {
        self.value = 0.0;
        self.hold = delay.max(0.0);
    }

    /// Lets `seconds` go by: the hold runs down first, and what is left of the time refills the
    /// bar at `rate` a second, up to 1 and no further. With `refilling` false the hold still runs
    /// down but the bar stays as it is, as while the player runs.
    pub fn tick(&mut self, seconds: f32, rate: f32, refilling: bool) {
        let mut seconds = seconds.max(0.0);
        let waited = self.hold.min(seconds);
        self.hold -= waited;
        seconds -= waited;
        if refilling {
            self.value = (self.value + rate.max(0.0) * seconds).min(1.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A step of the game, which the bar is ticked by.
    const STEP: f32 = 1.0 / 60.0;

    fn tick_for(bar: &mut Bar, seconds: f32, rate: f32, refilling: bool) {
        let steps = (seconds / STEP).round() as usize;
        for _ in 0..steps {
            bar.tick(STEP, rate, refilling);
        }
    }

    #[test]
    fn a_bar_starts_full_and_a_made_bar_is_held_between_0_and_1() {
        assert_eq!(Bar::full().value(), 1.0);
        assert!(!Bar::full().is_holding());
        assert_eq!(Bar::at(0.4).value(), 0.4);
        assert_eq!(Bar::at(7.0).value(), 1.0);
        assert_eq!(Bar::at(-3.0).value(), 0.0);
    }

    #[test]
    fn spending_lowers_the_bar_and_never_below_0() {
        let mut bar = Bar::full();
        bar.spend(0.25);
        assert!((bar.value() - 0.75).abs() < 1e-6);
        bar.spend(0.5);
        assert!((bar.value() - 0.25).abs() < 1e-6);
        bar.spend(10.0);
        assert_eq!(bar.value(), 0.0, "not below 0");
        bar.spend(1.0);
        assert_eq!(bar.value(), 0.0);
    }

    #[test]
    fn a_negative_amount_spends_nothing() {
        let mut bar = Bar::at(0.5);
        bar.spend(-0.3);
        assert_eq!(bar.value(), 0.5);
    }

    #[test]
    fn the_bar_refills_at_its_rate_and_never_above_1() {
        let mut bar = Bar::at(0.2);
        tick_for(&mut bar, 1.0, 0.5, true);
        assert!((bar.value() - 0.7).abs() < 1e-4, "{}", bar.value());
        tick_for(&mut bar, 5.0, 0.5, true);
        assert_eq!(bar.value(), 1.0, "not above 1");
        // A slower rate takes longer: the maul's 0.28 a second against the hatchet's 0.5.
        let mut slow = Bar::at(0.0);
        tick_for(&mut slow, 1.0, 0.28, true);
        assert!((slow.value() - 0.28).abs() < 1e-4, "{}", slow.value());
    }

    #[test]
    fn an_emptied_bar_stays_at_0_for_the_delay_and_then_refills_at_the_rate() {
        let mut bar = Bar::full();
        bar.empty_and_hold(0.30);
        assert_eq!(bar.value(), 0.0);
        assert!(bar.is_holding());
        // 0.25 s into the 0.30 s hold: still at 0.
        tick_for(&mut bar, 0.25, 0.5, true);
        assert_eq!(bar.value(), 0.0, "held at 0 during the delay");
        assert!(bar.is_holding());
        // The hold ends in the next 3 steps; the rest of those steps and the steps after refill.
        tick_for(&mut bar, 1.0, 0.5, true);
        assert!(!bar.is_holding());
        let refilled = 1.25 - 0.30;
        assert!(
            (bar.value() - refilled * 0.5).abs() < 1e-3,
            "{} after 1.25 s of which 0.30 s were the delay",
            bar.value()
        );
    }

    #[test]
    fn the_time_left_in_the_step_that_ends_the_hold_refills() {
        let mut bar = Bar::at(0.0);
        bar.empty_and_hold(0.01);
        bar.tick(0.03, 1.0, true);
        assert!(
            (bar.value() - 0.02).abs() < 1e-6,
            "0.03 s less the 0.01 s delay: {}",
            bar.value()
        );
        assert!(!bar.is_holding());
    }

    #[test]
    fn a_hold_never_starts_below_0_and_a_second_one_replaces_the_first() {
        let mut bar = Bar::full();
        bar.empty_and_hold(-1.0);
        assert!(!bar.is_holding(), "a negative delay is no delay");
        bar.empty_and_hold(2.0);
        bar.empty_and_hold(0.5);
        tick_for(&mut bar, 0.6, 1.0, true);
        assert!(!bar.is_holding(), "the later delay is the one that counts");
        assert!(bar.value() > 0.05, "and the refill began after it");
    }

    #[test]
    fn with_the_refill_switched_off_the_bar_stays_and_the_hold_runs_down() {
        let mut bar = Bar::at(0.4);
        tick_for(&mut bar, 2.0, 0.5, false);
        assert_eq!(bar.value(), 0.4, "no refill while it is off");
        bar.empty_and_hold(0.5);
        tick_for(&mut bar, 1.0, 0.5, false);
        assert!(!bar.is_holding(), "the delay runs down all the same");
        assert_eq!(bar.value(), 0.0);
        tick_for(&mut bar, 1.0, 0.5, true);
        assert!((bar.value() - 0.5).abs() < 1e-3, "and it refills once on");
    }

    #[test]
    fn a_negative_time_or_rate_changes_nothing() {
        let mut bar = Bar::at(0.5);
        bar.tick(-1.0, 0.5, true);
        bar.tick(1.0, -0.5, true);
        assert_eq!(bar.value(), 0.5);
    }
}
