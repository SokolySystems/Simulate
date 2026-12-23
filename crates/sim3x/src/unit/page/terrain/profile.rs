//! The ground along the track, seen from the side.

use sim_glass::{Point, Rect, Rgba8, Theme, Ui, pt};

use sim3x_avionics::sensed::GpsFix;

use super::super::super::View;
use super::super::super::act::Act;
use super::super::super::style::bold;
use super::super::chart_frame::{dashed, range_text};
use super::super::layers::Bands;

/// Places the ground is sampled at.
const SAMPLES: u8 = 96;
/// The ground.
const SOIL: Rgba8 = Rgba8::rgb(196, 146, 84);

/// The heights the plot spans and the step between its lines, feet.
struct Scale {
    plot: Rect,
    floor: f64,
    top: f64,
    grain: f64,
}

impl Scale {
    fn of(plot: Rect, lowest: f64, highest: f64) -> Self {
        let grain = [500.0, 1_000.0, 2_000.0, 5_000.0, 10_000.0]
            .into_iter()
            .find(|grain| (highest - lowest) / grain < 6.0)
            .unwrap_or(10_000.0);
        let floor = (lowest / grain).floor() * grain;
        Self {
            plot,
            floor,
            top: ((highest * 1.05) / grain).ceil().max(floor / grain + 1.0) * grain,
            grain,
        }
    }

    fn y(&self, ft: f64) -> f32 {
        let part = (ft - self.floor) / (self.top - self.floor);
        self.plot.bottom() - self.plot.h * part as f32
    }
}

/// The ground along the track, with the aircraft at its altitude at the left. Only what of
/// it stands in a band has the band's colour.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect, range_nm: f64) {
    let (Some(fix), Some(bands)) = (view.suite.sensed.gps, Bands::of(view.suite)) else {
        return;
    };
    ui.canvas
        .shade(area, Rgba8::rgb(24, 58, 128), Rgba8::rgb(74, 116, 180));
    let plot = Rect::new(area.x + 46.0, area.y + 8.0, area.w - 56.0, area.h - 30.0);
    let step = range_nm / f64::from(SAMPLES - 1);
    let heights: Vec<f64> = (0..SAMPLES)
        .map(|index| {
            let at = fix.at.moved(fix.track_deg, f64::from(index) * step);
            view.db.terrain_ft(at).unwrap_or(0.0)
        })
        .collect();
    let highest = heights.iter().copied().fold(fix.altitude_ft, f64::max);
    let lowest = heights.iter().copied().fold(f64::INFINITY, f64::min);
    let scale = Scale::of(plot, lowest, highest);
    let caution = view.suite.settings.hazards.terrain.caution.ft();
    let mut layers = vec![(scale.floor, SOIL)];
    let coloured = bands.listed(caution).into_iter();
    layers.extend(coloured.map(|(from, colour, _)| (from.max(scale.floor), colour)));
    let x = |index: usize| plot.x + plot.w * index as f32 / f32::from(SAMPLES - 1);
    ui.clip(plot, |ui| {
        for (from, colour) in layers {
            for (index, pair) in heights.windows(2).enumerate() {
                let [a, b] = pair else { continue };
                if a.max(*b) <= from {
                    continue;
                }
                let foot = scale.y(from);
                let right = x(index + 1) + 0.6;
                let slice = [
                    pt(x(index), foot),
                    pt(x(index), scale.y(a.max(from))),
                    pt(right, scale.y(b.max(from))),
                    pt(right, foot),
                ];
                ui.canvas.polygon(&slice, colour);
            }
        }
    });
    axes(ui, area, &scale, range_nm);
    aircraft(ui, pt(plot.x, scale.y(fix.altitude_ft)));
    flight_path(ui, fix, &scale, range_nm);
}

/// The aircraft from its side, its nose at the axis.
fn aircraft(ui: &mut Ui<'_, '_, Act>, at: Point) {
    let body = [
        pt(at.x + 22.0, at.y),
        pt(at.x + 4.0, at.y - 4.0),
        pt(at.x, at.y - 10.0),
        pt(at.x, at.y + 3.0),
    ];
    ui.canvas
        .edged_polygon(&body, Theme::WHITE, 1.0, Theme::BLACK);
}

/// Where the aircraft comes to at its present rate of climb or descent.
fn flight_path(ui: &mut Ui<'_, '_, Act>, fix: GpsFix, scale: &Scale, range_nm: f64) {
    if fix.ground_speed_kt < 30.0 {
        return;
    }
    let plot = scale.plot;
    let minutes = (range_nm / fix.ground_speed_kt * 60.0).min(3.0);
    let along = minutes / 60.0 * fix.ground_speed_kt / range_nm;
    let end = pt(
        plot.x + plot.w * along as f32,
        scale.y(fix.altitude_ft + fix.vertical_fpm * minutes),
    );
    let start = pt(plot.x + 24.0, scale.y(fix.altitude_ft));
    ui.clip(plot, |ui| {
        dashed(ui.canvas, &[start, end], 1.8, Theme::WHITE);
    });
}

fn axes(ui: &mut Ui<'_, '_, Act>, area: Rect, scale: &Scale, range_nm: f64) {
    let plot = scale.plot;
    let rows = ((scale.top - scale.floor) / scale.grain).round().max(1.0) as u8;
    let label = bold(9.5, Theme::WHITE);
    for row in 0..=rows {
        let height = scale.floor + f64::from(row) * scale.grain;
        let y = scale.y(height);
        let faint = Theme::with_alpha(Theme::WHITE, 60);
        ui.canvas
            .line(pt(plot.x, y), pt(plot.right(), y), 1.0, faint);
        let at = pt(plot.x - 5.0, y);
        ui.canvas.text(at, label.right(), &format!("{height:.0}"));
    }
    for quarter in 0..=4_u8 {
        let part = f32::from(quarter) / 4.0;
        let nm = range_text(range_nm * f64::from(quarter) / 4.0);
        let at = pt(plot.x + plot.w * part, area.bottom() - 10.0);
        let unit = bold(7.0, Theme::WHITE);
        // The last stands within the page's edge.
        let align = if quarter == 4 {
            sim_glass::Align::Right
        } else {
            sim_glass::Align::Centre
        };
        ui.canvas.runs(at, align, &[(label, &nm), (unit, "NM")]);
    }
}
