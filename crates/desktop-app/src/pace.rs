//! Even time steps for smooth motion.

/// Evens out the time between frames.
///
/// A screen shows pictures at a steady rate, but the clock that is read before
/// each of them jitters. Moving the world by the jittering time makes the
/// motion shake, even when no picture is late.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Pacer {
    usual: f64,
    /// Time that the game owes to the clock.
    debt: f64,
}

impl Default for Pacer {
    fn default() -> Self {
        Self {
            usual: 1.0 / 60.0,
            debt: 0.0,
        }
    }
}

impl Pacer {
    /// Turns the measured time of a frame into the time to simulate.
    pub(crate) fn even(&mut self, measured: f64) -> f64 {
        let measured = measured.clamp(0.0, 0.1);
        // A new pace, such as after a pause, is taken over quickly.
        let rate = if (measured - self.usual).abs() > 0.35 * self.usual {
            0.30
        } else {
            0.06
        };
        self.usual += (measured - self.usual) * rate;
        self.debt += measured;
        // The debt is paid back slowly, so that the clocks never drift apart.
        let step = (self.usual + (self.debt - self.usual) * 0.12).clamp(0.0, 0.1);
        self.debt -= step;
        if self.debt.abs() > 0.1 {
            self.debt = 0.0;
        }
        step
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jitter_disappears_and_no_time_is_lost() {
        let mut pacer = Pacer::default();
        let (mut real, mut shown) = (0.0, 0.0);
        let mut spread = 0.0_f64;
        for i in 0..600 {
            let jitter = if i % 2 == 0 { 0.003 } else { -0.003 };
            let dt = 1.0 / 60.0 + jitter;
            let step = pacer.even(dt);
            real += dt;
            shown += step;
            if i > 100 {
                spread = spread.max((step - 1.0 / 60.0).abs());
            }
        }
        assert!(spread < 0.0009, "{spread}");
        assert!((real - shown).abs() < 0.05, "{real} and {shown}");
    }

    #[test]
    fn a_slower_pace_is_followed() {
        let mut pacer = Pacer::default();
        let mut last = 0.0;
        for _ in 0..60 {
            last = pacer.even(1.0 / 30.0);
        }
        assert!((last - 1.0 / 30.0).abs() < 0.001, "{last}");
    }
}
