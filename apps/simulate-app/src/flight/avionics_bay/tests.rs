//! Installed avionics on a whole flight.

#[cfg(not(target_arch = "wasm32"))]
mod measured;

use sim_avionics_bay::RoutePoint;
use sim_core::ControlInputs;
use sim_flight_chain::ServoShares;
use sim_geo::Geodetic;
use sim_navaids::NavReceiver;
use sim_scenario::SimTimeScale;

use sim_avionics_bay::AvionicsMaker;

use super::*;
use crate::flight::SpawnMode;
use crate::tests::two_axis::{
    GYRO, STEP_HZ, Shelf, State, TUNED_KHZ, TwoAxis, TwoAxisMaker, turn_deg,
};
use crate::vehicles::FreeFlightVehicle;

/// The Cessna 172 under `livery`, in the air, where one maker equips N642SP.
fn cessna(livery: &str) -> (Flight, Rc<Shelf>) {
    let maker = TwoAxisMaker::for_livery("n642sp");
    let shelf = Rc::clone(&maker.shelf);
    let mut flight = Flight::new().unwrap();
    flight.equip(vec![Rc::new(maker)]).unwrap();
    flight.select_livery("c172s", livery).unwrap();
    flight.restart().unwrap();
    (flight, shelf)
}

fn cruise() -> ControlInputs {
    ControlInputs {
        throttle: 0.72,
        ..ControlInputs::default()
    }
}

/// Flies `seconds` in frames of `frame_s`.
fn fly(flight: &mut Flight, seconds: f64, frame_s: f64) {
    for _ in 0..(seconds / frame_s).round() as u32 {
        flight
            .advance_by(frame_s, cruise(), SimTimeScale::RealTime)
            .unwrap();
    }
}

fn set(flight: &mut Flight) -> &mut TwoAxis {
    TwoAxis::of_mut(flight.avionics_mut().unwrap())
}

fn state(flight: &Flight) -> State {
    TwoAxis::of(flight.avionics().unwrap()).state.clone()
}

fn heading_deg(flight: &Flight) -> f64 {
    state(flight).seen.unwrap().heading_deg
}

/// Has the autopilot turn `turn_deg` to the right of the present heading, and returns the
/// heading it is to come out on.
fn turn_right(flight: &mut Flight, turn_deg: f64) -> f64 {
    let selected = (heading_deg(flight) + turn_deg).rem_euclid(360.0);
    set(flight).hold(selected);
    selected
}

impl Flight {
    /// What the servos of the Cessna 172 have of its controls.
    pub(crate) fn servo_shares(&self) -> ServoShares {
        let Mode::Free { world, .. } = &self.mode else {
            return ServoShares::RELEASED;
        };
        let plant = world.session().unwrap().block().plant();
        let c172 = plant.autopilot_c172().unwrap();
        c172.chain().board().airframe().servos()
    }
}

/// The heights the avionics look up are the elevation surface's to the bit, and unknown where
/// it has none.
#[test]
fn the_ground_of_the_avionics_is_the_elevation_surface() {
    let (mut flight, _) = cessna("n642sp");
    let mut heights = Vec::new();
    // Around Dover, on the hills to the north-west, and where no terrain is on the disk.
    for (lat_deg, lon_deg) in [
        (39.129_5, -75.466_0),
        (39.25, -75.60),
        (39.80, -75.75),
        (0.0, -150.0),
    ] {
        let place = Geodetic::from_degrees(lat_deg, lon_deg, 0.0);
        let surface = flight.surface.orthometric_ground_m(&place);
        assert_eq!(set(&mut flight).ground.height_msl_m(&place), surface);
        heights.push(surface);
    }
    let known: Vec<f64> = heights.iter().copied().flatten().collect();
    assert_eq!(known.len(), 3, "{heights:?}");
    assert!(known.windows(2).all(|pair| pair[0] != pair[1]), "{known:?}");
}

/// A receiver of the avionics and one of the aircraft itself hear the same station alike.
#[test]
fn the_avionics_hear_a_station_as_the_aircraft_s_own_receivers_do() {
    let (mut flight, shelf) = cessna("n642sp");
    *shelf.surface.borrow_mut() = Some(flight.world_surface().clone());
    fly(&mut flight, 2.0, 0.25);
    let seen = state(&flight).seen.unwrap();
    let own = flight
        .hear(&flight.vehicle_state(), None, |ether| {
            NavReceiver::default().listen(TUNED_KHZ, &ether.listener, ether.scene)
        })
        .unwrap();
    assert_eq!(own.unwrap().ident, *b"ENO\0");
    assert_eq!(seen.station, own);
    assert!(
        seen.surface_free,
        "they may look a height up as they listen"
    );
}

#[test]
fn a_maker_equips_its_own_tail_alone() {
    let (mut flight, shelf) = cessna("n642sp");
    assert_eq!(state(&flight).registration, "N642SP");
    flight.select_livery("c172s", "n172sp").unwrap();
    fly(&mut flight, 0.1, 0.1);
    assert!(
        flight.avionics().is_none(),
        "the other tail flies with dials"
    );
    assert_eq!(shelf.log().last().unwrap(), "N642SP off");
    flight.select_livery("c172s", "n642sp").unwrap();
    fly(&mut flight, 0.1, 0.1);
    assert_eq!(state(&flight).registration, "N642SP");
}

#[test]
fn the_livery_chooses_among_the_makers() {
    let mut flight = Flight::new().unwrap();
    let one: Rc<dyn AvionicsMaker> = Rc::new(TwoAxisMaker::for_livery("n642sp"));
    let other: Rc<dyn AvionicsMaker> = Rc::new(TwoAxisMaker::for_livery("n172sp"));
    flight.equip(vec![one, other]).unwrap();
    let first = flight.avionics_id().unwrap();
    assert_eq!(first.maker, 0);
    flight.select_livery("c172s", "n172sp").unwrap();
    fly(&mut flight, 0.1, 0.1);
    let second = flight.avionics_id().unwrap();
    assert_eq!(second.maker, 1);
    assert_ne!(second.number, first.number);
    assert_eq!(state(&flight).registration, "N172SP");
}

#[test]
fn an_aircraft_that_a_controller_flies_has_nothing_installed() {
    let (mut flight, _) = cessna("n642sp");
    let by_itself = FreeFlightVehicle::AviateFixedWingDirect;
    assert_eq!(flight.vehicle_aircraft_id(by_itself), Some("c172s"));
    flight.select_vehicle(by_itself).unwrap();
    fly(&mut flight, 0.1, 0.1);
    assert!(flight.avionics().is_none());
}

#[test]
fn a_set_that_reads_and_asks_nothing_by_name_misses_nothing() {
    let (flight, _) = cessna("n642sp");
    assert!(flight.avionics().is_some());
    assert_eq!(flight.untold_signals(), []);
    assert_eq!(flight.untaken_asks(), []);
}

#[test]
fn the_avionics_step_at_their_own_rate_whatever_the_frames() {
    let (mut flight, _) = cessna("n642sp");
    for (seconds, frame_s) in [(2.0, 0.25), (3.0, 1.0 / 60.0)] {
        let before = state(&flight).steps;
        fly(&mut flight, seconds, frame_s);
        let ran = state(&flight).steps - before;
        assert_eq!(ran, seconds as u64 * STEP_HZ);
    }
}

#[test]
fn the_avionics_read_the_flight_that_is_flown() {
    let (mut flight, _) = cessna("n642sp");
    fly(&mut flight, 5.0, 0.1);
    let known = state(&flight);
    let seen = known.seen.unwrap();
    assert!(known.on_for_s > 600.0, "it started long before the flight");
    let place = sim_geo::ecef_to_geodetic(flight.vehicle_state().position_ecef);
    let geoid_m = sim_geo::egm96_undulation_m(place.lat_rad, place.lon_rad);
    assert!((seen.altitude_m - (place.height_m - geoid_m)).abs() < 20.0);
    assert!(seen.airspeed_m_s.unwrap() > 30.0);
    assert!((230.0..320.0).contains(&seen.temperature_k.unwrap()));
    assert!(seen.servos_ready);
}

#[test]
fn a_flight_from_the_ground_begins_with_the_power_just_on() {
    let (mut flight, _) = cessna("n642sp");
    let (_, dover) = sim_scenery::builtin_airport_database()
        .by_code("KDOV")
        .unwrap();
    flight
        .spawn_at_airport_record(dover, 0, SpawnMode::Threshold)
        .unwrap();
    fly(&mut flight, 1.0, 0.05);
    let known = state(&flight);
    assert!(known.on_for_s < f64::EPSILON);
    let above_m = known.seen.unwrap().above_ground_m.unwrap();
    assert!(
        (0.0..8.0).contains(&above_m),
        "standing {above_m} m above the ground the wheels stand on"
    );
}

#[test]
fn the_aircraft_flies_what_the_avionics_ask_for() {
    let (mut flight, _) = cessna("n642sp");
    fly(&mut flight, 2.0, 0.05);
    let selected = turn_right(&mut flight, 60.0);
    let height_m = state(&flight).seen.unwrap().altitude_m;
    fly(&mut flight, 60.0, 0.05);
    let off_deg = turn_deg(heading_deg(&flight), selected);
    assert!(off_deg.abs() < 5.0, "{off_deg} degrees off");
    let off_m = state(&flight).seen.unwrap().altitude_m - height_m;
    assert!(off_m.abs() < 60.0, "{off_m} metres off");
}

#[test]
fn the_avionics_do_not_depend_on_the_length_of_a_frame() {
    let (mut flight, _) = cessna("n642sp");
    fly(&mut flight, 1.0, 0.25);
    turn_right(&mut flight, 30.0);
    fly(&mut flight, 8.5, 0.25);
    let long_frames = (state(&flight), flight.vehicle_state());
    // The same flight over again, as each one starts at the hour it is flown.
    let back_s = flight.rewind_by_seconds(8.0).unwrap();
    fly(&mut flight, back_s, 0.125);
    let short_frames = (state(&flight), flight.vehicle_state());
    assert_eq!(short_frames, long_frames);
}

#[test]
fn rewinding_takes_the_avionics_and_the_servos_back() {
    let (mut flight, _) = cessna("n642sp");
    fly(&mut flight, 2.0, 0.25);
    turn_right(&mut flight, 45.0);
    fly(&mut flight, 6.0, 0.25);
    let live = (state(&flight), flight.vehicle_state());
    let back_s = flight.rewind_by_seconds(4.0).unwrap();
    let earlier = state(&flight);
    assert_ne!(earlier, live.0);
    assert!(earlier.flying);
    fly(&mut flight, back_s, 0.25);
    let again = (state(&flight), flight.vehicle_state());
    assert_eq!(again, live, "the same flight, bit for bit");
}

#[test]
fn the_servos_let_go_when_the_avionics_do_or_are_taken_out() {
    let (mut flight, _) = cessna("n642sp");
    fly(&mut flight, 1.0, 0.1);
    assert_eq!(flight.servo_shares(), ServoShares::RELEASED);
    turn_right(&mut flight, 45.0);
    fly(&mut flight, 1.0, 0.1);
    assert!(flight.servo_shares().connected());
    assert!(!set(&mut flight).switch_fault("another", true));
    assert!(set(&mut flight).switch_fault(GYRO, true));
    fly(&mut flight, 1.0, 0.1);
    assert_eq!(
        flight.servo_shares(),
        ServoShares::RELEASED,
        "without its gyro"
    );
    set(&mut flight).switch_fault(GYRO, false);
    fly(&mut flight, 1.0, 0.1);
    assert!(flight.servo_shares().connected());
    flight.select_livery("c172s", "n172sp").unwrap();
    fly(&mut flight, 0.1, 0.1);
    assert_eq!(
        flight.servo_shares(),
        ServoShares::RELEASED,
        "without avionics"
    );
}

#[test]
fn a_set_is_switched_off_before_the_next_one_which_can_remember_it() {
    let (mut flight, shelf) = cessna("n642sp");
    let points = [RoutePoint {
        ident: "ENO".to_owned(),
        latitude_deg: 39.23,
        longitude_deg: -75.52,
    }];
    set(&mut flight).offer_route(&points);
    let before = shelf.log().len();
    flight.restart().unwrap();
    assert_eq!(shelf.log()[before..], ["N642SP off", "N642SP on"]);
    assert_eq!(state(&flight).route, points);
    flight.switch_avionics_off();
    assert_eq!(shelf.log().last().unwrap(), "N642SP off");
    assert!(flight.avionics().is_none());
}

/// The crew enters the points `idents`, wherever they are, into the set.
fn enter(flight: &mut Flight, idents: &[&str]) {
    let points: Vec<RoutePoint> = idents
        .iter()
        .map(|ident| RoutePoint {
            ident: (*ident).to_owned(),
            latitude_deg: 39.23,
            longitude_deg: -75.52,
        })
        .collect();
    set(flight).use_route(&points);
}

fn route(flight: &Flight) -> Vec<String> {
    let points = state(flight).route;
    points.into_iter().map(|point| point.ident).collect()
}

#[test]
fn a_set_that_a_rewind_leaves_behind_is_switched_off_and_remembered() {
    let (mut flight, shelf) = cessna("n642sp");
    enter(&mut flight, &["ENO"]);
    fly(&mut flight, 1.0, 0.25);
    flight.select_livery("c172s", "n172sp").unwrap();
    fly(&mut flight, 4.0, 0.25);
    assert!(flight.avionics().is_none());
    flight.select_livery("c172s", "n642sp").unwrap();
    fly(&mut flight, 1.0, 0.25);
    assert_eq!(route(&flight), ["ENO"]);
    enter(&mut flight, &["ENO", "KPHL"]);
    let left = flight.avionics_id().unwrap();

    let before = shelf.log().len();
    flight.rewind_by_seconds(3.0).unwrap();
    assert!(flight.avionics().is_none(), "nobody equipped it then");
    assert_eq!(shelf.log()[before..], ["N642SP off"]);
    // It still wears the livery, so it is equipped again as it flies on.
    fly(&mut flight, 0.25, 0.25);
    assert_eq!(route(&flight), ["ENO", "KPHL"]);
    assert!(flight.avionics_id().unwrap().number > left.number);
}

#[test]
fn a_rewind_to_another_makers_set_switches_the_present_one_off() {
    let mut flight = Flight::new().unwrap();
    let makers = ["n642sp", "n172sp"].map(TwoAxisMaker::for_livery);
    let shelves = [0, 1].map(|maker: usize| Rc::clone(&makers[maker].shelf));
    let makers = makers.map(|maker| -> Rc<dyn AvionicsMaker> { Rc::new(maker) });
    flight.equip(makers.into()).unwrap();
    flight.select_livery("c172s", "n642sp").unwrap();
    flight.restart().unwrap();
    fly(&mut flight, 4.0, 0.25);
    let (first, steps) = (flight.avionics_id().unwrap(), state(&flight).steps);
    flight.select_livery("c172s", "n172sp").unwrap();
    fly(&mut flight, 1.0, 0.25);
    let second = flight.avionics_id().unwrap();
    assert_eq!((first.maker, second.maker), (0, 1));

    let logs = [0, 1].map(|maker: usize| shelves[maker].log().len());
    flight.rewind_by_seconds(3.0).unwrap();
    assert_eq!(shelves[1].log()[logs[1]..], ["N172SP off"]);
    assert_eq!(flight.avionics_id(), Some(first), "the same set again");
    assert!(state(&flight).steps < steps, "as it was then");

    // And forth again, to the set that was just switched off.
    flight.scrub_to_live().unwrap();
    assert_eq!(shelves[0].log()[logs[0]..], ["N642SP off"]);
    assert_eq!(flight.avionics_id(), Some(second));
}

#[test]
fn a_rewind_within_the_life_of_a_set_leaves_its_power_on() {
    let (mut flight, shelf) = cessna("n642sp");
    fly(&mut flight, 4.0, 0.25);
    let (id, log) = (flight.avionics_id(), shelf.log());
    flight.rewind_by_seconds(2.0).unwrap();
    fly(&mut flight, 1.0, 0.25);
    assert_eq!((flight.avionics_id(), shelf.log()), (id, log));
}

#[test]
fn traffic_grows_older_until_it_is_heard_again() {
    let (mut flight, _) = cessna("n642sp");
    flight.hear_traffic(vec![HeardTraffic {
        ident: "AAL1".to_owned(),
        latitude_deg: 39.0,
        longitude_deg: -75.0,
        pressure_altitude_ft: Some(3_000.0),
        geometric_altitude_ft: None,
        vertical_speed_fpm: None,
        track_deg: None,
        ground_speed_kt: None,
        on_ground: false,
        age_s: 0.5,
    }]);
    fly(&mut flight, 2.0, 0.25);
    let traffic = state(&flight).seen.unwrap().traffic;
    let [(ident, age_s)] = traffic.as_slice() else {
        panic!("{traffic:?}");
    };
    assert_eq!(ident, "AAL1");
    assert!((age_s - 2.5).abs() < 0.05, "{age_s} s");
}

/// The Cessna with its avionics from `utc_s` on, in seconds since 1970. Which satellites are
/// in view hangs on the time, and a free flight begins at the clock of the computer.
fn cessna_at(utc_s: f64) -> Flight {
    let (mut flight, _) = cessna("n642sp");
    flight
        .respawn_free_at(crate::flight::FreeSpawn::Delaware, utc_s)
        .unwrap();
    flight
}

#[test]
fn installed_avionics_see_satellites_and_lose_fix_under_jamming() {
    // The next satellite rises a minute and a half later.
    let mut flight = cessna_at(1_798_306_640.0);
    fly(&mut flight, 2.0, 0.25);
    let clear = state(&flight).seen.unwrap();
    assert!(clear.fix_present);
    assert!(clear.satellites_in_view >= 7, "{clear:?}");
    assert_eq!(clear.satellites_sought, 0);

    flight.set_jammer(crate::flight::Jammer::Regional);
    fly(&mut flight, 4.0, 0.25);
    let jammed = state(&flight).seen.unwrap();
    assert!(!jammed.fix_present);
    assert!(jammed.satellites_in_view >= 7, "{jammed:?}");
    assert_eq!(jammed.satellites_sought, jammed.satellites_in_view);
}

/// A satellite that rises while the receiver works is sought for the ten seconds that it
/// takes to find one, and the fix stands on the others meanwhile.
#[test]
fn a_satellite_that_rises_is_sought_until_it_is_found() {
    // One rises between the first and the second second of this flight.
    let mut flight = cessna_at(1_798_306_733.0);
    let mut seen = |seconds| {
        fly(&mut flight, seconds, 0.25);
        let seen = state(&flight).seen.unwrap();
        assert!(seen.fix_present, "{seen:?}");
        (seen.satellites_in_view, seen.satellites_sought)
    };
    assert_eq!(seen(1.0), (11, 0));
    assert_eq!(seen(1.0), (12, 1));
    assert_eq!(seen(8.0), (12, 1));
    assert_eq!(seen(3.0), (12, 0));
}
