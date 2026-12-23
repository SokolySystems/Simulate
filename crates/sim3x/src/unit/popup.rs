//! Windows over the page.

mod direct;
mod feature;
mod find;
mod hazards;
mod menus;
mod modes;
mod options;
mod plan;
mod procedures;
mod radios;
mod setup;
mod tools;
mod vnav;

pub(crate) use find::row as find_row;
pub(crate) use menus::procedures_airport;
pub(crate) use options::chooser;
pub(crate) use plan::limit;
pub(crate) use radios::{choose_radio, frequency, group};
pub(crate) use tools::{databases, mark_here};

use sim_glass::{ButtonLook, Rect, Theme, Ui, pt};

use super::View;
use super::act::{Act, Choices, ListId, Popup, Setup, Tool};
use super::forms::{self, GAP, Tile};
use super::painter::SCREEN;
use super::state::instruments_left;
use super::style::{bold, plain};
use super::{data_bar, eis};

/// Where windows stand: over the page when there is one, else over the flight
/// instruments.
pub(crate) fn area(view: &View<'_>) -> Rect {
    let top = data_bar::HEIGHT;
    let height = SCREEN.h - top - data_bar::STATUS_H;
    let half = (SCREEN.w - eis::WIDTH) / 2.0;
    let left = if view.state.split && !instruments_left(view.suite) {
        eis::WIDTH
    } else {
        eis::WIDTH + half
    };
    Rect::new(left, top, half, height)
}

/// Size of a window, pixels, no larger than its area.
fn size(popup: &Popup) -> [f32; 2] {
    match popup {
        Popup::Pad(pad) => super::pad::size(pad),
        Popup::Choices(choices) => {
            let rows = choices.options.len().min(10) as f32;
            [360.0, 56.0 + rows * forms::ROW]
        }
        Popup::Confirm { .. } => [380.0, 210.0],
        Popup::Timer => [300.0, 126.0],
        Popup::Hazard(about) => hazards::size(*about),
        Popup::Radio(which) => radios::size(which),
        Popup::PlanPoint(_) => [400.0, 520.0],
        Popup::ModeController => [420.0, 456.0],
        Popup::PfdOptions => [440.0, 560.0],
        Popup::Setup(Setup::Keyboard | Setup::Units | Setup::Position | Setup::Autopilot) => {
            [500.0, 330.0]
        }
        Popup::Tool(Tool::Databases) => [540.0, 440.0],
        _ => [548.0, 660.0],
    }
}

/// Draws `popup`.
pub(crate) fn draw(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, popup: &Popup) {
    let area = area(view);
    let [w, h] = size(popup);
    let window = Rect::centred(area.centre(), w.min(area.w - 8.0), h.min(area.h - 8.0));
    // Nothing beneath the window is reached past its edge.
    ui.hit(area, Act::Nothing);
    match popup {
        Popup::Pad(pad) => {
            super::pad::show(ui, view, pad, window);
            refusal(ui, view, window);
        }
        Popup::Choices(choices) => choose(ui, view, window, choices),
        Popup::Confirm { question, act } => confirm(ui, window, question, act),
        Popup::PfdOptions => options::pfd(ui, view, window),
        Popup::Timer => options::timer(ui, view, window),
        Popup::Messages => options::messages(ui, view, window),
        Popup::BarField(_) | Popup::InfoField(_) => options::fields(ui, view, window),
        Popup::MainMenu => menus::main(ui, view, window),
        Popup::PageMenu => menus::page(ui, view, window),
        Popup::SelectPage => menus::select_page(ui, view, window),
        Popup::SetupMenu => menus::setup(ui, window),
        Popup::ModeController => modes::draw(ui, view, window),
        Popup::Audio => radios::audio(ui, view, window),
        Popup::FindFrequency(id) => radios::find(ui, view, window, *id),
        Popup::Radio(which) => radios::draw(ui, view, window, which),
        Popup::Setup(page) => setup::draw(ui, view, window, *page),
        Popup::Tool(tool) => tools::draw(ui, view, window, *tool),
        Popup::Checklist(index) => tools::checklist(ui, view, window, *index),
        Popup::LeanAssist => tools::lean(ui, view, window),
        Popup::Hazard(about) => hazards::draw(ui, view, window, *about),
        Popup::Direct => direct::draw(ui, view, window),
        Popup::Vnav => vnav::draw(ui, view, window),
        Popup::PlanPoint(index) => plan::point(ui, view, window, *index),
        Popup::Procedures { airport, kind } => {
            procedures::list(ui, view, window, airport, *kind);
        }
        Popup::Procedure { airport, key } => procedures::one(ui, view, window, airport, key),
        Popup::Find(what) => find::draw(ui, view, window, *what),
        Popup::Feature(told) => feature::draw(ui, view, window, told),
    }
}

/// Why what was entered was not taken, at the foot of the window.
fn refusal(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect) {
    let Some(why) = view.state.refused else {
        return;
    };
    let plate = Rect::centred(
        pt(window.centre().x, window.y + 112.0),
        window.w - 40.0,
        24.0,
    );
    ui.canvas.fill(plate, Theme::YELLOW);
    ui.canvas
        .text_within(plate.centre(), bold(12.0, Theme::BLACK), plate.w, why);
}

fn choose(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect, choices: &Choices) {
    let inside = ui.window(window, &choices.title, Some(Act::Nothing));
    let place = (ListId::Popup, inside, forms::ROW);
    let count = choices.options.len();
    forms::list(ui, view.state, place, count, |ui, index, cell| {
        if let Some((name, act)) = choices.options.get(index) {
            let look = ButtonLook::default()
                .sized(13.0)
                .selected(choices.chosen == Some(index));
            ui.button(cell.inset(2.0), name, look, act.clone());
        }
    });
}

fn confirm(ui: &mut Ui<'_, '_, Act>, window: Rect, question: &str, act: &Act) {
    let inside = ui.window(window, "Confirm", Some(Act::Nothing));
    let (words, buttons) = inside.split_bottom(56.0);
    let lines = forms::wrapped(ui, plain(14.0, Theme::WHITE), words.w - 20.0, question);
    ui.lines(words, &lines.join("\n"), plain(14.0, Theme::WHITE));
    let yes = Act::All(vec![Act::Close, act.clone()]);
    let tiles = vec![Tile::new("Yes", yes), Tile::new("No", Act::Close)];
    forms::grid(ui, buttons, 2, 50.0, tiles);
}

/// The strip of buttons at the foot of a window, and what is left above it.
fn footer(ui: &mut Ui<'_, '_, Act>, inside: Rect, tiles: Vec<Tile>) -> Rect {
    if tiles.is_empty() {
        return inside;
    }
    let (body, strip) = inside.split_bottom(52.0);
    let count = tiles.len();
    let strip = Rect::new(strip.x, strip.y + 4.0, strip.w, strip.h - 4.0);
    forms::grid(ui, strip, count, strip.h, tiles);
    Rect::new(body.x, body.y, body.w, body.h - GAP)
}
