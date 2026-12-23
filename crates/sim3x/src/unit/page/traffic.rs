//! Traffic round the aircraft.

mod on_map;
mod scope;
mod symbol;

use sim_glass::{ButtonLook, Point, Rect, Theme, Ui, pt};

use sim3x_avionics::Suite;
use sim3x_avionics::earth::wrap_360;
use sim3x_avionics::sensed::ReceiverState;
use sim3x_avionics::suite::hazards::TrafficTrack;
use sim3x_avionics::suite::settings::AltitudeMode;

use super::super::View;
use super::super::act::{Act, HazardAct};
use super::super::forms::Row;
use super::super::style::{bold, compass};
use super::alerting::{ALERTS, choice, switch};
use super::chart_frame::zoom_buttons;

pub(crate) use on_map::{draw as on_map, status};
pub(crate) use scope::Scope;
pub(super) use scope::dashed_ring;

/// Symbols nearer together than this lie over each other, pixels.
const TOGETHER_PX: f32 = 34.0;

/// The page.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let suite = view.suite;
    let look = &view.state.hazards;
    let setup = suite.settings.hazards.traffic;
    ui.canvas.fill(area, Theme::BLACK);
    ui.hit(area, Act::Hazard(HazardAct::Choose(None)));
    let radius = area.w.min(area.h) / 2.0 - 28.0;
    let centre = pt(area.centre().x, area.centre().y + 16.0);
    let known = |ident: &&str| {
        suite
            .hazards
            .traffic
            .iter()
            .any(|t| t.traffic.ident == **ident)
    };
    let chosen = look.chosen.as_deref().filter(known);
    let shown = Scope {
        centre,
        radius,
        rings_nm: &look.rings_nm(),
        size: 10.0,
        idents: setup.idents,
        relative: setup.relative_vectors,
        chosen,
    };
    let mut placed = Vec::new();
    ui.clip(area, |ui| placed = shown.draw(ui.canvas, suite));
    for (track, at) in &placed {
        let ident = Some(track.traffic.ident.clone());
        let act = Act::Hazard(HazardAct::Choose(ident));
        ui.hit(Rect::centred(*at, 44.0, 44.0), act);
    }
    source(ui, suite, area);
    states(ui, suite, area, centre, radius);
    let corner = pt(area.x + 6.0, area.bottom() - 56.0);
    on_map::service(ui.canvas, corner, suite);
    if let Some((track, at)) = placed
        .iter()
        .find(|(t, _)| Some(t.traffic.ident.as_str()) == chosen)
    {
        details(ui, suite, area, track, next(&placed, track, *at));
    }
    if setup.relative_vectors {
        let plate = Rect::new(area.right() - 124.0, area.bottom() - 42.0, 118.0, 36.0);
        ui.canvas.fill(plate, Theme::DARK_SHADE);
        ui.canvas.frame(plate, 1.0, Theme::EDGE);
        let ahead = super::super::state::look_ahead_s(look.rings_nm()[1]);
        let time = if ahead < 100.0 {
            format!("{ahead:.0} sec")
        } else {
            format!("{:.0} min", ahead / 60.0)
        };
        ui.lines(
            plate,
            &format!("Relative Vectors\n{time}"),
            bold(10.0, symbol::RELATIVE),
        );
    }
    if suite.settings.display.zoom_buttons {
        let below = Rect::new(area.x, area.y + 18.0, area.w, area.h - 18.0);
        let zoom = |steps| Act::Hazard(HazardAct::ZoomTraffic(steps));
        zoom_buttons(ui, below, [zoom(1), zoom(-1)]);
    }
}

/// The box that names the receiver and says how it is and which heights are shown.
fn source(ui: &mut Ui<'_, '_, Act>, suite: &Suite, area: Rect) {
    let source = Rect::new(area.x + 6.0, area.y + 6.0, 112.0, 60.0);
    ui.canvas.fill(source, Theme::DARK_SHADE);
    ui.canvas.frame(source, 1.0, Theme::EDGE);
    let state = suite.sensed.data_link.state;
    let ads = match state {
        ReceiverState::Operating => "OPER",
        ReceiverState::Standby => "STBY",
        ReceiverState::Unavailable => "UNAVL",
        ReceiverState::Failed => "FAIL",
    };
    let heights = match suite.settings.hazards.traffic.in_force().altitude {
        AltitudeMode::Unrestricted => "UNR",
        AltitudeMode::Normal => "NORM",
        AltitudeMode::Above => "ABV",
        AltitudeMode::Below => "BLW",
    };
    let works = state == ReceiverState::Operating;
    let colour = if works { Theme::WHITE } else { Theme::YELLOW };
    let lines = [
        ("ADS-B RCVR".to_owned(), Theme::WHITE),
        (format!("ADS: {ads}"), colour),
        (format!("ALT: {heights}"), Theme::WHITE),
    ];
    for (index, (line, colour)) in (0_u8..).zip(lines) {
        let at = pt(source.x + 7.0, source.y + 12.0 + f32::from(index) * 18.0);
        ui.canvas.text(at, bold(10.5, colour).left(), &line);
    }
}

/// Which way is up, and the words that say why there is nothing to see or to hear.
fn states(ui: &mut Ui<'_, '_, Act>, suite: &Suite, area: Rect, centre: Point, radius: f32) {
    if let Some((_, heading)) = scope::nose(suite) {
        let up = if heading { "HDG UP" } else { "TRK UP" };
        let at = pt(area.right() - 8.0, area.y + 12.0);
        ui.canvas.text(at, bold(10.5, Theme::WHITE).right(), up);
    }
    let words = match suite.sensed.data_link.state {
        ReceiverState::Operating => None,
        ReceiverState::Standby => Some("TRAFFIC STANDBY"),
        ReceiverState::Unavailable => Some("TRAFFIC UNAVAILABLE"),
        ReceiverState::Failed => Some("TRAFFIC FAILED"),
    };
    if let Some(words) = words {
        let at = pt(centre.x, centre.y + radius * 0.5);
        ui.canvas.text(at, bold(14.0, Theme::YELLOW), words);
    }
    if !suite.settings.hazards.traffic.in_force().alerts {
        let at = pt(centre.x, area.y + 14.0);
        ui.canvas
            .text(at, bold(11.0, Theme::YELLOW), "ALERTS INHIBITED");
    }
}

/// The next of the aircraft that stand where `chosen` does, `at` on the screen.
fn next(placed: &[(&TrafficTrack, Point)], chosen: &TrafficTrack, at: Point) -> Option<String> {
    let together = placed
        .iter()
        .filter(|(_, other)| (other.x - at.x).hypot(other.y - at.y) < TOGETHER_PX);
    let mut idents: Vec<&str> = together.map(|(t, _)| t.traffic.ident.as_str()).collect();
    idents.sort_unstable();
    let now = chosen.traffic.ident.as_str();
    let after = idents.iter().find(|ident| **ident > now);
    let next = after.or(idents.first()).copied()?;
    (next != now).then(|| next.to_owned())
}

/// What is known of the aircraft picked out, and the button that turns to the one behind it.
fn details(
    ui: &mut Ui<'_, '_, Act>,
    suite: &Suite,
    area: Rect,
    track: &TrafficTrack,
    next: Option<String>,
) {
    let plate = Rect::new(area.x + 36.0, area.bottom() - 112.0, 112.0, 106.0);
    ui.canvas.fill(plate, Theme::DARK_SHADE);
    ui.canvas.frame(plate, 1.0, Theme::EDGE);
    ui.hit(plate, Act::Nothing);
    let dashes = || "___".to_owned();
    let closing = track.closing_kt().map(|kt| format!("{kt:.0}"));
    let toward = track.traffic.track_deg;
    let toward = toward.map(|deg| compass(wrap_360(deg - suite.flight.variation_deg)));
    let speed = toward
        .as_ref()
        .map(|_| format!("{:.0}", track.traffic.ground_speed_kt));
    let lines = [
        track.traffic.ident.clone(),
        format!("CR: {}kt", closing.unwrap_or_else(dashes)),
        format!("TRK: {}°", toward.unwrap_or_else(dashes)),
        format!("GS: {}kt", speed.unwrap_or_else(dashes)),
    ];
    for (index, line) in (0_u8..).zip(lines) {
        let at = pt(plate.x + 7.0, plate.y + 11.0 + f32::from(index) * 16.0);
        ui.canvas.text(at, bold(10.5, Theme::WHITE).left(), &line);
    }
    let button = Rect::new(plate.x + 4.0, plate.bottom() - 36.0, plate.w - 8.0, 32.0);
    let look = ButtonLook::default().sized(12.0).enabled(next.is_some());
    let act = next.map_or(Act::Nothing, |ident| {
        Act::Hazard(HazardAct::Choose(Some(ident)))
    });
    ui.button(button, "Next", look, act);
}

/// The page's menu.
pub(super) fn menu(view: &View<'_>) -> Vec<Row> {
    const HEIGHTS: [(&str, AltitudeMode); 4] = [
        ("Above", AltitudeMode::Above),
        ("Normal", AltitudeMode::Normal),
        ("Below", AltitudeMode::Below),
        ("Unrestricted", AltitudeMode::Unrestricted),
    ];
    let setup = view.suite.settings.hazards;
    let now = setup.traffic.altitude;
    let mut rows = Vec::new();
    // What the hidden page could not show is as it is at power-up, and stays so.
    if setup.traffic.page {
        rows.push(switch(setup, "Alerts", ALERTS, |s| &mut s.traffic.alerts));
        rows.push(choice(setup, "Alt Mode", now, &HEIGHTS, |s, v| {
            s.traffic.altitude = v;
        }));
    }
    rows.extend([
        switch(setup, "Flight ID", ["On", "Off"], |s| &mut s.traffic.idents),
        switch(setup, "Relative Vectors", ["On", "Off"], |s| {
            &mut s.traffic.relative_vectors
        }),
        shown(view),
    ]);
    rows
}

/// Takes the page out of the pages, and puts it back.
pub(super) fn shown(view: &View<'_>) -> Row {
    let setup = view.suite.settings.hazards;
    switch(setup, "Traffic Page", ["Show", "Hide"], |s| {
        &mut s.traffic.page
    })
}
