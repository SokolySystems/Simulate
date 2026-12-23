//! A light aircraft, an airport and a sky to fly the avionics in.

use crate::Suite;
use crate::aircraft::c172s;
use crate::command::Command;
use crate::earth::{FEET_PER_NM, LatLon, wrap_360};
use crate::navdata::{
    Airport, Airspace, AirwayLeg, ApproachGuidance, Edition, FixRole, NavDb, NavPoint, Obstacle,
    PointKind, ProcedureFix, ProcedureHead, ProcedureKind, Runway, RunwayEnd,
};
use crate::sensed::{
    AirData, Attitude, EngineSensors, GpsFix, NavGuidance, NavSignal, Sensed, Servos,
};

/// Seconds between two steps of the avionics.
pub(super) const STEP_S: f64 = 0.05;
/// Variation everywhere, degrees.
pub(super) const VARIATION_DEG: f64 = -11.0;
/// Where the test airport is.
pub(super) const FIELD: LatLon = LatLon::new(39.0, -75.5);
/// Its elevation, feet.
pub(super) const FIELD_FT: f64 = 50.0;
/// Its localizer, kilohertz.
pub(super) const LOCALIZER_KHZ: u32 = 110_300;
/// A station a hundred miles of sky around, kilohertz.
pub(super) const VOR_KHZ: u32 = 114_100;

/// A point of the test world.
pub(super) fn point(ident: &str, kind: PointKind, course_deg: f64, nm: f64) -> NavPoint {
    NavPoint {
        ident: ident.to_owned(),
        name: format!("{ident} POINT"),
        region: "XX".to_owned(),
        kind,
        at: FIELD.moved(course_deg, nm),
        elevation_ft: (kind == PointKind::Airport).then_some(FIELD_FT),
        khz: (kind == PointKind::Vor).then_some(VOR_KHZ),
        longest_runway_ft: (kind == PointKind::Airport).then_some(6_000.0),
        towered: false,
    }
}

/// One airport with a runway toward the east, its approaches, a station and an airway.
#[derive(Debug, Default)]
pub(super) struct World {
    /// Height of the ground from ten miles east on, feet.
    pub(super) ridge_ft: f64,
    /// Obstacles.
    pub(super) obstacles: Vec<Obstacle>,
    /// Airspaces.
    pub(super) airspaces: Vec<Airspace>,
}

impl World {
    fn points() -> Vec<NavPoint> {
        vec![
            point("KTST", PointKind::Airport, 0.0, 0.0),
            point("KFAR", PointKind::Airport, 0.0, 60.0),
            point("TSV", PointKind::Vor, 180.0, 10.0),
            point("ALPHA", PointKind::Fix, 270.0, 30.0),
            point("BRAVO", PointKind::Fix, 270.0, 20.0),
            point("CHARL", PointKind::Fix, 315.0, 25.0),
        ]
    }

    fn end(ident: &str, from_nm: f64, course: f64) -> RunwayEnd {
        RunwayEnd {
            ident: ident.to_owned(),
            threshold: FIELD.moved(course + 180.0, from_nm),
            course_deg: course,
            elevation_ft: FIELD_FT,
            glidepath_deg: Some(3.0),
            displaced_ft: 0.0,
        }
    }
}

impl NavDb for World {
    fn editions(&self) -> Vec<Edition> {
        vec![Edition::default()]
    }
    fn airport(&self, ident: &str) -> Option<Airport> {
        let point = Self::points()
            .into_iter()
            .find(|p| p.ident == ident && p.kind == PointKind::Airport)?;
        Some(Airport {
            point,
            city: "TESTVILLE".to_owned(),
            fuel: true,
            runways: vec![Runway {
                length_ft: 6_000.0,
                width_ft: 100.0,
                surface: "ASPH".to_owned(),
                lighted: true,
                ends: [Self::end("09", 0.5, 90.0), Self::end("27", 0.5, 270.0)],
            }],
            frequencies: Vec::new(),
        })
    }
    fn named(&self, ident: &str, _near: LatLon) -> Vec<NavPoint> {
        let named = |p: &NavPoint| p.ident == ident;
        Self::points().into_iter().filter(named).collect()
    }
    fn starting_with(&self, prefix: &str, _near: LatLon, limit: usize) -> Vec<NavPoint> {
        let starts = |p: &NavPoint| p.ident.starts_with(prefix);
        Self::points()
            .into_iter()
            .filter(starts)
            .take(limit)
            .collect()
    }
    fn searching(&self, _text: &str, _city: bool, _near: LatLon, _limit: usize) -> Vec<NavPoint> {
        Vec::new()
    }
    fn nearest(&self, kind: PointKind, near: LatLon, limit: usize) -> Vec<NavPoint> {
        let mut found: Vec<_> = Self::points()
            .into_iter()
            .filter(|p| p.kind == kind)
            .collect();
        found.sort_by(|a, b| a.at.distance_nm(near).total_cmp(&b.at.distance_nm(near)));
        found.truncate(limit);
        found
    }
    fn within(&self, _: [LatLon; 2], _: &[PointKind], _: usize) -> Vec<NavPoint> {
        Vec::new()
    }
    fn procedures(&self, _ident: &str) -> Vec<ProcedureHead> {
        let head = |key: &str, title: &str, guidance| ProcedureHead {
            key: key.to_owned(),
            title: title.to_owned(),
            kind: ProcedureKind::Approach,
            runway: Some("09".to_owned()),
            guidance,
            transitions: vec!["ALPHA".to_owned()],
        };
        vec![
            head("I09", "ILS 09", ApproachGuidance::Ils),
            head("R09", "RNAV 09", ApproachGuidance::Lpv),
        ]
    }
    fn procedure(&self, _: &str, _: &str, transition: Option<&str>) -> Vec<ProcedureFix> {
        let fix = |ident: &str, course, nm, role| ProcedureFix {
            point: point(ident, PointKind::Fix, course, nm),
            limit: None,
            role,
        };
        let mut fixes = vec![
            fix("INTER", 270.0, 12.0, FixRole::Enroute),
            fix("FINAL", 270.0, 6.5, FixRole::Final),
            fix("RW09", 270.0, 0.5, FixRole::MissedApproachPoint),
            fix("MISSD", 90.0, 8.0, FixRole::Missed),
        ];
        if transition.is_some() {
            fixes.insert(0, fix("ALPHA", 270.0, 30.0, FixRole::Initial));
        }
        fixes
    }
    fn airway_through(&self, route: &str, _through: &str) -> Vec<NavPoint> {
        self.airway(route, "CHARL", "TSV")
    }
    fn airway_legs(&self, _near: LatLon, _radius_nm: f64, _limit: usize) -> Vec<AirwayLeg> {
        Vec::new()
    }
    fn airway(&self, route: &str, from: &str, to: &str) -> Vec<NavPoint> {
        if route != "V1" || from != "CHARL" || to != "TSV" {
            return Vec::new();
        }
        ["CHARL", "BRAVO", "TSV"]
            .iter()
            .flat_map(|ident| self.named(ident, FIELD))
            .collect()
    }
    fn airspaces(&self, _near: LatLon, _radius_nm: f64) -> Vec<Airspace> {
        self.airspaces.clone()
    }
    fn obstacles(&self, _near: LatLon, _radius_nm: f64) -> Vec<Obstacle> {
        self.obstacles.clone()
    }
    fn terrain_ft(&self, at: LatLon) -> Option<f64> {
        let east = at.lon_deg > FIELD.moved(90.0, 10.0).lon_deg;
        Some(if east { self.ridge_ft } else { FIELD_FT })
    }
    fn variation_deg(&self, _at: LatLon) -> f64 {
        VARIATION_DEG
    }
}

/// The avionics in a light aircraft that does what the director asks.
pub(super) struct Flier {
    pub(super) suite: Suite,
    pub(super) world: World,
    pub(super) at: LatLon,
    pub(super) altitude_ft: f64,
    pub(super) heading_true: f64,
    pub(super) roll_deg: f64,
    pub(super) pitch_deg: f64,
    pub(super) tas_kt: f64,
    pub(super) vs_fpm: f64,
    /// Acceleration of full power in level flight, knots per second.
    pub(super) thrust: f64,
    /// Wind toward the north and the east, knots.
    pub(super) wind: [f64; 2],
    pub(super) gps: bool,
    pub(super) servos: Servos,
    pub(super) uptime_s: f64,
    /// The bank and pitch the pilot flies without the autopilot.
    pub(super) hands: Option<[f64; 2]>,
}

impl Flier {
    /// Level at 3000 feet and 100 knots, `nm` from the airport on the true bearing
    /// `course_deg`, heading `heading_true`.
    pub(super) fn at(course_deg: f64, nm: f64, heading_true: f64) -> Self {
        let mut flier = Self {
            suite: Suite::new(c172s("N12345")),
            world: World::default(),
            at: FIELD.moved(course_deg, nm),
            altitude_ft: 3_000.0,
            heading_true,
            roll_deg: 0.0,
            pitch_deg: 2.0,
            tas_kt: 105.0,
            vs_fpm: 0.0,
            thrust: 0.0,
            wind: [0.0; 2],
            gps: true,
            servos: Servos {
                available: true,
                ..Servos::default()
            },
            uptime_s: 100.0,
            hands: None,
        };
        flier.trim_for(105.0);
        flier.fly(1.0);
        flier
    }

    /// Sets the power that holds `tas_kt` in level flight.
    pub(super) fn trim_for(&mut self, tas_kt: f64) {
        self.thrust = drag(tas_kt);
    }

    pub(super) fn send(&mut self, command: Command) {
        self.suite.command(command, &self.world);
    }

    fn sensed(&self) -> Sensed {
        let (velocity_n, velocity_e) = self.velocity();
        let track = wrap_360(velocity_e.atan2(velocity_n).to_degrees());
        // Close enough below ten thousand feet: two percent a thousand feet.
        let ias = self.tas_kt / (1.0 + 0.017 * self.altitude_ft / 1_000.0);
        Sensed {
            uptime_s: self.uptime_s,
            utc_s: Some(1.8e9 + self.uptime_s),
            air: Some(AirData {
                ias_kt: ias,
                pressure_alt_ft: self.altitude_ft,
                vs_fpm: self.vs_fpm,
                oat_c: Some(15.0 - 0.002 * self.altitude_ft),
                aoa: Some(0.4),
            }),
            attitude: Some(Attitude {
                pitch_deg: self.pitch_deg,
                roll_deg: self.roll_deg,
                heading_deg: Some(wrap_360(self.heading_true - VARIATION_DEG)),
                turn_rate_dps: 0.0,
                lateral_g: 0.0,
                normal_g: 1.0 / self.roll_deg.to_radians().cos(),
            }),
            gps: self.gps.then_some(GpsFix {
                at: self.at,
                altitude_ft: self.altitude_ft,
                ground_speed_kt: velocity_n.hypot(velocity_e),
                track_deg: track,
                vertical_fpm: self.vs_fpm,
                accuracy_ft: 10.0,
                augmented: true,
            }),
            engine: EngineSensors::default(),
            nav: [self.receive(0), self.receive(1)],
            traffic: Some(Vec::new()),
            servos: self.servos,
            ..Sensed::default()
        }
    }

    fn receive(&self, receiver: usize) -> Option<NavSignal> {
        let khz = self.suite.radios.nav.get(receiver)?.active_khz;
        let guidance = match khz {
            LOCALIZER_KHZ => {
                // The antenna stands beyond the far end of the runway.
                let antenna = FIELD.moved(90.0, 0.7);
                let threshold = FIELD.moved(270.0, 0.5);
                let place = self.at.about(antenna, 270.0);
                let right = place.across_nm.atan2(place.along_nm).to_degrees();
                let out = self.at.distance_nm(threshold).max(0.05);
                let up = ((self.altitude_ft - FIELD_FT - 50.0) / (out * FEET_PER_NM)).atan();
                NavGuidance::Localizer {
                    course_deg: wrap_360(90.0 - VARIATION_DEG),
                    right_deg: right,
                    up_deg: Some(3.0 - up.to_degrees()),
                }
            }
            VOR_KHZ => {
                let station = point("TSV", PointKind::Vor, 180.0, 10.0).at;
                NavGuidance::Vor {
                    radial_deg: wrap_360(station.course_deg(self.at) - VARIATION_DEG),
                }
            }
            _ => return None,
        };
        Some(NavSignal {
            khz,
            ident: "TST".to_owned(),
            guidance,
            dme_nm: None,
        })
    }

    fn velocity(&self) -> (f64, f64) {
        let heading = self.heading_true.to_radians();
        let [north, east] = self.wind;
        (
            self.tas_kt * heading.cos() + north,
            self.tas_kt * heading.sin() + east,
        )
    }

    /// Flies for `seconds`.
    pub(super) fn fly(&mut self, seconds: f64) {
        let steps = (seconds / STEP_S).round() as u32;
        for _ in 0..steps {
            self.step();
        }
    }

    /// Flies until `done`, for at most `seconds`. True when it was done.
    pub(super) fn fly_until(&mut self, seconds: f64, done: impl Fn(&Self) -> bool) -> bool {
        let steps = (seconds / STEP_S).round() as u32;
        for _ in 0..steps {
            if done(self) {
                return true;
            }
            self.step();
        }
        done(self)
    }

    fn step(&mut self) {
        self.uptime_s += STEP_S;
        let sensed = self.sensed();
        self.suite.step(sensed, STEP_S, &self.world);
        let asked = self.suite.afcs.servo_commands().follow;
        let [roll, pitch] = match (asked, self.hands) {
            (Some(asked), _) => [asked.roll_deg, asked.pitch_deg],
            (None, Some(hands)) => hands,
            (None, None) => [self.roll_deg, self.pitch_deg],
        };
        self.roll_deg += (roll - self.roll_deg) * STEP_S / 0.7;
        self.pitch_deg += (pitch - self.pitch_deg) * STEP_S / 0.7;
        // The slower it flies, the more of the pitch is angle of attack.
        let incidence = 3.0 * (105.0 / self.tas_kt).powi(2) - 1.0;
        let climb = (self.pitch_deg - incidence).to_radians();
        let wanted = self.tas_kt * climb.sin() * FEET_PER_NM / 60.0;
        self.vs_fpm += (wanted - self.vs_fpm) * STEP_S / 0.8;
        self.altitude_ft += self.vs_fpm / 60.0 * STEP_S;
        let accel = self.thrust - drag(self.tas_kt) - 19.05 * climb.sin();
        self.tas_kt += accel * STEP_S;
        let turn = 1_091.0 * self.roll_deg.to_radians().tan() / self.tas_kt;
        self.heading_true = wrap_360(self.heading_true + turn * STEP_S);
        let (north, east) = self.velocity();
        let track = east.atan2(north).to_degrees();
        let nm = north.hypot(east) * STEP_S / 3_600.0;
        self.at = self.at.moved(track, nm);
    }

    /// The magnetic heading.
    pub(super) fn heading(&self) -> f64 {
        wrap_360(self.heading_true - VARIATION_DEG)
    }
}

/// Deceleration of the drag at `tas_kt`, knots per second.
fn drag(tas_kt: f64) -> f64 {
    let ratio = tas_kt / 105.0;
    1.1 * ratio * ratio + 0.6 / (ratio * ratio)
}
