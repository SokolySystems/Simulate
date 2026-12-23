//! What is known of something on the map.

use sim_glass::{Align, ButtonLook, Rect, Theme, Ui, pt};

use super::super::View;
use super::super::act::{Act, PointFor, Told};
use super::super::forms;
use super::super::style::{bold, plain};
use super::super::symbols::{self, Ground};

const LINE: f32 = 26.0;
const BUTTON: f32 = 62.0;

pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect, told: &Told) {
    let inside = ui.window(window, told.kind, Some(Act::Nothing)).inset(10.0);
    let head = bold(17.0, Theme::WHITE).left();
    let mut y = inside.y + 14.0;
    ui.canvas
        .text_within(pt(inside.x, y), head, inside.w, &told.name);
    y += LINE * 1.5;
    for (name, value) in &told.facts {
        ui.canvas
            .text(pt(inside.x, y), bold(14.0, Theme::WHITE).left(), name);
        let at = pt(inside.x + inside.w * 0.32, y);
        ui.canvas
            .runs(at, Align::Left, &[(bold(14.0, Theme::WHITE), value)]);
        y += LINE;
    }
    let style = plain(14.0, Theme::WHITE);
    for line in forms::wrapped(ui, style, inside.w, &told.text) {
        ui.canvas.text(pt(inside.x, y), style.left(), &line);
        y += 21.0;
    }
    y += LINE * 0.6;
    for point in &told.points {
        let button = Rect::new(inside.x, y, inside.w * 0.48, BUTTON);
        let act = Act::All(vec![
            Act::CloseAll,
            Act::Take(PointFor::Look, Box::new(point.clone())),
        ]);
        ui.button(button, "", ButtonLook::default(), act);
        let at = pt(button.x + 22.0, button.centre().y);
        symbols::known(ui.canvas, view.db, (at, 11.0), point, Ground::Coloured);
        let name = pt(button.x + 44.0, button.centre().y);
        ui.canvas
            .text(name, bold(16.0, Theme::WHITE).left(), &point.ident);
        y += BUTTON + 16.0;
    }
}
