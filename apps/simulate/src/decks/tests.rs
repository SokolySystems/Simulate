use std::any::Any;

use sim_core::ControlInputs;
use simulate_app::bench::Bench;

use super::*;

/// The avionics aboard after a second in the air, named by their type.
fn aboard(bench: &mut Bench) -> Option<&'static str> {
    bench.fly(1.0, 0.02, ControlInputs::default()).unwrap();
    let set: &dyn Any = bench.avionics()?;
    if set.is::<sim1000_simulate::Set>() {
        Some("Sim1000")
    } else if set.is::<sim3x_simulate::FlightDeck>() {
        Some("Sim3X")
    } else {
        Some("unknown")
    }
}

#[test]
fn who_picks_an_aircraft_has_its_avionics() {
    let folder = tempfile::tempdir().unwrap();
    let equipment = installed_with_maker(std::iter::empty(), folder.path(), |_| {
        sim1000_simulate::Maker::default()
    })
    .unwrap();
    let mut bench = Bench::new(equipment).unwrap();
    for (aircraft, avionics) in [
        ("c172s", Some("Sim3X")),
        (sim1000_aircraft::ID, Some("Sim1000")),
        ("c172p", None),
    ] {
        bench.take_aircraft(aircraft).unwrap();
        assert_eq!(aboard(&mut bench), avionics, "{aircraft}");
    }
}

#[test]
fn another_livery_of_n642sp_keeps_its_dials() {
    let folder = tempfile::tempdir().unwrap();
    let equipment = installed_with_maker(std::iter::empty(), folder.path(), |_| {
        sim1000_simulate::Maker::default()
    })
    .unwrap();
    let mut bench = Bench::new(equipment).unwrap();
    bench.wear("n172sp").unwrap();
    assert_eq!(aboard(&mut bench), None);
}

#[test]
fn without_a_folder_for_its_aircraft_only_sim1000_is_missing() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("a file, not a folder");
    std::fs::write(&file, "").unwrap();
    let equipment = installed_with_maker(std::iter::empty(), &file, |_| {
        sim1000_simulate::Maker::default()
    })
    .unwrap();
    let mut bench = Bench::new(equipment).unwrap();
    assert!(bench.take_aircraft(sim1000_aircraft::ID).is_err());
    bench.take_aircraft("c172s").unwrap();
    assert_eq!(aboard(&mut bench), Some("Sim3X"));
}
