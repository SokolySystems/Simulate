//! Setting up a descent.

use sim_glass::{Rect, Theme, Ui, pt};

use sim3x_avionics::command::{Command, VnavCommand};
use sim3x_avionics::suite::vnav::VnavProfile;

use super::super::View;
use super::super::act::{Act, Entry, ListId, NumberFor};
use super::super::fields::enroute;
use super::super::forms::{self, Row};
use super::super::style::{bold, distance};

/// Draws the window.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect) {
    let inside = ui.window(window, "Vertical Navigation", Some(Act::Nothing));
    let suite = view.suite;
    let points = &suite.fms.plan.points;
    let Some(last) = points.last() else {
        forms::nothing(ui, inside, "No active flight plan");
        return;
    };
    let elevation = last.point.elevation_ft.unwrap_or(0.0);
    let start = VnavProfile {
        waypoint: last.point.ident.clone(),
        rate_fpm: 500.0,
        altitude_ft: 1_000.0,
        above_waypoint: true,
        before_nm: 5.0,
    };
    let on = suite.vnav.profile.is_some();
    let profile = suite.vnav.profile.clone().unwrap_or(start);
    let set = |profile| Act::Send(Command::Vnav(VnavCommand::Set(profile)));
    let set_close = |profile| Act::SendClose(Command::Vnav(VnavCommand::Set(Some(profile))));
    let waypoints = points
        .iter()
        .map(|p| {
            let changed = VnavProfile {
                waypoint: p.point.ident.clone(),
                ..profile.clone()
            };
            (p.point.ident.clone(), set_close(changed))
        })
        .collect();
    let chosen = points
        .iter()
        .position(|p| p.point.ident == profile.waypoint);
    let reference = ["Above Waypoint", "MSL"]
        .into_iter()
        .zip([true, false])
        .map(|(name, above_waypoint)| {
            let changed = VnavProfile {
                above_waypoint,
                ..profile.clone()
            };
            (name.to_owned(), set_close(changed))
        })
        .collect();
    let typed = |name, value: String, what| Row::typed(name, value, Entry::Number(what));
    let rows = [
        Row::switch("VNAV", on, set((!on).then(|| profile.clone()))),
        Row::choice("Waypoint", chosen.unwrap_or(0), waypoints),
        typed(
            "Target Altitude",
            format!("{:.0} FT", profile.altitude_ft),
            NumberFor::VnavAltitude,
        ),
        Row::choice("Reference", usize::from(!profile.above_waypoint), reference),
        typed(
            "Distance Before",
            format!("{} NM", distance(profile.before_nm)),
            NumberFor::VnavBefore,
        ),
        typed(
            "Descent Rate",
            format!("{:.0} FPM", profile.rate_fpm),
            NumberFor::VnavRate,
        ),
        Row::switch(
            "Messages",
            suite.vnav.messages,
            Act::Send(Command::Vnav(VnavCommand::Messages(!suite.vnav.messages))),
        ),
        Row::Button(
            "Capture Descent Path".to_owned(),
            Act::Send(Command::Vnav(VnavCommand::Capture)),
        ),
    ];
    let (form, foot) = inside.split_bottom(120.0);
    forms::form(ui, view.state, ListId::Popup, form, &rows);
    summary(ui, view, foot, elevation);
}

/// Where the descent starts and what it needs.
fn summary(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect, elevation_ft: f64) {
    let Some(path) = view.suite.vnav.path else {
        let words = format!("Destination elevation {elevation_ft:.0} FT");
        ui.canvas
            .text(area.centre(), bold(12.0, Theme::LABEL), &words);
        return;
    };
    let begins = path.to_descent_s.filter(|s| *s > 0.0);
    let begins = begins.map_or_else(
        || "Descent under way".to_owned(),
        |s| format!("Descent begins in {}", enroute(s)),
    );
    let lines = [
        format!("Target {:.0} FT MSL", path.target_ft),
        begins,
        format!("Required {:.0} FPM", path.required_fpm),
    ];
    for (index, line) in (0_u8..).zip(lines) {
        let at = pt(area.centre().x, area.y + 28.0 + f32::from(index) * 28.0);
        ui.canvas.text(at, bold(13.0, Theme::MAGENTA), &line);
    }
}
