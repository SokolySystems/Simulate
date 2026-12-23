//! The menus.

use sim_glass::{Rect, Ui};

use sim3x_avionics::command::TunerId;
use sim3x_avionics::navdata::ProcedureKind;

use super::super::View;
use super::super::act::{Act, Entry, HazardWindow, ListId, Page, Popup, Setup, Tool};
use super::super::forms::{self, Tile};
use super::super::page;
use super::super::state::{main_pages, nearest_pages, page_names};

/// The airport whose procedures are offered first: the destination, else the nearest.
pub(crate) fn procedures_airport(view: &View<'_>) -> Option<String> {
    let points = &view.suite.fms.plan.points;
    let airport = points
        .iter()
        .rev()
        .find(|p| p.point.kind == sim3x_avionics::navdata::PointKind::Airport)
        .map(|p| p.point.ident.clone());
    let nearest = view.suite.nearest_airport.as_ref();
    airport.or_else(|| nearest.map(|point| point.ident.clone()))
}

/// The main menu.
pub(super) fn main(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect) {
    let inside = ui.window(window, "Main Menu", Some(Act::Nothing));
    let open = |label: &str, popup: Popup| Tile::new(label, Act::Instead(popup));
    let tune = |label: &str, id| Tile::new(label, Act::Enter(Entry::Frequency(id)));
    let airport = procedures_airport(view);
    let procedures = Popup::Procedures {
        airport: airport.clone().unwrap_or_default(),
        kind: ProcedureKind::Approach,
    };
    let tiles = vec![
        tune("COM 1\nRadio", TunerId::Com(0)),
        tune("COM 2\nRadio", TunerId::Com(1)),
        tune("NAV 1\nRadio", TunerId::Nav(0)),
        tune("NAV 2\nRadio", TunerId::Nav(1)),
        open("Audio\nPanel", Popup::Audio),
        Tile::new("XPDR", Act::Enter(Entry::Code)),
        open("Flight\nControls", Popup::ModeController),
        open("PFD", Popup::PfdOptions),
        open("Direct-To", Popup::Direct),
        open("Procedures", procedures).enabled(airport.is_some()),
        open("VNAV", Popup::Vnav),
        open("Flight Plan\nList", Popup::Tool(Tool::StoredPlans)),
        open("User\nWaypoints", Popup::Tool(Tool::UserPoints)),
        open("User\nTimer", Popup::Timer),
        open("Track\nLog", Popup::Tool(Tool::TrackLog)),
        open("Flight\nLog", Popup::Tool(Tool::FlightLog)),
        open("Weight &\nBalance", Popup::Tool(Tool::WeightBalance)),
        Tile::new("Checklists", Act::Show(Page::Checklists)),
        open("Messages", Popup::Messages),
        open("Databases", Popup::Tool(Tool::Databases)),
        open("Data\nLink", Popup::Hazard(HazardWindow::DataLink)),
        open("Setup", Popup::SetupMenu),
    ];
    forms::grid(ui, inside, 4, 92.0, tiles);
}

/// The page's own menu.
pub(super) fn page(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect) {
    let [name, _] = page_names(view.state.page);
    let inside = ui.window(window, &format!("{name} Options"), Some(Act::Nothing));
    let rows = page::menu(view);
    if rows.is_empty() {
        forms::nothing(ui, inside, "No Options");
        return;
    }
    forms::form(ui, view.state, ListId::Popup, inside, &rows);
}

/// Every page of the present group.
pub(super) fn select_page(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect) {
    let nearest = matches!(view.state.page, Page::Nearest(_));
    let title = if nearest {
        "Select Nearest Page"
    } else {
        "Select Page"
    };
    let inside = ui.window(window, title, Some(Act::Nothing));
    let pages = if nearest {
        nearest_pages(view.suite)
    } else {
        main_pages(view.suite)
    };
    let tiles = pages
        .into_iter()
        .map(|page| {
            let [name, _] = page_names(page);
            Tile::new(name, Act::Show(page)).selected(page == view.state.page)
        })
        .collect();
    forms::grid(ui, inside, 3, 84.0, tiles);
}

/// The pages of the setup.
pub(super) fn setup(ui: &mut Ui<'_, '_, Act>, window: Rect) {
    let inside = ui.window(window, "Setup", Some(Act::Nothing));
    let tiles = [
        ("Data Bar", Setup::DataBar),
        ("Display", Setup::Display),
        ("Sound", Setup::Sound),
        ("Units", Setup::Units),
        ("Time", Setup::Time),
        ("Map", Setup::Map),
        ("Position", Setup::Position),
        ("Alarms", Setup::Alarms),
        ("Airspace", Setup::Airspace),
        ("PFD", Setup::Pfd),
        ("XPDR", Setup::Transponder),
        ("Autopilot", Setup::Autopilot),
        ("Flight\nDirector", Setup::Director),
        ("Navigation", Setup::Navigation),
        ("Keyboard", Setup::Keyboard),
    ]
    .map(|(name, page)| Tile::new(name, Act::Open(Popup::Setup(page))));
    forms::grid(ui, inside, 3, 84.0, tiles.to_vec());
}
