//! The flight instruments as round gauges: airspeed, altimeter, turn coordinator and
//! vertical speed round the attitude indicator.

use sim_glass::{Align, GroupId, LayerId, Point, Rect, Rgba8, Theme, Ui, polar, pt};

use super::super::act::{Act, Entry};
use super::super::style::flight;
use super::Scene;
use super::airspeed::held_kt;
use super::altitude::HPA_PER_INHG;
use super::vertical::held_fpm;

/// Radius of the large dials.
const LARGE: f32 = 128.0;
/// Radius of the small ones.
const SMALL: f32 = 104.0;

/// A dial's scale: its ends, and the angles they lie at in degrees clockwise from up.
#[derive(Clone, Copy)]
struct Dial {
    centre: Point,
    radius: f32,
    ends: [f64; 2],
    sweep: [f32; 2],
}

impl Dial {
    fn angle(&self, value: f64) -> f32 {
        let [low, high] = self.ends;
        let share = ((value - low) / (high - low)).clamp(0.0, 1.0) as f32;
        (self.sweep[0] + (self.sweep[1] - self.sweep[0]) * share).to_radians()
    }

    fn at(&self, value: f64, inset: f32) -> Point {
        polar(self.centre, self.radius - inset, self.angle(value))
    }

    fn face(&self, ui: &mut Ui<'_, '_, Act>) {
        ui.canvas
            .disc(self.centre, self.radius, Rgba8::rgb(12, 13, 15));
        ui.canvas.ring(self.centre, self.radius, 3.0, Theme::EDGE);
    }

    fn band(&self, ui: &mut Ui<'_, '_, Act>, from: f64, to: f64, inset: f32, colour: Rgba8) {
        let start = self.angle(from);
        let arc = [start, self.angle(to) - start];
        ui.canvas
            .arc(self.centre, self.radius - inset, arc, 6.0, colour);
    }

    fn tick(&self, ui: &mut Ui<'_, '_, Act>, value: f64, long: f32) {
        ui.canvas.line(
            self.at(value, 5.0),
            self.at(value, 5.0 + long),
            2.0,
            Theme::WHITE,
        );
    }

    fn hand(&self, ui: &mut Ui<'_, '_, Act>, angle: f32, length: f32, width: f32) {
        let tip = polar(self.centre, length, angle);
        let side = |s: f32| polar(self.centre, width, angle + s * std::f32::consts::FRAC_PI_2);
        let tail = polar(self.centre, -length * 0.16, angle);
        ui.canvas.edged_polygon(
            &[tip, side(1.0), tail, side(-1.0)],
            Theme::WHITE,
            1.0,
            Theme::BLACK,
        );
        ui.canvas.disc(self.centre, 6.0, Theme::LABEL);
    }
}

pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>) {
    ui.canvas.layer(LayerId::Tapes);
    let at = scene.at.centre;
    let upper = at.y - 28.0;
    let lower = scene.at.compass.y + 12.0;
    airspeed(ui, scene, pt(at.x - 300.0, upper));
    altimeter(ui, scene, pt(at.x + 300.0, upper));
    turn(ui, scene, pt(at.x - 300.0, lower));
    climb(ui, scene, pt(at.x + 300.0, lower));
    ui.canvas.layer(LayerId::Annunciation);
}

fn airspeed(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>, centre: Point) {
    let speeds = &scene.suite.aircraft.speeds;
    let dial = Dial {
        centre,
        radius: LARGE,
        ends: [30.0, 180.0],
        sweep: [20.0, 335.0],
    };
    dial.face(ui);
    dial.band(
        ui,
        speeds.stall_clean_kt,
        speeds.rough_air_kt,
        9.0,
        Theme::GREEN,
    );
    dial.band(
        ui,
        speeds.rough_air_kt,
        speeds.never_exceed_kt,
        9.0,
        Theme::YELLOW,
    );
    dial.band(
        ui,
        speeds.stall_flaps_kt,
        speeds.full_flaps_kt,
        17.0,
        Theme::WHITE,
    );
    for step in 0..=30_u8 {
        let kt = 30.0 + f64::from(step) * 5.0;
        let whole = step % 2 == 0;
        dial.tick(ui, kt, if whole { 18.0 } else { 11.0 });
        if step % 4 == 2 {
            let style = flight(12.0, Theme::WHITE).of(GroupId::Air);
            ui.canvas
                .text(dial.at(kt, 39.0), style, &format!("{kt:.0}"));
        }
    }
    let red = speeds.never_exceed_kt;
    ui.canvas
        .line(dial.at(red, 3.0), dial.at(red, 24.0), 4.0, Theme::RED);
    let Some(air) = scene.suite.sensed.air else {
        super::airspeed::failed(ui, Rect::centred(centre, 150.0, 150.0), "AIRSPEED\nFAIL");
        return;
    };
    value(
        ui,
        pt(centre.x, centre.y + 40.0),
        &format!("{:.0}", air.ias_kt),
        "KT",
        GroupId::Air,
    );
    if let Some(tas) = scene.suite.flight.tas_kt {
        ui.canvas.runs(
            pt(centre.x, centre.y + 66.0),
            Align::Centre,
            &[
                (flight(8.5, Theme::LABEL), "TAS "),
                (
                    flight(10.0, Theme::WHITE).of(GroupId::Air),
                    &format!("{tas:.0}"),
                ),
            ],
        );
    }
    if let Some(kt) = held_kt(scene.suite) {
        held(ui, &dial, kt, &format!("{kt:.0}"), "KT");
    }
    dial.hand(ui, dial.angle(air.ias_kt), LARGE - 20.0, 5.0);
}

/// What the director holds: a mark at the rim, and the figure above the gauge.
fn held(ui: &mut Ui<'_, '_, Act>, dial: &Dial, value: f64, text: &str, unit: &str) {
    ui.canvas.disc(dial.at(value, 4.0), 6.0, Theme::CYAN);
    let above = pt(dial.centre.x, dial.centre.y - dial.radius - 15.0);
    let plate = Rect::centred(above, 84.0, 22.0);
    ui.canvas.fill(plate, Theme::BLACK);
    ui.canvas.frame(plate, 1.5, Theme::EDGE);
    let cyan = flight(12.0, Theme::CYAN);
    let runs = [(cyan.of(GroupId::ApTargets), text), (cyan.sized(7.5), unit)];
    ui.canvas.runs(above, Align::Centre, &runs);
}

fn value(ui: &mut Ui<'_, '_, Act>, at: Point, text: &str, unit: &str, group: GroupId) {
    let plate = Rect::centred(at, 74.0, 24.0);
    ui.canvas.fill(plate, Theme::BLACK);
    ui.canvas.frame(plate, 1.0, Theme::EDGE);
    ui.canvas.runs(
        at,
        Align::Centre,
        &[
            (flight(13.0, Theme::WHITE).of(group), text),
            (flight(7.5, Theme::WHITE), unit),
        ],
    );
}

fn altimeter(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>, centre: Point) {
    let dial = Dial {
        centre,
        radius: LARGE,
        ends: [0.0, 10.0],
        sweep: [0.0, 360.0],
    };
    dial.face(ui);
    for step in 0..50_u8 {
        let hundreds = f64::from(step) / 5.0;
        let whole = step % 5 == 0;
        dial.tick(ui, hundreds, if whole { 18.0 } else { 10.0 });
        if whole {
            let style = flight(14.0, Theme::WHITE).of(GroupId::Altitude);
            ui.canvas
                .text(dial.at(hundreds, 36.0), style, &format!("{hundreds:.0}"));
        }
    }
    let suite = scene.suite;
    let setting = Rect::centred(pt(centre.x, centre.y - 38.0), 84.0, 22.0);
    ui.canvas.fill(setting, Theme::BLACK);
    ui.canvas.frame(setting, 1.0, Theme::EDGE);
    ui.hit(setting.inset(-8.0), Act::Enter(Entry::Baro));
    let inhg = suite.selections.baro_inhg;
    let pressure = suite.settings.units.pressure;
    let text = if pressure.is_metric() {
        format!("{:.0}", inhg * HPA_PER_INHG)
    } else {
        format!("{inhg:.2}")
    };
    let unit = pressure.letters();
    let cyan = flight(12.0, Theme::CYAN);
    ui.canvas.runs(
        setting.centre(),
        Align::Centre,
        &[(cyan.of(GroupId::Air), &text), (cyan.sized(7.5), unit)],
    );
    let bug = suite.selections.altitude_ft.rem_euclid(1_000.0) / 100.0;
    let marker = dial.at(bug, 4.0);
    ui.canvas.disc(marker, 6.0, Theme::CYAN);
    let Some(altitude) = suite.flight.altitude_ft else {
        super::airspeed::failed(ui, Rect::centred(centre, 150.0, 150.0), "ALTITUDE\nFAIL");
        return;
    };
    let text = format!("{:.0}", (altitude / 10.0).round() * 10.0);
    value(
        ui,
        pt(centre.x, centre.y + 42.0),
        &text,
        "FT",
        GroupId::Altitude,
    );
    let turn = |per: f64| dial.angle((altitude / per).rem_euclid(1.0) * 10.0);
    dial.hand(ui, turn(10_000.0), LARGE * 0.5, 7.0);
    dial.hand(ui, turn(1_000.0), LARGE - 20.0, 4.5);
    let selected = Rect::centred(pt(centre.x, centre.y - LARGE - 15.0), 96.0, 24.0);
    ui.canvas.fill(selected, Theme::BLACK);
    ui.canvas.frame(selected, 1.5, Theme::EDGE);
    ui.hit(selected, Act::Enter(Entry::Altitude));
    let text = format!("{:.0}", suite.selections.altitude_ft);
    ui.canvas.runs(
        selected.centre(),
        Align::Centre,
        &[
            (cyan.of(GroupId::Selections), &text),
            (cyan.sized(7.5), "FT"),
        ],
    );
}

fn turn(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>, centre: Point) {
    let dial = Dial {
        centre,
        radius: SMALL,
        ends: [-1.0, 1.0],
        sweep: [-90.0, 90.0],
    };
    dial.face(ui);
    let Some(attitude) = scene.suite.sensed.attitude else {
        return;
    };
    // A standard rate, three degrees a second, tips the aeroplane to its marks.
    let tip = (attitude.turn_rate_dps / 3.0 * 20.0).clamp(-40.0, 40.0) as f32;
    for side in [-90.0_f32, 90.0] {
        for deg in [0.0_f32, 20.0] {
            let angle = (side + deg * side.signum()).to_radians();
            ui.canvas.line(
                polar(centre, SMALL - 5.0, angle),
                polar(centre, SMALL - 19.0, angle),
                4.0,
                Theme::WHITE,
            );
        }
    }
    for (x, letter) in [(-52.0, "L"), (52.0, "R")] {
        ui.canvas.text(
            pt(centre.x + x, centre.y + 40.0),
            flight(12.0, Theme::WHITE),
            letter,
        );
    }
    ui.canvas.placed(centre, tip.to_radians(), |c| {
        c.line(pt(-74.0, 0.0), pt(74.0, 0.0), 6.0, Theme::WHITE);
        c.line(pt(-18.0, -12.0), pt(18.0, -12.0), 4.0, Theme::WHITE);
        c.disc(pt(0.0, 0.0), 9.0, Theme::WHITE);
    });
    ui.canvas.text(
        pt(centre.x, centre.y + 82.0),
        flight(8.5, Theme::LABEL),
        "2 MIN",
    );
}

fn climb(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>, centre: Point) {
    let dial = Dial {
        centre,
        radius: SMALL,
        ends: [-2_000.0, 2_000.0],
        sweep: [-260.0, 80.0],
    };
    dial.face(ui);
    for step in -20..=20_i8 {
        let fpm = f64::from(step) * 100.0;
        let whole = step % 5 == 0;
        dial.tick(ui, fpm, if whole { 15.0 } else { 8.0 });
        if whole {
            let style = flight(11.0, Theme::WHITE).of(GroupId::Air);
            let text = format!("{:.0}", fpm.abs() / 100.0);
            ui.canvas.text(dial.at(fpm, 31.0), style, &text);
        }
    }
    ui.canvas.text(
        pt(centre.x + 18.0, centre.y - 24.0),
        flight(8.0, Theme::LABEL),
        "100 FPM",
    );
    if let Some(air) = scene.suite.sensed.air {
        if let Some(fpm) = held_fpm(scene.suite) {
            held(ui, &dial, fpm, &format!("{fpm:+.0}"), "FPM");
        }
        dial.hand(ui, dial.angle(air.vs_fpm), SMALL - 16.0, 4.5);
        let text = format!("{:.0}", (air.vs_fpm / 50.0).round() * 50.0);
        value(
            ui,
            pt(centre.x, centre.y + 42.0),
            &text,
            "FPM",
            GroupId::Air,
        );
    }
}
