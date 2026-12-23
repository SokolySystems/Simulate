//! The standby instrument beside the primary units, and in their place.

use sim3x_avionics::earth::wrap_180;
use sim3x_avionics::suite::Reversion;

use super::*;

impl Flown {
    fn alerted(&self, text: &str) -> bool {
        let alerts = &self.deck.suite.alerts;
        alerts.crew.iter().any(|alert| alert.text == text)
    }

    fn told(&self, text: &str) -> bool {
        let messages = &self.deck.suite.alerts.messages;
        messages.iter().any(|message| message.text == text)
    }

    /// How far the attitude the displays show is from the aeroplane's, degrees of pitch,
    /// bank and heading.
    fn attitude_error(&self) -> f64 {
        let shown = self.deck.suite.sensed.attitude.unwrap();
        let motion = crate::installation::Motion::of(&self.board.true_state(), None);
        let truly = motion.attitude(&self.world);
        let heading = shown.heading_deg.unwrap() - truly.heading_deg.unwrap();
        (shown.pitch_deg - truly.pitch_deg)
            .abs()
            .max((shown.roll_deg - truly.roll_deg).abs())
            .max(wrap_180(heading).abs())
    }
}

#[test]
fn the_standby_agrees_with_the_primary_units_until_one_of_them_errs() {
    let mut flown = Flown::at(FIELD, 70.0);
    flown.watch(20.0, |flown| {
        let status = &flown.deck.suite.status;
        assert!(status.miscompares.is_empty(), "{:?}", status.miscompares);
        assert!(status.uncompared.is_empty(), "{:?}", status.uncompared);
    });
    let standby = flown.deck.suite.sensed.standby.unwrap();
    let primary = flown.deck.suite.sensed.attitude.unwrap();
    assert_ne!(
        standby.attitude.unwrap().roll_deg,
        primary.roll_deg,
        "it measures for itself"
    );
    flown.broken.pitot_m_s = 12.0;
    flown.fly(1.0);
    assert_eq!(flown.deck.suite.status.miscompares, ["IAS"]);
    flown.broken.pitot_m_s = 0.0;
    flown.fly(1.0);
    assert!(flown.deck.suite.status.miscompares.is_empty());
}

#[test]
fn the_standby_stands_in_for_a_failed_reference_until_that_has_settled_again() {
    let mut flown = Flown::at(FIELD, 70.0);
    flown.broken.reference = true;
    flown.fly(5.0);
    assert_eq!(flown.deck.suite.status.attitude, Reversion::Standby);
    assert!(flown.alerted("AHRS FAIL") && flown.alerted("AHRS REVERT"));
    assert!(!flown.alerted("ADC FAIL"));
    assert!(flown.attitude_error() < 3.0, "{}", flown.attitude_error());
    assert!(flown.deck.suite.sensed.gps.is_some(), "satellites go on");
    assert_eq!(flown.deck.suite.status.uncompared, ["ATT", "HDG"]);
    flown.engage_level();
    flown.fly(20.0);
    let [bank, _] = flown.bank_pitch();
    assert!(bank.abs() < 5.0, "the autopilot flies on: {bank}");
    flown.broken.reference = false;
    flown.fly(5.0);
    assert_eq!(flown.deck.suite.status.attitude, Reversion::Primary);
    assert!(flown.deck.suite.sensed.aligning.is_some() && !flown.alerted("AHRS FAIL"));
    flown.fly(10.0);
    assert!(flown.deck.suite.sensed.aligning.is_none());
}

#[test]
fn the_standby_gives_air_data_when_the_static_port_of_the_primary_is_blocked() {
    let mut flown = Flown::at(FIELD, 70.0);
    flown.broken.static_port = true;
    flown.fly(5.0);
    assert_eq!(flown.deck.suite.status.air, Reversion::Standby);
    assert!(flown.alerted("ADC FAIL") && flown.alerted("ADC REVERT"));
    let air = flown.deck.suite.sensed.air.unwrap();
    assert!((air.pressure_alt_ft - flown.height_ft()).abs() < 60.0);
    assert!((85.0..115.0).contains(&air.ias_kt), "{}", air.ias_kt);
    assert_eq!(flown.deck.suite.status.attitude, Reversion::Primary);
}

#[test]
fn without_satellites_and_air_data_the_reference_has_no_attitude() {
    let mut flown = Flown::at(FIELD, 70.0);
    flown.broken.satellites = true;
    flown.fly(2.0);
    assert_eq!(flown.deck.suite.status.attitude, Reversion::Primary);
    assert!(
        flown.told("AHRS not receiving GPS data"),
        "{:?}",
        flown.deck.suite.alerts.messages
    );
    flown.broken.static_port = true;
    flown.fly(2.0);
    assert_eq!(flown.deck.suite.status.attitude, Reversion::Standby);
    assert_eq!(flown.deck.suite.status.air, Reversion::Standby);
    flown.broken.satellites = false;
    flown.fly(2.0);
    assert_eq!(flown.deck.suite.status.attitude, Reversion::Primary);
}

#[test]
fn the_reference_finds_its_level_after_power_comes_on() {
    let mut flown = Flown::at(FIELD, 70.0);
    flown.deck = Installation::new(Suite::new(c172s("N12345")), 0.0);
    flown.fly(20.0);
    assert!(flown.deck.suite.sensed.attitude.is_none());
    assert!(flown.deck.suite.status.aligning);
    assert!(flown.deck.suite.sensed.air.is_some());
    flown.fly(15.0);
    assert!(flown.deck.suite.sensed.attitude.is_some());
    assert!(!flown.deck.suite.status.aligning);
    assert!(flown.deck.suite.status.uncompared.is_empty());
}

#[test]
fn the_receiver_uses_satellites_only_while_it_has_a_fix() {
    let mut flown = Flown::at(FIELD, 70.0);
    let used = |flown: &Flown| {
        let sky = &flown.deck.suite.sensed.satellites;
        (sky.len(), sky.iter().filter(|seen| seen.used).count())
    };
    let (seen, using) = used(&flown);
    assert!(using >= 4 && seen >= using);
    flown.broken.satellites = true;
    flown.fly(1.0);
    assert_eq!(used(&flown), (seen, 0));
    assert!(flown.deck.suite.sensed.utc_s.is_none(), "nor the time");
}
