//! The weather, drawn as cells and outlines.

use sim_glass::{Canvas, MapProjection, Rgba8, Theme, pt};

use sim3x_avionics::Suite;
use sim3x_avionics::sensed::{AdvisoryKind, Metar, Precipitation};

use super::cells::{Cells, Shading, cells};
use super::{may_show, traced};

/// The colour of a level of precipitation, one to seven.
pub(crate) const fn rain_colour(level: u8) -> Option<Rgba8> {
    Some(match level {
        0 => return None,
        1 => Rgba8::rgba(92, 214, 92, 170),
        2 => Rgba8::rgba(28, 158, 40, 190),
        3 => Rgba8::rgba(236, 226, 36, 200),
        4 => Rgba8::rgba(244, 156, 24, 210),
        5 => Rgba8::rgba(226, 32, 24, 215),
        6 => Rgba8::rgba(156, 12, 22, 220),
        _ => Rgba8::rgba(206, 44, 206, 220),
    })
}

/// The precipitation.
pub(crate) fn precipitation(map: &MapProjection, rain: &Precipitation) -> Shading {
    let grid = Cells {
        corner: rain.south_west,
        cell_deg: [rain.cell_lat_deg, rain.cell_lon_deg],
        columns: usize::from(rain.columns),
        count: rain.levels.len(),
    };
    cells(map, &grid, |index| {
        rain.levels.get(index).copied().and_then(rain_colour)
    })
}

/// The colour of an airport's flight conditions.
pub(crate) fn conditions(metar: &Metar) -> Rgba8 {
    let (ceiling, visibility) = (
        metar.ceiling_ft.unwrap_or(f64::INFINITY),
        metar.visibility_sm,
    );
    let Some(visibility) = visibility else {
        return Theme::DISABLED;
    };
    if ceiling < 500.0 || visibility < 1.0 {
        Rgba8::rgb(236, 64, 236)
    } else if ceiling < 1_000.0 || visibility < 3.0 {
        Theme::RED
    } else if ceiling <= 3_000.0 || visibility <= 5.0 {
        Rgba8::rgb(60, 130, 255)
    } else {
        Theme::GREEN
    }
}

/// A flag beside every airport that reports its weather.
pub(crate) fn metars(c: &mut Canvas<'_>, map: &MapProjection, reports: &[Metar]) {
    let shown = map.rect.inset(12.0);
    for metar in reports.iter().take(150) {
        let at = map.project(metar.at.lat_deg, metar.at.lon_deg);
        if !shown.contains(at) {
            continue;
        }
        let flag = [
            pt(at.x + 9.0, at.y - 3.0),
            pt(at.x + 9.0, at.y - 15.0),
            pt(at.x + 21.0, at.y - 9.0),
        ];
        c.edged_polygon(&flag, conditions(metar), 1.2, Theme::BLACK);
    }
}

/// The colour an advisory's outline is drawn in.
pub(crate) const fn advisory_colour(kind: AdvisoryKind) -> Rgba8 {
    match kind {
        AdvisoryKind::FlightRestriction => Theme::RED,
        AdvisoryKind::Sigmet => Rgba8::rgb(255, 140, 0),
        AdvisoryKind::Airmet => Rgba8::rgb(180, 150, 255),
        AdvisoryKind::PilotReport => Theme::CYAN,
    }
}

/// The outlines of the advisories of the kinds `wanted`.
pub(crate) fn advisories(
    c: &mut Canvas<'_>,
    suite: &Suite,
    map: &MapProjection,
    wanted: impl Fn(AdvisoryKind) -> bool,
) {
    let Some(weather) = &suite.sensed.weather else {
        return;
    };
    for advisory in weather
        .advisories
        .iter()
        .filter(|a| wanted(a.kind))
        .take(60)
    {
        let colour = advisory_colour(advisory.kind);
        let mut points = traced(map, &advisory.outline);
        if let ([only], true) = (points.as_slice(), advisory.outline.len() < 3) {
            c.disc(*only, 7.0, Theme::BLACK);
            c.disc(*only, 5.5, colour);
            continue;
        }
        if points.len() > 2 && may_show(&points, map.rect) {
            points.extend(points.first().copied());
            c.path(&points, 2.5, colour);
        }
    }
}
