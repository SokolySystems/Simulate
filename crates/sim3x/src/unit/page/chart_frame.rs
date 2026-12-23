//! Where a map looks, and what stands round it: the range, the north arrow, the zoom
//! buttons and the compass arc.

mod strokes;

use sim_glass::{
    ButtonLook, MapContent, MapProjection, MapView, Point, Rect, Rgba8, Theme, TopDownView, Ui,
    polar, pt,
};

use sim3x_avionics::Suite;
use sim3x_avionics::earth::{FEET_PER_NM, LatLon, METRES_PER_NM, wrap_360};
use sim3x_avionics::suite::settings::{ColourMode, MapOrientation};

use super::super::View;
use super::super::act::{Act, MapAct, Page};
use super::super::detail::Shows;
use super::super::state::{MapLook, nearest_range, north_is_set};
use super::super::style::{bold, compass};
use super::super::symbols::Ground;

pub(crate) use strokes::{Pattern, blocks, dashed, dotted, patterned, toothed};

/// How far down the map the aircraft stands when the way ahead is up, as a part of its
/// height.
const AHEAD: f32 = 0.68;
/// Length of the scale bar, pixels: a tenth of the width of a page's map.
const BAR_PX: f64 = 56.0;

/// How a map is framed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Framing {
    /// Its rectangle.
    pub(crate) rect: Rect,
    /// What half of its width spans, nautical miles.
    pub(crate) range_nm: f64,
    /// The aircraft stands below the middle when the way ahead is up.
    pub(crate) ahead: bool,
}

impl Framing {
    /// The range its scale bar carries, nautical miles.
    fn scale_nm(&self) -> f64 {
        nearest_range(self.range_nm * 2.0 * BAR_PX / f64::from(self.rect.w))
    }
}

/// Which way is up now, true, and whether that is north. Above `scale_nm` the pilot may
/// want north.
fn upward(suite: &Suite, look: &MapLook, scale_nm: f64) -> (f64, bool) {
    let setup = &suite.settings.map;
    let Some(fix) = suite.flight.last_fix else {
        return (0.0, true);
    };
    let north = look.turned_north;
    if north.unwrap_or_else(|| north_is_set(suite, scale_nm)) {
        return (0.0, true);
    }
    let course = suite.fms.guidance.map(|g| g.course_deg);
    let course = course.filter(|_| setup.orientation == MapOrientation::CourseUp);
    let slow = fix.ground_speed_kt < 5.0;
    let heading = suite.sensed.attitude.and_then(|a| a.heading_deg);
    let variation = suite.flight.variation_deg;
    let up = match (course, slow, heading) {
        (Some(course), _, _) => course,
        // A track is meaningless while standing.
        (None, true, Some(heading)) => heading + variation,
        _ => fix.track_deg,
    };
    (wrap_360(up), false)
}

/// What is up on a map that is turned as the map page is, true.
pub(crate) fn up(suite: &Suite, look: &MapLook, framing: Framing) -> f64 {
    upward(suite, look, framing.scale_nm()).0
}

/// The projection of a map that follows the aircraft, or looks where it was dragged to.
/// Without a position it stays where the aircraft was last known to be.
pub(crate) fn frame(suite: &Suite, look: &MapLook, framing: Framing) -> Option<MapProjection> {
    let here = suite.flight.last_fix.map(|fix| fix.at);
    let (up, north) = upward(suite, look, framing.scale_nm());
    let centre = match (look.centre, here) {
        (Some(centre), _) => centre,
        (None, Some(here)) if framing.ahead && !north => {
            let rect = framing.rect;
            let below = rect.h * (AHEAD - 0.5);
            here.moved(up, framing.range_nm * f64::from(below / (rect.w / 2.0)))
        }
        (None, Some(here)) => here,
        (None, None) => return None,
    };
    Some(looking_at(centre, up, framing))
}

/// The projection of a map that looks at `centre`.
pub(crate) fn looking_at(centre: LatLon, up_true_deg: f64, framing: Framing) -> MapProjection {
    let rect = framing.rect;
    let metres = framing.range_nm * METRES_PER_NM;
    MapProjection {
        lat_deg: centre.lat_deg,
        lon_deg: centre.lon_deg,
        zoom: MapProjection::zoom_for(centre.lat_deg, metres, f64::from(rect.w) / 2.0),
        up_true_deg,
        rect,
    }
}

/// Whether a map or a chart coloured by `mode` is drawn for the night now. By itself it is
/// between seven in the evening and six by the sun where the aircraft is.
pub(crate) fn night(suite: &Suite, mode: ColourMode) -> bool {
    match mode {
        ColourMode::Day => false,
        ColourMode::Night => true,
        ColourMode::Auto => {
            let here = suite.sensed.utc_s.zip(suite.sensed.gps);
            here.is_some_and(|(utc_s, fix)| {
                let hour = (utc_s / 3_600.0 + fix.at.lon_deg / 15.0).rem_euclid(24.0);
                !(6.0..19.0).contains(&hour)
            })
        }
    }
}

/// The picture of the ground beneath a map, as the map is set up.
pub(crate) fn ground(view: &View<'_>, id: &str, projection: MapProjection) -> MapView {
    let detail = Shows::on(view, &projection).ground_parts();
    MapView {
        id: id.to_owned(),
        rect: projection.rect,
        content: MapContent::TopDown(TopDownView { projection, detail }),
    }
}

/// A range as it is written.
pub(crate) fn range_text(nm: f64) -> String {
    if nm <= 0.0 {
        "0".to_owned()
    } else if nm < 1.0 {
        format!("{nm:.2}")
    } else if nm < 10.0 {
        format!("{nm:.1}")
    } else {
        format!("{nm:.0}")
    }
}

/// What stands round a map: its frame is drawn over every symbol.
pub(crate) fn chrome(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, map: &MapProjection) {
    let rect = map.rect;
    north_arrow(ui, map);
    // A chart is not turned: there the arrow only shows where north is.
    if view.state.page != Page::Charts {
        ui.hit(arrow(map), Act::Map(MapAct::ToggleNorth));
    }
    scale(ui, map, Shows::on(view, map).ground());
    let display = &view.suite.settings.display;
    if display.zoom_buttons {
        zoom_buttons(
            ui,
            rect,
            [Act::Map(MapAct::Zoom(1)), Act::Map(MapAct::Zoom(-1))],
        );
    }
    if view.state.map.centre.is_some() {
        let place = Rect::new(rect.right() - 46.0, rect.y + 100.0, 40.0, 40.0);
        ui.button_body(place, ButtonLook::default());
        super::super::symbols::ownship(ui.canvas, place.centre(), 0.8, 13.0);
        ui.hit(place.inset(-4.0), Act::Map(MapAct::Recentre));
    }
}

/// The two buttons that change the range.
pub(crate) fn zoom_buttons(ui: &mut Ui<'_, '_, Act>, rect: Rect, acts: [Act; 2]) {
    for ((index, act), label) in (0_u8..).zip(acts).zip(["+", "-"]) {
        // Zooming in is below zooming out.
        let y = rect.y + 51.0 - f32::from(index) * 45.0;
        let place = Rect::new(rect.right() - 46.0, y, 40.0, 40.0);
        ui.button_body(place, ButtonLook::default());
        let at = place.centre();
        ui.canvas.fill(Rect::centred(at, 18.0, 4.0), Theme::WHITE);
        if label == "+" {
            ui.canvas.fill(Rect::centred(at, 4.0, 18.0), Theme::WHITE);
        }
        ui.hit(place.inset(-2.0), act);
    }
}

/// Where the arrow to true north is.
fn arrow(map: &MapProjection) -> Rect {
    Rect::centred(pt(map.rect.x + 26.0, map.rect.y + 28.0), 46.0, 46.0)
}

/// The arrow to true north.
fn north_arrow(ui: &mut Ui<'_, '_, Act>, map: &MapProjection) {
    let at = arrow(map).centre();
    let angle = map.screen_angle(0.0);
    ui.canvas.disc(at, 19.0, Theme::DARK_SHADE);
    ui.canvas.ring(at, 19.0, 1.5, Theme::EDGE);
    ui.canvas.placed(at, angle, |c| {
        let left = [pt(0.0, -16.0), pt(-9.0, 11.0), pt(0.0, 5.0)];
        let right = [pt(0.0, -16.0), pt(9.0, 11.0), pt(0.0, 5.0)];
        c.polygon(&left, Theme::WHITE);
        c.polygon(&right, Rgba8::rgb(120, 128, 134));
    });
    ui.canvas.text(at, bold(9.0, Theme::BLACK), "N");
}

/// The range a map is set to, nautical miles: what its scale bar spans.
pub(crate) fn scale_nm(map: &MapProjection) -> f64 {
    nearest_range(BAR_PX * map.metres_per_pixel() / METRES_PER_NM)
}

/// The range, and a bar that spans as much of the ground as it says.
pub(crate) fn scale(ui: &mut Ui<'_, '_, Act>, map: &MapProjection, ground: Ground) {
    let rect = map.rect;
    let px_per_nm = METRES_PER_NM / map.metres_per_pixel();
    let range = scale_nm(map);
    let long = (range * px_per_nm) as f32;
    let (number, unit) = scale_text(range);
    let plate = Rect::new(
        rect.right() - long - 14.0,
        rect.bottom() - 27.0,
        long + 10.0,
        24.0,
    );
    let ink = ground.ink();
    ui.canvas.fill(plate, ground.shade());
    ui.canvas.runs(
        pt(plate.right() - 5.0, plate.y + 9.0),
        sim_glass::Align::Right,
        &[(bold(11.5, ink), &number), (bold(8.0, ink), unit)],
    );
    let (left, right, y) = (plate.x + 5.0, plate.right() - 5.0, plate.bottom() - 4.0);
    let bar = [
        pt(left, y - 4.0),
        pt(left, y),
        pt(right, y),
        pt(right, y - 4.0),
    ];
    ui.canvas.path(&bar, 1.5, ink);
}

/// A range as the scale bar carries it: the closest are in feet.
pub(crate) fn scale_text(nm: f64) -> (String, &'static str) {
    if nm < 0.15 {
        (format!("{:.0}", nm * FEET_PER_NM), "FT")
    } else {
        (nm.to_string(), "NM")
    }
}

/// The compass arc over a map whose way ahead is up.
pub(crate) fn compass_arc(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, map: &MapProjection) {
    const BLUE: Rgba8 = Rgba8::rgb(28, 64, 152);
    let suite = view.suite;
    let Some(fix) = suite.sensed.gps else { return };
    let centre = map.project(fix.at.lat_deg, fix.at.lon_deg);
    let radius = (map.rect.w * 0.42).min(centre.y - map.rect.y - 26.0);
    if map.up_true_deg.abs() < f64::EPSILON || radius < 60.0 {
        return;
    }
    let variation = suite.flight.variation_deg;
    let ink = match Shows::on(view, map).ground() {
        Ground::Coloured => {
            let shade = Theme::SHADE;
            ui.canvas.arc(centre, radius, [-1.05, 2.1], 3.5, shade);
            Theme::WHITE
        }
        Ground::White => BLUE,
    };
    ui.canvas.arc(centre, radius, [-1.05, 2.1], 1.5, ink);
    for step in 0..72_u8 {
        let magnetic = f64::from(step) * 5.0;
        let angle = map.screen_angle(magnetic + variation);
        let turned = angle.sin().atan2(angle.cos());
        if turned.abs() > 1.05 {
            continue;
        }
        let long = if step % 2 == 0 { 9.0 } else { 5.0 };
        let mark = |r: f32| polar(centre, r, turned);
        ui.canvas.line(mark(radius), mark(radius + long), 1.5, ink);
        if step % 6 == 0 {
            let text = match step / 6 {
                0 => "N".to_owned(),
                3 => "E".to_owned(),
                6 => "S".to_owned(),
                9 => "W".to_owned(),
                tens => (u16::from(tens) * 3).to_string(),
            };
            ui.canvas.text(mark(radius + 18.0), bold(11.0, ink), &text);
        }
    }
    let up = compass(map.up_true_deg - variation);
    let top = pt(centre.x, map.rect.y + 13.0);
    let plate = Rect::centred(top, 50.0, 20.0);
    ui.canvas.fill(plate, Theme::BLACK);
    ui.canvas.frame(plate, 1.5, Theme::EDGE);
    ui.canvas
        .text(top, bold(12.0, Theme::WHITE), &format!("{up}°"));
    if view.state.heading_drawn(view.now_s) {
        heading_line(ui, suite, map, (centre, radius), ink);
    }
}

/// The heading as a dashed line, where the wind turns the nose from the track.
fn heading_line(
    ui: &mut Ui<'_, '_, Act>,
    suite: &Suite,
    map: &MapProjection,
    (centre, radius): (Point, f32),
    ink: Rgba8,
) {
    let heading = suite.sensed.attitude.and_then(|a| a.heading_deg);
    let Some(heading) = heading else { return };
    let angle = map.screen_angle(heading + suite.flight.variation_deg);
    let turned = angle.sin().atan2(angle.cos());
    if turned.abs() < 0.035 || turned.abs() > 1.05 {
        return;
    }
    let ends = [polar(centre, 24.0, turned), polar(centre, radius, turned)];
    dashed(ui.canvas, &ends, 1.5, ink);
}
