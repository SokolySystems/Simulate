//! Where the aircraft is, how it is known, and fields of the pilot's choosing.

use sim_glass::{ButtonLook, Rect, Rgba8, Theme, Ui, polar, pt};

use sim3x_avionics::Suite;
use sim3x_avionics::command::Command;
use sim3x_avionics::earth::wrap_360;
use sim3x_avionics::suite::timers::TimerCommand;

use super::super::View;
use super::super::act::{Act, Popup, Tabs};
use super::super::fields;
use super::super::forms::{self, Row};
use super::super::popup::mark_here;
use super::super::position::written;
use super::super::style::{bold, compass, plain};

/// The eight points of the compass, from north.
const POINTS: [&str; 8] = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];

/// The page.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let (head, rest) = area.inset(6.0).split_top(156.0);
    position(ui, view, head);
    let names = ["Satellite Status", "Data Fields"];
    let body = forms::tabs(ui, view.state, rest, Tabs::Info, &names);
    if view.state.tab(Tabs::Info) == 0 {
        satellites(ui, view.suite, body);
    } else {
        data_fields(ui, view.suite, body);
    }
}

fn position(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let suite = view.suite;
    let top = pt(area.centre().x, area.y + 14.0);
    ui.canvas
        .text(top, bold(14.0, Theme::WHITE), "Current Position");
    let box_at = Rect::new(area.x + 8.0, area.y + 32.0, area.w * 0.46, 62.0);
    ui.button_body(box_at, ButtonLook::default());
    let Some(fix) = suite.sensed.gps else {
        ui.lines(box_at, "__°__.___'\n___°__.___'", bold(14.0, Theme::WHITE));
        return;
    };
    ui.lines(
        box_at,
        &written(fix.at, suite.settings.position).join("\n"),
        bold(15.0, Theme::WHITE),
    );
    let sure = Act::Open(Popup::Confirm {
        question: "Store a waypoint at the present position?".to_owned(),
        act: Box::new(mark_here(view, fix.at)),
    });
    ui.hit(box_at, sure);
    let x = box_at.right() + 18.0;
    let label = plain(12.0, Theme::LABEL).left();
    ui.canvas.text(pt(x, box_at.y + 14.0), label, "Accuracy");
    ui.canvas.text(
        pt(x, box_at.y + 38.0),
        bold(15.0, Theme::WHITE).left(),
        &format!("{:.0} FT", fix.accuracy_ft),
    );
    let Some(airport) = &suite.nearest_airport else {
        return;
    };
    let bearing = airport.at.course_deg(fix.at);
    let toward = (wrap_360(bearing + 22.5) / 45.0) as usize;
    let text = format!(
        "From {}:   {}°   {:.1} NM   {}",
        airport.ident,
        compass(bearing - suite.flight.variation_deg),
        airport.at.distance_nm(fix.at),
        POINTS.get(toward).copied().unwrap_or("N")
    );
    ui.canvas.text(
        pt(area.x + 10.0, area.y + 118.0),
        bold(13.0, Theme::WHITE).left(),
        &text,
    );
}

/// What the receiver has made of the satellites.
fn fix_status(suite: &Suite) -> &'static str {
    match suite.sensed.gps {
        Some(fix) if fix.augmented => "3D Differential Location",
        Some(_) => "3D GPS Location",
        None if suite.sensed.satellites.is_empty() => "Searching the Sky",
        None => "Acquiring Satellites",
    }
}

fn satellites(ui: &mut Ui<'_, '_, Act>, suite: &Suite, area: Rect) {
    let radius = (area.h * 0.27).min(area.w * 0.27);
    let centre = pt(area.x + radius + 26.0, area.y + radius + 22.0);
    ui.canvas.ring(centre, radius, 2.0, Theme::EDGE);
    ui.canvas.ring(centre, radius * 0.5, 1.5, Theme::RULE);
    for (name, angle) in ["N", "E", "S", "W"].into_iter().zip(0_u8..) {
        let angle = f32::from(angle) * std::f32::consts::FRAC_PI_2;
        let at = polar(centre, radius + 11.0, angle);
        ui.canvas.text(at, bold(11.0, Theme::WHITE), name);
    }
    let sky = &suite.sensed.satellites;
    for satellite in sky {
        let out = radius * (1.0 - satellite.elevation_deg / 90.0).clamp(0.0, 1.0);
        let at = polar(centre, out, satellite.azimuth_deg.to_radians());
        let colour = if satellite.used {
            Theme::GREEN
        } else {
            Theme::DISABLED
        };
        ui.canvas.disc(at, 10.0, colour);
        let prn = satellite.prn.to_string();
        ui.canvas.text(at, bold(9.0, Theme::BLACK), &prn);
    }
    let x = centre.x + radius + 34.0;
    let clock = fields::clock(suite);
    let used = sky.iter().filter(|satellite| satellite.used).count();
    let altitude = suite.sensed.gps.map(|fix| fix.altitude_ft);
    let altitude = altitude.map_or_else(|| "____ FT".to_owned(), |ft| format!("{ft:.0} FT"));
    let facts = [
        ("Status", fix_status(suite).to_owned()),
        ("Time", format!("{} {}", clock.text, clock.label)),
        ("GPS Altitude", altitude),
        ("Satellites Used", format!("{used} of {}", sky.len())),
    ];
    for (index, (name, value)) in (0_u8..).zip(facts) {
        let y = area.y + 14.0 + f32::from(index) * 44.0;
        ui.canvas
            .text(pt(x, y), plain(11.0, Theme::LABEL).left(), name);
        let room = area.right() - x;
        ui.canvas.text_within(
            pt(x, y + 19.0),
            bold(13.0, Theme::WHITE).left(),
            room,
            &value,
        );
    }
    let foot = centre.y + radius + 34.0;
    signals(
        ui,
        suite,
        Rect::new(area.x, foot, area.w, area.bottom() - foot),
    );
}

/// A bar of each satellite's signal strength.
fn signals(ui: &mut Ui<'_, '_, Act>, suite: &Suite, area: Rect) {
    let sky = &suite.sensed.satellites;
    let count = sky.len().max(12);
    let base = area.bottom() - 20.0;
    ui.canvas
        .line(pt(area.x, base), pt(area.right(), base), 1.5, Theme::EDGE);
    let wide = area.w / count as f32;
    for (index, satellite) in sky.iter().enumerate() {
        let x = area.x + index as f32 * wide;
        let tall = (area.h - 26.0) * satellite.signal.clamp(0.0, 1.0);
        let bar = Rect::new(x + 3.0, base - tall, wide - 6.0, tall);
        if satellite.used {
            ui.canvas.fill(bar, Theme::GREEN);
        } else {
            ui.canvas.frame(bar, 1.5, Rgba8::rgb(120, 160, 126));
        }
        let prn = satellite.prn.to_string();
        let at = pt(x + wide / 2.0, base + 10.0);
        ui.canvas.text(at, bold(9.5, Theme::WHITE), &prn);
    }
}

fn data_fields(ui: &mut Ui<'_, '_, Act>, suite: &Suite, area: Rect) {
    let chosen = &suite.settings.info_fields.0;
    let rows = chosen.len().div_ceil(2).max(1);
    let tall = (area.h / rows as f32).min(84.0);
    let grid = Rect::new(area.x, area.y, area.w, tall * rows as f32);
    for (index, field) in chosen.iter().enumerate() {
        let cell = grid.cell([2, rows], [index % 2, index / 2], 6.0);
        let shown = fields::value(suite, *field);
        let value = format!("{} {}", shown.text, shown.unit);
        let look = ButtonLook::default().sized(14.0);
        let act = Act::Open(Popup::InfoField(index));
        ui.setting(cell, field.title(), value.trim(), look, act);
    }
}

/// The page's menu.
pub(super) fn menu(view: &View<'_>) -> Vec<Row> {
    let mut rows = Vec::new();
    if let Some(fix) = view.suite.sensed.gps {
        let mark = mark_here(view, fix.at);
        rows.push(Row::Button(
            "Mark Waypoint".to_owned(),
            Act::All(vec![mark, Act::Close]),
        ));
    }
    let reset = Command::Timer(TimerCommand::ResetFlight);
    rows.push(Row::Button(
        "Reset Flight Timer".to_owned(),
        Act::SendClose(reset),
    ));
    rows
}
