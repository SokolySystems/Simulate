//! The two windows beside the compass when the flight instruments fill the screen.

mod lists;

use sim_glass::{GlassError, LayerId, Rect, Theme, Ui};

use sim3x_avionics::command::{Command, Select};
use sim3x_avionics::suite::settings::Inset;

use super::View;
use super::act::{Act, ListId, Page};
use super::detail::Shows;
use super::page::{self, Framing};
use super::painter::Painter;
use super::pfd;
use super::state::RANGES_NM;
use super::style::bold;

/// Height of a window's title.
const TITLE_H: f32 = 22.0;
/// Names of the maps the host draws in the windows.
const MAPS: [&str; 2] = ["inset-0", "inset-1"];

/// Draws both windows.
pub(crate) fn draw(
    p: &mut Painter<'_>,
    view: &View<'_>,
    at: &pfd::Layout,
) -> Result<(), GlassError> {
    let kinds = view.suite.settings.pfd.insets;
    for (index, (kind, rect)) in kinds.into_iter().zip(at.insets()).enumerate() {
        match kind {
            Inset::Off => {}
            Inset::Map => map(p, view, index, rect)?,
            _ => p.scene(|ui| plain(ui, view, (index, kind), rect))?,
        }
    }
    Ok(())
}

/// The window's frame and title. Pressing it opens the page it is a small copy of.
fn frame(ui: &mut Ui<'_, '_, Act>, rect: Rect, title: &str, opens: Act) -> Rect {
    let (head, inside) = rect.split_top(TITLE_H);
    ui.canvas.layer(LayerId::Guidance);
    ui.canvas.fill(head, Theme::WINDOW);
    ui.canvas
        .text(head.centre(), bold(11.0, Theme::WHITE), title);
    ui.canvas.frame(rect, 1.5, Theme::EDGE);
    ui.hit(rect, opens);
    inside.inset(1.5)
}

fn range(view: &View<'_>, index: usize) -> f64 {
    let at = view.state.inset_range.get(index).copied().unwrap_or(11);
    RANGES_NM.get(at).copied().unwrap_or(8.0)
}

fn zoom(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, index: usize, inside: Rect) {
    if !view.suite.settings.display.zoom_buttons {
        return;
    }
    let acts = [Act::ZoomInset(index, 1), Act::ZoomInset(index, -1)];
    page::zoom_buttons(ui, inside, acts);
}

fn map(p: &mut Painter<'_>, view: &View<'_>, index: usize, rect: Rect) -> Result<(), GlassError> {
    let (_, inside) = rect.split_top(TITLE_H);
    let inside = inside.inset(1.5);
    let range_nm = range(view, index);
    let framing = Framing {
        rect: inside,
        range_nm,
        ahead: true,
    };
    let look = super::state::MapLook::default();
    let projection = page::frame(view.suite, &look, framing);
    // The instruments beneath are not to show through where the host has no map.
    p.scene(|ui| ui.canvas.fill(inside, Theme::BLACK))?;
    if let Some(projection) = &projection {
        let name = MAPS.get(index).copied().unwrap_or("inset-0");
        p.map(page::ground(view, name, *projection));
    }
    p.scene(|ui| {
        let inside = frame(ui, rect, "Map", Act::Show(Page::Map));
        let Some(projection) = &projection else {
            ui.lines(inside, "No Position", bold(12.0, Theme::YELLOW));
            return;
        };
        ui.clip(inside, |ui| {
            let c = &mut *ui.canvas;
            page::small_map(c, view, projection);
        });
        page::scale(ui, projection, Shows::on(view, projection).ground());
        zoom(ui, view, index, inside);
    })
}

fn plain(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, (index, kind): (usize, Inset), rect: Rect) {
    let suite = view.suite;
    let (title, opens) = match kind {
        Inset::Traffic => ("Traffic", Act::Show(Page::Traffic)),
        Inset::FlightPlan => ("Flight Plan", Act::Show(Page::Plan)),
        Inset::GMeter => ("G Meter", Act::Send(Command::Select(Select::ResetG))),
        _ => (
            "Nearest Airports",
            Act::Show(Page::Nearest(super::act::Nearest::Airport)),
        ),
    };
    let inside = frame(ui, rect, title, opens);
    ui.canvas.fill(inside, Theme::BLACK);
    let radius = inside.h.min(inside.w) / 2.0 - 10.0;
    match kind {
        Inset::Traffic => {
            let range_nm = range(view, index).clamp(2.0, 40.0);
            ui.clip(inside, |ui| {
                let scope = page::Scope {
                    centre: inside.centre(),
                    radius,
                    rings_nm: &[range_nm / 2.0, range_nm],
                    size: 8.0,
                    idents: false,
                    relative: suite.settings.hazards.traffic.relative_vectors,
                    chosen: None,
                };
                scope.draw(ui.canvas, suite);
            });
            zoom(ui, view, index, inside);
        }
        Inset::FlightPlan => lists::plan(ui, view, ListId::Inset(index), inside),
        Inset::GMeter => pfd::draw_g(ui, suite, inside.centre(), radius),
        _ => lists::airports(ui, view, ListId::Inset(index), inside),
    }
}
