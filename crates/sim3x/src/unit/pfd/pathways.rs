//! Gates in the sky along the way the needle leads.

use sim_glass::{Point, Rect, Rgba8, Theme, Ui, pt};

use sim3x_avionics::Suite;
use sim3x_avionics::earth::{FEET_PER_NM, LatLon, wrap_180};
use sim3x_avionics::navdata::FixRole;
use sim3x_avionics::suite::fms::FlightPhase;
use sim3x_avionics::suite::nav::{NavSource, SourceKind};

use super::super::act::Act;
use super::Scene;
use super::eye::Eye;

/// Distance between two gates, nautical miles.
const APART_NM: f64 = 0.5;
/// Gates shown on the way at its height, and the most shown off it.
const FEWEST: usize = 4;
const MOST: usize = 8;
/// Greatest width of a gate, feet.
const WIDE_FT: f64 = 700.0;
/// Half its height.
const HALF_TALL_FT: f64 = 100.0;
/// A gate nearer than this fills the view and is left out, nautical miles.
const NEAREST_NM: f64 = 0.25;
/// Room between the last gate of a leg and the first of the next, nautical miles.
const JOIN_NM: f64 = 0.1;
/// Half the width of a localizer's full scale at the threshold, feet, and what a nautical
/// mile before it adds.
const LOCALIZER_FT: [f64; 2] = [350.0, 265.0];
/// Farthest from the runway a localizer's gates reach, nautical miles.
const LOCALIZER_NM: f64 = 18.0;

/// One gate.
#[derive(Debug, Clone, Copy)]
pub(super) struct Gate {
    /// Its middle on the Earth.
    pub(super) centre: LatLon,
    /// Height of its middle above mean sea level by the satellite receiver, feet.
    pub(super) altitude_ft: f64,
    /// True course through it, degrees.
    course_deg: f64,
    pub(super) half_wide_ft: f64,
    pub(super) colour: Rgba8,
    /// Its corners point along the way: the aircraft has yet to meet it.
    pub(super) pointed: bool,
}

/// The altitude the pilot selected, as the satellite receiver measures it: the altimeter
/// may read another altitude than that.
fn selected_ft(suite: &Suite, eye: &Eye) -> f64 {
    let indicated = suite.flight.altitude_ft.unwrap_or(eye.altitude_ft);
    suite.selections.altitude_ft - indicated + eye.altitude_ft
}

/// The gates ahead, the nearest first.
pub(super) fn gates(suite: &Suite, eye: &Eye) -> Vec<Gate> {
    match (suite.nav.source, suite.nav.cdi.kind) {
        (NavSource::Gps, _) => along_plan(suite, eye),
        (NavSource::Vloc(_), SourceKind::Localizer) => along_localizer(suite, eye),
        // Along a radial there are none.
        (NavSource::Vloc(_), _) => Vec::new(),
    }
}

/// How many gates show the way to an aircraft `off` half gates away from it.
fn count(off: f64) -> usize {
    FEWEST.saturating_add(off.max(0.0) as usize).min(MOST)
}

/// Distances before the end of a leg its gates stand at, for an aircraft `ahead_nm`
/// before that end.
fn stations(ahead_nm: f64) -> impl Iterator<Item = f64> {
    let first = ((ahead_nm - NEAREST_NM) / APART_NM).floor();
    let gates = if first < 0.0 { 0 } else { first as u32 + 1 };
    (0..gates).map(move |gate| (first - f64::from(gate)) * APART_NM)
}

fn along_plan(suite: &Suite, eye: &Eye) -> Vec<Gate> {
    let fms = &suite.fms;
    let (Some(leg), Some(guidance)) = (&fms.leg, fms.guidance) else {
        return Vec::new();
    };
    let selected = selected_ft(suite, eye);
    let half_wide_ft = if guidance.phase == FlightPhase::Approach {
        WIDE_FT.min(guidance.full_scale_nm * FEET_PER_NM / 2.0) / 2.0
    } else {
        WIDE_FT / 2.0
    };
    let across_ft = guidance.across_nm.abs() * FEET_PER_NM;
    let high = (selected - eye.altitude_ft).abs() / HALF_TALL_FT;
    let most = count((across_ft / half_wide_ft).max(high) - 1.0);
    let held = fms.obs_deg.is_some();
    let turn = wrap_180(guidance.bearing_deg - guidance.course_deg).to_radians();
    let to = leg.to.point.at;
    let from = if held {
        to.moved(guidance.course_deg + 180.0, guidance.distance_nm.max(1.0))
    } else {
        leg.from
    };
    let before = (guidance.distance_nm * turn.cos()).min(from.distance_nm(to));
    let mut legs = vec![(from, &leg.to, before, true)];
    if !held && !fms.suspended && leg.to.role != FixRole::MissedApproachPoint {
        let ahead = fms.ahead();
        for (start, end) in ahead.iter().zip(ahead.iter().skip(1)) {
            let from = start.point.at;
            // The whole of a leg not yet flown is ahead. Where it starts the leg before
            // has its last gate.
            let whole = from.distance_nm(end.point.at) + NEAREST_NM - JOIN_NM;
            legs.push((from, end, whole, false));
            if end.role == FixRole::MissedApproachPoint {
                break;
            }
        }
    }
    let gates = legs.into_iter().flat_map(|(from, end, before, active)| {
        let to = end.point.at;
        let (course, back) = (from.course_deg(to), to.course_deg(from));
        stations(before).map(move |to_go| {
            let centre = to.moved(back, to_go);
            let published = fms.published_ft(end, centre);
            Gate {
                centre,
                altitude_ft: published.map_or(selected, |ft| ft.min(selected)),
                course_deg: course,
                half_wide_ft,
                colour: if active { Theme::MAGENTA } else { Theme::WHITE },
                pointed: active && across_ft > half_wide_ft,
            }
        })
    });
    gates.take(most).collect()
}

/// Down the localizer and the glide slope of the approach in the plan.
fn along_localizer(suite: &Suite, eye: &Eye) -> Vec<Gate> {
    let (Some(path), Some(right)) = (suite.fms.final_path, suite.nav.cdi.right) else {
        return Vec::new();
    };
    let place = eye.at.about(path.threshold, path.course_deg);
    let out_nm = -place.along_nm;
    if !(0.0..LOCALIZER_NM).contains(&out_nm) {
        return Vec::new();
    }
    let selected = selected_ft(suite, eye);
    let slope = suite.nav.vdi.is_some_and(|vdi| vdi.up.is_some());
    let [at_threshold, a_mile] = LOCALIZER_FT;
    let half_wide = |nm: f64| WIDE_FT.min((at_threshold + a_mile * nm) / 2.0) / 2.0;
    let across_ft = place.across_nm.abs() * FEET_PER_NM;
    let pointed = across_ft > half_wide(out_nm) && right.abs() > 0.1;
    let most = count(across_ft / half_wide(out_nm) - 1.0);
    let gates = stations(out_nm).map(|to_go| {
        let path_ft = path.height_ft(to_go);
        Gate {
            centre: path.threshold.moved(path.course_deg + 180.0, to_go),
            altitude_ft: if slope {
                path_ft.min(selected)
            } else {
                selected
            },
            course_deg: path.course_deg,
            half_wide_ft: half_wide(to_go),
            colour: Theme::GREEN,
            pointed,
        }
    });
    gates.take(most).collect()
}

impl Gate {
    /// Its four corners, `ahead_nm` farther along the way, from the upper left clockwise.
    fn corners(&self, eye: &Eye, ahead_nm: f64) -> Option<[Point; 4]> {
        let centre = self.centre.moved(self.course_deg, ahead_nm);
        let corner = |side: f64, up: f64| {
            let across = self.half_wide_ft / FEET_PER_NM;
            let at = centre.moved(self.course_deg + 90.0 * side, across);
            eye.place(at, self.altitude_ft + up * HALF_TALL_FT)
        };
        Some([
            corner(-1.0, 1.0)?,
            corner(1.0, 1.0)?,
            corner(1.0, -1.0)?,
            corner(-1.0, -1.0)?,
        ])
    }

    fn draw(&self, ui: &mut Ui<'_, '_, Act>, eye: &Eye) {
        let Some(corners) = self.corners(eye, 0.0) else {
            return;
        };
        ui.canvas.outline(&corners, 2.0, self.colour);
        let Some(tips) = self.corners(eye, 0.12).filter(|_| self.pointed) else {
            return;
        };
        for (corner, tip) in corners.into_iter().zip(tips) {
            let (dx, dy) = (tip.x - corner.x, tip.y - corner.y);
            let long = dx.hypot(dy);
            if long < 1.0 {
                continue;
            }
            // Long enough to show where they point, however near or far the gate.
            let size = long.clamp(7.0, 16.0) / long;
            let (dx, dy) = (dx * size, dy * size);
            let head = [
                pt(corner.x + dx, corner.y + dy),
                pt(corner.x - dy * 0.35, corner.y + dx * 0.35),
                pt(corner.x + dy * 0.35, corner.y - dx * 0.35),
            ];
            ui.canvas.polygon(&head, self.colour);
        }
    }
}

/// Draws the gates that lie ahead, the farthest first.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>, eye: &Eye) {
    let area = scene.at.area;
    let view = Rect::new(area.x - area.w, area.y - area.h, area.w * 3.0, area.h * 3.0);
    for gate in gates(scene.suite, eye).iter().rev() {
        if eye
            .place(gate.centre, gate.altitude_ft)
            .is_some_and(|at| view.contains(at))
        {
            gate.draw(ui, eye);
        }
    }
}
