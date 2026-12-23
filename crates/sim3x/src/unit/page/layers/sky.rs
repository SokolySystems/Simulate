//! The weather, drawn as cells and outlines.

use sim_glass::{Canvas, MapProjection, Point, Rgba8, Theme};

use sim3x_avionics::earth::LatLon;
use sim3x_avionics::sensed::{Advisory, AdvisoryKind, AirmetKind, Weather, WeatherGrid};

use super::super::chart_frame::dashed;
use super::cells::{Cells, Shading, cells};
use super::{may_show, traced};

/// Where no radar sees.
pub(crate) const NOT_COVERED: Rgba8 = Rgba8::rgba(80, 32, 96, 200);

/// The colour of a level of precipitation, one to seven.
pub(crate) const fn rain_colour(level: u8) -> Option<Rgba8> {
    Some(match level {
        0 => return None,
        1 => Rgba8::rgba(0, 222, 0, 220),
        2 => Rgba8::rgba(0, 160, 0, 220),
        3 => Rgba8::rgba(255, 240, 0, 220),
        4 => Rgba8::rgba(255, 170, 0, 220),
        5 => Rgba8::rgba(255, 112, 0, 220),
        6 => Rgba8::rgba(255, 0, 0, 220),
        WeatherGrid::HEAVIEST => Rgba8::rgba(186, 0, 0, 220),
        _ => NOT_COVERED,
    })
}

fn grid_of(grid: &WeatherGrid) -> Cells {
    Cells {
        corner: grid.south_west,
        cell_deg: [grid.cell_lat_deg, grid.cell_lon_deg],
        columns: usize::from(grid.columns),
        count: grid.levels.len(),
    }
}

/// A grid of the weather, each value in its colour.
pub(crate) fn weather_cells(
    map: &MapProjection,
    grid: &WeatherGrid,
    colour: impl Fn(u8) -> Option<Rgba8>,
) -> Shading {
    let value = |index: usize| grid.levels.get(index).copied();
    cells(map, &grid_of(grid), |index| value(index).and_then(&colour))
}

/// The radar pictures, the finest first. Where one sees, those after it are not looked at;
/// where none does, the ground is marked.
pub(crate) fn radar(map: &MapProjection, pictures: &[&WeatherGrid]) -> Shading {
    let Some((widest, finer)) = pictures.split_last() else {
        return Shading::new();
    };
    let sees = |grid: &WeatherGrid, at: LatLon| {
        let level = grid.at(at);
        level.is_some_and(|level| level != WeatherGrid::NOT_COVERED)
    };
    let [tall, wide] = [widest.cell_lat_deg, widest.cell_lon_deg];
    let columns = usize::from(widest.columns).max(1);
    let seen_better = |index: usize| {
        let at = LatLon::new(
            widest.south_west.lat_deg + ((index / columns) as f64 + 0.5) * tall,
            widest.south_west.lon_deg + ((index % columns) as f64 + 0.5) * wide,
        );
        finer.iter().any(|grid| sees(grid, at))
    };
    let mut shading = beyond(map, widest);
    shading.extend(cells(map, &grid_of(widest), |index| {
        let level = widest.levels.get(index).copied()?;
        rain_colour(level).filter(|_| !seen_better(index))
    }));
    for grid in finer.iter().rev() {
        let echoes = |level| rain_colour(level).filter(|_| level != WeatherGrid::NOT_COVERED);
        shading.extend(weather_cells(map, grid, echoes));
    }
    shading
}

/// The ground around a picture, as far as a map reaches.
fn beyond(map: &MapProjection, grid: &WeatherGrid) -> Shading {
    const FAR_DEG: f64 = 40.0;
    let rows = (grid.levels.len() / usize::from(grid.columns).max(1)) as f64;
    let (south, west) = (grid.south_west.lat_deg, grid.south_west.lon_deg);
    let north = south + rows * grid.cell_lat_deg;
    let east = west + f64::from(grid.columns) * grid.cell_lon_deg;
    let (bottom, top) = ((south - FAR_DEG).max(-80.0), (north + FAR_DEG).min(80.0));
    let (left, right) = (west - FAR_DEG, east + FAR_DEG);
    let strips = [
        [bottom, south, left, right],
        [north, top, left, right],
        [south, north, left, west],
        [south, north, east, right],
    ];
    strips
        .map(|[south, north, west, east]| {
            let corners = [(south, west), (south, east), (north, east), (north, west)];
            corners.map(|(lat, lon)| map.project(lat, lon))
        })
        .into_iter()
        .filter(|corners| may_show(corners, map.rect))
        .map(|corners| (corners, NOT_COVERED))
        .collect()
}

/// The top a cloud's value stands for, feet: steps of 1,500 up to 15,000, then of 3,000 up
/// to 24,000. None below the lowest.
pub(crate) fn top_ft(value: u8) -> Option<f64> {
    let ft = f64::from(value) * Weather::TOPS_STEP_FT;
    let step = if ft < 15_000.0 { 1_500.0 } else { 3_000.0 };
    let top = ((ft / step).floor() * step).min(24_000.0);
    (top > 0.0).then_some(top)
}

/// The gray of a cloud's top: the higher, the lighter.
pub(crate) fn cloud_colour(top_ft: f64) -> Rgba8 {
    let light = 70.0 + 170.0 * top_ft / 24_000.0;
    let light = light as u8;
    Rgba8::rgba(light, light, light, 225)
}

/// The colour of a severity of turbulence, as the forecast numbers it.
pub(crate) const fn turbulence_colour(level: u8) -> Option<Rgba8> {
    Some(match level {
        0 | 1 => return None,
        2 => Rgba8::rgba(238, 230, 60, 225),
        3 => Rgba8::rgba(255, 150, 40, 225),
        4 => Rgba8::rgba(244, 50, 40, 225),
        _ => Rgba8::rgba(160, 10, 24, 225),
    })
}

/// The colour of a severity of ice, as the forecast numbers it.
pub(crate) const fn ice_colour(level: u8) -> Option<Rgba8> {
    Some(match level {
        0 => return None,
        1 => Rgba8::rgba(140, 214, 226, 225),
        2 => Rgba8::rgba(72, 168, 190, 225),
        3 => Rgba8::rgba(36, 104, 164, 225),
        _ => Rgba8::rgba(248, 74, 108, 225),
    })
}

/// The colour of the dots where large drops are likely.
pub(crate) const LARGE_DROPS: Rgba8 = Rgba8::rgb(230, 0, 230);

/// The colour an advisory's outline is drawn in.
pub(crate) const fn advisory_colour(kind: AdvisoryKind) -> Rgba8 {
    match kind {
        AdvisoryKind::FlightRestriction { active: true } => Theme::RED,
        AdvisoryKind::FlightRestriction { active: false } | AdvisoryKind::Sigmet => Theme::YELLOW,
        AdvisoryKind::CentreAdvisory => Rgba8::rgb(206, 124, 60),
        AdvisoryKind::Airmet(AirmetKind::Turbulence) => Rgba8::rgb(255, 150, 40),
        AdvisoryKind::Airmet(AirmetKind::Icing) => Rgba8::rgb(40, 190, 190),
        AdvisoryKind::Airmet(AirmetKind::LowVisibility) => Rgba8::rgb(236, 64, 236),
        AdvisoryKind::Airmet(AirmetKind::MountainObscuration) => Rgba8::rgb(160, 96, 240),
        AdvisoryKind::Airmet(AirmetKind::SurfaceWinds) => Rgba8::rgb(222, 40, 84),
        AdvisoryKind::Airmet(AirmetKind::WindShear) => Rgba8::rgb(150, 200, 90),
    }
}

/// The outline of an area as it lies on the screen, closed, when any of it may be seen.
fn outlined(map: &MapProjection, advisory: &Advisory) -> Option<Vec<Point>> {
    let mut points = traced(map, &advisory.outline);
    let shown = points.len() > 2 && may_show(&points, map.rect);
    points.extend(points.first().copied());
    shown.then_some(points)
}

/// The outlines of `advisories`: a line round what may not be entered, dashes round the
/// weather.
pub(crate) fn advisories<'a>(
    c: &mut Canvas<'_>,
    map: &MapProjection,
    advisories: impl Iterator<Item = &'a Advisory>,
) {
    for advisory in advisories.take(60) {
        let Some(points) = outlined(map, advisory) else {
            continue;
        };
        let colour = advisory_colour(advisory.kind);
        if matches!(advisory.kind, AdvisoryKind::FlightRestriction { .. }) {
            c.polygon(&points, Theme::with_alpha(colour, 48));
            c.path(&points, 3.0, colour);
        } else {
            dashed(c, &points, 2.5, colour);
        }
    }
}

/// The outline of the advisory that is looked at.
pub(crate) fn chosen_advisory(c: &mut Canvas<'_>, map: &MapProjection, advisory: &Advisory) {
    if let Some(points) = outlined(map, advisory) {
        c.path(&points, 7.0, Theme::WHITE);
        dashed(c, &points, 3.0, advisory_colour(advisory.kind));
    }
}
