//! The mode controller on the screen.

use sim_glass::{Rect, Theme, Ui, pt};

use sim3x_avionics::command::Command;
use sim3x_avionics::suite::afcs::{AfcsKey, Lateral, Vertical};

use super::super::View;
use super::super::act::Act;
use super::super::forms::{self, Tile};
use super::super::style::{bold, plain};

/// Draws it.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect) {
    let inside = ui.window(window, "Autopilot", Some(Act::Nothing));
    let afcs = &view.suite.afcs;
    let flying = afcs.director;
    let lateral = |mode| flying && (afcs.lateral == mode || afcs.lateral_armed == Some(mode));
    let vertical = |mode| {
        let armed = afcs.path_armed == Some(mode) || afcs.altitude_armed == Some(mode);
        flying && (afcs.vertical == mode || armed)
    };
    let tile = |label: &str, key, lit| Tile::new(label, Act::Send(Command::Afcs(key))).lamp(lit);
    let paths = [Vertical::Glidepath, Vertical::Glideslope];
    let coupled = paths.into_iter().any(vertical);
    let sources = [
        Lateral::Gps,
        Lateral::Vor,
        Lateral::Localizer,
        Lateral::BackCourse,
    ];
    let nav = !coupled && sources.into_iter().any(lateral);
    let ready = view.suite.sensed.servos.available;
    let tiles = vec![
        tile("HDG", AfcsKey::Heading, lateral(Lateral::Heading)),
        tile("AP", AfcsKey::Autopilot, afcs.engaged).enabled(ready),
        tile("ALT", AfcsKey::Altitude, vertical(Vertical::Altitude)),
        tile("TRK", AfcsKey::Track, lateral(Lateral::Track)),
        tile("LVL", AfcsKey::Level, lateral(Lateral::Level)),
        tile("IAS", AfcsKey::Airspeed, vertical(Vertical::Airspeed)),
        tile("NAV", AfcsKey::Nav, nav),
        tile("FD", AfcsKey::Director, flying),
        tile(
            "VS",
            AfcsKey::VerticalSpeed,
            vertical(Vertical::VerticalSpeed),
        ),
        tile("APR", AfcsKey::Approach, coupled),
        tile("TO/GA", AfcsKey::TakeoffGoAround, false),
        tile("VNAV", AfcsKey::VerticalNav, vertical(Vertical::Profile)),
        tile("Nose\nUp", AfcsKey::Wheel(1), false),
        tile("ESP", AfcsKey::Protection, afcs.protection.enabled),
        tile("Nose\nDown", AfcsKey::Wheel(-1), false),
    ];
    forms::grid(ui, inside, 3, 74.0, tiles);
    let foot = pt(inside.centre().x, inside.bottom() - 30.0);
    let words = if !ready {
        "Autopilot servos not available"
    } else if afcs.engaged {
        "Autopilot engaged"
    } else if flying {
        "Flight director only: pilot flies the bars"
    } else {
        "Flight director off"
    };
    ui.canvas.text(foot, plain(12.0, Theme::LABEL), words);
    if let Some(limit) = afcs.limit {
        let words = match limit {
            sim3x_avionics::suite::afcs::SpeedLimit::Minimum => "MIN SPEED",
            sim3x_avionics::suite::afcs::SpeedLimit::Maximum => "MAX SPEED",
        };
        ui.canvas
            .text(pt(foot.x, foot.y + 20.0), bold(12.0, Theme::YELLOW), words);
    }
}
