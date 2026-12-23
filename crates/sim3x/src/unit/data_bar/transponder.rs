//! The transponder on the bar.

use sim_glass::{Rect, Theme, Ui, pt};

use sim3x_avionics::Suite;
use sim3x_avionics::command::{Command, RadioCommand};
use sim3x_avionics::suite::radios::Operation;

use super::super::act::{Act, Entry};
use super::super::style::bold;
use super::halves;

/// Draws the box.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, suite: &Suite, area: Rect) {
    let transponder = &suite.radios.transponder;
    let sensed = &suite.sensed;
    let [code, ident] = halves(ui, area, area.w - 66.0);
    let y = area.y + 11.0;
    let named = if transponder.flight_id.is_empty() {
        ("NO ID", Theme::YELLOW)
    } else {
        (transponder.flight_id.as_str(), Theme::WHITE)
    };
    let (id, colour) = named;
    let at = pt(code.centre().x, y);
    ui.canvas
        .text_within(at, bold(10.5, colour), code.w - 36.0, id);
    if transponder.replied() {
        let at = pt(code.right() - 6.0, y);
        ui.canvas.text(at, bold(11.0, Theme::GREEN).right(), "R");
    }
    let operation = transponder.operation(sensed.on_ground);
    let silent = operation == Operation::Standby;
    let colour = if silent { Theme::WHITE } else { Theme::GREEN };
    let shown = format!("{:04o}", transponder.code);
    let line = area.y + 31.0;
    ui.canvas
        .text(pt(code.x + 38.0, line), bold(15.0, colour), &shown);
    let at = pt(code.right() - 28.0, line);
    ui.canvas.text(at, bold(12.0, colour), operation.label());
    let trouble = match sensed.units.transponder {
        Some(fault) => Some(fault.message()),
        None if transponder.can_broadcast(sensed) => None,
        None => Some("NO ADSB"),
    };
    if let Some(trouble) = trouble {
        let at = pt(code.centre().x, area.bottom() - 8.0);
        ui.canvas
            .text_within(at, bold(9.5, Theme::YELLOW), code.w - 8.0, trouble);
    }
    ui.hit(code, Act::Enter(Entry::Code));

    let letters = if silent {
        Theme::DISABLED
    } else {
        Theme::WHITE
    };
    let middle = ident.centre().x;
    ui.canvas
        .text(pt(middle, area.y + 22.0), bold(11.0, letters), "IDENT");
    let lamp = Rect::centred(pt(middle, area.y + 40.0), 40.0, 5.0);
    let identing = transponder.ident_s > 0.0 && !silent;
    let lit = if identing { Theme::GREEN } else { Theme::RULE };
    ui.canvas.fill(lamp, lit);
    if !silent {
        ui.hit(ident, Act::Send(Command::Radio(RadioCommand::Ident)));
    }
}
