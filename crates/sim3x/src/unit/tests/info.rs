//! The information page.

use sim3x_avionics::earth::LatLon;
use sim3x_avionics::navdata::PointKind;
use sim3x_avionics::suite::receiver::GpsState;
use sim3x_avionics::suite::settings::{DataField, FlightField, PlaceField};

use super::choosing::{asks, opens_list};
use super::crew::Crew;
use crate::unit::Key;
use crate::unit::act::{Act, Entry, Page, PointFor, PointWindow, Popup, Tabs, TextFor};
use crate::unit::fields;

fn on_the_page() -> Crew {
    let mut crew = Crew::aboard();
    crew.unit.state.show(Page::Info);
    crew.look();
    crew
}

/// Opens the page's menu and touches what `wanted` accepts.
fn from_menu(crew: &mut Crew, wanted: impl Fn(&Act) -> bool) {
    crew.key(Key::Menu);
    assert_eq!(crew.top(), Some(&Popup::PageMenu));
    crew.tap_on(wanted);
}

fn new_location(act: &Act) -> bool {
    opens_list(act, "New Location")
}

fn last_at(crew: &Crew) -> Option<LatLon> {
    crew.flier.suite.receiver.last_at
}

#[test]
fn the_page_says_how_far_the_receiver_has_come() {
    let mut crew = on_the_page();
    assert_eq!(crew.lettered("3D Differential"), 1);
    crew.flier.gps = false;
    crew.pass(1.0);
    assert_eq!(crew.lettered("Lost Satellite Reception"), 1);
    assert_eq!(crew.lettered("___°__.___'"), 2);
    crew.flier.gps = true;
    crew.flier.fault = |sensed| {
        if let Some(fix) = &mut sensed.gps {
            fix.augmented = false;
        }
    };
    crew.pass(1.0);
    assert_eq!(crew.lettered("3D GPS Location"), 1);
}

#[test]
fn a_searching_receiver_is_told_where_it_is() {
    let mut crew = on_the_page();
    // A receiver that has its place needs no help.
    crew.key(Key::Menu);
    assert!(!crew.offers(new_location));
    crew.key(Key::Back);
    crew.flier.fault = |sensed| {
        sensed.gps = None;
        sensed.satellites.clear();
    };
    crew.pass(1.0);
    from_menu(&mut crew, new_location);
    crew.choose("Automatic");
    crew.pass(1.0);
    assert_eq!(last_at(&crew), None);
    assert_eq!(crew.lettered("Autolocate"), 1);

    from_menu(&mut crew, new_location);
    crew.choose("Use Identifier");
    crew.enter("KFAR");
    crew.pass(1.0);
    let far = LatLon::new(39.0, -75.5).moved(0.0, 60.0);
    assert!(last_at(&crew).unwrap().distance_nm(far) < 0.1);
    assert_eq!(crew.unit.state.page, Page::Info);
    assert_eq!(crew.flier.suite.receiver.state, GpsState::Searching);
    assert_eq!(crew.lettered("Searching the Sky"), 1);

    from_menu(&mut crew, new_location);
    crew.choose("Use Map");
    assert_eq!(crew.unit.state.page, Page::Map);
    crew.finger(&[sim_glass::pt(960.0, 260.0)]);
    let pointed = crew.unit.state.map.cursor.unwrap();
    crew.tap_on(|act| matches!(act, Act::Take(PointFor::Location, _)));
    assert_eq!(crew.unit.state.page, Page::Info);
    assert!(last_at(&crew).unwrap().distance_nm(pointed) < 0.1);
}

#[test]
fn the_position_is_told_from_a_landmark_of_the_pilots_choice() {
    let mut crew = on_the_page();
    let kind = |crew: &Crew| crew.unit.cache.landmark.as_ref().map(|point| point.kind);
    assert_eq!(kind(&crew), Some(PointKind::Airport));
    from_menu(&mut crew, |act| opens_list(act, "Nearest Type"));
    crew.choose("VOR");
    crew.pass(1.0);
    assert_eq!(kind(&crew), Some(PointKind::Vor));
    assert_eq!(crew.lettered("From ELMWOOD (ELM):"), 1);
}

#[test]
fn the_date_is_given_with_the_time_here_and_the_universal_time() {
    let mut crew = on_the_page();
    crew.tap(&Act::Tab(Tabs::Info, 0));
    assert_eq!(crew.lettered("15-JAN-27"), 1);
    assert_eq!(crew.lettered("08:31 UTC"), 1);
    assert_eq!(crew.lettered("03:31:"), 1);
    crew.flier.gps = false;
    crew.pass(1.0);
    assert_eq!(crew.lettered("03:31:"), 1);
    crew.flier.fault = |sensed| sensed.utc_s = None;
    crew.pass(1.0);
    assert_eq!(crew.lettered("__-___-__"), 1);
}

#[test]
fn a_waypoint_is_marked_here_after_a_question_and_given_a_name() {
    let mut crew = on_the_page();
    let before = crew.flier.suite.fms.user_points.len();
    from_menu(&mut crew, |act| asks(act, "Store a waypoint"));
    crew.tap(&Act::Close);
    assert_eq!(crew.flier.suite.fms.user_points.len(), before);
    from_menu(&mut crew, |act| asks(act, "Store a waypoint"));
    let here = crew.flier.at;
    crew.confirm();
    let window = |name: &str| Popup::Point(PointWindow::User(name.to_owned()));
    let stored = crew.flier.suite.fms.user_points.last().unwrap();
    assert!(stored.at.distance_nm(here) < 0.05);
    assert_eq!(crew.top(), Some(&window(&stored.ident)));
    let named = |act: &Act| matches!(act, Act::Enter(Entry::Text(TextFor::UserName(_))));
    crew.tap_on(named);
    crew.enter("FARM");
    let stored = crew.flier.suite.fms.user_points.last().unwrap();
    assert_eq!(stored.ident, "FARM");
    assert_eq!(crew.top(), Some(&window("FARM")));
    assert!(crew.lettered("FARM") >= 1);
}

#[test]
fn the_fields_of_the_sun_and_the_weather_are_chosen_from_the_list() {
    let mut crew = on_the_page();
    crew.tap(&Act::Tab(Tabs::Info, 1));
    let chosen = [
        (DataField::Place(PlaceField::Sunrise), "07:2"),
        (DataField::Place(PlaceField::Sunset), "17:0"),
        (DataField::Place(PlaceField::ReportedTemperature), "14 °C"),
        (DataField::Place(PlaceField::ReportedDewPoint), "8 °C"),
        (DataField::Place(PlaceField::ReportedHumidity), "67 %"),
        (DataField::Flight(FlightField::VerticalSpeed), " FPM"),
    ];
    for (index, (field, text)) in chosen.into_iter().enumerate() {
        crew.tap(&Act::Open(Popup::InfoField(index)));
        crew.reach(|act| *act == Act::Field(field));
        crew.tap(&Act::Field(field));
        assert_eq!(crew.top(), None);
        assert_eq!(crew.flier.suite.settings.info_fields.0[index], field);
        assert!(crew.lettered(field.title()) >= 1, "{field:?}");
        let shown = fields::value(&crew.flier.suite, field);
        let shown = format!("{} {}", shown.text, shown.unit);
        assert!(shown.contains(text), "{field:?} {shown}");
        assert!(crew.lettered(shown.trim()) >= 1, "{field:?} {shown}");
    }
}
