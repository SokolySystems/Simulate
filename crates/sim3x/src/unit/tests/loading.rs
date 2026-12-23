//! Weight and balance.

use sim3x_avionics::command::{Command, Setting};
use sim3x_avionics::suite::load::{Balance, LoadCommand};

use super::choosing::asks;
use super::crew::Crew;
use crate::unit::Key;
use crate::unit::act::{Act, Entry, NumberFor, Popup, Tool};

fn balance(crew: &Crew) -> Balance {
    let suite = &crew.flier.suite;
    let fuel_gal = suite.engine.fuel_remaining_gal;
    suite.load.balance(&suite.aircraft, fuel_gal)
}

fn load(crew: &mut Crew, station: usize, typed: &str) {
    crew.tap(&Act::Enter(Entry::Number(NumberFor::Station(station))));
    crew.enter(typed);
}

fn open(crew: &mut Crew) {
    crew.key(Key::Menu);
    crew.key(Key::Menu);
    crew.tap(&Act::Instead(Popup::Tool(Tool::WeightBalance)));
}

#[test]
fn stations_are_loaded_and_the_graph_follows() {
    let mut crew = Crew::aboard();
    open(&mut crew);
    assert_eq!(crew.lettered("Aircraft Empty"), 1);
    assert!(crew.lettered("Arm 37.00") >= 1);
    assert!(crew.lettered("Max 800.0 lbs") >= 1);
    let empty = LoadCommand::Station(0, 0.0);
    crew.flier.send(Command::Load(empty));
    let before = balance(&crew);
    load(&mut crew, 0, "340");
    let after = balance(&crew);
    assert!((after.weight_lb - before.weight_lb - 340.0).abs() < 0.1);
    assert_eq!(
        crew.lettered(&format!("{:.1} lbs", after.weight_lb)),
        1,
        "{after:?}"
    );
    assert_eq!(crew.lettered(&format!("{:+.1}", after.arm_in)), 1);
    assert_eq!(crew.lettered("Out Of Range"), 0);
}

#[test]
fn too_much_is_out_of_range_and_an_empty_aircraft_is_not_loaded() {
    let mut crew = Crew::aboard();
    open(&mut crew);
    load(&mut crew, 0, "790");
    load(&mut crew, 1, "790");
    assert_eq!(crew.lettered("Out Of Range"), 1);
    crew.menu(|act| asks(act, "Empty the aircraft?"));
    crew.confirm();
    let stations = &crew.flier.suite.load.stations_lb;
    assert!(stations.iter().all(|lb| *lb == 0.0), "{stations:?}");
    assert_eq!(crew.top(), Some(&Popup::Tool(Tool::WeightBalance)));
}

#[test]
fn a_station_over_its_limit_is_kept_as_it_was_typed() {
    let mut crew = Crew::aboard();
    open(&mut crew);
    let plain = crew.frame().clone();
    load(&mut crew, 1, "900");
    assert_eq!(crew.flier.suite.load.stations_lb[1], 900.0);
    assert!(!crew.flier.suite.aircraft.mass.stations[1].holds(900.0));
    assert_eq!(crew.lettered("900.0 lbs"), 1);
    assert_ne!(plain, *crew.frame());
}

#[test]
fn weights_are_shown_and_typed_in_kilograms() {
    let mut crew = Crew::aboard();
    open(&mut crew);
    let kilograms = |act: &Act| matches!(act, Act::SendClose(Command::Set(Setting::Units(units))) if units.kilograms);
    crew.menu(kilograms);
    assert_eq!(crew.top(), Some(&Popup::Tool(Tool::WeightBalance)));
    load(&mut crew, 0, "100");
    let lb = crew.flier.suite.load.stations_lb[0];
    assert!((lb - 220.46).abs() < 0.05, "{lb}");
    assert_eq!(crew.lettered("100.0 kg"), 1);
    assert_eq!(crew.lettered(" lbs"), 0);
}

#[test]
fn the_stations_stand_beside_the_graph_on_the_full_screen() {
    let mut crew = Crew::aboard();
    open(&mut crew);
    let first = Act::Enter(Entry::Number(NumberFor::Station(0)));
    let stacked = crew.place(|act| *act == first).unwrap();
    let fuel = Act::Enter(Entry::Number(NumberFor::LoadedFuel));
    assert!(!crew.offers(|act| *act == fuel));
    crew.hold(Key::Back);
    open(&mut crew);
    assert!(crew.place(|act| *act == first).unwrap().y < stacked.y - 100.0);
    // Every station is in sight.
    assert!(crew.offers(|act| *act == fuel));
}

#[test]
fn the_graph_shows_moments_when_asked() {
    let mut crew = Crew::aboard();
    open(&mut crew);
    assert_eq!(crew.lettered("Loading - Weight vs CG"), 1);
    let moment = Act::SendClose(Command::Load(LoadCommand::ByMoment(true)));
    crew.menu(|act| *act == moment);
    load(&mut crew, 0, "300");
    assert_eq!(crew.lettered("Loading - Weight vs Moment"), 1);
    assert_eq!(crew.lettered("Moment +11100"), 1);
    let whole = format!("{:+.0}", balance(&crew).moment());
    assert_eq!(crew.lettered(&whole), 1, "{whole}");
}

#[test]
fn the_fuel_to_plan_with_is_typed_in_gallons() {
    let mut crew = Crew::aboard();
    open(&mut crew);
    let entry = Act::Enter(Entry::Number(NumberFor::LoadedFuel));
    crew.reach(|act| *act == entry);
    crew.tap(&entry);
    crew.enter("30");
    assert_eq!(crew.flier.suite.load.fuel_gal, Some(30.0));
    let suite = &crew.flier.suite;
    let fuel_lb = suite.load.weight_at(4, &suite.aircraft, 0.0);
    assert!((fuel_lb - 180.0).abs() < 1.0, "{fuel_lb}");
}
