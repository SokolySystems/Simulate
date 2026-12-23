//! The engine strip beside the flight instruments.

use sim_glass::{Align, Canvas, GroupId, LayerId, Point, Rect, Rgba8, Theme, Ui, polar, pt};

use sim3x_avionics::Suite;
use sim3x_avionics::aircraft::{BandKind, Gauge};

use super::act::{Act, Page};
use super::style::{BAR, bold, flash};

/// Width of the strip.
pub(crate) const WIDTH: f32 = 158.0;

/// Colour of a band.
pub(crate) const fn band_colour(kind: BandKind) -> Rgba8 {
    match kind {
        BandKind::Normal => Theme::GREEN,
        BandKind::Caution => Theme::YELLOW,
        BandKind::Warning => Theme::RED,
        BandKind::Plain => Theme::WHITE,
    }
}

/// A value's colour, and whether its flashing hides it now.
fn judged(gauge: &Gauge, value: f64, now_s: f64) -> (Rgba8, bool) {
    match gauge.judge(value) {
        BandKind::Warning => (Theme::RED, flash(now_s * 2.0)),
        BandKind::Caution => (Theme::YELLOW, false),
        _ => (Theme::WHITE, false),
    }
}

/// A round gauge: an arc with its bands, a needle, its name and its value.
pub(crate) fn round(
    c: &mut Canvas<'_>,
    [centre, corner]: [Point; 2],
    radius: f32,
    gauge: &Gauge,
    (name, value, now_s): (&str, Option<f64>, f64),
) {
    const START: f32 = -146.0;
    const SWEEP: f32 = 236.0;
    let angle = |v: f64| (START + SWEEP * gauge.fraction(v) as f32).to_radians();
    c.ring_arc(
        centre,
        radius,
        [angle(gauge.low), angle(gauge.high)],
        Theme::RULE,
    );
    for band in &gauge.bands {
        let arc = [angle(band.from), angle(band.to)];
        c.ring_arc(centre, radius, arc, band_colour(band.kind));
    }
    let right = |size: f32, colour| bold(size, colour).right();
    c.text(corner, right(11.0, Theme::WHITE), name);
    let below = pt(corner.x, corner.y + 21.0);
    let Some(value) = value else {
        cross(c, Rect::centred(centre, radius * 1.3, radius * 1.3));
        return;
    };
    let (colour, hidden) = judged(gauge, value, now_s);
    let needle = polar(centre, radius - 9.0, angle(value));
    let wide = |s: f32| polar(centre, 4.0, angle(value) + s * std::f32::consts::FRAC_PI_2);
    c.polygon(&[needle, wide(1.0), wide(-1.0)], Theme::WHITE);
    c.disc(centre, 4.5, Theme::WHITE);
    let text = format!("{value:.0}");
    if !hidden {
        c.text(below, right(15.0, colour).of(GroupId::Engine), &text);
    }
}

/// The red cross over a value that is not known.
fn cross(c: &mut Canvas<'_>, r: Rect) {
    c.line(pt(r.x, r.y), pt(r.right(), r.bottom()), 3.0, Theme::RED);
    c.line(pt(r.right(), r.y), pt(r.x, r.bottom()), 3.0, Theme::RED);
}

/// Draws an arc of a gauge's ring.
trait RingArc {
    fn ring_arc(&mut self, centre: Point, radius: f32, ends: [f32; 2], colour: Rgba8);
}

impl RingArc for Canvas<'_> {
    fn ring_arc(&mut self, centre: Point, radius: f32, [from, to]: [f32; 2], colour: Rgba8) {
        self.arc(centre, radius, [from, to - from], 6.0, colour);
    }
}

/// How a bar gauge is lettered.
#[derive(Clone, Copy)]
pub(crate) struct BarLook<'a> {
    pub(crate) name: &'a str,
    /// Figures after the point.
    pub(crate) decimals: usize,
}

/// A bar gauge: a coloured scale with a pointer for each value. A single value is lettered
/// beside the name; two point from above and below.
pub(crate) fn bar(
    c: &mut Canvas<'_>,
    area: Rect,
    gauge: &Gauge,
    look: BarLook<'_>,
    values: &[(Option<f64>, &str)],
    now_s: f64,
) {
    let top = area.y + 8.0;
    c.text(pt(area.x, top), bold(10.5, Theme::WHITE).left(), look.name);
    let scale = Rect::new(area.x, area.y + 27.0, area.w, 6.0);
    let x = |v: f64| scale.x + scale.w * gauge.fraction(v) as f32;
    c.fill(scale, Theme::RULE);
    for band in &gauge.bands {
        let (from, to) = (x(band.from), x(band.to));
        c.fill(
            Rect::new(from, scale.y, to - from, scale.h),
            band_colour(band.kind),
        );
    }
    let single = values.len() == 1;
    for (index, (value, letter)) in values.iter().enumerate() {
        let Some(value) = *value else {
            cross(c, Rect::centred(scale.centre(), 26.0, 20.0));
            continue;
        };
        let (colour, hidden) = judged(gauge, value, now_s);
        let above = index == 0;
        let (tip, base) = if above {
            (scale.y + 5.0, scale.y - 9.0)
        } else {
            (scale.y + 1.0, scale.y + 15.0)
        };
        let pointer = [
            pt(x(value), tip),
            pt(x(value) - 8.0, base),
            pt(x(value) + 8.0, base),
        ];
        let body = if hidden { Theme::RED } else { Theme::WHITE };
        c.edged_polygon(&pointer, body, 1.0, Theme::BLACK);
        if !letter.is_empty() {
            let at = pt(x(value), if above { base + 4.5 } else { base - 4.5 });
            c.text(at, bold(6.5, Theme::BLACK), letter);
        }
        if single && !hidden {
            let text = format!("{value:.*}", look.decimals);
            let style = bold(11.5, colour).right().of(GroupId::Engine);
            c.text(pt(area.right(), top), style, &text);
        }
    }
}

/// The hottest of several readings, and which cylinder it is.
pub(crate) fn hottest(readings: &[Option<f64>]) -> Option<(usize, f64)> {
    readings
        .iter()
        .enumerate()
        .filter_map(|(index, value)| Some((index, (*value)?)))
        .max_by(|a, b| a.1.total_cmp(&b.1))
}

/// Draws the strip. Pressing it opens the engine page.
pub(crate) fn draw(ui: &mut Ui<'_, '_, Act>, suite: &Suite, area: Rect, now_s: f64) {
    ui.canvas.layer(LayerId::Background);
    ui.canvas.fill(area, BAR);
    ui.canvas.layer(LayerId::Tapes);
    ui.hit(area, Act::Show(Page::Engine));
    let sensors = &suite.sensed.engine;
    let limits = &suite.aircraft.engine;
    let c = &mut *ui.canvas;
    let corner = area.right() - 14.0;
    let left = area.x + 78.0;
    round(
        c,
        [pt(left, area.y + 72.0), pt(corner, area.y + 97.0)],
        62.0,
        &limits.manifold,
        ("MAN IN", sensors.manifold_inhg, now_s),
    );
    round(
        c,
        [pt(left, area.y + 206.0), pt(corner, area.y + 231.0)],
        62.0,
        &limits.rpm,
        (
            "RPM",
            sensors.rpm.map(|rpm| (rpm / 10.0).round() * 10.0),
            now_s,
        ),
    );
    let strip = |index: u8| {
        let y = area.y + 278.0 + f32::from(index) * 55.0;
        Rect::new(area.x + 8.0, y, area.w - 22.0, 44.0)
    };
    let one = |name, decimals| BarLook { name, decimals };
    let flow = suite.engine.flow_gph(sensors);
    bar(
        c,
        strip(0),
        &limits.fuel_flow,
        one("GPH", 1),
        &[(flow, "")],
        now_s,
    );
    let single = [
        ("OIL PSI", &limits.oil_pressure, sensors.oil_psi),
        ("OIL °F", &limits.oil_temperature, sensors.oil_f),
    ];
    for (index, (name, gauge, value)) in (1_u8..).zip(single) {
        bar(c, strip(index), gauge, one(name, 0), &[(value, "")], now_s);
    }
    let hot = [
        ("CHT °F", &limits.cht, hottest(&sensors.cht_f)),
        ("EGT °F", &limits.egt, hottest(&sensors.egt_f)),
    ];
    for (index, (name, gauge, value)) in (3_u8..).zip(hot) {
        let cylinder = value.map_or(String::new(), |(n, _)| (n + 1).to_string());
        let shown = [(value.map(|(_, v)| v), cylinder.as_str())];
        bar(c, strip(index), gauge, one(name, 0), &shown, now_s);
    }
    let tanks = [(sensors.fuel_left_gal, "L"), (sensors.fuel_right_gal, "R")];
    bar(c, strip(5), &limits.fuel, one("FUEL QTY", 0), &tanks, now_s);
    bar(
        c,
        strip(6),
        &limits.volts,
        one("VOLTS", 1),
        &[(sensors.volts, "")],
        now_s,
    );
    c.line(
        pt(area.right() - 1.0, area.y),
        pt(area.right() - 1.0, area.bottom()),
        2.0,
        Theme::RULE,
    );
}

/// A name and a value on one line.
pub(crate) fn line(c: &mut Canvas<'_>, r: Rect, name: &str, value: &str, unit: &str) {
    let y = r.centre().y;
    c.text(pt(r.x, y), bold(11.0, Theme::LABEL).left(), name);
    c.runs(
        pt(r.right(), y),
        Align::Right,
        &[
            (bold(13.0, Theme::WHITE), value),
            (bold(8.0, Theme::LABEL), unit),
        ],
    );
}
