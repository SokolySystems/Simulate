//! The mode controller on the screen.

use sim_glass::{Rect, Theme, Ui, pt};

use sim3x_avionics::command::Command;
use sim3x_avionics::suite::afcs::{AfcsKey, Lateral, Vertical};

use super::super::View;
use super::super::act::Act;
use super::super::forms::{GAP, Tile};

/// Height of a button.
const TALL: f32 = 76.0;
/// Height of a row of buttons with the rule beneath it.
const ROW: f32 = 112.0;

/// Draws it.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect) {
    let title = "Automatic Flight Control System";
    let inside = ui.window(window, title, Some(Act::Nothing));
    let afcs = &view.suite.afcs;
    let lateral = |modes: &[Lateral]| {
        let armed = afcs.lateral_armed.is_some_and(|mode| modes.contains(&mode));
        afcs.director && (modes.contains(&afcs.lateral) || armed)
    };
    let vertical = |modes: &[Vertical]| {
        let armed = afcs.path_armed.is_some_and(|mode| modes.contains(&mode));
        afcs.director && (modes.contains(&afcs.vertical) || armed)
    };
    // A button that would do nothing is dim.
    let tile = |label: &str, key, lit| {
        Tile::new(label, Act::Send(Command::Afcs(key)))
            .lamp(lit)
            .enabled(view.suite.would_take(key))
    };
    let path = vertical(&[Vertical::Glidepath, Vertical::Glideslope]);
    let course = lateral(&[
        Lateral::Gps,
        Lateral::Vor,
        Lateral::Localizer,
        Lateral::BackCourse,
    ]);
    let mut system = vec![
        tile("AP", AfcsKey::Autopilot, afcs.engaged),
        tile("FD", AfcsKey::Director, afcs.director),
    ];
    if view.suite.aircraft.autopilot.yaw_damper {
        system.push(tile("YD", AfcsKey::YawDamper, afcs.yaw_damper));
    }
    system.push(tile("ESP", AfcsKey::Protection, afcs.protection.enabled));
    let level = lateral(&[Lateral::Level]);
    system.push(tile("LVL", AfcsKey::Level, level));
    let (up, down) = match afcs.vertical {
        Vertical::Altitude => ("Higher\nAlt", "Lower\nAlt"),
        Vertical::Airspeed => ("Slower", "Faster"),
        _ => ("Nose\nUp", "Nose\nDown"),
    };
    let wheel = |label: &str, clicks| {
        let key = AfcsKey::Wheel(clicks);
        let moves = afcs.director && view.suite.would_take(key);
        Tile::new(label, Act::Send(Command::Afcs(key))).enabled(moves)
    };
    let rows = [
        system,
        vec![
            tile("HDG", AfcsKey::Heading, lateral(&[Lateral::Heading])),
            tile("TRK", AfcsKey::Track, lateral(&[Lateral::Track])),
            tile("NAV", AfcsKey::Nav, course && !path),
            tile("APPR", AfcsKey::Approach, path),
        ],
        vec![
            tile("IAS", AfcsKey::Airspeed, vertical(&[Vertical::Airspeed])),
            tile("ALT", AfcsKey::Altitude, vertical(&[Vertical::Altitude])),
            tile(
                "VS",
                AfcsKey::VerticalSpeed,
                vertical(&[Vertical::VerticalSpeed]),
            ),
            tile("VNAV", AfcsKey::VerticalNav, vertical(&[Vertical::Profile])),
        ],
        vec![wheel(up, 1), wheel(down, -1)],
    ];
    lay_out(ui, inside, rows);
}

fn lay_out(ui: &mut Ui<'_, '_, Act>, inside: Rect, rows: [Vec<Tile>; 4]) {
    let mut y = inside.y + GAP;
    for (index, row) in rows.into_iter().enumerate() {
        // The last row stands under the first two buttons of the one above it.
        let columns = if index == 3 { 4 } else { row.len() } as f32;
        let wide = (inside.w - GAP * (columns + 1.0)) / columns;
        for (column, tile) in row.into_iter().enumerate() {
            let x = inside.x + GAP + column as f32 * (wide + GAP);
            tile.draw(ui, Rect::new(x, y, wide, TALL));
        }
        y += if index < 2 { ROW } else { TALL + 2.0 * GAP };
        if index < 2 {
            let rule = y - (ROW - TALL) / 2.0;
            let (from, to) = (pt(inside.x + 12.0, rule), pt(inside.right() - 12.0, rule));
            ui.canvas.line(from, to, 1.5, Theme::RULE);
        }
    }
}
