//! The window that comes up when terrain or traffic threatens.

use sim_glass::{GlassError, MapProjection, Rect, Theme, Ui};

use sim3x_avionics::Suite;
use sim3x_avionics::command::{AlertCommand, Command};
use sim3x_avionics::earth::METRES_PER_NM;
use sim3x_avionics::suite::alerts::AlertLevel;
use sim3x_avionics::suite::hazards::{HazardAlert, Threat};

use super::super::View;
use super::super::act::{Act, Page};
use super::super::painter::Painter;
use super::super::style::bold;
use super::chart_frame::{self, Framing};
use super::{layers, terrain, traffic};

/// Edge of the window.
const SIDE: f32 = 178.0;
/// What half of the terrain window spans, nautical miles.
const TERRAIN_NM: f64 = 3.0;
/// The farthest and nearest the outer ring of the traffic window stands, nautical miles.
const TRAFFIC_NM: [f64; 2] = [2.0, 6.0];
/// The traffic window stays away at a ground speed below this, knots.
const SLOW_KT: f64 = 30.0;

/// What the window is about.
enum About {
    Terrain(HazardAlert),
    Traffic,
}

/// The alert the page in sight does not show itself and the crew has not put away.
fn about(view: &View<'_>) -> Option<About> {
    let hazards = &view.suite.hazards;
    let shows = |page| view.state.split && view.state.page == page;
    let terrain = hazards
        .terrain
        .filter(|_| !hazards.terrain_silenced && !shows(Page::Terrain));
    if let Some(alert) = terrain {
        return Some(About::Terrain(alert));
    }
    let given = hazards.traffic_alert().is_some() && !hazards.traffic_silenced;
    (given && !shows(Page::Traffic) && leaves_room(view.suite)).then_some(About::Traffic)
}

/// Taxiing and on the approach the crew looks at other things.
fn leaves_room(suite: &Suite) -> bool {
    let moves = suite
        .sensed
        .gps
        .is_some_and(|fix| fix.ground_speed_kt >= SLOW_KT);
    moves && suite.fms.approach_guidance().is_none()
}

/// Draws the window in the lower left of `body` while there is an alert to show. Touching
/// it puts the window and the voice away.
pub(crate) fn draw(p: &mut Painter<'_>, view: &View<'_>, body: Rect) -> Result<(), GlassError> {
    let window = Rect::new(body.x + 4.0, body.bottom() - SIDE - 4.0, SIDE, SIDE);
    let (head, inside) = window.split_top(22.0);
    let (title, colour, silence) = match about(view) {
        None => return Ok(()),
        Some(About::Terrain(alert)) => {
            ground(p, view, inside, alert)?;
            let colour = level_colour(alert.level);
            ("Terrain", colour, AlertCommand::SilenceTerrain)
        }
        Some(About::Traffic) => {
            p.scene(|ui| others(ui, view.suite, inside))?;
            ("Traffic", Theme::YELLOW, AlertCommand::SilenceTraffic)
        }
    };
    p.scene(|ui| {
        ui.canvas.fill(head, Theme::WINDOW);
        ui.canvas
            .text(head.centre(), bold(11.5, Theme::WHITE), title);
        ui.canvas.frame(window, 2.5, colour);
        ui.hit(window, Act::Send(Command::Alert(silence)));
    })
}

/// Red for a warning, yellow for a caution.
pub(super) const fn level_colour(level: AlertLevel) -> sim_glass::Rgba8 {
    match level {
        AlertLevel::Warning => Theme::RED,
        _ => Theme::YELLOW,
    }
}

/// The terrain round the aircraft, and where it threatens.
fn ground(
    p: &mut Painter<'_>,
    view: &View<'_>,
    inside: Rect,
    alert: HazardAlert,
) -> Result<(), GlassError> {
    p.scene(|ui| ui.canvas.fill(inside, Theme::BLACK))?;
    let Some(fix) = view.suite.sensed.gps else {
        return Ok(());
    };
    let framing = Framing {
        rect: inside,
        range_nm: TERRAIN_NM,
        ahead: false,
    };
    let map = chart_frame::looking_at(fix.at, fix.track_deg, framing);
    p.shade(
        inside,
        &layers::relief(view.suite, &map, &view.cache.warned),
    )?;
    p.scene(|ui| {
        ui.clip(inside, |ui| {
            rings(ui, &map);
            if let Some(at) = alert.at {
                let place = map.project(at.lat_deg, at.lon_deg);
                terrain::cross(ui.canvas, place, 7.0, level_colour(alert.level));
            }
            layers::ownship(ui.canvas, view.suite, &map);
        });
    })
}

/// A ring at each whole mile.
fn rings(ui: &mut Ui<'_, '_, Act>, map: &MapProjection) {
    let mile = (METRES_PER_NM / map.metres_per_pixel()) as f32;
    let centre = map.rect.centre();
    let reach = map.rect.w * 0.5 * std::f32::consts::SQRT_2;
    let mut radius = mile;
    while radius < reach {
        // Dashes of equal length, however large the ring.
        let dashes = (radius * 0.45).round().max(8.0);
        let turn = std::f32::consts::TAU / dashes;
        for dash in 0..dashes as u32 {
            let from = dash as f32 * turn;
            ui.canvas
                .arc(centre, radius, [from, turn * 0.5], 1.2, Theme::WHITE);
        }
        radius += mile;
    }
}

/// The traffic round the aircraft, as far out as the farthest that threatens.
fn others(ui: &mut Ui<'_, '_, Act>, suite: &Suite, inside: Rect) {
    ui.canvas.fill(inside, Theme::BLACK);
    let threats = suite.hazards.traffic.iter();
    let farthest = threats
        .filter(|track| track.threat == Threat::Alert)
        .fold(0.0, |far, track| track.distance_nm.max(far));
    let [least, most] = TRAFFIC_NM;
    let miles = farthest.ceil().clamp(least, most) as u8;
    let rings: Vec<f64> = (1..=miles).map(f64::from).collect();
    let scope = traffic::Scope {
        centre: inside.centre(),
        radius: inside.h / 2.0 - 10.0,
        rings_nm: &rings,
        size: 8.0,
        idents: false,
        relative: false,
        chosen: None,
    };
    ui.clip(inside, |ui| {
        scope.draw(ui.canvas, suite);
    });
}
