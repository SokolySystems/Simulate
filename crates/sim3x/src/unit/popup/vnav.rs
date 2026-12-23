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
    let elevation = last.point.elevation_ft;
    let start = VnavProfile {
        waypoint: last.point.ident.clone(),
        rate_fpm: 500.0,
        altitude_ft: 1_000.0,
        above_waypoint: elevation.is_some(),
        before_nm: 5.0,
    };
    let on = suite.vnav.profile.is_some();
    let profile = suite.vnav.profile.clone().unwrap_or(start);
    let set = |profile| Act::Send(Command::Vnav(VnavCommand::Set(profile)));
    let waypoints = points
        .iter()
        .map(|p| {
            let changed = VnavProfile {
                waypoint: p.point.ident.clone(),
                // Only a waypoint of known elevation can be flown above.
                above_waypoint: profile.above_waypoint && p.point.elevation_ft.is_some(),
                ..profile.clone()
            };
            (p.point.ident.clone(), set_close(changed))
        })
        .collect();
    let chosen = points
        .iter()
        .position(|p| p.point.ident == profile.waypoint);
    let high = chosen.and_then(|at| points.get(at)?.point.elevation_ft);
    let after = profile.before_nm.is_sign_negative();
    let typed = |name, value: String, what| Row::typed(name, value, Entry::Number(what));
    let by = format!("{} NM", distance(profile.before_nm.abs()));
    let rate = format!("{:.0} FPM", profile.rate_fpm);
    let height = format!("{:.0} FT", profile.altitude_ft);
    let above = usize::from(profile.above_waypoint);
    let messages = VnavCommand::Messages(!suite.vnav.messages);
    let rows = [
        Row::switch("VNAV", on, set((!on).then(|| profile.clone()))),
        Row::choice("Waypoint", chosen.unwrap_or(0), waypoints),
        typed("Profile", rate, NumberFor::VnavRate),
        typed("Altitude", height, NumberFor::VnavAltitude),
        Row::choice("Reference", above, references(&profile, high.is_some())),
        typed("By", by, NumberFor::VnavBefore),
        Row::choice("Before / After", usize::from(after), sides(&profile)),
        Row::switch(
            "VNAV Messages",
            suite.vnav.messages,
            Act::Send(Command::Vnav(messages)),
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

fn set_close(profile: VnavProfile) -> Act {
    Act::SendClose(Command::Vnav(VnavCommand::Set(Some(profile))))
}

/// What the altitude is counted from: above the waypoint only when its elevation is `known`.
fn references(profile: &VnavProfile, known: bool) -> Vec<(String, Act)> {
    let reference = |name: &str, above_waypoint| {
        let changed = VnavProfile {
            above_waypoint,
            ..profile.clone()
        };
        (name.to_owned(), set_close(changed))
    };
    let mut references = vec![reference("MSL", false)];
    if known {
        references.push(reference("Above WPT", true));
    }
    references
}

/// The sides of the waypoint the altitude can be reached on.
fn sides(profile: &VnavProfile) -> Vec<(String, Act)> {
    let side = |name: &str, sign: f64| {
        let changed = VnavProfile {
            before_nm: profile.before_nm.copysign(sign),
            ..profile.clone()
        };
        (name.to_owned(), set_close(changed))
    };
    vec![side("Before", 1.0), side("After", -1.0)]
}

/// Where the descent starts and what it needs.
fn summary(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect, elevation_ft: Option<f64>) {
    let Some(path) = view.suite.vnav.path else {
        if let Some(elevation) = elevation_ft {
            let words = format!("Destination elevation {elevation:.0} FT");
            ui.canvas
                .text(area.centre(), bold(12.0, Theme::LABEL), &words);
        }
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
