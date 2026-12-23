//! How the attitude and heading reference finds its level.

use sim3x_avionics::sensed::Attitude;

/// Seconds the reference takes to find its level after the power comes on.
pub(crate) const ALIGN_S: f64 = 30.0;
/// Seconds the reference is still settling when it has its attitude back.
const SETTLE_S: f64 = 10.0;
/// The steepest bank and pitch the reference finds its level in, degrees.
const LEVEL_DEG: [f64; 2] = [10.0, 5.0];

/// The alignment of the reference.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Alignment {
    /// Seconds it has been finding its level since the power came on.
    levelled_s: f64,
    /// Seconds it still needs to settle after a failure.
    settling_s: f64,
}

impl Alignment {
    /// The alignment of a reference that has had power for `uptime_s`.
    pub(crate) const fn new(uptime_s: f64) -> Self {
        Self {
            levelled_s: uptime_s,
            settling_s: 0.0,
        }
    }

    /// Whether it has yet to find its level.
    pub(crate) fn begins(&self) -> bool {
        self.levelled_s < ALIGN_S
    }

    /// What the reference gives of the attitude it measures and, while it is aligning, the
    /// share of that it has done. It gives no attitude until it has found its level, and
    /// afterwards one that is usable while it settles.
    pub(crate) fn step(
        &mut self,
        measured: Option<Attitude>,
        dt_s: f64,
    ) -> (Option<Attitude>, Option<f64>) {
        let Some(attitude) = measured else {
            self.settling_s = SETTLE_S;
            return (None, self.begins().then(|| self.levelled()));
        };
        if self.begins() {
            self.settling_s = 0.0;
            let [bank, pitch] = LEVEL_DEG;
            if attitude.roll_deg.abs() <= bank && attitude.pitch_deg.abs() <= pitch {
                self.levelled_s += dt_s;
            }
            return (None, Some(self.levelled()));
        }
        self.settling_s = (self.settling_s - dt_s).max(0.0);
        let settles = self.settling_s > 0.0;
        let settled = settles.then_some(1.0 - self.settling_s / SETTLE_S);
        (Some(attitude), settled)
    }

    /// The share of finding its level that is done.
    fn levelled(&self) -> f64 {
        (self.levelled_s / ALIGN_S).min(1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seconds_to_align(roll_deg: f64) -> Option<u32> {
        let mut alignment = Alignment::new(0.0);
        let measured = Attitude {
            roll_deg,
            ..Attitude::default()
        };
        (0..120).find(|_| alignment.step(Some(measured), 1.0).0.is_some())
    }

    #[test]
    fn the_wings_must_be_level_to_align_after_power_comes_on() {
        assert_eq!(seconds_to_align(3.0), Some(30));
        assert_eq!(seconds_to_align(25.0), None);
    }

    #[test]
    fn an_attitude_that_returns_is_usable_while_it_settles() {
        let mut alignment = Alignment::new(100.0);
        let measured = Some(Attitude::default());
        assert_eq!(alignment.step(measured, 1.0), (measured, None));
        assert_eq!(alignment.step(None, 1.0), (None, None));
        for second in 1..10 {
            let (given, done) = alignment.step(measured, 1.0);
            assert_eq!(given, measured);
            assert!((done.unwrap() - f64::from(second) / 10.0).abs() < 1e-9);
        }
        assert_eq!(alignment.step(measured, 1.0), (measured, None));
    }
}
