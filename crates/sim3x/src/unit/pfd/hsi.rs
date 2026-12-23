//! The horizontal situation indicator.

use sim_glass::{GroupId, LayerId, Point, Rect, Theme, Ui, polar, pt};

use sim3x_avionics::Suite;
use sim3x_avionics::earth::{wrap_180, wrap_360};
use sim3x_avionics::suite::afcs::Lateral;

use super::super::act::{Act, Entry, Popup};
use super::super::style::{PLATE, PLATE_EDGE, compass, flight};
use super::airspeed::crossed;
use super::{Scene, needles, source};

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
    // Without a heading the card is turned by the ground track. Without either it says
    // nothing about directions.
    let up_deg = heading(suite).or(moving_along(suite));
    let card = Card {
        centre,
        up_deg: up_deg.unwrap_or(0.0),
    };
    ui.hit(
        Rect::centred(centre, RADIUS * 1.6, RADIUS * 1.6),
        Act::Open(Popup::PfdOptions),
    );
    ticks(ui, &card);
    lubber_marks(ui, centre);
    if up_deg.is_none() {
        source::draw(ui, scene);
        aircraft(ui, centre);
        return;
    }
    letters(ui, &card);
    turn_rate(ui, scene);
    bug(ui, scene, &card);
    needles::bearings(ui, scene, &card);
    needles::preview(ui, scene, &card);
    needles::course(ui, scene, &card);
    track(ui, scene, &card);
    source::draw(ui, scene);
    aircraft(ui, centre);
}

fn ticks(ui: &mut Ui<'_, '_, Act>, card: &Card) {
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
}

fn letters(ui: &mut Ui<'_, '_, Act>, card: &Card) {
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

fn heading(suite: &Suite) -> Option<f64> {
    suite.sensed.attitude?.heading_deg
}

/// The ground track. One who hardly moves has none.
fn moving_along(suite: &Suite) -> Option<f64> {
    let moving = suite.sensed.gps?.ground_speed_kt > 5.0;
    suite.flight.track_deg.filter(|_| moving)
}

/// The ground track: a dashed line out to a small triangle. When it turns the card for want
/// of a heading, all of it is magenta and its figure stands in it, so that nobody takes the
/// card for one that shows the heading.
fn track(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>, card: &Card) {
    let Some(track) = moving_along(scene.suite) else {
        return;
    };
    let alone = heading(scene.suite).is_none();
    let line = if alone { Theme::MAGENTA } else { Theme::WHITE };
    ui.canvas.placed(card.centre, card.angle(track), |c| {
        let mut y = -24.0_f32;
        while y > -RADIUS + 12.0 {
            let end = (y - 7.0).max(-RADIUS + 12.0);
            c.line(pt(0.0, y), pt(0.0, end), 4.0, Theme::BLACK);
            c.line(pt(0.0, y), pt(0.0, end), 2.0, line);
            y -= 13.0;
        }
        let tip = [
            pt(0.0, -RADIUS - 1.0),
            pt(-7.0, -RADIUS + 12.0),
            pt(7.0, -RADIUS + 12.0),
        ];
        c.edged_polygon(&tip, Theme::MAGENTA, 1.0, Theme::BLACK);
    });
    if alone {
        let text = format!("TRK {}°", compass(track));
        let y = card.centre.y - 66.0;
        source::word(ui, card.centre.x, y, &text, Theme::MAGENTA);
    }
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

/// The heading over the lubber line, and the selections beside it. They stay when the
/// accelerometer takes the compass's place.
pub(super) fn readout(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>) {
    let centre = scene.at.compass;
    let suite = scene.suite;
    let (x, y) = (centre.x, centre.y - RADIUS - 32.0);
    heading_box(ui, scene, pt(x, y));
    let tracking = suite.afcs.director && suite.afcs.lateral == Lateral::Track;
    let name = if tracking { "TRK" } else { "HDG" };
    let selected = format!("{}°", compass(suite.selections.heading_deg));
    let plate = Rect::new(x - 146.0, y + 2.0, 90.0, 29.0);
    let act = Act::Enter(Entry::Heading);
    selection(ui, plate, name, Some(&selected), Theme::CYAN, act);
    let course = source::course_deg(suite);
    let course = course.map(|deg| format!("{}°", compass(wrap_360(deg))));
    let plate = Rect::new(x + 56.0, y + 2.0, 90.0, 29.0);
    let (name, act) = source::course_button(suite);
    let colour = source::colour(suite);
    selection(ui, plate, name, course.as_deref(), colour, act);
}

/// The heading, or the cross that says there is none.
fn heading_box(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>, at: Point) {
    ui.canvas.layer(LayerId::Annunciation);
    let (x, y) = (at.x, at.y);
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
    let attitude = scene.suite.sensed.attitude;
    let Some(heading) = heading(scene.suite) else {
        crossed(ui, Rect::centred(at, 58.0, 30.0), "HDG");
        return;
    };
    let doubtful = attitude.is_some_and(|attitude| attitude.heading_doubtful);
    let colour = if doubtful {
        Theme::YELLOW
    } else {
        Theme::WHITE
    };
    let text = format!("{}°", compass(heading));
    let style = flight(15.0, colour).of(GroupId::Heading);
    ui.canvas.text(at, style, &text);
}

/// A selected value, or the place it stands in without its frame.
fn selection(
    ui: &mut Ui<'_, '_, Act>,
    plate: Rect,
    name: &str,
    value: Option<&str>,
    colour: sim_glass::Rgba8,
    act: Act,
) {
    let edge = value.map(|_| (1.5, Theme::EDGE));
    ui.canvas.rounded(plate, 5.0, Some(PLATE), edge);
    let y = plate.centre().y;
    let label = flight(10.0, Theme::WHITE).left();
    ui.canvas.text(pt(plate.x + 6.0, y), label, name);
    let style = flight(12.5, colour).right();
    let at = pt(plate.right() - 5.0, y);
    match value {
        Some(value) => ui.canvas.text(at, style.of(GroupId::Selections), value),
        None => ui.canvas.text(at, style, "___°"),
    }
    ui.hit(plate, act);
}
