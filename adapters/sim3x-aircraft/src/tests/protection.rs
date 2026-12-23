//! Envelope protection against the pilot's own hands.

use super::*;

/// The steepest bank a pilot holding the yoke over reaches in `seconds`, degrees.
fn rolled(protected: bool, seconds: f64) -> f64 {
    let mut flown = Flown::at(FIELD, 0.0);
    if !protected {
        flown.press(AfcsKey::Protection);
    }
    flown.hands.roll += 0.12;
    let mut steepest = 0.0_f64;
    flown.watch(seconds, |flown| {
        steepest = steepest.max(flown.bank_pitch()[0].abs());
    });
    steepest
}

#[test]
fn the_servos_push_back_at_a_steep_bank() {
    let (free, held) = (rolled(false, 8.0), rolled(true, 8.0));
    assert!(free > 60.0, "the pilot alone reaches {free} degrees");
    assert!(
        held < free - 10.0,
        "against the servos {held} of {free} degrees"
    );
}

#[test]
fn a_pilot_who_goes_on_pushing_is_levelled() {
    let mut flown = Flown::at(FIELD, 0.0);
    flown.hands.roll += 0.12;
    flown.fly(25.0);
    assert!(flown.deck.suite.afcs.engaged, "the autopilot took over");
    flown.fly(20.0);
    let [bank, _] = flown.bank_pitch();
    assert!(bank.abs() < 4.0, "wings level, {bank} degrees");
}
