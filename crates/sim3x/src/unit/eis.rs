//! The engine strip beside the flight instruments.

use sim_glass::{Align, Canvas, GroupId, LayerId, Point, Rect, Rgba8, Theme, Ui, polar, pt};

use sim3x_avionics::Suite;
use sim3x_avionics::aircraft::{BandKind, Gauge};
use sim3x_avionics::suite::settings::Side;

use super::View;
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

/// What lean assist draws in.
pub(crate) const PEAK: Rgba8 = Rgba8::rgb(64, 196, 208);

/// How far a temperature is from a peak: above it with a sign, as below it.
pub(crate) fn deviation(above_f: f64) -> String {
    let whole = above_f.round() as i64;
    if whole == 0 {
        "0".to_owned()
    } else {
        format!("{whole:+}")
    }
}

/// A value's colour, and whether its flashing hides it now.
pub(crate) fn judged(gauge: &Gauge, value: f64, now_s: f64) -> (Rgba8, bool) {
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
        cross(c, Rect::centred(centre, radius * 1.5, radius * 1.5));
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

/// The red cross over an instrument whose value is not known.
pub(crate) fn cross(c: &mut Canvas<'_>, r: Rect) {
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
struct BarLook<'a> {
    name: &'a str,
    /// Figures after the point.
    decimals: usize,
    /// The value at the peak that lean assist found.
    peak: Option<f64>,
    /// How far above that peak the value is, lettered in its place.
    above: Option<f64>,
}

impl<'a> BarLook<'a> {
    const fn new(name: &'a str, decimals: usize) -> Self {
        Self {
            name,
            decimals,
            peak: None,
            above: None,
        }
    }
}

/// A bar gauge: a coloured scale with a pointer for each value. A single value is lettered
/// beside the name; two point from above and below.
fn bar(
    c: &mut Canvas<'_>,
    area: Rect,
    gauge: &Gauge,
    look: BarLook<'_>,
    values: &[(Option<f64>, &str)],
    now_s: f64,
) {
    let top = area.y + 8.0;
    let titled = if look.above.is_some() {
        PEAK
    } else {
        Theme::WHITE
    };
    let title = if look.above.is_some() {
        delta(c, pt(area.x, top), 10.5)
    } else {
        area.x
    };
    c.text(pt(title, top), bold(10.5, titled).left(), look.name);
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
            // Each of two values has its own half.
            let wide = area.w / values.len() as f32;
            let left = area.x + wide * index as f32;
            cross(
                c,
                Rect::new(left + 3.0, area.y + 3.0, wide - 6.0, area.h - 4.0),
            );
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
            let (text, colour) = look.above.map_or_else(
                || (format!("{value:.*}", look.decimals), colour),
                |above| (deviation(above), PEAK),
            );
            let style = bold(11.5, colour).right().of(GroupId::Engine);
            c.text(pt(area.right(), top), style, &text);
        }
    }
    if let Some(peak) = look.peak {
        hollow(c, pt(x(peak), scale.y + 5.0));
    }
}

/// The sign of a difference from the peak, `size` as the letters beside it, which have none
/// of their own. Its left is at `left`; returns where the next letter begins.
pub(crate) fn delta(c: &mut Canvas<'_>, left: Point, size: f32) -> f32 {
    let (wide, half) = (size * 0.8, size * 0.36);
    let corners = [
        pt(left.x + wide / 2.0, left.y - half),
        pt(left.x + wide, left.y + half),
        pt(left.x, left.y + half),
    ];
    c.outline(&corners, size * 0.14, PEAK);
    left.x + wide + size * 0.16
}

/// The hollow pointer at a peak, above a scale and pointing down at `tip`.
fn hollow(c: &mut Canvas<'_>, tip: Point) {
    let corners = [
        tip,
        pt(tip.x - 8.0, tip.y - 14.0),
        pt(tip.x + 8.0, tip.y - 14.0),
    ];
    c.outline(&corners, 4.0, Theme::BLACK);
    c.outline(&corners, 2.0, PEAK);
}

/// The hottest of several readings, and which cylinder it is.
pub(crate) fn hottest(readings: &[Option<f64>]) -> Option<(usize, f64)> {
    readings
        .iter()
        .enumerate()
        .filter_map(|(index, value)| Some((index, (*value)?)))
        .max_by(|a, b| a.1.total_cmp(&b.1))
}

/// The cylinder whose exhaust temperature the strip shows, its gauge and how it is
/// lettered: the hottest, or while lean assist is on the one nearest to its own peak.
fn exhaust(suite: &Suite) -> (Option<(usize, f64)>, &Gauge, BarLook<'static>) {
    let sensors = &suite.sensed.engine;
    let gauge = &suite.aircraft.engine.egt;
    let lean = suite.engine.lean.as_ref();
    let nearest = lean.and_then(|lean| lean.nearest_peak(sensors));
    if let Some((index, above)) = nearest {
        let now = sensors.egt_f.get(index).copied().flatten();
        let look = BarLook {
            peak: now.map(|now| now - above),
            above: Some(above),
            ..BarLook::new("EGT °F", 0)
        };
        return (now.map(|now| (index, now)), gauge, look);
    }
    (hottest(&sensors.egt_f), gauge, BarLook::new("EGT °F", 0))
}

/// Draws the strip. Pressing it opens the engine page.
pub(crate) fn draw(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let (suite, now_s) = (view.suite, view.now_s);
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
    let flow = [(suite.engine.flow_gph(sensors), "")];
    let look = BarLook {
        peak: suite.engine.flow_at_peak_gph(),
        ..BarLook::new("GPH", 1)
    };
    bar(c, strip(0), &limits.fuel_flow, look, &flow, now_s);
    let single = [
        ("OIL PSI", &limits.oil_pressure, sensors.oil_psi),
        ("OIL °F", &limits.oil_temperature, sensors.oil_f),
    ];
    for (index, (name, gauge, value)) in (1_u8..).zip(single) {
        let look = BarLook::new(name, 0);
        bar(c, strip(index), gauge, look, &[(value, "")], now_s);
    }
    let cylinders = [
        (
            hottest(&sensors.cht_f),
            &limits.cht,
            BarLook::new("CHT °F", 0),
        ),
        exhaust(suite),
    ];
    for (index, (value, gauge, look)) in (3_u8..).zip(cylinders) {
        let cylinder = value.map_or(String::new(), |(n, _)| (n + 1).to_string());
        let shown = [(value.map(|(_, v)| v), cylinder.as_str())];
        bar(c, strip(index), gauge, look, &shown, now_s);
    }
    let tanks = [(sensors.fuel_left_gal, "L"), (sensors.fuel_right_gal, "R")];
    let look = BarLook::new("FUEL QTY", 0);
    bar(c, strip(5), &limits.fuel, look, &tanks, now_s);
    let volts = [(sensors.volts, "")];
    let look = BarLook::new("VOLTS", 1);
    bar(c, strip(6), &limits.volts, look, &volts, now_s);
    let inner = if suite.settings.display.engine_side == Side::Left {
        area.right() - 1.0
    } else {
        area.x + 1.0
    };
    c.line(
        pt(inner, area.y),
        pt(inner, area.bottom()),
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
