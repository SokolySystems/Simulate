//! The databases aboard, and what the crew acknowledges of them as power comes on.

use sim_glass::{Align, Canvas, Point, Rect, Rgba8, Theme, Ui, pt};

use sim3x_avionics::navdata::Edition;

use super::super::View;
use super::super::act::Act;
use super::super::forms;
use super::super::style::{bold, plain};

const WEATHER: &str = "CAUTION - ADVISORY ONLY\n\
    Datalink weather information is subject to service interruptions, may contain errors or \
    inaccuracies, and should not be relied upon exclusively. You are urged to check \
    alternate weather information sources prior to making safety related decisions.\n\
    \n\
    You acknowledge and agree that you shall be solely responsible for use of weather \
    information and all decisions taken with respect thereto.";
const TERRAIN: &str = "All map and terrain data provided is only to be used as a general \
    reference to your surrounding and as an aid to situational awareness.";
/// Height of a line of what is to be acknowledged.
const LINE: f32 = 16.0;

/// Draws the databases, and beneath them what the crew acknowledges.
pub(crate) fn draw(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let terrain = forms::wrapped(ui, bold(11.0, Theme::YELLOW), area.w - 24.0, TERRAIN);
    let weather = forms::wrapped(ui, plain(11.0, Theme::WHITE), area.w - 24.0, WEATHER);
    let tall = |lines: &[String]| lines.len() as f32 * LINE + 12.0;
    let (rest, foot) = area.split_bottom(tall(&terrain));
    let (rows, middle) = rest.split_bottom(tall(&weather));
    editions(ui, view, rows);
    for (place, lines, colour) in [
        (middle, weather, Theme::WHITE),
        (foot, terrain, Theme::YELLOW),
    ] {
        let ends = [pt(place.x, place.y), pt(place.right(), place.y)];
        ui.canvas.path(&ends, 1.5, Theme::EDGE);
        for (index, line) in lines.iter().enumerate() {
            let at = pt(
                place.centre().x,
                place.y + 6.0 + (index as f32 + 0.5) * LINE,
            );
            ui.canvas.text(at, bold(10.5, colour), line);
        }
    }
}

/// A row for each edition, all of it yellow once it is out of date.
fn editions(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let editions = view.db.editions();
    if editions.is_empty() {
        forms::nothing(ui, area, "No databases found");
        return;
    }
    let row = (area.h / editions.len() as f32).min(34.0);
    for (index, edition) in editions.iter().enumerate() {
        let y = area.y + (index as f32 + 0.5) * row;
        let expired = view
            .suite
            .sensed
            .utc_s
            .is_some_and(|utc| edition.expired(utc));
        let colour = if expired { Theme::YELLOW } else { Theme::WHITE };
        icon(ui.canvas, pt(area.x + 20.0, y), edition);
        let name = format!("{} {}", edition.coverage, edition.cycle);
        let style = bold(12.0, colour);
        ui.canvas
            .text_within(pt(area.x + 40.0, y), style.left(), area.w * 0.5, &name);
        let dated = match (edition.expires.as_str(), edition.effective.as_str()) {
            ("", "") => continue,
            ("", effective) => format!("Effective {effective}"),
            (expires, _) if expired => format!("Expired {expires}"),
            (expires, _) => format!("Expires {expires}"),
        };
        ui.canvas.runs(
            pt(area.right() - 8.0, y),
            Align::Right,
            &[(style.sized(11.0), &dated)],
        );
    }
}

/// The sign of what an edition holds.
fn icon(c: &mut Canvas<'_>, at: Point, edition: &Edition) {
    let place = |x: f32, y: f32| pt(at.x + x, at.y + y);
    if edition.coverage.contains("Obstacle") {
        let mast = [place(-6.0, 9.0), place(0.0, -9.0), place(6.0, 9.0)];
        c.path(&mast, 1.8, Theme::WHITE);
        c.line(place(-4.0, 3.0), place(4.0, 3.0), 1.5, Theme::WHITE);
        c.disc(place(0.0, -9.0), 2.5, Theme::RED);
    } else if edition.coverage.contains("Terrain") {
        let far = [place(-2.0, 8.0), place(4.0, -8.0), place(10.0, 8.0)];
        let near = [place(-10.0, 8.0), place(-4.0, -3.0), place(3.0, 8.0)];
        c.polygon(&far, Theme::YELLOW);
        c.polygon(&near, Theme::RED);
    } else {
        let diamond = [
            place(0.0, -10.0),
            place(10.0, 0.0),
            place(0.0, 10.0),
            place(-10.0, 0.0),
        ];
        c.polygon(&diamond, Rgba8::rgb(220, 60, 190));
        c.line(place(-4.0, 4.0), place(4.0, -4.0), 2.0, Theme::WHITE);
    }
}
