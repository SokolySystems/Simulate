//! What the map's setup changes, set as a crew sets it: through the window.

use sim_glass::{MapContent, MapDetail, Rect, Rgba8, Theme, pt};

use super::super::album::{set_map, show_page};
use super::super::crew::Crew;
use super::super::drawn::{on_ground, projection};
use super::super::ink::{Ink, Word};
use crate::unit::Key;
use crate::unit::act::{Act, MapAct, Page, Popup, Setup, Tabs};
use sim3x_avionics::command::Command;
use sim3x_avionics::demo::{FIELD, VARIATION_DEG};
use sim3x_avionics::suite::fms::PlanCommand;
use sim3x_avionics::suite::settings::{
    Airways, DetailLevel, MapOrientation, MapSetup, MapType, Shown,
};

/// The dashes of an extended centre line.
const EXTENSION: Rgba8 = Rgba8::rgb(108, 204, 92);

fn ink(crew: &Crew) -> Ink {
    Ink::of(crew.frame())
}

/// Whether `text` stands on the map.
fn names(crew: &Crew, text: &str) -> bool {
    ink(crew).says(projection(crew).rect, text)
}

/// What the host draws beneath the page's map.
fn beneath(crew: &Crew) -> MapDetail {
    let maps = crew.frame().sheets.iter().flat_map(|sheet| &sheet.maps);
    let mut views = maps.filter(|map| map.id == "page");
    match &views.next().unwrap().content {
        MapContent::TopDown(view) => view.detail,
        other => panic!("{other:?}"),
    }
}

/// Sets the map's range, as the buttons do.
fn range(crew: &mut Crew, nm: f64) {
    for _ in 0..30 {
        let off = (crew.unit.state.map.scale_nm() / nm).ln();
        if off.abs() < 0.05 {
            return;
        }
        crew.tap(&Act::Map(MapAct::Zoom(if off > 0.0 { 1 } else { -1 })));
    }
    panic!("no range of {nm}");
}

/// Moves through the open list until `wanted` can be touched.
fn find_in_list(crew: &mut Crew, what: &str, wanted: impl Fn(&Act) -> bool) {
    for _ in 0..20 {
        // A row just past the edge of the list has a region with no height.
        let shown = |at| {
            let hits = &crew.unit.hits;
            let mut on_it = hits.iter().filter(|hit| hit.rect.contains(at));
            on_it.any(|hit| wanted(&hit.action))
        };
        if crew.place(&wanted).is_some_and(shown) {
            return;
        }
        // The windows stand over the map.
        crew.finger(&[pt(1_000.0, 480.0), pt(1_000.0, 460.0), pt(1_000.0, 380.0)]);
    }
    panic!("{what} is not in the list");
}

fn turn_to(crew: &mut Crew, tab: usize) {
    crew.key(Key::Menu);
    let setup = |act: &Act| matches!(act, Act::Instead(Popup::Setup(Setup::Map)));
    find_in_list(crew, "the setup", setup);
    crew.tap_on(setup);
    crew.tap(&Act::Tab(Tabs::MapSetup, tab));
}

/// Opens the setup's `tab`, chooses `option` for the row `name` and closes the window.
fn choose(crew: &mut Crew, tab: usize, name: &str, option: &str) {
    turn_to(crew, tab);
    let row = |act: &Act| match act {
        Act::Open(Popup::Choices(choices)) => choices.title == name,
        _ => false,
    };
    find_in_list(crew, name, row);
    crew.tap_on(row);
    let Some(Popup::Choices(choices)) = crew.top().cloned() else {
        panic!("no choices for {name}");
    };
    let wanted = choices.options.iter().find(|(label, _)| label == option);
    let act = wanted.unwrap().1.clone();
    find_in_list(crew, option, |other| *other == act);
    crew.tap(&act);
    crew.key(Key::Back);
    crew.pass(0.5);
}

/// Every setting has a row whose choice reaches the avionics.
#[test]
fn every_tab_sets_what_it_names() {
    type Case = (usize, &'static str, &'static str, fn(&MapSetup) -> bool);
    let cases: [Case; 12] = [
        (0, "Orientation", "Track Up", |map| {
            map.orientation == MapOrientation::TrackUp
        }),
        (0, "North Up Above", "50 NM", |map| {
            map.north_up_above_nm == Some(50.0)
        }),
        (0, "Detail Level", "Least", |map| {
            map.detail == DetailLevel::Least
        }),
        (1, "Map Type", "IFR", |map| map.map_type == MapType::Ifr),
        (2, "Track Vector", "5 Minutes", |map| {
            map.track_vector_s == Some(300)
        }),
        (3, "Small Airports", "20 NM", |map| {
            map.airports.small == Shown::UpTo(20)
        }),
        (3, "Visual Rpt Points", "Off", |map| {
            map.airports.visual_points == Shown::Off
        }),
        (4, "NDBs", "On", |map| map.navaids.ndbs == Shown::On),
        (4, "Airways", "Both", |map| {
            map.navaids.airways == Airways::Both
        }),
        (5, "Class C/TCA", "Off", |map| {
            map.airspaces.class_c == Shown::Off
        }),
        (5, "MOA (Military)", "80 NM", |map| {
            map.airspaces.military == Shown::UpTo(80)
        }),
        (5, "Altitude Labels", "120 NM", |map| {
            map.airspaces.labels == Shown::UpTo(120)
        }),
    ];
    for (tab, name, option, holds) in cases {
        let mut crew = Crew::aboard();
        assert!(!holds(&crew.flier.suite.settings.map), "{name} is {option}");
        choose(&mut crew, tab, name, option);
        assert!(holds(&crew.flier.suite.settings.map), "{name}: {option}");
    }
}

#[test]
fn the_reserve_is_set_by_minutes_in_hours_and_minutes() {
    let mut crew = Crew::aboard();
    let reserve = |crew: &Crew| crew.flier.suite.settings.map.fuel_reserve_min;
    turn_to(&mut crew, 1);
    let sets = |minutes: u16| {
        move |act: &Act| match act {
            Act::Send(Command::Set(sim3x_avionics::command::Setting::Map(map))) => {
                map.fuel_reserve_min == minutes
            }
            _ => false,
        }
    };
    let start = reserve(&crew);
    find_in_list(&mut crew, "the reserve", sets(start + 5));
    let mut now = start;
    while now < 90 {
        crew.tap_on(sets(now + 5));
        now += 5;
        assert_eq!(reserve(&crew), now);
    }
    assert!(ink(&crew).words.iter().any(|word| word.text == "01:30"));
    crew.tap_on(sets(now - 5));
    assert!(ink(&crew).words.iter().any(|word| word.text == "01:25"));
}

#[test]
fn each_step_of_map_detail_removes_more_of_the_map() {
    let mut crew = Crew::aboard();
    set_map(&mut crew, |map| map.navaids.airways = Airways::Low);
    let step = |crew: &mut Crew, step: u8| {
        crew.key(Key::Menu);
        crew.tap(&Act::Map(MapAct::Declutter(step)));
        crew.key(Key::Back);
        crew.pass(0.5);
    };
    let shown = |crew: &Crew| {
        let detail = beneath(crew);
        assert!(detail.borders && detail.water);
        // The flight plan and other aircraft are never removed.
        let (ink, rect) = (ink(crew), projection(crew).rect);
        let other_aircraft = |word: &Word| word.text.starts_with(['+', '-']);
        assert!(ink.words_in(rect).any(other_aircraft));
        assert!(ink.lines_of(Theme::MAGENTA).any(|line| line.width == 4.0));
        [
            detail.places && detail.roads,
            names(crew, "SFC"),
            names(crew, "KABL") && names(crew, "BRAVO") && names(crew, "V1"),
        ]
    };
    step(&mut crew, 0);
    assert_eq!(shown(&crew), [true, true, true]);
    step(&mut crew, 1);
    assert_eq!(shown(&crew), [false, true, true]);
    step(&mut crew, 2);
    assert_eq!(shown(&crew), [false, false, true]);
    step(&mut crew, 3);
    assert_eq!(shown(&crew), [false, false, false]);
    step(&mut crew, 0);
    assert_eq!(shown(&crew), [true, true, true]);
}

#[test]
fn the_detail_level_moves_the_range_at_which_features_go() {
    let mut crew = Crew::aboard();
    let fixes = |crew: &mut Crew, level| {
        set_map(crew, |map| map.detail = level);
        crew.pass(0.5);
        names(crew, "BRAVO")
    };
    range(&mut crew, 5.0);
    assert!(!fixes(&mut crew, DetailLevel::Normal));
    assert!(fixes(&mut crew, DetailLevel::Most));
    range(&mut crew, 3.0);
    assert!(fixes(&mut crew, DetailLevel::Normal));
    assert!(!fixes(&mut crew, DetailLevel::Least));
}

#[test]
fn a_feature_is_shown_as_far_as_the_range_it_is_set_to() {
    let mut crew = Crew::aboard();
    choose(&mut crew, 4, "Intersections", "8 NM");
    for (nm, there) in [(3.0, true), (8.0, true), (12.0, false)] {
        range(&mut crew, nm);
        assert_eq!(names(&crew, "BRAVO"), there, "{nm} NM");
    }
    choose(&mut crew, 4, "Intersections", "Off");
    range(&mut crew, 3.0);
    assert!(!names(&crew, "BRAVO"));
}

#[test]
fn letters_beside_airports_are_as_large_as_they_are_set() {
    let mut crew = Crew::aboard();
    let size = |crew: &Crew, name: &str| {
        let ink = ink(crew);
        let word = ink.words.iter().find(|word| word.text == name);
        word.unwrap().size
    };
    let sizes = ["Small", "Medium", "Large"].map(|name| {
        choose(&mut crew, 3, "Text Size", name);
        assert!((size(&crew, "XMI") - 10.0).abs() < 0.01);
        size(&crew, "KABL")
    });
    assert!(sizes[0] < sizes[1] && sizes[1] < sizes[2], "{sizes:?}");
}

#[test]
fn each_class_of_airspace_is_shown_or_not_by_itself() {
    let mut crew = Crew::aboard();
    // The restricted area reaches the ground; the class D has its ceiling in brackets.
    let shown = |crew: &Crew| [names(crew, "SFC"), names(crew, "28")];
    assert_eq!(shown(&crew), [true, true]);
    choose(&mut crew, 5, "Class D", "Off");
    assert_eq!(shown(&crew), [true, false]);
    choose(&mut crew, 5, "Restricted", "2 NM");
    assert_eq!(shown(&crew), [false, false]);
    range(&mut crew, 2.0);
    crew.unit
        .state
        .map
        .act(MapAct::Go(FIELD.moved(275.0, 13.0)));
    crew.pass(0.5);
    assert_eq!(shown(&crew), [true, false]);
}

#[test]
fn an_ifr_map_has_a_white_ground_and_keeps_every_airspace_plain() {
    let mut crew = Crew::aboard();
    let by_altitude = |act: &Act| match act {
        Act::Send(Command::Set(sim3x_avionics::command::Setting::Map(map))) => {
            !map.airspaces.by_altitude
        }
        _ => false,
    };
    assert!(!beneath(&crew).white && beneath(&crew).topography);
    turn_to(&mut crew, 5);
    assert!(crew.offers(by_altitude));
    crew.key(Key::Back);
    choose(&mut crew, 1, "Map Type", "IFR");
    assert!(beneath(&crew).white && !beneath(&crew).topography);
    turn_to(&mut crew, 5);
    assert!(!crew.offers(by_altitude));
    crew.key(Key::Back);
    for page in [Page::Plan, Page::Waypoint] {
        show_page(&mut crew, page);
        assert!(beneath(&crew).white, "{page:?}");
    }
}

#[test]
fn airways_are_shown_by_their_level_with_the_fixes_they_join() {
    let mut crew = Crew::aboard();
    choose(&mut crew, 4, "Intersections", "Off");
    let shown = |crew: &Crew| ["V12", "J80", "BRAVO"].map(|name| names(crew, name));
    let cases = [
        ("Low", [true, false, true]),
        ("High", [false, true, false]),
        ("Both", [true, true, true]),
        ("Off", [false, false, false]),
    ];
    for (choice, expected) in cases {
        choose(&mut crew, 4, "Airways", choice);
        assert_eq!(shown(&crew), expected, "{choice}");
    }
}

#[test]
fn a_runway_is_extended_along_its_course_and_numbered() {
    let mut crew = Crew::aboard();
    crew.unit.state.map.act(MapAct::Go(FIELD));
    crew.pass(0.5);
    let map = projection(&crew);
    let far = |crew: &Crew| {
        let drawn = ink(crew);
        let dashes = drawn.lines_of(EXTENSION);
        let places = dashes.flat_map(|line| line.points.clone());
        let places = places.map(|at| on_ground(&map, at).about(FIELD, 90.0));
        let mut ends = [0.0_f64; 2];
        for place in places {
            // Every dash lies on the course of the runway through the airport.
            assert!(place.across_nm.abs() < 0.05, "{}", place.across_nm);
            ends = [ends[0].min(place.along_nm), ends[1].max(place.along_nm)];
        }
        ends
    };
    let [west, east] = far(&crew);
    assert!((-13.2..-12.5).contains(&west), "{west}");
    assert!((12.5..13.2).contains(&east), "{east}");
    // The runway toward the east is approached from the west.
    let at = |text: &str| {
        let ink = ink(&crew);
        let mut words = ink.words.iter().filter(|word| word.text == text);
        words
            .find(|word| map.rect.contains(word.at))
            .map(|word| word.at.x)
    };
    assert!(at("09").unwrap() < at("27").unwrap());
    choose(&mut crew, 3, "Runway Numbers", "Off");
    assert!(!names(&crew, "09") && far(&crew)[1] > 12.0);
    choose(&mut crew, 3, "Runway Extensions", "Off");
    assert_eq!(far(&crew), [0.0, 0.0]);
}

#[test]
fn the_plan_stands_on_the_map_and_the_charts_and_leads_to_its_page() {
    for page in [Page::Map, Page::Charts] {
        let mut crew = Crew::aboard();
        crew.flier.send(Command::Plan(PlanCommand::ActivateLeg(1)));
        show_page(&mut crew, page);
        let foot = |crew: &Crew| {
            let rect = projection(crew).rect;
            let plate = Rect::new(rect.x, rect.bottom() - 60.0, rect.w, 60.0);
            let ink = ink(crew);
            let words = ink.words_in(plate).map(|word| word.text.clone());
            words.collect::<Vec<_>>()
        };
        assert!(!foot(&crew).contains(&"KTST".to_owned()));
        set_map(&mut crew, |map| map.plan_info = true);
        crew.pass(0.5);
        let foot = foot(&crew);
        assert!(foot.contains(&"VPBRG".to_owned()) && foot.contains(&"KTST".to_owned()));
        crew.tap(&Act::Show(Page::Plan));
        assert_eq!(crew.unit.state.page, Page::Plan);
    }
}

#[test]
fn the_pages_beside_the_map_page_are_turned_as_it_is() {
    let mut crew = Crew::aboard();
    let up = |crew: &mut Crew, page| {
        show_page(crew, page);
        projection(crew).up_true_deg
    };
    for page in [Page::Map, Page::Plan, Page::Waypoint] {
        assert!(up(&mut crew, page).abs() < 0.01, "{page:?}");
    }
    set_map(&mut crew, |map| map.orientation = MapOrientation::TrackUp);
    let track = up(&mut crew, Page::Map);
    assert!(track > 40.0);
    for page in [Page::Plan, Page::Waypoint] {
        assert!((up(&mut crew, page) - track).abs() < 1.0, "{page:?}");
    }
}

#[test]
fn the_heading_is_drawn_for_several_seconds() {
    let mut crew = Crew::aboard();
    set_map(&mut crew, |map| map.orientation = MapOrientation::TrackUp);
    crew.pass(0.5);
    let dashes = |crew: &Crew| {
        let map = projection(crew);
        let at = crew.flier.suite.sensed.gps.unwrap().at;
        let here = map.project(at.lat_deg, at.lon_deg);
        let heading = crew.flier.heading() + VARIATION_DEG;
        let turned = map.screen_angle(heading);
        let on_it = |p: &sim_glass::Point| {
            let (x, y) = (p.x - here.x, here.y - p.y);
            let off = x * turned.cos() - y * turned.sin();
            off.abs() < 0.5 && y > 5.0
        };
        let ink = ink(crew);
        let lines = ink.lines_of(Theme::WHITE);
        lines.filter(|line| line.points.iter().all(on_it)).count()
    };
    assert!(dashes(&crew) > 4, "{}", dashes(&crew));
    crew.pass(20.0);
    assert_eq!(dashes(&crew), 0);
}

#[test]
fn everything_at_every_range_fits_in_the_scenes() {
    let mut crew = Crew::aboard();
    for map_type in [MapType::Vfr, MapType::Ifr] {
        set_map(&mut crew, |map| {
            map.map_type = map_type;
            map.detail = DetailLevel::Most;
            map.navaids.airways = Airways::Both;
            map.airspaces.labels = Shown::UpTo(120);
            for shown in [
                &mut map.airports.large,
                &mut map.airports.medium,
                &mut map.airports.small,
                &mut map.navaids.vors,
                &mut map.navaids.ndbs,
                &mut map.navaids.fixes,
                &mut map.airspaces.restricted,
                &mut map.airspaces.military,
            ] {
                *shown = Shown::On;
            }
            map.glide_ring = true;
            map.fuel_range = true;
            map.plan_info = true;
        });
        for page in [Page::Map, Page::Plan, Page::Waypoint, Page::Charts] {
            show_page(&mut crew, page);
            for range in 0..crate::unit::state::RANGES_NM.len() {
                crew.unit.state.map.range = range;
                // A scene that holds too much is refused, and the frame with it.
                crew.pass(0.2);
            }
        }
    }
}
