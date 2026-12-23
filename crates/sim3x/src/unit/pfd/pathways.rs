//! Gates in the sky along the flight plan.

use sim_glass::{Rect, Theme, Ui};

use sim3x_avionics::Suite;
use sim3x_avionics::earth::{FEET_PER_NM, LatLon, wrap_180};

use super::super::act::Act;
use super::attitude::Horizon;

/// Distance between two gates, nautical miles.
const APART_NM: f64 = 0.5;
/// Gates drawn at once.
const GATES: u8 = 8;
/// Half the width of a gate, feet.
const HALF_WIDE_FT: f64 = 350.0;
/// Half its height.
const HALF_TALL_FT: f64 = 100.0;
/// A gate nearer than this fills the view and is left out, nautical miles.
const NEAREST_NM: f64 = 0.25;
/// Edge of the field of view, degrees either side of the nose.
const VIEW_DEG: f64 = 40.0;

/// The altitude the plan is flown at `to_go_nm` before its active point, feet: the
/// glidepath or the descent where there is one, else the selected altitude.
fn altitude_ft(suite: &Suite, to_go_nm: f64) -> f64 {
    if let Some(path) = suite
        .fms
        .final_path
        .filter(|_| suite.fms.glidepath.is_some())
    {
        let slope = path.angle_deg.to_radians().tan() * FEET_PER_NM;
        return path.elevation_ft + to_go_nm * slope;
    }
    let descending = suite.vnav.path.filter(|path| path.above_ft.is_some());
    if let Some(path) = descending {
        let distance = suite.fms.guidance.map_or(0.0, |g| g.distance_nm);
        let from_target = path.to_target_nm - (distance - to_go_nm);
        let slope = path.path_fpm.abs()
            / (suite
                .sensed
                .gps
                .map_or(100.0, |fix| fix.ground_speed_kt)
                .max(40.0)
                / 60.0);
        return path.target_ft + from_target.max(0.0) * slope;
    }
    suite.selections.altitude_ft
}

/// Draws the gates that lie ahead, the farthest first.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, suite: &Suite, area: Rect, horizon: &Horizon) {
    let (Some(leg), Some(fix), Some(guidance)) =
        (&suite.fms.leg, suite.sensed.gps, suite.fms.guidance)
    else {
        return;
    };
    let heading = suite.sensed.attitude.and_then(|a| a.heading_deg);
    let Some(heading) = heading else { return };
    let heading_true = heading + suite.flight.variation_deg;
    let to = leg.to.point.at;
    // The course at the point, so gates near it stand square to the leg.
    let course = leg.from.course_deg(to);
    let back = to.course_deg(leg.from);
    let first = (guidance.distance_nm / APART_NM).floor();
    let view = Rect::new(area.x - area.w, area.y - area.h, area.w * 3.0, area.h * 3.0);
    for gate in (0..GATES).rev() {
        let to_go = (first - f64::from(gate)) * APART_NM;
        if to_go < 0.0 || !guidance.to {
            continue;
        }
        let centre = to.moved(back, to_go);
        if fix.at.distance_nm(centre) < NEAREST_NM {
            continue;
        }
        let height = altitude_ft(suite, to_go) - fix.altitude_ft;
        let corner = |side: f64, up: f64| {
            let at: LatLon = centre.moved(course + 90.0 * side, HALF_WIDE_FT / FEET_PER_NM);
            let right = wrap_180(fix.at.course_deg(at) - heading_true);
            let along_ft = fix.at.distance_nm(at) * FEET_PER_NM;
            let above = ((height + up * HALF_TALL_FT) / along_ft)
                .atan()
                .to_degrees();
            (right.abs() < VIEW_DEG).then(|| horizon.place(right as f32, above as f32))
        };
        let corners = [
            corner(-1.0, 1.0),
            corner(1.0, 1.0),
            corner(1.0, -1.0),
            corner(-1.0, -1.0),
        ];
        if let [Some(a), Some(b), Some(c), Some(d)] = corners
            && view.contains(a)
        {
            ui.canvas.outline(&[a, b, c, d], 2.0, Theme::MAGENTA);
        }
    }
}
