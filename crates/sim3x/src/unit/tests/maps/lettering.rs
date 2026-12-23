//! Whether what is lettered and drawn on a map can be read there.

use sim_glass::{Point, Rgba8, Theme, pt};

use super::super::album::set_map;
use super::super::crew::Crew;
use super::super::drawn::projection;
use super::super::ink::{Fill, Ink, Line, Word};
use crate::unit::state::RANGES_NM;
use sim3x_avionics::suite::settings::{Airways, DetailLevel, MapOrientation, MapType, Shown};

/// The least contrast at which small letters are read with ease.
const READ: f32 = 4.5;

/// How much one colour stands out from another: 1 not at all, 21 black from white.
fn contrast(one: Rgba8, other: Rgba8) -> f32 {
    let part = |part: u8| {
        let part = f32::from(part) / 255.0;
        if part <= 0.04 {
            part / 12.92
        } else {
            ((part + 0.055) / 1.055).powf(2.4)
        }
    };
    let bright = |Rgba8 { r, g, b, .. }: Rgba8| {
        0.2126 * part(r) + 0.7152 * part(g) + 0.0722 * part(b) + 0.05
    };
    let (one, other) = (bright(one), bright(other));
    one.max(other) / one.min(other)
}

/// What is seen of `colour` on white ground.
fn over_white(Rgba8 { r, g, b, a }: Rgba8) -> Rgba8 {
    let part = |part: u8| 255 - (u32::from(255 - part) * u32::from(a) / 255) as u8;
    Rgba8::rgb(part(r), part(g), part(b))
}

/// Looks at the map at each range from close by to far out.
fn at_each_range(crew: &mut Crew, mut look: impl FnMut(&Crew, &Ink)) {
    for range in 0..RANGES_NM.len() {
        crew.unit.state.map.range = range;
        crew.pass(0.5);
        look(crew, &Ink::of(crew.frame()));
    }
}

fn near(a: Point, b: Point, [x, y]: [f32; 2]) -> bool {
    (a.x - b.x).abs() < x && (a.y - b.y).abs() < y
}

#[test]
fn everything_lettered_on_a_white_map_stands_out_from_it() {
    let mut crew = Crew::aboard();
    set_map(&mut crew, |map| {
        map.map_type = MapType::Ifr;
        map.navaids.airways = Airways::Both;
        map.plan_info = true;
    });
    for orientation in [MapOrientation::NorthUp, MapOrientation::TrackUp] {
        set_map(&mut crew, |map| map.orientation = orientation);
        at_each_range(&mut crew, |crew, ink| {
            let map = projection(crew);
            let range = crew.unit.state.map.scale_nm();
            for Word {
                text, at, colour, ..
            } in ink.words_in(map.rect)
            {
                // A plate or a symbol, not the ground of a whole window.
                let beneath = |fill: &Fill| fill.over.w < 250.0 && fill.over.contains(*at);
                let mut fills = ink.fills.iter().filter(|fill| beneath(fill));
                let read = contrast(*colour, Theme::WHITE) > READ
                    || fills.any(|fill| contrast(*colour, over_white(fill.colour)) > READ);
                assert!(read, "{text} in {colour:?} at {range} NM");
            }
        });
    }
}

#[test]
fn other_aircraft_stand_out_from_a_white_map() {
    let mut crew = Crew::aboard();
    let diamonds = |crew: &Crew, colour: Rgba8| {
        let map = projection(crew);
        let ink = Ink::of(crew.frame());
        let words = ink.words_in(map.rect).filter(|word| word.colour == colour);
        let heights = words.filter(|word| word.text.starts_with(['+', '-']));
        heights.count()
    };
    crew.pass(0.5);
    let seen = diamonds(&crew, Theme::WHITE);
    let dark = diamonds(&crew, Theme::BLACK);
    assert!(seen > 2 && dark == 0, "{seen} {dark}");
    set_map(&mut crew, |map| map.map_type = MapType::Ifr);
    crew.pass(0.5);
    assert_eq!(diamonds(&crew, Theme::BLACK), seen);
    assert_eq!(diamonds(&crew, Theme::WHITE), 0);
}

#[test]
fn airway_names_and_altitudes_leave_the_symbols_free() {
    let mut crew = Crew::aboard();
    set_map(&mut crew, |map| {
        map.navaids.airways = Airways::Both;
        map.airspaces.labels = Shown::On;
        map.detail = DetailLevel::Most;
    });
    let lettering = |word: &&Word| {
        let airway = word.text.strip_prefix(['V', 'J']);
        let airway = airway.is_some_and(|number| number.parse::<u32>().is_ok());
        airway || word.text == "SFC"
    };
    let mut met = 0;
    at_each_range(&mut crew, |crew, ink| {
        let map = projection(crew);
        let room = &crew.unit.cache.around;
        let symbols = room.with_symbols().map(|point| {
            let at = map.project(point.at.lat_deg, point.at.lon_deg);
            (point.ident.clone(), at)
        });
        let symbols: Vec<_> = symbols.filter(|(_, at)| map.rect.contains(*at)).collect();
        for word in ink.words_in(map.rect).filter(lettering) {
            met += 1;
            let under = symbols
                .iter()
                .find(|(_, at)| near(*at, word.at, [16.0, 10.0]));
            assert!(under.is_none(), "{} stands on {under:?}", word.text);
        }
    });
    assert!(met > 20, "{met}");
}

#[test]
fn the_scale_is_white_on_dark_ground_and_black_on_white() {
    let mut crew = Crew::aboard();
    for (map_type, ink) in [(MapType::Vfr, Theme::WHITE), (MapType::Ifr, Theme::BLACK)] {
        set_map(&mut crew, |map| map.map_type = map_type);
        crew.pass(0.5);
        let map = projection(&crew);
        let drawn = Ink::of(crew.frame());
        let units: Vec<_> = drawn
            .words_in(map.rect)
            .filter(|w| w.text == "NM")
            .collect();
        assert_eq!(units.len(), 1);
        assert_eq!(units[0].colour, ink);
        // The bar that is as long as it says: up, along and down again.
        let bar = |line: &&Line| {
            line.points.len() == 4 && line.points.iter().all(|at| at.y > units[0].at.y)
        };
        assert_eq!(drawn.lines_of(ink).filter(bar).count(), 1, "{map_type:?}");
    }
}

/// How much the rays round the tops of the lighted obstacles on the map stand out from
/// `ground`, by their colour or by the edge drawn round it.
fn rays(crew: &Crew, ground: Rgba8) -> Vec<f32> {
    let map = projection(crew);
    let ink = Ink::of(crew.frame());
    let around = crew.unit.cache.around.obstacles.iter();
    let lit = around.filter(|obstacle| obstacle.lighted).map(|obstacle| {
        let high = if obstacle.height_ft > 1_000.0 {
            21.0
        } else {
            12.0
        };
        let foot = map.project(obstacle.at.lat_deg, obstacle.at.lon_deg);
        pt(foot.x, foot.y - high)
    });
    lit.filter(|top| map.rect.inset(20.0).contains(*top))
        .map(|top| {
            let upright = [pt(top.x, top.y - 4.0), pt(top.x, top.y - 8.0)];
            let is_ray = |line: &&Line| {
                let ends = line.points.iter().zip(upright);
                line.points.len() == 2
                    && ends.fold(true, |all, (a, b)| all && near(*a, b, [0.5; 2]))
            };
            let seen = ink.lines.iter().filter(is_ray);
            seen.map(|ray| contrast(ray.colour, ground))
                .fold(0.0, f32::max)
        })
        .collect()
}

#[test]
fn the_light_of_an_obstacle_is_seen_on_either_ground() {
    let mut crew = Crew::aboard();
    let close_by = RANGES_NM.iter().position(|range| *range == 1.2);
    crew.unit.state.map.range = close_by.unwrap();
    for (map_type, ground) in [(MapType::Vfr, Theme::BLACK), (MapType::Ifr, Theme::WHITE)] {
        set_map(&mut crew, |map| map.map_type = map_type);
        crew.pass(0.5);
        let rays = rays(&crew, ground);
        assert!(!rays.is_empty(), "{map_type:?}");
        assert!(
            rays.iter().all(|seen| *seen > 3.0),
            "{map_type:?}: {rays:?}"
        );
    }
}
