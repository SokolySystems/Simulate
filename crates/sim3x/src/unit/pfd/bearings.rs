//! The windows of the two bearing pointers, in the lower corners of the compass.

use sim_glass::{GroupId, Point, Rect, Theme, Ui, pt};

use sim3x_avionics::suite::nav::{Bearing, BearingSource};

use super::super::act::Act;
use super::super::style::{PLATE, distance, flight};
use super::Scene;

/// The first window names the pointer's source, the second how far its point is.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>) {
    let nav = &scene.suite.nav;
    let centre = scene.at.compass;
    let bottom = scene.at.area.bottom() - 25.0;
    let [first, second] = nav.bearing_sources;
    let [to_first, to_second] = &nav.bearings;
    if let Some(name) = source_name(first) {
        let plate = Rect::new(centre.x - 262.0, bottom, 180.0, 24.0);
        let (y, middle) = (plate.centre().y, plate.centre().x + 6.0);
        ui.canvas.rounded(plate, 5.0, Some(PLATE), None);
        let style = flight(9.5, Theme::WHITE).left();
        ui.canvas.text(pt(plate.x + 6.0, y), style, &name);
        ident(ui, pt(middle, y), to_first);
        icon(ui, pt(plate.right() - 20.0, y), false);
    }
    if source_name(second).is_some() {
        let plate = Rect::new(centre.x + 82.0, bottom, 180.0, 24.0);
        let (y, middle) = (plate.centre().y, plate.centre().x - 6.0);
        ui.canvas.rounded(plate, 5.0, Some(PLATE), None);
        icon(ui, pt(plate.x + 20.0, y), true);
        ident(ui, pt(middle, y), to_second);
        let far = to_second.distance_nm;
        let far = far.map_or_else(|| "_._".to_owned(), |nm| format!("{}NM", distance(nm)));
        let style = flight(9.5, Theme::WHITE).right();
        let style = style.of(GroupId::BearingPointers);
        ui.canvas.text(pt(plate.right() - 6.0, y), style, &far);
    }
}

fn source_name(source: BearingSource) -> Option<String> {
    match source {
        BearingSource::Off => None,
        BearingSource::Vloc(n) => Some(format!("NAV{}", n + 1)),
        BearingSource::Gps => Some("GPS".to_owned()),
        BearingSource::NearestAirport => Some("NRST".to_owned()),
        BearingSource::BestAirport => Some("BEST".to_owned()),
    }
}

/// What the pointer points at.
fn ident(ui: &mut Ui<'_, '_, Act>, at: Point, to: &Bearing) {
    let words = if to.ident.is_empty() {
        "NO DATA"
    } else {
        to.ident.as_str()
    };
    ui.canvas.text(at, flight(10.5, Theme::CYAN), words);
}

/// The pointer's own shape, to tell the two apart: a single arrow, or a hollow one.
fn icon(ui: &mut Ui<'_, '_, Act>, at: Point, double: bool) {
    let c = &mut *ui.canvas;
    let x = |dx: f32| at.x + dx;
    if double {
        let outline = [
            pt(x(-12.0), at.y - 2.5),
            pt(x(3.0), at.y - 2.5),
            pt(x(3.0), at.y - 7.0),
            pt(x(12.0), at.y),
            pt(x(3.0), at.y + 7.0),
            pt(x(3.0), at.y + 2.5),
            pt(x(-12.0), at.y + 2.5),
        ];
        c.outline(&outline, 1.6, Theme::CYAN);
        return;
    }
    c.line(pt(x(12.0), at.y), pt(x(-12.0), at.y), 1.6, Theme::CYAN);
    let head = [
        pt(x(-5.0), at.y - 6.0),
        pt(x(-12.0), at.y),
        pt(x(-5.0), at.y + 6.0),
    ];
    c.path(&head, 1.6, Theme::CYAN);
}
