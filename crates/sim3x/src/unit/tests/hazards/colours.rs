//! What the weather is coloured by.

use sim_glass::{Point, Rgba8, Theme};

use sim3x_avionics::sensed::{Advisory, AdvisoryKind, AirmetKind, Metar, Weather, WeatherGrid};

use super::super::crew::Crew;
use crate::unit::act::{Act, MapAct, Page, Tabs, WeatherChoice};
use crate::unit::page::layers;

const RADAR: usize = 0;
const METARS: usize = 5;
const AIRMETS: usize = 6;
const SIGMETS: usize = 8;
const RESTRICTIONS: usize = 9;

/// The weather page at a product, with only what `kept` leaves of the weather.
fn on_page(product: usize, kept: impl FnOnce(&mut Weather)) -> Crew {
    let mut crew = Crew::aboard();
    kept(crew.flier.weather.as_mut().unwrap());
    crew.unit.state.map.range = 15;
    crew.unit.state.tabs.insert(Tabs::Weather, product);
    crew.unit.state.show(Page::Weather);
    crew.pass(0.2);
    crew
}

/// How often something is drawn in `colour`.
fn drawn_in(crew: &Crew, colour: Rgba8) -> usize {
    let bytes = [colour.r, colour.g, colour.b, colour.a];
    let scenes = crew.frame().sheets.iter().flat_map(|sheet| &sheet.scenes);
    let places = scenes.flat_map(|slot| slot.scene.windows(4));
    places.filter(|place| **place == bytes).count()
}

#[test]
fn a_flag_has_the_colour_of_the_ceiling_and_the_visibility() {
    let light_blue = layers::flight_conditions(None, Some(10.0));
    let green = layers::flight_conditions(Some(2_000.0), Some(10.0));
    let gray = layers::flight_conditions(None, None);
    assert!(light_blue.b > light_blue.r && light_blue.g > light_blue.r);
    assert!(green.g > green.r && green.g > green.b);
    let reported = [
        (Some(3_100.0), Some(5.1), light_blue),
        (Some(3_000.0), Some(10.0), green),
        (None, Some(5.0), green),
        (Some(1_000.0), Some(3.0), green),
        (Some(900.0), Some(10.0), Theme::YELLOW),
        (None, Some(2.5), Theme::YELLOW),
        (Some(500.0), Some(1.0), Theme::YELLOW),
        (Some(400.0), Some(10.0), Theme::RED),
        (None, Some(0.75), Theme::RED),
        (None, None, gray),
    ];
    let without = on_page(METARS, |weather| weather.metars.clear());
    for (ceiling_ft, visibility_sm, colour) in reported {
        let crew = on_page(METARS, |weather| {
            weather.metars.truncate(1);
            let metar: &mut Metar = &mut weather.metars[0];
            metar.ceiling_ft = ceiling_ft;
            metar.visibility_sm = visibility_sm;
        });
        let shown = drawn_in(&crew, colour) - drawn_in(&without, colour);
        assert!(shown > 0, "{ceiling_ft:?} ft and {visibility_sm:?} miles");
    }
}

#[test]
fn each_kind_of_advisory_has_its_colour() {
    let only = |product, wanted: fn(&Advisory) -> bool| {
        on_page(product, move |weather| weather.advisories.retain(wanted))
    };
    let nothing = |product| only(product, |_| false);
    let more = |crew: &Crew, product, colour| {
        drawn_in(crew, colour).saturating_sub(drawn_in(&nothing(product), colour))
    };
    let sigmet = only(SIGMETS, |a| a.kind == AdvisoryKind::Sigmet);
    assert!(more(&sigmet, SIGMETS, Theme::YELLOW) > 0);
    let entered = only(RESTRICTIONS, |a| {
        a.kind == AdvisoryKind::FlightRestriction { active: true }
    });
    assert!(more(&entered, RESTRICTIONS, Theme::RED) > 0);
    assert_eq!(more(&entered, RESTRICTIONS, Theme::YELLOW), 0);
    let coming = only(RESTRICTIONS, |a| {
        a.kind == AdvisoryKind::FlightRestriction { active: false }
    });
    assert!(more(&coming, RESTRICTIONS, Theme::YELLOW) > 0);
    assert_eq!(more(&coming, RESTRICTIONS, Theme::RED), 0);

    // One kind after the other is chosen among all of them.
    let mut crew = on_page(AIRMETS, |_| {});
    let colours = AirmetKind::ALL.map(|kind| layers::advisory_colour(AdvisoryKind::Airmet(kind)));
    for index in 0..colours.len() {
        crew.tap(&Act::Tab(Tabs::Sky(WeatherChoice::Airmets), index + 1));
        for (other, its) in colours.iter().enumerate() {
            let shown = more(&crew, AIRMETS, *its) > 0;
            assert_eq!(shown, other == index, "{other} while {index} is chosen");
        }
    }
}

/// What the radar shows at the middle of the map, on the page as it is.
fn echo_in_the_middle(crew: &Crew) -> Option<Rgba8> {
    let map = crew.unit.projection.unwrap();
    let weather = crew.flier.suite.sensed.weather.as_ref().unwrap();
    let shading = layers::radar(&map, &[weather.national.newest.as_ref().unwrap()]);
    let middle = map.rect.centre();
    let is_over = |corners: &[Point; 4]| {
        let next = corners.iter().cycle().skip(1);
        let side = |(a, b): (&Point, &Point)| {
            (b.x - a.x) * (middle.y - a.y) - (b.y - a.y) * (middle.x - a.x) > 0.0
        };
        let sides: Vec<bool> = corners.iter().zip(next).map(side).collect();
        sides.iter().all(|side| *side) || !sides.contains(&true)
    };
    let mut over = shading.iter().filter(|(corners, _)| is_over(corners));
    over.next_back().map(|(_, colour)| *colour)
}

#[test]
fn the_ground_no_radar_sees_is_marked_and_is_not_the_same_as_no_rain() {
    let mut crew = on_page(RADAR, |_| {});
    let fill = |crew: &mut Crew, level: u8| {
        let weather = crew.flier.weather.as_mut().unwrap();
        weather.national.newest.as_mut().unwrap().levels.fill(level);
        crew.pass(0.2);
    };
    fill(&mut crew, 0);
    assert_eq!(echo_in_the_middle(&crew), None);
    fill(&mut crew, WeatherGrid::HEAVIEST);
    assert_eq!(echo_in_the_middle(&crew), layers::rain_colour(7));
    fill(&mut crew, WeatherGrid::NOT_COVERED);
    assert_eq!(echo_in_the_middle(&crew), Some(layers::NOT_COVERED));
    // Far away from the whole picture.
    fill(&mut crew, 0);
    let far = sim3x_avionics::demo::FIELD.moved(270.0, 900.0);
    crew.unit.state.map.act(MapAct::Go(far));
    crew.pass(0.2);
    assert_eq!(echo_in_the_middle(&crew), Some(layers::NOT_COVERED));
}
