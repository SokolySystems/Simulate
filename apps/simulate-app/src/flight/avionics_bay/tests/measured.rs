//! When the units of installed avionics measured what they give, and how they differ.

use sim_avionics_bay::Units;
use sim_core::{StampedReading, TICKS_PER_SECOND};

use super::*;
use crate::tests::logbook::{Entry, Logbook, LogbookMaker};
use crate::tests::one_bus::hangar::Package;

const TWO_OF_MOST: Units = Units {
    receivers: 2,
    attitudes: 2,
    air: 2,
    standby: 1,
};

/// Who equips `aircraft` with a set of `units` that writes down what it reads fifty times a
/// second.
fn writer(aircraft: &str, units: Units) -> Rc<dyn AvionicsMaker> {
    Rc::new(LogbookMaker {
        aircraft: aircraft.to_owned(),
        period: TickSpan::from_ticks(TICKS_PER_SECOND / 50),
        units,
    })
}

/// The Cessna 172 in the air with a set of `units`.
fn written_down(units: Units) -> Flight {
    let mut flight = Flight::new().unwrap();
    flight.equip(vec![writer("c172s", units)]).unwrap();
    flight
}

fn entries(flight: &Flight) -> &[Entry] {
    Logbook::entries_of(flight.avionics().unwrap())
}

/// When a unit measured and what: it has to be there and to be usable.
fn usable<T: Copy>(reading: &Option<StampedReading<T>>) -> (SimInstant, T) {
    let reading = reading.unwrap();
    assert!(reading.validity.is_usable(), "{:?}", reading.validity);
    (reading.timestamp, reading.value)
}

fn seconds_between(from: SimInstant, to: SimInstant) -> f64 {
    to.duration_since(from).as_seconds()
}

#[test]
fn every_reading_tells_the_instant_it_was_measured_at() {
    // Its flight model steps 120 times a second, which is no whole number of steps to one of
    // the set.
    let package = Package::new("measured");
    let mut flight = Flight::new().unwrap();
    flight.bring_packages(&[package.folder()]);
    let maker = writer(&package.id, TWO_OF_MOST);
    flight.equip(vec![maker]).unwrap();
    package.fly_in(&mut flight).unwrap();
    fly(&mut flight, 2.0, 0.25);
    let entries = entries(&flight);
    assert_eq!(entries.len(), 100);
    for entry in entries {
        let at = entry.airframe_at;
        assert!(at <= entry.now, "nothing is measured later than now");
        assert_eq!([entry.attitudes.len(), entry.air.len()], [2, 2]);
        for attitude in &entry.attitudes {
            assert_eq!(usable(attitude).0, at);
        }
        for air in &entry.air {
            assert_eq!(usable(air).0, at);
        }
        // A receiver that was just switched on has no fix yet.
        assert_eq!(entry.fixes.len(), 2);
        assert!(entry.fixes.iter().flatten().all(|fix| fix.at <= at));
        assert_eq!(usable(&entry.standby[0]).0, at);
        assert_eq!(entry.antenna_at, at, "the antenna is part of the aircraft");
        assert_eq!(entry.signals_at, None, "it has no systems");
    }

    // The way the aircraft made between two readings, over the time between them, is its
    // speed; over the time between two steps of the set it is not.
    let mut worst_by_steps: f64 = 0.0;
    for pair in entries.windows(2) {
        let ((from, earlier), (to, later)) =
            (usable(&pair[0].standby[0]), usable(&pair[1].standby[0]));
        let way_m = (later.motion.position_ecef - earlier.motion.position_ecef).length();
        let speed_m_s = later.motion.velocity_ecef.length();
        let off = |over_s: f64| (way_m / over_s / speed_m_s - 1.0).abs();
        assert!(off(seconds_between(from, to)) < 1e-3, "{way_m} m");
        worst_by_steps = worst_by_steps.max(off(seconds_between(pair[0].now, pair[1].now)));
    }
    assert!(worst_by_steps > 0.1, "the two clocks step apart here");
}

#[test]
fn two_units_measure_one_aircraft_each_with_errors_of_its_own() {
    let mut flight = written_down(TWO_OF_MOST);
    fly(&mut flight, 4.0, 0.25);
    let last = entries(&flight).last().unwrap();
    let (_, first) = usable(&last.attitudes[0]);
    let (_, second) = usable(&last.attitudes[1]);
    let apart_rad = first.body_to_level.angle_between(second.body_to_level);
    assert!((1e-6..0.01).contains(&apart_rad), "{apart_rad} rad");
    let [one, two] = [0, 1].map(|unit: usize| usable(&last.air[unit]).1);
    let apart_pa = (one.static_pa.unwrap() - two.static_pa.unwrap()).abs();
    assert!((1e-3..100.0).contains(&apart_pa), "{apart_pa} Pa");
    assert_eq!(one.temperature_k, two.temperature_k, "one probe");
    let [one, two] = [0, 1].map(|unit: usize| last.fixes[unit].unwrap());
    assert_eq!((one.at, one.utc), (two.at, two.utc));
    let [here, there] = [one, two].map(|fix| sim_geo::geodetic_to_ecef(&fix.position));
    let apart_m = (here - there).length();
    assert!((1e-3..10.0).contains(&apart_m), "{apart_m} m");

    // The first one errs by what the sensors of the aircraft do.
    let (_, standby) = usable(&last.standby[0]);
    let errs = first.rates_body_rad_s - standby.motion.angular_rate_body;
    let sensors = flight.sensors.current().rate_body_rad_s;
    assert!((errs - sensors).length() < 1e-12, "{errs} for {sensors}");
}

#[test]
fn a_rewind_takes_every_unit_back() {
    let mut flight = written_down(TWO_OF_MOST);
    fly(&mut flight, 4.0, 0.25);
    let live = entries(&flight).to_vec();
    let back_s = flight.rewind_by_seconds(2.0).unwrap();
    assert!(entries(&flight).len() < live.len());
    fly(&mut flight, back_s, 0.125);
    assert!(entries(&flight) == live, "the same readings, bit for bit");
}

#[test]
fn a_receiver_without_a_fix_takes_neither_attitude_nor_air_with_it() {
    let mut flight = written_down(Units::default());
    fly(&mut flight, 2.0, 0.25);
    let fix = entries(&flight).last().unwrap().fixes[0].unwrap();
    assert_eq!(fix.utc, flight.sim_epoch().utc_at(fix.at).unwrap());
    flight.set_jammer(crate::flight::Jammer::Regional);
    fly(&mut flight, 4.0, 0.25);
    let last = entries(&flight).last().unwrap();
    assert_eq!(last.fixes, [None], "and the time of day is gone with it");
    assert_eq!(usable(&last.attitudes[0]).0, last.airframe_at);
    assert!(usable(&last.air[0]).1.impact_pa.is_some());
}
