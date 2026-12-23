//! Weight and balance: the graph of the envelope, and what each station carries.

use sim_glass::{Align, ButtonLook, Point, Rect, Rgba8, Theme, Ui, pt};

use sim3x_avionics::Suite;
use sim3x_avionics::aircraft::StationKind;
use sim3x_avionics::command::{Command, Setting};
use sim3x_avionics::suite::load::{Balance, LoadCommand};

use super::super::super::View;
use super::super::super::act::{Act, Entry, ListId, NumberFor, Popup};
use super::super::super::forms::{self, Row};
use super::super::super::style::{LB_PER_KG, bold, plain};

/// Height of a line about a station.
const LINE: f32 = 20.0;
/// The most lines of the grid up the graph.
const GRID: f64 = 9.0;
/// Room between two figures along the graph.
const FIGURES_APART: f32 = 12.0;
/// A window this wide has the stations beside the graph.
const WIDE: f32 = 800.0;
/// The envelope's ground.
const INSIDE: Rgba8 = Rgba8::rgb(52, 82, 40);

/// The weights as the pilot has set them up.
#[derive(Clone, Copy)]
struct Scale {
    per_lb: f64,
    unit: &'static str,
}

impl Scale {
    fn new(suite: &Suite) -> Self {
        if suite.settings.units.kilograms {
            Self {
                per_lb: 1.0 / LB_PER_KG,
                unit: "kg",
            }
        } else {
            Self {
                per_lb: 1.0,
                unit: "lbs",
            }
        }
    }

    fn weight(self, lb: f64) -> String {
        format!("{:.1} {}", lb * self.per_lb, self.unit)
    }

    /// A moment, in the unit of weight times inches.
    fn moment(self, lb_in: f64) -> String {
        format!("{:+.0}", lb_in * self.per_lb)
    }
}

/// Draws the graph over the stations, or beside them where there is room.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let (upper, lower) = if area.w > WIDE {
        area.split_left(area.w * 0.5)
    } else {
        area.split_top(area.h * 0.46)
    };
    let suite = view.suite;
    let fuel_gal = suite.engine.fuel_remaining_gal;
    let balance = suite.load.balance(&suite.aircraft, fuel_gal);
    graph(ui, suite, upper.inset(3.0), balance);
    let (head, list) = lower.split_top(28.0);
    title(ui, head, "Station");
    stations(ui, view, list, fuel_gal);
}

fn title(ui: &mut Ui<'_, '_, Act>, area: Rect, words: &str) {
    ui.canvas.shade(area, Theme::PANEL, Theme::BLACK);
    ui.canvas
        .text(area.centre(), bold(13.0, Theme::WHITE), words);
}

/// The empty aircraft, then every station with its arm, its limit and what it carries.
fn stations(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect, fuel_gal: f64) {
    let suite = view.suite;
    let layout = &suite.aircraft.mass;
    let scale = Scale::new(suite);
    let by_moment = suite.load.by_moment;
    let told = if by_moment { 4_u8 } else { 3 };
    let tall = LINE * f32::from(told) + 8.0;
    let place = (ListId::Popup, area, tall);
    let count = layout.stations.len() + 1;
    forms::list(ui, view.state, place, count, |ui, line, cell| {
        let cell = cell.inset(2.0);
        ui.canvas.frame(cell, 1.0, Theme::RULE);
        let Some(index) = line.checked_sub(1) else {
            let mut empty = vec![
                "Aircraft Empty".to_owned(),
                format!("Arm {:.2}", layout.empty_arm_in),
            ];
            if by_moment {
                let moment = layout.empty_lb * layout.empty_arm_in;
                empty.push(format!("Moment {}", scale.moment(moment)));
            }
            empty.push(format!("Weight {}", scale.weight(layout.empty_lb)));
            lines(ui, cell, Theme::WHITE, &empty);
            return;
        };
        let Some(station) = layout.stations.get(index) else {
            return;
        };
        let lb = suite.load.weight_at(index, &suite.aircraft, fuel_gal);
        let per_gal = suite.aircraft.fuel_lb_per_gal;
        let is_fuel = station.kind == StationKind::Fuel;
        let (most, held, number) = if is_fuel {
            let gallons = |lb: f64| format!("{:.1} gal", lb / per_gal);
            (gallons(station.max_lb), gallons(lb), NumberFor::LoadedFuel)
        } else {
            let number = NumberFor::Station(index);
            (scale.weight(station.max_lb), scale.weight(lb), number)
        };
        let ink = if station.holds(lb) {
            Theme::WHITE
        } else {
            Theme::YELLOW
        };
        let mut told = vec![station.name.clone(), format!("Arm {:.2}", station.arm_in)];
        if by_moment {
            told.push(format!("Moment {}", scale.moment(lb * station.arm_in)));
        }
        told.push(format!("Max {most}"));
        lines(ui, cell, ink, &told);
        let button = Rect::centred(pt(cell.right() - 79.0, cell.centre().y), 142.0, 52.0);
        let look = ButtonLook::default().sized(14.0).coloured(ink);
        ui.button(button, &held, look, Act::Enter(Entry::Number(number)));
    });
}

fn lines(ui: &mut Ui<'_, '_, Act>, cell: Rect, ink: Rgba8, told: &[String]) {
    let apart = cell.h / (told.len() as f32 + 0.4);
    for (row, text) in told.iter().enumerate() {
        let at = pt(cell.x + 10.0, cell.y + apart * (row as f32 + 0.7));
        let style = bold(if row == 0 { 13.0 } else { 11.5 }, ink).left();
        ui.canvas.text_within(at, style, cell.w - 180.0, text);
    }
}

/// An axis of the graph: what it spans, and how far apart the lines of its grid are.
#[derive(Clone, Copy)]
struct Axis {
    low: f64,
    high: f64,
    step: f64,
}

impl Axis {
    /// An axis that holds all of `values`, with at most `lines` of the grid between them.
    fn over(values: impl Iterator<Item = f64>, lines: f64) -> Self {
        let [low, high] = values.fold([f64::INFINITY, f64::NEG_INFINITY], |[low, high], v| {
            [low.min(v), high.max(v)]
        });
        let span = (high - low).max(1e-3);
        let ten = 10_f64.powf((span / lines).log10().floor());
        let steps = [1.0, 2.0, 5.0, 10.0].map(|part| part * ten);
        let step = steps.into_iter().find(|step| span / step <= lines);
        let step = step.unwrap_or(ten * 10.0);
        Self {
            low: (low / step).floor() * step,
            high: (high / step).ceil() * step,
            step,
        }
    }

    fn marks(self) -> impl Iterator<Item = f64> {
        let count = ((self.high - self.low) / self.step).round() as u32;
        (0..=count).map(move |index| self.low + f64::from(index) * self.step)
    }

    fn share(self, value: f64) -> f32 {
        ((value - self.low) / (self.high - self.low)) as f32
    }
}

/// The envelope with the balance in it.
fn graph(ui: &mut Ui<'_, '_, Act>, suite: &Suite, area: Rect, balance: Balance) {
    let scale = Scale::new(suite);
    let layout = &suite.aircraft.mass;
    let by_moment = suite.load.by_moment;
    let across = |balance: Balance| {
        if by_moment {
            balance.moment() * scale.per_lb
        } else {
            balance.arm_in
        }
    };
    let corner = |[arm_in, weight_lb]: [f64; 2]| {
        let corner = Balance { weight_lb, arm_in };
        [across(corner), weight_lb * scale.per_lb]
    };
    let corners: Vec<[f64; 2]> = layout.envelope.iter().copied().map(corner).collect();
    let here = [across(balance), balance.weight_lb * scale.per_lb];
    let allowed = layout.allows(balance);
    let (head, rest) = area.split_top(24.0);
    let name = if by_moment {
        "Loading - Weight vs Moment"
    } else {
        "Loading - Weight vs CG"
    };
    title(ui, head, name);
    let (words, plot) = rest.split_top(44.0);
    let second = if by_moment {
        ("Moment", scale.moment(balance.moment()))
    } else {
        ("CG", format!("{:+.1}", balance.arm_in))
    };
    let totals = [("Weight", scale.weight(balance.weight_lb)), second];
    for (row, (name, value)) in (0_u8..).zip(totals) {
        let y = words.y + 13.0 + f32::from(row) * 19.0;
        let style = bold(13.0, Theme::WHITE).left();
        ui.canvas.text(pt(words.x + 8.0, y), style, name);
        ui.canvas.text(pt(words.x + 86.0, y), style, &value);
    }
    if !allowed {
        let at = pt(words.right() - 10.0, words.y + 13.0);
        ui.canvas
            .text(at, bold(14.0, Theme::RED).right(), "Out Of Range");
    }
    let plot = Rect::new(plot.x + 52.0, plot.y + 6.0, plot.w - 80.0, plot.h - 30.0);
    let most = corners.iter().map(|[x, _]| *x).fold(0.0, f64::max);
    let figure = ui
        .canvas
        .width(plain(11.0, Theme::WHITE), &format!("{most:.0}"));
    let fits = f64::from(plot.w / (figure + FIGURES_APART)).floor();
    let xs = Axis::over(corners.iter().map(|[x, _]| *x), fits.clamp(2.0, GRID));
    let ys = Axis::over(corners.iter().map(|[_, y]| *y), GRID);
    let place = |[x, y]: [f64; 2]| {
        pt(
            plot.x + plot.w * xs.share(x).clamp(0.0, 1.0),
            plot.bottom() - plot.h * ys.share(y).clamp(0.0, 1.0),
        )
    };
    let outline: Vec<Point> = corners.iter().copied().map(place).collect();
    ui.canvas.polygon(&outline, INSIDE);
    grid(ui, plot, [xs, ys]);
    ui.canvas.outline(&outline, 1.5, Theme::WHITE);
    let ink = if allowed { Theme::CYAN } else { Theme::RED };
    let at = place(here);
    ui.canvas.disc(at, 6.5, Theme::BLACK);
    ui.canvas.disc(at, 5.0, ink);
}

fn grid(ui: &mut Ui<'_, '_, Act>, plot: Rect, [xs, ys]: [Axis; 2]) {
    let style = plain(11.0, Theme::WHITE);
    let written = |step: f64, value: f64| {
        let figures = usize::from(step < 1.0);
        format!("{value:.figures$}")
    };
    for value in xs.marks() {
        let x = plot.x + plot.w * xs.share(value);
        let ends = [pt(x, plot.y), pt(x, plot.bottom())];
        ui.canvas.line(ends[0], ends[1], 1.0, Theme::RULE);
        let at = pt(x, plot.bottom() + 12.0);
        ui.canvas.text(at, style, &written(xs.step, value));
    }
    for value in ys.marks() {
        let y = plot.bottom() - plot.h * ys.share(value);
        let (left, right) = (pt(plot.x, y), pt(plot.right(), y));
        ui.canvas.line(left, right, 1.0, Theme::RULE);
        let value = written(ys.step, value);
        let at = pt(plot.x - 6.0, y);
        ui.canvas.runs(at, Align::Right, &[(style, &value)]);
    }
}

/// The menu.
pub(super) fn menu(view: &View<'_>) -> Vec<Row> {
    let suite = view.suite;
    let empty = Act::Send(Command::Load(LoadCommand::Empty));
    let sure = Popup::asking("Empty the aircraft?", empty);
    let mut units = suite.settings.units;
    units.kilograms = !units.kilograms;
    let weights = if units.kilograms {
        "Show Kilograms"
    } else {
        "Show Pounds"
    };
    let by_moment = !suite.load.by_moment;
    let graph = if by_moment {
        "Show Weight vs Moment"
    } else {
        "Show Weight vs CG"
    };
    vec![
        Row::Button("Empty Aircraft".to_owned(), Act::Instead(sure)),
        Row::Button(
            weights.to_owned(),
            Act::SendClose(Command::Set(Setting::Units(units))),
        ),
        Row::Button(
            graph.to_owned(),
            Act::SendClose(Command::Load(LoadCommand::ByMoment(by_moment))),
        ),
    ]
}
