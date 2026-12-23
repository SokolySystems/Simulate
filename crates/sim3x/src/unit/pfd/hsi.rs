//! The horizontal situation indicator.

use sim_glass::{GroupId, LayerId, Point, Rect, Theme, Ui, polar, pt};

use sim3x_avionics::earth::{wrap_180, wrap_360};
use sim3x_avionics::suite::afcs::Lateral;
use sim3x_avionics::suite::fms::PlanSource;
use sim3x_avionics::suite::nav::{NavSource, SourceKind};

use super::super::act::{Act, Entry, Popup};
use super::super::style::{PLATE, PLATE_EDGE, compass, distance, flight};
use super::{Scene, needles};

/// Radius of the compass card.
pub(super) const RADIUS: f32 = 129.0;
/// Seconds ahead the turn-rate trend shows.
const TREND_S: f64 = 6.0;

/// The compass card and what turns with it.
#[derive(Debug, Clone, Copy)]
pub(super) struct Card {
    pub(super) centre: Point,
    pub(super) up_deg: f64,
}

impl Card {
    /// Where the magnetic direction `deg` lies on a circle of `radius`.
    pub(super) fn at(&self, deg: f64, radius: f32) -> Point {
        polar(self.centre, radius, self.angle(deg))
    }

    /// The angle of `deg`, radians clockwise from straight up.
    pub(super) fn angle(&self, deg: f64) -> f32 {
        (wrap_180(deg - self.up_deg) as f32).to_radians()
    }
}

pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>) {
    let centre = scene.at.compass;
    let suite = scene.suite;
    ui.canvas.layer(LayerId::Tapes);
    ui.canvas
        .disc(centre, RADIUS, sim_glass::Rgba8::rgba(0, 0, 0, 104));
    let heading = suite.sensed.attitude.and_then(|a| a.heading_deg);
    // Without a heading the card is turned by the ground track.
    let card = Card {
        centre,
        up_deg: heading.or(suite.flight.track_deg).unwrap_or(0.0),
    };
    ui.hit(
        Rect::centred(centre, RADIUS * 1.6, RADIUS * 1.6),
        Act::Open(Popup::PfdOptions),
    );
    rose(ui, &card);
    lubber_marks(ui, centre);
    turn_rate(ui, scene);
    bug(ui, scene, &card);
    annunciations(ui, scene);
    needles::bearings(ui, scene, &card);
    needles::course(ui, scene, &card);
    track(ui, scene, &card);
    aircraft(ui, centre);
    readout(ui, scene, heading);
}

fn rose(ui: &mut Ui<'_, '_, Act>, card: &Card) {
    for tick in 0..72_u8 {
        let deg = f64::from(tick) * 5.0;
        let major = tick % 2 == 0;
        let inner = if major { 14.0 } else { 8.0 };
        ui.canvas.line(
            card.at(deg, RADIUS - 2.0),
            card.at(deg, RADIUS - 2.0 - inner),
            if major { 2.5 } else { 1.8 },
            Theme::WHITE,
        );
    }
    let labels = [
        "N", "3", "6", "E", "12", "15", "S", "21", "24", "W", "30", "33",
    ];
    for (index, label) in (0_u8..).zip(labels) {
        let deg = f64::from(index) * 30.0;
        ui.canvas.text(
            card.at(deg, RADIUS - 29.0),
            flight(13.5, Theme::WHITE).of(GroupId::Heading),
            label,
        );
    }
}

/// Marks on the glass each forty-five degrees round the card.
fn lubber_marks(ui: &mut Ui<'_, '_, Act>, centre: Point) {
    for step in 1..8_u8 {
        let angle = f32::from(step) * std::f32::consts::FRAC_PI_4;
        ui.canvas.line(
            polar(centre, RADIUS + 4.0, angle),
            polar(centre, RADIUS + 19.0, angle),
            2.5,
            Theme::WHITE,
        );
    }
}

fn turn_rate(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>) {
    let centre = scene.at.compass;
    let radius = RADIUS + 6.0;
    let band = std::f32::consts::FRAC_PI_6;
    ui.canvas.arc(
        centre,
        radius + 6.0,
        [-band, 2.0 * band],
        15.0,
        sim_glass::Rgba8::rgba(0, 0, 0, 120),
    );
    // Half and standard rate: nine and eighteen degrees in six seconds.
    for deg in [-18.0_f32, -9.0, 9.0, 18.0] {
        let angle = deg.to_radians();
        ui.canvas.line(
            polar(centre, radius, angle),
            polar(centre, radius + 13.0, angle),
            2.5,
            Theme::WHITE,
        );
    }
    let Some(attitude) = scene.suite.sensed.attitude else {
        return;
    };
    let ahead = attitude.turn_rate_dps * TREND_S;
    if ahead.abs() < 0.6 {
        return;
    }
    let shown = ahead.clamp(-24.0, 24.0) as f32;
    let sweep = shown.to_radians();
    ui.canvas
        .arc(centre, radius + 4.0, [0.0, sweep], 6.0, Theme::MAGENTA);
    if attitude.turn_rate_dps.abs() > 4.0 {
        let tip = polar(centre, radius + 4.0, sweep + shown.signum() * 0.06);
        let head = [
            tip,
            polar(centre, radius + 12.0, sweep),
            polar(centre, radius - 4.0, sweep),
        ];
        ui.canvas.polygon(&head, Theme::MAGENTA);
    }
}

/// The selected heading, or the selected track when that is what the director flies.
fn bug(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>, card: &Card) {
    let angle = card.angle(scene.suite.selections.heading_deg);
    ui.canvas.placed(card.centre, angle, |c| {
        let y = -RADIUS;
        let shape = [
            pt(-14.0, y - 8.0),
            pt(-14.0, y + 7.0),
            pt(-6.0, y + 7.0),
            pt(0.0, y),
            pt(6.0, y + 7.0),
            pt(14.0, y + 7.0),
            pt(14.0, y - 8.0),
        ];
        c.edged_polygon(&shape, Theme::CYAN, 1.0, Theme::BLACK);
    });
}

/// The ground track: a dashed line out to a small triangle.
fn track(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>, card: &Card) {
    let suite = scene.suite;
    let moving = suite
        .sensed
        .gps
        .is_some_and(|fix| fix.ground_speed_kt > 5.0);
    let Some(track) = suite.flight.track_deg.filter(|_| moving) else {
        return;
    };
    ui.canvas.placed(card.centre, card.angle(track), |c| {
        let mut y = -24.0_f32;
        while y > -RADIUS + 12.0 {
            let end = (y - 7.0).max(-RADIUS + 12.0);
            c.line(pt(0.0, y), pt(0.0, end), 4.0, Theme::BLACK);
            c.line(pt(0.0, y), pt(0.0, end), 2.0, Theme::WHITE);
            y -= 13.0;
        }
        let tip = [
            pt(0.0, -RADIUS - 1.0),
            pt(-7.0, -RADIUS + 12.0),
            pt(7.0, -RADIUS + 12.0),
        ];
        c.edged_polygon(&tip, Theme::MAGENTA, 1.0, Theme::BLACK);
    });
}

fn aircraft(ui: &mut Ui<'_, '_, Act>, at: Point) {
    ui.canvas.layer(LayerId::Guidance);
    let mirrored = [
        (0.0, -19.0),
        (2.6, -14.0),
        (2.6, -5.0),
        (18.0, 2.5),
        (18.0, 6.0),
        (2.6, 3.0),
        (2.0, 11.0),
        (7.5, 15.0),
        (7.5, 18.0),
        (0.0, 16.0),
    ];
    let mut outline: Vec<Point> = mirrored
        .iter()
        .map(|(x, y)| pt(at.x + x, at.y + y))
        .collect();
    let left = mirrored.iter().rev().skip(1).take(8);
    outline.extend(left.map(|(x, y)| pt(at.x - x, at.y + y)));
    ui.canvas
        .edged_polygon(&outline, Theme::WHITE, 1.0, Theme::BLACK);
    ui.canvas.layer(LayerId::Tapes);
}

/// What the needle follows, its scale, and what stands out of the ordinary.
fn annunciations(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>) {
    let suite = scene.suite;
    let centre = scene.at.compass;
    let (source, colour) = match (suite.nav.source, suite.nav.cdi.kind) {
        (NavSource::Gps, _) => ("GPS".to_owned(), Theme::MAGENTA),
        (NavSource::Vloc(n), SourceKind::Localizer) => (format!("LOC{}", n + 1), Theme::GREEN),
        (NavSource::Vloc(n), _) => (format!("VOR{}", n + 1), Theme::GREEN),
    };
    let left = centre.x - 38.0;
    let right = centre.x + 38.0;
    let above = centre.y - 38.0;
    let below = centre.y - 17.0;
    ui.canvas
        .text(pt(left, above), flight(11.0, colour), &source);
    let gps = suite.nav.source == NavSource::Gps;
    if gps {
        let label = suite.fms.phase_label();
        let caution = label == "SUSP" || label == "OBS";
        let shade = if caution { Theme::YELLOW } else { colour };
        ui.canvas.text(pt(left, below), flight(10.0, shade), label);
        if suite.fms.source == PlanSource::Internal {
            ui.canvas
                .text(pt(right, below), flight(10.0, Theme::MAGENTA), "VFR");
        }
        if let Some(guidance) = suite.fms.guidance {
            let scale = format!("{:.2}", guidance.full_scale_nm);
            let scale = scale.trim_end_matches('0').trim_end_matches('.');
            ui.canvas.runs(
                pt(right, above),
                sim_glass::Align::Centre,
                &[
                    (flight(10.0, colour).of(GroupId::Nav), scale),
                    (flight(7.0, colour), "NM"),
                ],
            );
        }
    }
    let off_scale = suite.nav.cdi.right.is_some_and(|right| right.abs() > 1.0);
    if let Some(across) = suite.nav.cdi.across_nm.filter(|_| gps && off_scale) {
        let text = distance(across.abs());
        ui.canvas.runs(
            pt(centre.x, centre.y + 44.0),
            sim_glass::Align::Centre,
            &[
                (flight(8.5, Theme::MAGENTA), "XTK "),
                (flight(11.0, Theme::MAGENTA).of(GroupId::Nav), &text),
                (flight(7.0, Theme::MAGENTA), "NM"),
            ],
        );
    }
    let lost = suite.sensed.gps.is_none();
    if lost && gps {
        ui.canvas.text(
            pt(centre.x, centre.y + 26.0),
            flight(11.0, Theme::YELLOW),
            "LOI",
        );
    }
}

/// The heading over the lubber line, and the selections beside it.
fn readout(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>, heading: Option<f64>) {
    let centre = scene.at.compass;
    let suite = scene.suite;
    ui.canvas.layer(LayerId::Annunciation);
    let y = centre.y - RADIUS - 32.0;
    let x = centre.x;
    let body = [
        pt(x - 29.0, y - 15.0),
        pt(x + 29.0, y - 15.0),
        pt(x + 29.0, y + 15.0),
        pt(x + 9.0, y + 15.0),
        pt(x, y + 26.0),
        pt(x - 9.0, y + 15.0),
        pt(x - 29.0, y + 15.0),
    ];
    ui.canvas
        .edged_polygon(&body, Theme::BLACK, 1.0, PLATE_EDGE);
    if let Some(heading) = heading {
        let text = format!("{}°", compass(heading));
        let style = flight(15.0, Theme::WHITE).of(GroupId::Heading);
        ui.canvas.text(pt(x, y), style, &text);
    } else {
        ui.canvas.layer(LayerId::Failure);
        for (a, b) in [(-29.0, 29.0), (29.0, -29.0)] {
            let line = (pt(x + a, y - 15.0), pt(x + b, y + 15.0));
            ui.canvas.line(line.0, line.1, 3.0, Theme::RED);
        }
        ui.canvas.layer(LayerId::Annunciation);
    }
    let tracking = suite.afcs.director && suite.afcs.lateral == Lateral::Track;
    let name = if tracking { "TRK" } else { "HDG" };
    let selected = format!("{}°", compass(suite.selections.heading_deg));
    let plate = Rect::new(x - 146.0, y + 2.0, 90.0, 29.0);
    selection(
        ui,
        plate,
        name,
        &selected,
        Theme::CYAN,
        Act::Enter(Entry::Heading),
    );
    let shown = suite.fms.leg.is_some().then_some(suite.nav.cdi.course_deg);
    let shown = match suite.nav.source {
        NavSource::Gps => suite.fms.obs_deg.or(shown),
        NavSource::Vloc(_) => Some(suite.nav.cdi.course_deg),
    };
    let course = shown.map_or("---°".to_owned(), |deg| {
        format!("{}°", compass(wrap_360(deg)))
    });
    let colour = if suite.nav.source == NavSource::Gps {
        Theme::MAGENTA
    } else {
        Theme::GREEN
    };
    let plate = Rect::new(x + 56.0, y + 2.0, 90.0, 29.0);
    selection(ui, plate, "CRS", &course, colour, Act::Enter(Entry::Course));
}

fn selection(
    ui: &mut Ui<'_, '_, Act>,
    plate: Rect,
    name: &str,
    value: &str,
    colour: sim_glass::Rgba8,
    act: Act,
) {
    ui.canvas
        .rounded(plate, 5.0, Some(PLATE), Some((1.5, Theme::EDGE)));
    let y = plate.centre().y;
    ui.canvas.text(
        pt(plate.x + 6.0, y),
        flight(10.0, Theme::WHITE).left(),
        name,
    );
    let known = !value.starts_with('-');
    let style = flight(12.5, colour).right();
    let style = if known {
        style.of(GroupId::Selections)
    } else {
        style
    };
    ui.canvas.text(pt(plate.right() - 5.0, y), style, value);
    ui.hit(plate, act);
}
