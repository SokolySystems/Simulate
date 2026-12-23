use super::flights::{FLIGHTS_KEPT, Flight};
use super::track::{SavedTrack, TRACK_KEPT, TRACKS_SAVED};
use super::trail::{Trail, TrailPoint};
use super::*;
use crate::Command;
use crate::command::Setting;
use crate::demo::{FIELD, Flier};
use crate::suite::settings::{RecordMode, TrackColour, TrackInterval};
use alloc::borrow::ToOwned;
use alloc::string::String;
use alloc::vec::Vec;

const T0: f64 = 1.8e9;

/// A flight told second by second, without the rest of the avionics.
struct Pen {
    logs: Logs,
    setup: TrackSetup,
    now_s: f64,
    at: LatLon,
    track_deg: f64,
    speed_kt: f64,
    engine: bool,
    flying: bool,
}

impl Pen {
    fn new() -> Self {
        Self {
            logs: Logs::default(),
            setup: TrackSetup::default(),
            now_s: T0,
            at: FIELD,
            track_deg: 90.0,
            speed_kt: 120.0,
            engine: true,
            flying: true,
        }
    }

    fn run(&mut self, seconds: u32) {
        for _ in 0..seconds {
            self.now_s += 1.0;
            self.at = self.at.moved(self.track_deg, self.speed_kt / 3_600.0);
            let progress = Progress {
                at: Some(self.at),
                speed_kt: self.speed_kt,
                track_deg: self.track_deg,
                utc_s: Some(self.now_s),
                airport: Some(if self.at.distance_nm(FIELD) < 20.0 {
                    "KTST"
                } else {
                    "KFAR"
                }),
                engine_runs: self.engine,
                flying: self.flying,
            };
            self.logs.step(&progress, &self.setup, 1.0);
        }
    }

    fn stop(&mut self, seconds: u32) {
        (self.engine, self.flying) = (false, false);
        self.run(seconds);
        (self.engine, self.flying) = (true, true);
    }

    fn track(&mut self, command: TrackCommand) -> Result<(), Refusal> {
        let command = LogCommand::Track(command);
        self.logs.command(command, Some(self.now_s))
    }

    fn times(&self) -> Vec<f64> {
        self.logs.track.active.points().map(|p| p.utc_s).collect()
    }
}

#[test]
fn a_flight_lasts_as_long_as_the_engine_runs() {
    let mut pen = Pen::new();
    pen.run(1_200);
    let under_way = pen.logs.flights.listed(0).unwrap();
    assert_eq!(under_way.route(), "KTST-___");
    assert!(pen.logs.flights.flights.is_empty());
    pen.stop(5);
    let [flight] = pen.logs.flights.flights.as_slice() else {
        panic!("one flight");
    };
    assert_eq!(flight.route(), "KTST-KFAR");
    assert_eq!(flight.began_utc_s, Some(T0 + 1.0));
    assert_eq!(flight.ended_utc_s, Some(T0 + 1_201.0));
    assert!((flight.lasted_s - 1_200.0).abs() < 1.0);
    assert!((flight.distance_nm - 40.0).abs() < 0.1);
    assert!((flight.path.length_nm() - 40.0).abs() < 0.2);
    assert!(flight.path.len() > 50, "{}", flight.path.len());
}

#[test]
fn a_stop_of_less_than_ten_minutes_belongs_to_the_flight() {
    let mut pen = Pen::new();
    pen.run(600);
    pen.stop(599);
    pen.run(300);
    pen.stop(1);
    assert_eq!(pen.logs.flights.flights.len(), 1);
    let flight = &pen.logs.flights.flights[0];
    assert!((flight.lasted_s - 900.0).abs() < 1.0, "engine hours only");
    pen.stop(601);
    pen.run(300);
    pen.stop(1);
    assert_eq!(pen.logs.flights.flights.len(), 2);
}

#[test]
fn an_engine_run_on_the_ground_is_no_flight() {
    let mut pen = Pen::new();
    pen.flying = false;
    pen.run(100);
    pen.stop(1);
    assert!(pen.logs.flights.flights.is_empty());
}

#[test]
fn fifty_flights_are_kept_and_can_be_deleted() {
    let mut pen = Pen::new();
    for _ in 0..FLIGHTS_KEPT + 3 {
        pen.run(2);
        pen.stop(700);
    }
    assert_eq!(pen.logs.flights.flights.len(), FLIGHTS_KEPT);
    let latest = pen.logs.flights.flights[0].began_utc_s;
    pen.logs.command(LogCommand::DeleteFlight(0), None).unwrap();
    assert_eq!(pen.logs.flights.flights.len(), FLIGHTS_KEPT - 1);
    assert_ne!(pen.logs.flights.flights[0].began_utc_s, latest);
    let missing = pen.logs.command(LogCommand::DeleteFlight(49), None);
    assert_eq!(missing, Err(Refusal::NoSuchItem));
    // The flight under way heads the list.
    pen.run(50);
    let filed = pen.logs.flights.flights.clone();
    pen.logs.command(LogCommand::DeleteFlight(0), None).unwrap();
    assert_eq!(pen.logs.flights.flights, filed);
    pen.run(1);
    assert!(pen.logs.flights.current.as_ref().unwrap().lasted_s < 2.0);
    pen.logs.command(LogCommand::DeleteFlight(1), None).unwrap();
    assert_eq!(pen.logs.flights.flights, filed[1..]);
    pen.logs.command(LogCommand::DeleteFlights, None).unwrap();
    assert!(pen.logs.flights.listed(0).is_none());
}

#[test]
fn a_place_is_recorded_by_time_or_by_distance() {
    let mut pen = Pen::new();
    pen.setup.interval = TrackInterval::Time(10);
    pen.run(61);
    let apart: Vec<_> = pen.times().windows(2).map(|w| w[1] - w[0]).collect();
    assert_eq!(apart, [10.0; 6]);
    pen.track(TrackCommand::Clear).unwrap();
    pen.setup.interval = TrackInterval::Distance(0.5);
    // Half a mile takes fifteen seconds at 120 knots, and the step after it is seen.
    pen.run(70);
    let apart: Vec<_> = pen.times().windows(2).map(|w| w[1] - w[0]).collect();
    assert!(apart.iter().all(|s| (15.0..=16.0).contains(s)), "{apart:?}");
}

#[test]
fn the_automatic_interval_keeps_what_the_track_needs() {
    let mut pen = Pen::new();
    pen.run(140);
    assert_eq!(
        pen.logs.track.active.len(),
        1,
        "a straight line needs no more"
    );
    for _ in 0..60 {
        pen.track_deg += 3.0;
        pen.run(1);
    }
    let turn = pen.logs.track.active.len();
    assert!((6..=40).contains(&turn), "{turn} places in half a circle");
    pen.run(100);
    assert!(pen.logs.track.active.len() <= turn + 2);
}

#[test]
fn a_full_log_wraps_or_stops() {
    let mut pen = Pen::new();
    pen.setup.interval = TrackInterval::Time(1);
    pen.run(TRACK_KEPT as u32 + 100);
    assert_eq!(pen.logs.track.active.len(), TRACK_KEPT);
    assert!((pen.logs.track.used_percent() - 100.0).abs() < 1e-9);
    assert_eq!(pen.times()[0], T0 + 101.0, "the oldest places have gone");
    assert_eq!(*pen.times().last().unwrap(), pen.now_s);
    pen.track(TrackCommand::Clear).unwrap();
    pen.setup.record = RecordMode::Fill;
    pen.run(TRACK_KEPT as u32 + 100);
    assert_eq!(pen.logs.track.active.len(), TRACK_KEPT);
    assert!(pen.logs.track.full);
    pen.track(TrackCommand::Clear).unwrap();
    pen.run(5);
    assert!(!pen.logs.track.full);
    assert!(!pen.logs.track.active.is_empty(), "it records again");
}

#[test]
fn a_part_of_the_track_is_saved() {
    const DAY: u32 = 86_400;
    let mut pen = Pen::new();
    pen.setup.interval = TrackInterval::Time(600);
    pen.speed_kt = 1.0;
    pen.run(8 * DAY);
    let saved = |pen: &mut Pen, part| {
        pen.track(TrackCommand::Save(part)).unwrap();
        let track = pen.logs.track.saved.last().unwrap();
        let first = track.trail.points().next().unwrap();
        let last = track.trail.points().last().unwrap();
        (first.utc_s, last.utc_s)
    };
    let (first, last) = saved(&mut pen, TrackPart::Entire);
    assert_eq!(first, T0 + 1.0);
    let (day, end) = saved(&mut pen, TrackPart::PastDay);
    assert!((pen.now_s - day - f64::from(DAY)).abs() < 601.0);
    assert_eq!(end, last);
    let (week, _) = saved(&mut pen, TrackPart::PastWeek);
    assert!((pen.now_s - week - 7.0 * f64::from(DAY)).abs() < 601.0);
    let dates = [T0 + 90_000.0, T0 + 80_000.0];
    let (from, to) = saved(&mut pen, TrackPart::Dates(dates));
    assert!(from >= dates[1] && to <= dates[0]);
    let names: Vec<_> = pen.logs.track.saved.iter().map(|t| &t.name).collect();
    assert_eq!(names, ["Track 01", "Track 02", "Track 03", "Track 04"]);
    let none = pen.track(TrackCommand::Save(TrackPart::Dates([0.0, 10.0])));
    assert_eq!(none, Err(LogRefusal::NothingRecorded.into()));
}

#[test]
fn a_flight_of_the_log_is_saved_as_a_track() {
    let mut pen = Pen::new();
    pen.setup.interval = TrackInterval::Time(10);
    pen.run(600);
    pen.stop(700);
    pen.run(300);
    pen.track(TrackCommand::Save(TrackPart::Flight(1))).unwrap();
    let trail = &pen.logs.track.saved[0].trail;
    assert_eq!(trail.points().next().unwrap().utc_s, T0 + 1.0);
    assert!(trail.points().last().unwrap().utc_s <= T0 + 601.0);
    let missing = pen.track(TrackCommand::Save(TrackPart::Flight(2)));
    assert_eq!(missing, Err(Refusal::NoSuchItem));
}

#[test]
fn fifteen_tracks_are_saved_named_coloured_and_deleted() {
    let mut pen = Pen::new();
    pen.run(10);
    for _ in 0..TRACKS_SAVED {
        pen.track(TrackCommand::Save(TrackPart::Entire)).unwrap();
    }
    let full = pen.track(TrackCommand::Save(TrackPart::Entire));
    assert_eq!(full, Err(LogRefusal::TrackMemoryFull.into()));
    let name = |text: &str| TrackCommand::Rename(0, text.to_owned());
    assert_eq!(
        pen.track(name("Track 02")),
        Err(LogRefusal::TrackExists.into())
    );
    assert_eq!(pen.track(name("  ")), Err(Refusal::ValueOutOfRange));
    pen.track(name(" Coast ")).unwrap();
    pen.track(TrackCommand::Colour(0, TrackColour::Red))
        .unwrap();
    pen.track(TrackCommand::Show(0, true)).unwrap();
    let SavedTrack {
        name,
        colour,
        shown,
        ..
    } = &pen.logs.track.saved[0];
    assert_eq!(
        (name.as_str(), *colour, *shown),
        ("Coast", TrackColour::Red, true)
    );
    pen.track(TrackCommand::Delete(0)).unwrap();
    assert_eq!(pen.logs.track.saved[0].name, "Track 02");
    // A name that has become free is given again.
    pen.track(TrackCommand::Save(TrackPart::Entire)).unwrap();
    assert_eq!(pen.logs.track.saved.last().unwrap().name, "Track 01");
    pen.track(TrackCommand::DeleteAll).unwrap();
    assert!(pen.logs.track.saved.is_empty());
}

#[test]
fn a_trail_gives_back_what_it_was_given() {
    let points: Vec<_> = (0..200)
        .map(|index| TrailPoint {
            at: FIELD.moved(f64::from(index) * 7.0, f64::from(index)),
            utc_s: T0 + f64::from(index) * 13.0,
        })
        .collect();
    let mut trail: Trail = points.iter().copied().collect();
    let close = |trail: &Trail, points: &[TrailPoint]| {
        assert_eq!(trail.len(), points.len());
        for (kept, given) in trail.points().zip(points) {
            assert!(kept.at.distance_nm(given.at) < 0.001);
            assert_eq!(kept.utc_s, given.utc_s);
        }
    };
    close(&trail, &points);
    trail.drop_first();
    trail.drop_first();
    close(&trail, &points[2..]);
    let bytes = postcard::to_allocvec(&trail).unwrap();
    let copy: Trail = postcard::from_bytes(&bytes).unwrap();
    assert_eq!(copy, trail);
    assert!(bytes.len() < 198 * 9, "{} bytes", bytes.len());
}

#[test]
fn the_avionics_log_their_own_flight() {
    let mut flier = Flier::touring();
    flier.fly(60.0);
    let flight: &Flight = flier.suite.logs.flights.current.as_ref().unwrap();
    assert_eq!(flight.from, "KTST");
    assert!((flight.lasted_s - 60.0).abs() < 2.0, "{}", flight.lasted_s);
    let mut track = flier.suite.settings.track;
    (track.interval, track.record) = (TrackInterval::Time(1), RecordMode::Fill);
    flier.send(Command::Set(Setting::Track(track)));
    flier.fly(20.0);
    assert!(flier.suite.logs.track.active.len() >= 19);
    let refused = LogCommand::Track(TrackCommand::Rename(3, String::from("X")));
    let answer = flier.ask(Command::Log(refused));
    assert_eq!(answer, Err(Refusal::NoSuchItem));
}
