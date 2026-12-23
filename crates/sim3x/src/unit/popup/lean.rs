//! Lean assist beside any page: the exhaust temperatures and which cylinder peaked.

use sim_glass::{Rect, Theme, Ui, pt};

use sim3x_avionics::command::Command;
use sim3x_avionics::suite::engine::EngineCommand;

use super::super::View;
use super::super::act::Act;
use super::super::eis::PEAK;
use super::super::forms::Tile;
use super::super::page;
use super::super::style::{bold, plain};

/// Draws the window.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect) {
    let inside = ui.window(window, "Lean Assist", Some(Act::Nothing));
    let engine = &view.suite.engine;
    let on = engine.lean.is_some();
    let act = Act::Send(Command::Engine(EngineCommand::LeanAssist(!on)));
    let body = super::footer(ui, inside, vec![Tile::new("Lean Assist", act).lamp(on)]);
    page::cylinders(ui, view, Rect::new(body.x, body.y, body.w, 320.0));
    let Some(lean) = &engine.lean else {
        let foot = pt(body.centre().x, body.bottom() - 60.0);
        ui.canvas
            .text(foot, plain(13.0, Theme::LABEL), "Turn on, then lean slowly");
        return;
    };
    let peak = lean.first().map_or_else(
        || "No cylinder has peaked".to_owned(),
        |first| format!("Cylinder {} peaked first", first + 1),
    );
    let flow = engine
        .flow_at_peak_gph()
        .map_or_else(String::new, |gph| format!("Fuel flow at peak {gph:.1} GPH"));
    for (index, line) in (0_u8..).zip([peak, flow]) {
        let y = body.bottom() - 80.0 + f32::from(index) * 26.0;
        ui.canvas
            .text(pt(body.centre().x, y), bold(13.0, PEAK), &line);
    }
}
